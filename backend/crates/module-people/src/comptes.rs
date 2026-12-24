//! Accès d'un tuteur ou d'un élève à l'application : invitation par le
//! mécanisme du socle, ou rattachement d'un compte déjà membre (FR-STD-011).
//!
//! La personne garde l'identifiant de son invitation ; l'acceptation la relie
//! au compte créé (migration 0032). Aucun rapprochement par adresse : une
//! adresse partagée ou mal saisie donnerait le dossier au mauvais compte.

use axum::body::to_bytes;
use axum::extract::{Extension, State};
use axum::http::{HeaderMap, StatusCode};
use axum::response::IntoResponse;
use axum::{Json, response::Response};
use kernel::texte::nom_affiche;
use serde::Deserialize;
use serde_json::{Value, json};
use socle::{Acteur, AppState, Corps, ErreurApi, Operation, Resultat};
use sqlx::FromRow;
use uuid::Uuid;

use crate::commun::{Controle, Identifiant};
use crate::{eleves, tuteurs};

#[derive(Debug, Default, Deserialize)]
#[serde(default)]
pub struct AccesSaisie {
    email: Option<String>,
    /// Confirme que le membre déjà connu sous cette adresse est la même
    /// personne (un enseignant qui est aussi parent, par exemple).
    confirm_existing: bool,
}

fn adresse(saisie: &AccesSaisie) -> Result<String, ErreurApi> {
    let mut controle = Controle::default();
    let email = controle.email("email", saisie.email.as_deref());
    if saisie.email.as_deref().is_none_or(|v| v.trim().is_empty()) {
        controle.signaler("email", "Indiquez l'adresse e-mail à inviter.");
    }
    controle.terminer()?;
    Ok(email.unwrap_or_default())
}

pub async fn ouvrir_acces_tuteur(
    acteur: Acteur,
    State(etat): State<AppState>,
    Identifiant(tuteur): Identifiant,
    entetes: HeaderMap,
    Corps(saisie): Corps<AccesSaisie>,
) -> Resultat {
    let mut op = acteur.ouvrir(&etat, "parent.link.manage").await?;
    op.exiger("user.create")?;
    let perimetre = tuteurs::exiger_tuteur_visible(&mut op, "parent.link.manage", tuteur).await?;
    let email = adresse(&saisie)?;
    let (personne, statut, compte): (Uuid, String, Option<Uuid>) = sqlx::query_as(
        "SELECT g.person_id, g.status, p.user_id
         FROM guardians g JOIN persons p ON p.tenant_id = g.tenant_id AND p.id = g.person_id
         WHERE g.tenant_id = $1 AND g.id = $2 FOR UPDATE",
    )
    .bind(acteur.tenant_id())
    .bind(tuteur)
    .fetch_one(&mut *op)
    .await?;
    if statut != "active" {
        return Err(ErreurApi::conflit(
            "GUARDIAN_INACTIVE",
            "Cette fiche de tuteur est désactivée.",
        ));
    }
    exiger_sans_compte(compte)?;
    let lien_verifie: bool = sqlx::query_scalar(
        "SELECT EXISTS (SELECT 1 FROM guardian_students
          WHERE tenant_id = $1 AND guardian_id = $2 AND status = 'active'
            AND verified_at IS NOT NULL)",
    )
    .bind(acteur.tenant_id())
    .bind(tuteur)
    .fetch_one(&mut *op)
    .await?;
    if !lien_verifie {
        return Err(ErreurApi::conflit(
            "LINK_NOT_VERIFIED",
            "Vérifiez d'abord le lien entre ce tuteur et au moins un élève.",
        ));
    }
    if let Some(membre) = Membre::trouver(&mut op, &email).await? {
        membre
            .rattacher_tuteur(&mut op, tuteur, personne, saisie.confirm_existing)
            .await?;
        let corps = tuteurs::charger_un(&mut op, tuteur, &perimetre).await?;
        op.valider().await?;
        return Ok(Json(json!({ "status": "linked", "guardian": corps })).into_response());
    }
    op.valider().await?;

    let invitation = inviter(&etat, &acteur, entetes, &email, "PARENT").await?;
    let mut op = acteur.ouvrir(&etat, "parent.link.manage").await?;
    memoriser_invitation(&mut op, personne, &invitation).await?;
    let corps = tuteurs::charger_un(&mut op, tuteur, &perimetre).await?;
    op.valider().await?;
    Ok(reponse_invitation(&invitation, "guardian", corps))
}

/// Accès de l'élève à ses propres données publiées (rôle ELEVE).
pub async fn ouvrir_acces_eleve(
    acteur: Acteur,
    State(etat): State<AppState>,
    Identifiant(eleve): Identifiant,
    entetes: HeaderMap,
    Corps(saisie): Corps<AccesSaisie>,
) -> Resultat {
    let mut op = acteur.ouvrir(&etat, "student.update").await?;
    op.exiger("user.create")?;
    let perimetre = eleves::exiger_visible(&mut op, "student.update", eleve).await?;
    let email = adresse(&saisie)?;
    let (personne, statut, compte): (Uuid, String, Option<Uuid>) = sqlx::query_as(
        "SELECT s.person_id, s.status, p.user_id
         FROM students s JOIN persons p ON p.tenant_id = s.tenant_id AND p.id = s.person_id
         WHERE s.tenant_id = $1 AND s.id = $2 FOR UPDATE",
    )
    .bind(acteur.tenant_id())
    .bind(eleve)
    .fetch_one(&mut *op)
    .await?;
    eleves::exiger_non_archive(&statut)?;
    exiger_sans_compte(compte)?;
    if let Some(membre) = Membre::trouver(&mut op, &email).await? {
        // Le compte d'un parent ou d'un agent ne devient jamais celui de l'élève.
        return Err(membre.refus("Cette adresse est déjà celle du compte de"));
    }
    op.valider().await?;

    let invitation = inviter(&etat, &acteur, entetes, &email, "ELEVE").await?;
    let mut op = acteur.ouvrir(&etat, "student.update").await?;
    memoriser_invitation(&mut op, personne, &invitation).await?;
    let corps = eleves::fiche(&mut op, eleve, &perimetre).await?;
    op.valider().await?;
    Ok(reponse_invitation(&invitation, "student", corps))
}

fn exiger_sans_compte(compte: Option<Uuid>) -> Result<(), ErreurApi> {
    if compte.is_some() {
        Err(ErreurApi::conflit(
            "ACCOUNT_ALREADY_LINKED",
            "Cette personne a déjà un compte.",
        ))
    } else {
        Ok(())
    }
}

/// Membre actif de l'établissement utilisant déjà l'adresse.
#[derive(FromRow)]
struct Membre {
    user_id: Uuid,
    person_id: Option<Uuid>,
    last_name: Option<String>,
    middle_name: Option<String>,
    first_name: Option<String>,
    guardian_id: Option<Uuid>,
}

impl Membre {
    async fn trouver(op: &mut Operation<'_>, email: &str) -> Result<Option<Self>, ErreurApi> {
        Ok(sqlx::query_as(
            "SELECT m.user_id, p.id AS person_id, p.last_name, p.middle_name, p.first_name,
                    g.id AS guardian_id
             FROM iam_trouver_utilisateur($2) u
             JOIN tenant_memberships m
               ON m.tenant_id = $1 AND m.user_id = u.user_id AND m.status = 'active'
             LEFT JOIN persons p ON p.tenant_id = m.tenant_id AND p.user_id = m.user_id
             LEFT JOIN guardians g ON g.tenant_id = p.tenant_id AND g.person_id = p.id",
        )
        .bind(op.acteur.tenant_id())
        .bind(email)
        .fetch_optional(&mut **op)
        .await?)
    }

    fn nom(&self) -> Option<String> {
        let (nom, prenom) = (self.last_name.as_deref()?, self.first_name.as_deref()?);
        Some(nom_affiche(nom, self.middle_name.as_deref(), prenom))
    }

    fn refus(&self, debut: &str) -> ErreurApi {
        let titulaire = self
            .nom()
            .unwrap_or_else(|| "un membre de l'établissement".to_string());
        ErreurApi::conflit(
            "ACCOUNT_LINKED_TO_OTHER_PERSON",
            format!("{debut} {titulaire}. Chaque personne doit utiliser sa propre adresse."),
        )
    }

    /// Relie le tuteur au compte du membre. Si ce compte a déjà sa fiche de
    /// personne (enseignant, employé), le profil de tuteur la rejoint : une
    /// personne, plusieurs profils (DM-Q05).
    async fn rattacher_tuteur(
        &self,
        op: &mut Operation<'_>,
        tuteur: Uuid,
        personne: Uuid,
        confirme: bool,
    ) -> Result<(), ErreurApi> {
        if self.guardian_id.is_some() {
            return Err(self.refus("Cette adresse est déjà celle du compte du tuteur"));
        }
        if !confirme {
            let message = match self.nom() {
                Some(nom) => format!(
                    "Cette adresse est celle du compte de {nom}. Confirmez qu'il s'agit de la même personne."
                ),
                None => "Cette adresse est celle d'un membre de l'établissement. Confirmez qu'il s'agit de la même personne.".to_string(),
            };
            return Err(ErreurApi::conflit("ACCOUNT_IS_MEMBER", message)
                .avec_donnees(json!({ "display_name": self.nom() })));
        }
        let tenant = op.acteur.tenant_id();
        let finale = match self.person_id {
            None => {
                sqlx::query(
                    "UPDATE persons SET user_id = $3, updated_at = now(), version = version + 1
                     WHERE tenant_id = $1 AND id = $2",
                )
                .bind(tenant)
                .bind(personne)
                .bind(self.user_id)
                .execute(&mut **op)
                .await?;
                personne
            }
            Some(existante) => {
                // Les coordonnées connues du tuteur complètent la fiche gardée.
                sqlx::query(
                    "UPDATE persons cible
                     SET phone = coalesce(cible.phone, source.phone),
                         email = coalesce(cible.email, source.email),
                         address = coalesce(cible.address, source.address),
                         updated_at = now(), version = cible.version + 1
                     FROM persons source
                     WHERE cible.tenant_id = $1 AND cible.id = $2
                       AND source.tenant_id = $1 AND source.id = $3",
                )
                .bind(tenant)
                .bind(existante)
                .bind(personne)
                .execute(&mut **op)
                .await?;
                sqlx::query(
                    "UPDATE guardians SET person_id = $3, updated_at = now(), version = version + 1
                     WHERE tenant_id = $1 AND id = $2",
                )
                .bind(tenant)
                .bind(tuteur)
                .bind(existante)
                .execute(&mut **op)
                .await?;
                // La fiche en double disparaît si aucun autre profil ne l'utilise.
                sqlx::query(
                    "DELETE FROM persons p
                     WHERE p.tenant_id = $1 AND p.id = $2 AND p.user_id IS NULL
                       AND NOT EXISTS (SELECT 1 FROM guardians x
                                       WHERE x.tenant_id = p.tenant_id AND x.person_id = p.id)
                       AND NOT EXISTS (SELECT 1 FROM students x
                                       WHERE x.tenant_id = p.tenant_id AND x.person_id = p.id)
                       AND NOT EXISTS (SELECT 1 FROM employees x
                                       WHERE x.tenant_id = p.tenant_id AND x.person_id = p.id)
                       AND NOT EXISTS (SELECT 1 FROM teachers x
                                       WHERE x.tenant_id = p.tenant_id AND x.person_id = p.id)",
                )
                .bind(tenant)
                .bind(personne)
                .execute(&mut **op)
                .await?;
                existante
            }
        };
        op.auditer(
            "person.account_linked",
            "person",
            Some(finale),
            Some(&json!({ "person_id": personne, "user_id": null })),
            Some(&json!({
                "person_id": finale, "user_id": self.user_id, "guardian_id": tuteur,
            })),
        )
        .await
    }
}

struct Invitation {
    id: Uuid,
    email: String,
    expiration: Value,
    envoyee: bool,
}

/// Appelle l'endpoint d'invitation du socle, qui revérifie `user.create`,
/// refuse l'escalade de droits, audite et envoie l'e-mail.
async fn inviter(
    etat: &AppState,
    acteur: &Acteur,
    entetes: HeaderMap,
    email: &str,
    role: &str,
) -> Result<Invitation, ErreurApi> {
    let reponse = socle::iam::creer_invitation(
        State(etat.clone()),
        Extension(acteur.contexte.clone()),
        entetes,
        Json(json!({ "email": email, "role_code": role })),
    )
    .await;
    if reponse.status() != StatusCode::CREATED {
        return Err(reponse.into());
    }
    let octets = to_bytes(reponse.into_body(), 64 * 1024)
        .await
        .map_err(|err| ErreurApi::interne(&err))?;
    let corps: Value = serde_json::from_slice(&octets).map_err(|err| ErreurApi::interne(&err))?;
    let id = corps["invitation"]["id"]
        .as_str()
        .and_then(|brut| Uuid::parse_str(brut).ok())
        .ok_or_else(|| ErreurApi::interne(&"invitation sans identifiant"))?;
    Ok(Invitation {
        id,
        email: email.to_string(),
        expiration: corps["invitation"]["expires_at"].clone(),
        envoyee: corps["invitation_email_sent"] == json!(true),
    })
}

async fn memoriser_invitation(
    op: &mut Operation<'_>,
    personne: Uuid,
    invitation: &Invitation,
) -> Result<(), ErreurApi> {
    sqlx::query(
        "UPDATE persons SET invitation_id = $3, updated_at = now()
         WHERE tenant_id = $1 AND id = $2 AND user_id IS NULL",
    )
    .bind(op.acteur.tenant_id())
    .bind(personne)
    .bind(invitation.id)
    .execute(&mut **op)
    .await?;
    Ok(())
}

/// Le jeton d'activation n'est jamais relayé : il ne part que par e-mail.
fn reponse_invitation(invitation: &Invitation, cle: &str, fiche: Value) -> Response {
    let mut corps = json!({
        "status": "invited",
        "email": invitation.email,
        "expires_at": invitation.expiration,
        "email_sent": invitation.envoyee,
    });
    corps[cle] = fiche;
    (StatusCode::CREATED, Json(corps)).into_response()
}
