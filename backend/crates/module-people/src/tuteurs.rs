//! Tuteurs et liens avec les élèves (US-07-03). Un lien n'ouvre l'accès au
//! parent que s'il est actif et vérifié (BR-STD-07).

use axum::Json;
use axum::extract::{Query, State};
use axum::http::StatusCode;
use axum::response::IntoResponse;
use chrono::{DateTime, Utc};
use serde::Deserialize;
use serde_json::{Value, json};
use socle::{Acteur, AppState, Corps, ErreurApi, Operation, Pagination, Perimetre, Resultat, page};
use sqlx::FromRow;
use uuid::Uuid;

use crate::commun::{
    Controle, Identifiant, Identite, IdentiteSaisie, classe_ref, ecart, eleve_ref, motif_contenu,
    motifs_recherche, personne_ref,
};
use crate::eleves::exiger_visible;

/// Un enfant inscrit (`e`) dans l'une des classes `$visibles`, ou préinscrit dans une
/// classe dont l'acteur a la charge (`$charge`) : la règle de `eleves_couverts`.
macro_rules! enfant_couvert {
    ($visibles:literal, $charge:literal) => {
        concat!(
            "(e.status = 'active' AND e.class_id = ANY(",
            $visibles,
            ") OR e.status = 'draft' AND e.class_id = ANY(",
            $charge,
            "))"
        )
    };
}

const RELATIONS: [&str; 7] = [
    "father",
    "mother",
    "guardian",
    "grandparent",
    "sibling",
    "uncle_aunt",
    "other",
];
const TUTEURS_MAX: usize = 6;
/// Colonnes triables ; `-champ` pour l'ordre inverse.
const TRIS: [&str; 4] = ["name", "phone", "children", "account"];

/// Tuteur à rattacher : `guardian_id` pour une fiche existante, sinon
/// l'identité d'un nouveau tuteur.
#[derive(Debug, Default, Deserialize)]
#[serde(default)]
pub struct LienSaisie {
    guardian_id: Option<String>,
    #[serde(flatten)]
    identite: IdentiteSaisie,
    occupation: Option<String>,
    relationship_type: Option<String>,
    is_primary: Option<bool>,
    is_legal: bool,
    confirm_duplicate: bool,
}

pub struct Lien {
    source: Source,
    relation: String,
    principal: bool,
    legal: bool,
}

enum Source {
    Existant(Uuid),
    Nouveau {
        identite: Box<Identite>,
        profession: Option<String>,
    },
}

fn controler(controle: &mut Controle, saisie: &LienSaisie, principal: bool) -> Lien {
    let relation = controle.choix(
        "relationship_type",
        saisie.relationship_type.as_deref(),
        &RELATIONS,
    );
    if saisie
        .relationship_type
        .as_deref()
        .is_none_or(|valeur| valeur.trim().is_empty())
    {
        controle.signaler("relationship_type", "Indiquez le lien avec l'élève.");
    }
    let source = match controle.uuid("guardian_id", saisie.guardian_id.as_deref()) {
        Some(id) => Source::Existant(id),
        None => {
            let identite = Identite::controler(controle, &saisie.identite, "du tuteur");
            let contact_saisi = [&saisie.identite.phone, &saisie.identite.email]
                .iter()
                .any(|valeur| valeur.as_deref().is_some_and(|v| !v.trim().is_empty()));
            if principal && !contact_saisi {
                controle.signaler(
                    "phone",
                    "Indiquez un téléphone ou une adresse e-mail pour joindre le tuteur principal.",
                );
            }
            Source::Nouveau {
                identite: Box::new(identite),
                profession: controle.texte("occupation", saisie.occupation.as_deref(), 120),
            }
        }
    };
    Lien {
        source,
        relation: relation.unwrap_or_default(),
        principal,
        legal: saisie.is_legal,
    }
}

/// Tuteurs fournis à la création d'un élève : au moins un, un seul principal
/// (le premier à défaut).
pub fn controler_liste(controle: &mut Controle, saisies: &[LienSaisie]) -> Vec<Lien> {
    if saisies.is_empty() {
        controle.signaler("guardians", "Ajoutez au moins un tuteur.");
        return Vec::new();
    }
    if saisies.len() > TUTEURS_MAX {
        controle.signaler("guardians", "Six tuteurs au plus par élève.");
        return Vec::new();
    }
    let designes = saisies
        .iter()
        .filter(|saisie| saisie.is_primary == Some(true))
        .count();
    if designes > 1 {
        controle.signaler("guardians", "Un seul tuteur principal est possible.");
    }
    let liens: Vec<Lien> = saisies
        .iter()
        .enumerate()
        .map(|(rang, saisie)| {
            let principal = saisie.is_primary == Some(true) || (designes == 0 && rang == 0);
            controle.sous(&format!("guardians.{rang}"), |controle| {
                self::controler(controle, saisie, principal)
            })
        })
        .collect();
    let mut existants: Vec<Uuid> = liens.iter().filter_map(Lien::existant).collect();
    existants.sort_unstable();
    if existants.windows(2).any(|paire| paire[0] == paire[1]) {
        controle.signaler("guardians", "Le même tuteur est indiqué deux fois.");
    }
    liens
}

impl Lien {
    fn existant(&self) -> Option<Uuid> {
        match self.source {
            Source::Existant(id) => Some(id),
            Source::Nouveau { .. } => None,
        }
    }

    /// Ce qui fait reconnaître ce tuteur chez un autre élève : sa fiche ou son
    /// nom, et son téléphone.
    pub fn reperes(&self) -> (String, Option<String>) {
        match &self.source {
            Source::Existant(id) => (id.to_string(), None),
            Source::Nouveau { identite, .. } => (identite.cle(), identite.telephone.clone()),
        }
    }
}

/// Tuteurs du périmètre déjà enregistrés sous le même nom, par position dans
/// la liste.
pub async fn doublons(
    op: &mut Operation<'_>,
    liens: &[Lien],
    perimetre: &Perimetre,
) -> Result<Vec<Value>, ErreurApi> {
    let mut trouves = Vec::new();
    for (rang, lien) in liens.iter().enumerate() {
        let Source::Nouveau { identite, .. } = &lien.source else {
            continue;
        };
        let homonymes: Vec<Uuid> = sqlx::query_scalar(concat!(
            "SELECT g.id FROM guardians g
             JOIN persons p ON p.tenant_id = g.tenant_id AND p.id = g.person_id
             WHERE g.tenant_id = $1 AND g.status = 'active'
               AND (SELECT array_agg(mot ORDER BY mot COLLATE \"C\")
                    FROM regexp_split_to_table(p.search_name, ' ') AS mot) = $2::text[]
               AND ($3 OR EXISTS (
                    SELECT 1 FROM guardian_students gs
                    JOIN enrollments e
                      ON e.tenant_id = gs.tenant_id AND e.student_id = gs.student_id
                    WHERE gs.tenant_id = g.tenant_id AND gs.guardian_id = g.id
                      AND gs.status = 'active' AND ",
            enfant_couvert!("$4", "$5"),
            "))
             ORDER BY g.created_at LIMIT 5",
        ))
        .bind(op.acteur.tenant_id())
        .bind(identite.mots())
        .bind(perimetre.complet)
        .bind(perimetre.classes_visibles())
        .bind(&perimetre.classes)
        .fetch_all(&mut **op)
        .await?;
        if !homonymes.is_empty() {
            trouves.push(json!({
                "index": rang, "matches": charger(op, &homonymes, perimetre).await?,
            }));
        }
    }
    Ok(trouves)
}

/// Crée le tuteur si besoin et le lien, non vérifié. Un lien terminé est
/// rouvert, à vérifier de nouveau. Un tuteur existant doit être visible avec
/// `permission` : le lien ouvre sa fiche.
pub async fn rattacher(
    op: &mut Operation<'_>,
    permission: &str,
    eleve: Uuid,
    lien: &Lien,
) -> Result<Uuid, ErreurApi> {
    let tenant = op.acteur.tenant_id();
    let tuteur = match &lien.source {
        Source::Existant(id) => {
            exiger_tuteur_visible(op, permission, *id).await?;
            let actif: bool = sqlx::query_scalar(
                "SELECT status = 'active' FROM guardians WHERE tenant_id = $1 AND id = $2",
            )
            .bind(tenant)
            .bind(id)
            .fetch_one(&mut **op)
            .await?;
            if !actif {
                return Err(ErreurApi::conflit(
                    "GUARDIAN_INACTIVE",
                    "Cette fiche de tuteur est désactivée.",
                ));
            }
            *id
        }
        Source::Nouveau {
            identite,
            profession,
        } => {
            let personne = identite.inserer(op).await?;
            let id = Uuid::now_v7();
            sqlx::query(
                "INSERT INTO guardians (id, tenant_id, person_id, occupation) VALUES ($1, $2, $3, $4)",
            )
            .bind(id)
            .bind(tenant)
            .bind(personne)
            .bind(profession)
            .execute(&mut **op)
            .await?;
            let mut apres = identite.en_json();
            apres["occupation"] = json!(profession);
            op.auditer("guardian.created", "guardian", Some(id), None, Some(&apres))
                .await?;
            id
        }
    };
    if lien.principal {
        retirer_principal(op, eleve, None).await?;
    }
    let id: Option<Uuid> = sqlx::query_scalar(
        "INSERT INTO guardian_students
             (id, tenant_id, guardian_id, student_id, relationship_type, is_primary, is_legal)
         VALUES ($1, $2, $3, $4, $5, $6, $7)
         ON CONFLICT (tenant_id, guardian_id, student_id) DO UPDATE
            SET status = 'active', relationship_type = excluded.relationship_type,
                is_primary = excluded.is_primary, is_legal = excluded.is_legal,
                verified_at = NULL, verified_by = NULL, updated_at = now()
          WHERE guardian_students.status = 'ended'
         RETURNING id",
    )
    .bind(Uuid::now_v7())
    .bind(tenant)
    .bind(tuteur)
    .bind(eleve)
    .bind(&lien.relation)
    .bind(lien.principal)
    .bind(lien.legal)
    .fetch_optional(&mut **op)
    .await?;
    let Some(id) = id else {
        return Err(ErreurApi::conflit(
            "GUARDIAN_ALREADY_LINKED",
            "Ce tuteur est déjà lié à cet élève.",
        ));
    };
    op.auditer(
        "guardian.linked",
        "guardian_student",
        Some(id),
        None,
        Some(&json!({
            "guardian_id": tuteur, "student_id": eleve, "relationship_type": lien.relation,
            "is_primary": lien.principal, "is_legal": lien.legal,
        })),
    )
    .await?;
    Ok(id)
}

async fn retirer_principal(
    op: &mut Operation<'_>,
    eleve: Uuid,
    sauf: Option<Uuid>,
) -> Result<(), ErreurApi> {
    sqlx::query(
        "UPDATE guardian_students SET is_primary = false, updated_at = now()
         WHERE tenant_id = $1 AND student_id = $2 AND is_primary AND status = 'active'
           AND id IS DISTINCT FROM $3",
    )
    .bind(op.acteur.tenant_id())
    .bind(eleve)
    .bind(sauf)
    .execute(&mut **op)
    .await?;
    Ok(())
}

#[derive(FromRow)]
struct LigneLien {
    link_id: Uuid,
    guardian_id: Uuid,
    student_id: Uuid,
    relationship_type: String,
    is_primary: bool,
    is_legal: bool,
    verified_at: Option<DateTime<Utc>>,
    status: String,
    person_id: Uuid,
    last_name: String,
    middle_name: Option<String>,
    first_name: String,
    phone: Option<String>,
    email: Option<String>,
    occupation: Option<String>,
    account_email: Option<String>,
    invited_email: Option<String>,
    invitation_expires_at: Option<DateTime<Utc>>,
}

impl LigneLien {
    fn json(&self) -> Value {
        json!({
            "link_id": self.link_id,
            "guardian_id": self.guardian_id,
            "person": personne_ref(
                self.person_id, &self.last_name, self.middle_name.as_deref(), &self.first_name),
            "phone": self.phone,
            "email": self.email,
            "occupation": self.occupation,
            "relationship_type": self.relationship_type,
            "is_primary": self.is_primary,
            "is_legal": self.is_legal,
            "verified": self.verified_at.is_some(),
            "verified_at": self.verified_at,
            "account_email": self.account_email,
            "account": compte_json(
                self.account_email.as_deref(), self.invited_email.as_deref(),
                self.invitation_expires_at),
        })
    }
}

/// État du compte de connexion : aucun, invitation en attente ou actif.
pub fn compte_json(
    compte: Option<&str>,
    invite: Option<&str>,
    expiration: Option<DateTime<Utc>>,
) -> Value {
    match (compte, invite) {
        (Some(email), _) => json!({ "status": "active", "email": email, "expires_at": null }),
        (None, Some(email)) => {
            json!({ "status": "invited", "email": email, "expires_at": expiration })
        }
        (None, None) => json!({ "status": "none", "email": null, "expires_at": null }),
    }
}

/// Compte et invitation en cours d'une personne `p`.
macro_rules! compte_de_la_personne {
    () => {
        " LEFT JOIN LATERAL iam_lire_membre(p.tenant_id, p.user_id) compte ON true
          LEFT JOIN tenant_invitations i ON i.tenant_id = p.tenant_id AND i.id = p.invitation_id
               AND i.status = 'pending' AND i.expires_at > now()"
    };
}
pub(crate) use compte_de_la_personne;

macro_rules! liens {
    ($condition:literal) => {
        concat!(
            "SELECT gs.id AS link_id, gs.guardian_id, gs.student_id, gs.relationship_type,
                    gs.is_primary, gs.is_legal, gs.verified_at, gs.status, p.id AS person_id,
                    p.last_name, p.middle_name, p.first_name, p.phone, p.email, g.occupation,
                    compte.email AS account_email, i.email AS invited_email,
                    i.expires_at AS invitation_expires_at
             FROM guardian_students gs
             JOIN guardians g ON g.tenant_id = gs.tenant_id AND g.id = gs.guardian_id
             JOIN persons p ON p.tenant_id = g.tenant_id AND p.id = g.person_id",
            compte_de_la_personne!(),
            " WHERE gs.tenant_id = $1 AND ",
            $condition,
            " ORDER BY gs.is_primary DESC, p.search_name"
        )
    };
}

pub async fn liens_de_l_eleve(
    op: &mut Operation<'_>,
    eleve: Uuid,
) -> Result<Vec<Value>, ErreurApi> {
    let lignes: Vec<LigneLien> =
        sqlx::query_as(liens!("gs.student_id = $2 AND gs.status = 'active'"))
            .bind(op.acteur.tenant_id())
            .bind(eleve)
            .fetch_all(&mut **op)
            .await?;
    Ok(lignes.iter().map(LigneLien::json).collect())
}

/// Lit un lien dont l'élève est dans le périmètre de `parent.link.manage`, et
/// le verrouille.
async fn lien_visible(op: &mut Operation<'_>, id: Uuid) -> Result<LigneLien, ErreurApi> {
    let absent = || ErreurApi::introuvable("Lien introuvable.");
    let tenant = op.acteur.tenant_id();
    let eleve: Uuid = sqlx::query_scalar(
        "SELECT student_id FROM guardian_students WHERE tenant_id = $1 AND id = $2 FOR UPDATE",
    )
    .bind(tenant)
    .bind(id)
    .fetch_optional(&mut **op)
    .await?
    .ok_or_else(absent)?;
    exiger_visible(op, "parent.link.manage", eleve)
        .await
        .map_err(|_| absent())?;
    lien(op, id).await
}

async fn lien(op: &mut Operation<'_>, id: Uuid) -> Result<LigneLien, ErreurApi> {
    Ok(sqlx::query_as(liens!("gs.id = $2"))
        .bind(op.acteur.tenant_id())
        .bind(id)
        .fetch_one(&mut **op)
        .await?)
}

pub async fn ajouter(
    acteur: Acteur,
    State(etat): State<AppState>,
    Identifiant(eleve): Identifiant,
    Corps(saisie): Corps<LienSaisie>,
) -> Resultat {
    let mut op = acteur.ouvrir(&etat, "parent.link.manage").await?;
    let perimetre = exiger_visible(&mut op, "parent.link.manage", eleve).await?;
    let actifs: i64 = sqlx::query_scalar(
        "SELECT count(*) FROM guardian_students
         WHERE tenant_id = $1 AND student_id = $2 AND status = 'active'",
    )
    .bind(acteur.tenant_id())
    .bind(eleve)
    .fetch_one(&mut *op)
    .await?;
    let mut controle = Controle::default();
    // Le premier tuteur est forcément le principal.
    let principal = actifs == 0 || saisie.is_primary == Some(true);
    let nouveau = controler(&mut controle, &saisie, principal);
    controle.terminer()?;
    if !saisie.confirm_duplicate {
        let doublons = doublons(&mut op, std::slice::from_ref(&nouveau), &perimetre).await?;
        if !doublons.is_empty() {
            return Err(ErreurApi::conflit(
                "POSSIBLE_DUPLICATE",
                "Un tuteur portant ce nom est déjà enregistré. Réutilisez sa fiche, ou confirmez qu'il s'agit d'une autre personne.",
            )
            .avec_donnees(json!({ "duplicates": [], "guardian_duplicates": doublons })));
        }
    }
    let id = rattacher(&mut op, "parent.link.manage", eleve, &nouveau).await?;
    let corps = lien(&mut op, id).await?.json();
    op.valider().await?;
    Ok((StatusCode::CREATED, Json(corps)).into_response())
}

#[derive(Debug, Default, Deserialize)]
#[serde(default)]
pub struct LienModification {
    relationship_type: Option<String>,
    is_primary: Option<bool>,
    is_legal: Option<bool>,
}

pub async fn modifier_lien(
    acteur: Acteur,
    State(etat): State<AppState>,
    Identifiant(id): Identifiant,
    Corps(saisie): Corps<LienModification>,
) -> Resultat {
    let mut op = acteur.ouvrir(&etat, "parent.link.manage").await?;
    let ancien = lien_visible(&mut op, id).await?;
    exiger_actif(&ancien)?;
    let mut controle = Controle::default();
    let relation = controle
        .choix(
            "relationship_type",
            saisie.relationship_type.as_deref(),
            &RELATIONS,
        )
        .unwrap_or_else(|| ancien.relationship_type.clone());
    let principal = saisie.is_primary.unwrap_or(ancien.is_primary);
    if ancien.is_primary && !principal {
        controle.signaler(
            "is_primary",
            "Désignez plutôt un autre tuteur comme principal : il remplacera celui-ci.",
        );
    }
    controle.terminer()?;
    let legal = saisie.is_legal.unwrap_or(ancien.is_legal);
    if principal {
        retirer_principal(&mut op, ancien.student_id, Some(id)).await?;
    }
    sqlx::query(
        "UPDATE guardian_students
         SET relationship_type = $3, is_primary = $4, is_legal = $5, updated_at = now()
         WHERE tenant_id = $1 AND id = $2",
    )
    .bind(acteur.tenant_id())
    .bind(id)
    .bind(&relation)
    .bind(principal)
    .bind(legal)
    .execute(&mut *op)
    .await?;
    let avant = json!({
        "relationship_type": ancien.relationship_type, "is_primary": ancien.is_primary,
        "is_legal": ancien.is_legal,
    });
    let apres = json!({
        "relationship_type": relation, "is_primary": principal, "is_legal": legal,
    });
    if let Some((avant, apres)) = ecart(&avant, &apres) {
        op.auditer(
            "guardian.updated",
            "guardian_student",
            Some(id),
            Some(&avant),
            Some(&apres),
        )
        .await?;
    }
    let corps = lien(&mut op, id).await?.json();
    op.valider().await?;
    Ok(Json(corps).into_response())
}

fn exiger_actif(lien: &LigneLien) -> Result<(), ErreurApi> {
    if lien.status == "active" {
        Ok(())
    } else {
        Err(ErreurApi::conflit(
            "LINK_ENDED",
            "Ce lien est terminé. Ajoutez de nouveau le tuteur pour le rouvrir.",
        ))
    }
}

/// Termine le lien : l'accès du parent cesse immédiatement, l'historique
/// reste. Le plus ancien tuteur restant devient principal si besoin.
pub async fn terminer_lien(
    acteur: Acteur,
    State(etat): State<AppState>,
    Identifiant(id): Identifiant,
) -> Resultat {
    let mut op = acteur.ouvrir(&etat, "parent.link.manage").await?;
    let lien = lien_visible(&mut op, id).await?;
    exiger_actif(&lien)?;
    sqlx::query(
        "UPDATE guardian_students
         SET status = 'ended', is_primary = false, updated_at = now()
         WHERE tenant_id = $1 AND id = $2",
    )
    .bind(acteur.tenant_id())
    .bind(id)
    .execute(&mut *op)
    .await?;
    if lien.is_primary {
        sqlx::query(
            "UPDATE guardian_students SET is_primary = true, updated_at = now()
             WHERE tenant_id = $1 AND id = (
                 SELECT id FROM guardian_students
                 WHERE tenant_id = $1 AND student_id = $2 AND status = 'active'
                 ORDER BY created_at, id LIMIT 1)",
        )
        .bind(acteur.tenant_id())
        .bind(lien.student_id)
        .execute(&mut *op)
        .await?;
    }
    op.auditer(
        "guardian.unlinked",
        "guardian_student",
        Some(id),
        Some(&json!({
            "status": "active", "verified": lien.verified_at.is_some(),
            "guardian_id": lien.guardian_id, "student_id": lien.student_id,
        })),
        Some(&json!({ "status": "ended" })),
    )
    .await?;
    let restants = liens_de_l_eleve(&mut op, lien.student_id).await?;
    op.valider().await?;
    Ok(Json(json!({ "items": restants })).into_response())
}

/// L'établissement atteste le lien de parenté : le compte du tuteur, s'il
/// existe, accède alors au dossier de l'élève.
pub async fn verifier_lien(
    acteur: Acteur,
    State(etat): State<AppState>,
    Identifiant(id): Identifiant,
) -> Resultat {
    let mut op = acteur.ouvrir(&etat, "parent.link.manage").await?;
    let ancien = lien_visible(&mut op, id).await?;
    exiger_actif(&ancien)?;
    if ancien.verified_at.is_none() {
        sqlx::query(
            "UPDATE guardian_students
             SET verified_at = now(), verified_by = $3, updated_at = now()
             WHERE tenant_id = $1 AND id = $2",
        )
        .bind(acteur.tenant_id())
        .bind(id)
        .bind(acteur.user_id())
        .execute(&mut *op)
        .await?;
        op.auditer(
            "guardian.verified",
            "guardian_student",
            Some(id),
            Some(&json!({ "verified": false })),
            Some(&json!({
                "verified": true, "guardian_id": ancien.guardian_id,
                "student_id": ancien.student_id,
            })),
        )
        .await?;
    }
    let corps = lien(&mut op, id).await?.json();
    op.valider().await?;
    Ok(Json(corps).into_response())
}

#[derive(FromRow)]
struct LigneTuteur {
    id: Uuid,
    status: String,
    occupation: Option<String>,
    version: i64,
    person_id: Uuid,
    last_name: String,
    middle_name: Option<String>,
    first_name: String,
    gender: Option<String>,
    phone: Option<String>,
    email: Option<String>,
    address: Option<String>,
    account_email: Option<String>,
    invited_email: Option<String>,
    invitation_expires_at: Option<DateTime<Utc>>,
}

#[derive(FromRow)]
struct LigneEnfant {
    guardian_id: Uuid,
    link_id: Uuid,
    relationship_type: String,
    is_primary: bool,
    is_legal: bool,
    verified_at: Option<DateTime<Utc>>,
    student_id: Uuid,
    matricule: String,
    student_status: String,
    last_name: String,
    middle_name: Option<String>,
    first_name: String,
    class_id: Option<Uuid>,
    class_name: Option<String>,
}

/// Fiches des tuteurs demandés, dans l'ordre reçu, avec leurs enfants visibles
/// de l'acteur.
pub async fn charger(
    op: &mut Operation<'_>,
    ids: &[Uuid],
    perimetre: &Perimetre,
) -> Result<Vec<Value>, ErreurApi> {
    let tenant = op.acteur.tenant_id();
    let tuteurs: Vec<LigneTuteur> = sqlx::query_as(concat!(
        "SELECT g.id, g.status, g.occupation, g.version, p.id AS person_id, p.last_name,
                p.middle_name, p.first_name, p.gender, p.phone, p.email, p.address,
                compte.email AS account_email, i.email AS invited_email,
                i.expires_at AS invitation_expires_at
         FROM guardians g
         JOIN persons p ON p.tenant_id = g.tenant_id AND p.id = g.person_id",
        compte_de_la_personne!(),
        " WHERE g.tenant_id = $1 AND g.id = ANY($2)
          ORDER BY array_position($2, g.id)"
    ))
    .bind(tenant)
    .bind(ids)
    .fetch_all(&mut **op)
    .await?;
    let enfants: Vec<LigneEnfant> = sqlx::query_as(concat!(
        "SELECT gs.guardian_id, gs.id AS link_id, gs.relationship_type, gs.is_primary, gs.is_legal,
                gs.verified_at, s.id AS student_id, s.matricule, s.status AS student_status,
                p.last_name, p.middle_name, p.first_name,
                c.id AS class_id, c.display_name AS class_name
         FROM guardian_students gs
         JOIN students s ON s.tenant_id = gs.tenant_id AND s.id = gs.student_id
         JOIN persons p ON p.tenant_id = s.tenant_id AND p.id = s.person_id
         LEFT JOIN academic_years y ON y.tenant_id = s.tenant_id AND y.status = 'active'
         LEFT JOIN enrollments i ON i.tenant_id = s.tenant_id AND i.student_id = s.id
              AND i.status = 'active' AND i.academic_year_id = y.id
         LEFT JOIN classes c ON c.tenant_id = i.tenant_id AND c.id = i.class_id
         WHERE gs.tenant_id = $1 AND gs.guardian_id = ANY($2) AND gs.status = 'active'
           AND ($3 OR s.id = ANY($4) OR EXISTS (
                SELECT 1 FROM enrollments e
                WHERE e.tenant_id = s.tenant_id AND e.student_id = s.id AND ",
        enfant_couvert!("$5", "$6"),
        "))
         ORDER BY p.search_name",
    ))
    .bind(tenant)
    .bind(ids)
    .bind(perimetre.complet)
    .bind(&perimetre.eleves)
    .bind(perimetre.classes_visibles())
    .bind(&perimetre.classes)
    .fetch_all(&mut **op)
    .await?;
    Ok(tuteurs
        .iter()
        .map(|tuteur| {
            let lies: Vec<Value> = enfants
                .iter()
                .filter(|enfant| enfant.guardian_id == tuteur.id)
                .map(|enfant| {
                    json!({
                        "link_id": enfant.link_id,
                        "student": eleve_ref(
                            enfant.student_id, &enfant.matricule, &enfant.last_name,
                            enfant.middle_name.as_deref(), &enfant.first_name),
                        "student_status": enfant.student_status,
                        "class": classe_ref(enfant.class_id, enfant.class_name.as_deref()),
                        "relationship_type": enfant.relationship_type,
                        "is_primary": enfant.is_primary,
                        "is_legal": enfant.is_legal,
                        "verified": enfant.verified_at.is_some(),
                    })
                })
                .collect();
            json!({
                "id": tuteur.id,
                "person": personne_ref(
                    tuteur.person_id, &tuteur.last_name, tuteur.middle_name.as_deref(),
                    &tuteur.first_name),
                "gender": tuteur.gender,
                "phone": tuteur.phone,
                "email": tuteur.email,
                "address": tuteur.address,
                "occupation": tuteur.occupation,
                "status": tuteur.status,
                "account": compte_json(
                    tuteur.account_email.as_deref(), tuteur.invited_email.as_deref(),
                    tuteur.invitation_expires_at),
                "children": lies,
                "version": tuteur.version,
            })
        })
        .collect())
}

pub async fn charger_un(
    op: &mut Operation<'_>,
    id: Uuid,
    perimetre: &Perimetre,
) -> Result<Value, ErreurApi> {
    charger(op, &[id], perimetre)
        .await?
        .pop()
        .ok_or_else(|| ErreurApi::introuvable("Tuteur introuvable."))
}

/// `404` si l'acteur n'a accès ni à tout l'établissement ni à l'un des enfants.
pub async fn exiger_tuteur_visible(
    op: &mut Operation<'_>,
    permission: &str,
    tuteur: Uuid,
) -> Result<Perimetre, ErreurApi> {
    let perimetre = op.perimetre(permission).await?;
    let visible: bool = sqlx::query_scalar(concat!(
        "SELECT EXISTS (
             SELECT 1 FROM guardians g
             WHERE g.tenant_id = $1 AND g.id = $2 AND ($3 OR EXISTS (
                 SELECT 1 FROM guardian_students gs
                 JOIN enrollments e ON e.tenant_id = gs.tenant_id AND e.student_id = gs.student_id
                 WHERE gs.tenant_id = g.tenant_id AND gs.guardian_id = g.id
                   AND gs.status = 'active' AND ",
        enfant_couvert!("$4", "$5"),
        ")))",
    ))
    .bind(op.acteur.tenant_id())
    .bind(tuteur)
    .bind(perimetre.complet)
    .bind(perimetre.classes_visibles())
    .bind(&perimetre.classes)
    .fetch_one(&mut **op)
    .await?;
    if visible {
        Ok(perimetre)
    } else {
        Err(ErreurApi::introuvable("Tuteur introuvable."))
    }
}

#[derive(Debug, Default, Deserialize)]
#[serde(default)]
pub struct Filtres {
    q: Option<String>,
    /// `none`, `invited` ou `active`.
    account: Option<String>,
    /// `true` : au moins un lien reste à vérifier.
    unverified: Option<String>,
    sort: Option<String>,
}

macro_rules! depuis_tuteurs {
    () => {
        concat!(
            " FROM guardians g
              JOIN persons p ON p.tenant_id = g.tenant_id AND p.id = g.person_id",
            compte_de_la_personne!(),
            " WHERE g.tenant_id = $1 AND g.status = 'active'
                AND (p.search_name LIKE ALL($2::text[])
                     OR regexp_replace(p.phone, '[^0-9]', '', 'g') LIKE $3::text
                     OR lower(p.email) LIKE $4::text)
                AND ($5::text IS NULL OR $5 = CASE WHEN compte.email IS NOT NULL THEN 'active'
                     WHEN i.id IS NOT NULL THEN 'invited' ELSE 'none' END)
                AND ($6::boolean IS NULL OR $6 = EXISTS (
                     SELECT 1 FROM guardian_students v
                     WHERE v.tenant_id = g.tenant_id AND v.guardian_id = g.id
                       AND v.status = 'active' AND v.verified_at IS NULL))
                AND ($7 OR EXISTS (
                     SELECT 1 FROM guardian_students gs
                     JOIN enrollments e
                       ON e.tenant_id = gs.tenant_id AND e.student_id = gs.student_id
                     WHERE gs.tenant_id = g.tenant_id AND gs.guardian_id = g.id
                       AND gs.status = 'active' AND ",
            enfant_couvert!("$8", "$9"),
            "))"
        )
    };
}

pub async fn lister(
    acteur: Acteur,
    State(etat): State<AppState>,
    Query(filtres): Query<Filtres>,
    Query(pagination): Query<Pagination>,
) -> Resultat {
    let mut op = acteur.ouvrir(&etat, "parent.read").await?;
    let perimetre = op.perimetre("parent.read").await?;
    let mut controle = Controle::default();
    let compte = controle.choix(
        "account",
        filtres.account.as_deref(),
        &["none", "invited", "active"],
    );
    let a_verifier = controle
        .choix(
            "unverified",
            filtres.unverified.as_deref(),
            &["true", "false"],
        )
        .map(|valeur| valeur == "true");
    let tri = controle.tri(filtres.sort.as_deref(), &TRIS);
    controle.terminer()?;
    let recherche = filtres
        .q
        .as_deref()
        .map(str::trim)
        .filter(|q| !q.is_empty());
    let motifs = motifs_recherche(recherche);
    // Seuls les chiffres comptent, sans le zéro local : « 081 234 » retrouve
    // « +243812345678 », quelle que soit la façon dont il a été enregistré.
    let telephone = recherche
        .map(|q| q.chars().filter(char::is_ascii_digit).collect::<String>())
        .map(|chiffres| chiffres.trim_start_matches('0').to_string())
        .filter(|chiffres| chiffres.len() >= 3)
        .map(|chiffres| motif_contenu(&chiffres));
    let email = recherche
        .filter(|q| q.contains('@'))
        .map(|q| motif_contenu(&q.to_lowercase()));
    let classes = perimetre.classes_visibles();

    macro_rules! lier {
        ($requete:expr) => {
            $requete
                .bind(acteur.tenant_id())
                .bind(&motifs)
                .bind(&telephone)
                .bind(&email)
                .bind(&compte)
                .bind(a_verifier)
                .bind(perimetre.complet)
                .bind(&classes)
                .bind(&perimetre.classes)
        };
    }
    let total: i64 = lier!(sqlx::query_scalar(concat!(
        "SELECT count(*)",
        depuis_tuteurs!()
    )))
    .fetch_one(&mut *op)
    .await?;
    let ids: Vec<Uuid> = lier!(sqlx::query_scalar(concat!(
        "SELECT g.id",
        depuis_tuteurs!(),
        " ORDER BY CASE WHEN $10 = '-name' THEN p.search_name END DESC,
                   CASE WHEN $10 = 'phone' THEN p.phone END ASC NULLS LAST,
                   CASE WHEN $10 = '-phone' THEN p.phone END DESC NULLS LAST,
                   CASE WHEN $10 IN ('children', '-children') THEN (
                        SELECT count(*) FROM guardian_students n
                        WHERE n.tenant_id = g.tenant_id AND n.guardian_id = g.id
                          AND n.status = 'active') * CASE WHEN $10 = 'children' THEN 1 ELSE -1 END
                   END ASC,
                   CASE WHEN $10 IN ('account', '-account') THEN
                        CASE WHEN compte.email IS NOT NULL THEN 2 WHEN i.id IS NOT NULL THEN 1
                             ELSE 0 END * CASE WHEN $10 = 'account' THEN 1 ELSE -1 END
                   END ASC,
                   p.search_name, g.id
          LIMIT $11 OFFSET $12"
    )))
    .bind(&tri)
    .bind(pagination.limite())
    .bind(pagination.decalage())
    .fetch_all(&mut *op)
    .await?;
    let items = charger(&mut op, &ids, &perimetre).await?;
    op.valider().await?;
    Ok(Json(page(items, total, &pagination)).into_response())
}

pub async fn lire(
    acteur: Acteur,
    State(etat): State<AppState>,
    Identifiant(id): Identifiant,
) -> Resultat {
    let mut op = acteur.ouvrir(&etat, "parent.read").await?;
    let perimetre = exiger_tuteur_visible(&mut op, "parent.read", id).await?;
    let corps = charger_un(&mut op, id, &perimetre).await?;
    op.valider().await?;
    Ok(Json(corps).into_response())
}

#[derive(Debug, Default, Deserialize)]
#[serde(default)]
pub struct TuteurSaisie {
    #[serde(flatten)]
    identite: IdentiteSaisie,
    occupation: Option<String>,
    version: Option<i64>,
}

#[derive(FromRow)]
struct EtatTuteur {
    person_id: Uuid,
    version: i64,
    occupation: Option<String>,
    last_name: String,
    middle_name: Option<String>,
    first_name: String,
    gender: Option<String>,
    phone: Option<String>,
    email: Option<String>,
    address: Option<String>,
    birth_date: Option<chrono::NaiveDate>,
    birth_place: Option<String>,
    nationality: Option<String>,
}

impl EtatTuteur {
    fn audit(&self) -> Value {
        json!({
            "last_name": self.last_name, "middle_name": self.middle_name,
            "first_name": self.first_name, "gender": self.gender, "phone": self.phone,
            "email": self.email, "address": self.address, "occupation": self.occupation,
        })
    }
}

pub async fn modifier(
    acteur: Acteur,
    State(etat): State<AppState>,
    Identifiant(id): Identifiant,
    Corps(saisie): Corps<TuteurSaisie>,
) -> Resultat {
    let mut op = acteur.ouvrir(&etat, "parent.link.manage").await?;
    let perimetre = exiger_tuteur_visible(&mut op, "parent.link.manage", id).await?;
    let mut controle = Controle::default();
    let mut identite = Identite::controler(&mut controle, &saisie.identite, "du tuteur");
    let profession = controle.texte("occupation", saisie.occupation.as_deref(), 120);
    controle.terminer()?;
    let ancien: EtatTuteur = sqlx::query_as(
        "SELECT g.person_id, g.version, g.occupation, p.last_name, p.middle_name, p.first_name,
                p.gender, p.phone, p.email, p.address, p.birth_date, p.birth_place, p.nationality
         FROM guardians g JOIN persons p ON p.tenant_id = g.tenant_id AND p.id = g.person_id
         WHERE g.tenant_id = $1 AND g.id = $2 FOR UPDATE OF g",
    )
    .bind(acteur.tenant_id())
    .bind(id)
    .fetch_one(&mut *op)
    .await?;
    if saisie.version != Some(ancien.version) {
        return Err(ErreurApi::version_perimee());
    }
    // La fiche tuteur ne porte pas l'état civil : une personne qui est aussi
    // enseignante ou employée garde le sien.
    identite.naissance = ancien.birth_date;
    identite.lieu.clone_from(&ancien.birth_place);
    identite.nationalite.clone_from(&ancien.nationality);
    identite.modifier(&mut op, ancien.person_id).await?;
    sqlx::query(
        "UPDATE guardians SET occupation = $3, updated_at = now(), version = version + 1
         WHERE tenant_id = $1 AND id = $2",
    )
    .bind(acteur.tenant_id())
    .bind(id)
    .bind(&profession)
    .execute(&mut *op)
    .await?;
    let nouveau = json!({
        "last_name": identite.nom, "middle_name": identite.post_nom,
        "first_name": identite.prenom, "gender": identite.genre, "phone": identite.telephone,
        "email": identite.email, "address": identite.adresse, "occupation": profession,
    });
    if let Some((avant, apres)) = ecart(&ancien.audit(), &nouveau) {
        op.auditer(
            "guardian.updated",
            "guardian",
            Some(id),
            Some(&avant),
            Some(&apres),
        )
        .await?;
    }
    let corps = charger_un(&mut op, id, &perimetre).await?;
    op.valider().await?;
    Ok(Json(corps).into_response())
}
