//! Provisionnement et cycle de vie d'un tenant par la plateforme (US-05-01,
//! US-05-02, FR-SAAS-001..005, FR-SAAS-011, architecture § 6.5).
//!
//! - `POST /api/v1/platform/tenants` : crée un établissement en état
//!   « en configuration » (`configuration`) avec son nom, son type, son pays et
//!   un domaine unique, puis émet l'invitation expirante de l'administrateur
//!   initial (`role_code = PROMOTEUR`, marqueur `is_initial_admin`).
//! - `GET /api/v1/platform/tenants` : liste les établissements de la
//!   plateforme (`saas.tenant.read`), page par page, avec recherche par nom,
//!   code ou domaine, et l'état de l'invitation du premier administrateur.
//! - `POST /api/v1/platform/tenants/{tenant_id}/invitation` : renvoie cette
//!   invitation, à la même adresse ou à une adresse corrigée, tant que
//!   l'établissement n'a pas de propriétaire actif. L'ancienne est révoquée.
//! - `POST /api/v1/platform/tenants/{tenant_id}/activate|suspend|reactivate|archive` :
//!   transitions de cycle de vie motivées (`reason`, 5 à 500 caractères)
//!   vérifiées en base (`saas.tenant.approve`, `saas.tenant.suspend`,
//!   `saas.tenant.archive`) ; la suspension et l'archivage révoquent
//!   immédiatement les sessions actives du tenant (`tenant_suspended`,
//!   `tenant_archived`), l'accès est refusé dès que le statut n'est plus
//!   `active` (`iam_session_valide`, connexion `403 TENANT_INACTIVE`).
//! - Authentification : jeton de session valide (`valider_bearer`) et
//!   permission globale vérifiée dans les rôles SaaS du compte actif
//!   (`iam_permissions_globales_utilisateur`), jamais dans les rôles du tenant
//!   de la session. Les fonctions de la migration 0018/0019 revérifient ce
//!   droit côté base avant toute écriture.
//! - Isolation : toutes les écritures (tenant via la fonction SECURITY
//!   DEFINER, invitation et audit sous RLS) sont faites dans une seule
//!   transaction `TenantDb` portant le contexte du *nouveau* tenant ; aucune
//!   donnée métier d'un autre établissement n'est lue ni écrite.
//! - Audit : `tenant.provisioned` (création du tenant) et
//!   `iam.invitation_created` (invitation de l'administrateur initial), sans
//!   jeton brut, sans hachage et avec e-mail masqué ; chaque transition est
//!   auditée (`tenant.activated`, `tenant.suspended`, `tenant.reactivated`,
//!   `tenant.archived`) avec le motif, l'état avant/après et le nombre de
//!   sessions révoquées, dans la même transaction que la mise à jour. La direction
//!   de l'école en est prévenue par la même occasion ([`annoncer_acces`]).
//! - Limite connue : les sessions actuelles sont scopées à un tenant actif
//!   (`sessions.tenant_id NOT NULL`) ; l'administrateur de plateforme exerce
//!   donc depuis une session de son établissement de rattachement. Le
//!   back-office et les sessions de plateforme dédiées relèvent de
//!   FR-SAAS-011.
//!
//! Toute l'opération est atomique : en cas d'échec (domaine déjà utilisé,
//! erreur d'audit…), aucun tenant partiel n'est visible.

use std::collections::HashMap;

use axum::Json;
use axum::extract::{Extension, Path, Query, State};
use axum::http::{HeaderMap, StatusCode};
use axum::response::{IntoResponse, Response};
use iam::{
    DEFAULT_EXPIRATION_HOURS, MAX_EXPIRATION_HOURS, MIN_EXPIRATION_HOURS,
    generate_invitation_token, normalize_email,
};
use kernel::{TenantId, UserId};
use serde::Deserialize;
use serde_json::{Value, json};
use sqlx::PgConnection;
use uuid::Uuid;

use crate::contient_les_mots;
use crate::iam::{
    construire_message_invitation, erreur_interne, masquer_email, reponse_erreur, texte_obligatoire,
};
use crate::journal_audit::{ContexteAudit, EntreeAudit, ecrire_evenement};
use crate::mail::expedier;
use crate::notifier::{Notification, comptes_avec_roles, notifier};
use crate::observability::RequestContext;
use crate::requete::{
    Acteur, Corps, ErreurApi, Pagination, PaginationLarge, Resultat, mots_recherche, page,
};
use crate::session::valider_bearer;
use crate::state::AppState;

const PERMISSION_PLATEFORME_CREER_TENANT: &str = "saas.tenant.approve";
const PERMISSION_PLATEFORME_LIRE_TENANTS: &str = "saas.tenant.read";
const PERMISSION_PLATEFORME_SUSPENDRE_TENANT: &str = "saas.tenant.suspend";
const PERMISSION_PLATEFORME_ARCHIVER_TENANT: &str = "saas.tenant.archive";
pub(crate) const TAILLE_MOTIF_MIN: usize = 5;
pub(crate) const TAILLE_MOTIF_MAX: usize = 500;
const ROLE_ADMIN_INITIAL: &str = "PROMOTEUR";
const TYPES_ETABLISSEMENT: [&str; 4] = ["maternelle", "primaire", "secondaire", "mixte"];

const MESSAGE_PERMISSION_REFUSEE: &str =
    "Vous n'avez pas la permission de plateforme requise pour créer un établissement.";
const MESSAGE_VALIDATION: &str = "Les données de création de l'établissement sont invalides.";
const MESSAGE_DOMAINE_UTILISE: &str = "Ce domaine est déjà utilisé par un autre établissement.";
const MESSAGE_PERMISSION_REFUSEE_CYCLE_VIE: &str = "Vous n'avez pas la permission de plateforme requise pour gérer le cycle de vie de cet établissement.";
const MESSAGE_TENANT_INTROUVABLE: &str = "Cet établissement est introuvable.";
const MESSAGE_TRANSITION_INVALIDE: &str =
    "Cet établissement ne peut pas passer à cet état depuis son état actuel.";
const MESSAGE_MOTIF_INVALIDE: &str = "Le motif du changement d'état est invalide.";

/// Rôles prévenus par la plateforme dans une école, en plus de ses propriétaires.
pub const RESPONSABLES: &[&str] = &["PROMOTEUR", "DIRECTEUR", "COMPTABLE"];

/// Dit à la direction que l'accès de l'école vient de se fermer ou de se rouvrir
/// (FR-SAAS-010), avec l'adresse où écrire si la plateforme en a une. À appeler dans la
/// transaction du changement, ouverte dans le contexte de l'école. L'avis part aussi par
/// e-mail : école fermée, personne ne peut ouvrir sa boîte.
pub async fn annoncer_acces(
    conn: &mut PgConnection,
    etablissement: Uuid,
    titre: &str,
    corps: &str,
) -> Result<(), sqlx::Error> {
    let contact: Option<String> =
        sqlx::query_scalar("SELECT saas_parametres() ->> 'support_email'")
            .fetch_one(&mut *conn)
            .await?;
    let corps = match contact {
        Some(adresse) => format!("{corps} Pour en parler, écrivez à {adresse}."),
        None => corps.to_string(),
    };
    let comptes = comptes_avec_roles(&mut *conn, etablissement, RESPONSABLES).await?;
    notifier(
        conn,
        etablissement,
        &comptes,
        &Notification {
            type_code: "subscription.access_changed",
            titre,
            corps: &corps,
            lien: None,
            donnees: json!({}),
        },
    )
    .await?;
    Ok(())
}

/// Un motif saisi, à la fin d'une phrase qui reçoit son propre point.
pub fn motif_en_phrase(motif: &str) -> &str {
    motif.trim_end_matches(['.', ' '])
}

/// Normalise un domaine saisi (espaces, casse, point final) sans accepter de
/// schéma, de chemin ni de port. Retourne `None` si le format reste invalide.
pub(crate) fn normaliser_domaine(brut: &str) -> Option<String> {
    let domaine = brut.trim().trim_end_matches('.').to_ascii_lowercase();
    if !(4..=253).contains(&domaine.len()) || !domaine.is_ascii() {
        return None;
    }
    let labels: Vec<&str> = domaine.split('.').collect();
    if labels.len() < 2 {
        return None;
    }
    let (tld, autres) = labels.split_last()?;
    if !(2..=63).contains(&tld.len()) || !tld.bytes().all(|b| b.is_ascii_lowercase()) {
        return None;
    }
    let labels_valides = autres.iter().all(|label| {
        let octets = label.as_bytes();
        !octets.is_empty()
            && octets.len() <= 63
            && octets
                .iter()
                .all(|b| b.is_ascii_lowercase() || b.is_ascii_digit() || *b == b'-')
            && octets[0] != b'-'
            && octets[octets.len() - 1] != b'-'
    });
    labels_valides.then_some(domaine)
}

/// Translittère les caractères accentués courants en ASCII pour le code
/// technique du tenant.
fn replier_caractere(caractere: char) -> Option<&'static str> {
    match caractere {
        'à' | 'â' | 'ä' | 'á' | 'ã' | 'å' => Some("a"),
        'ç' => Some("c"),
        'è' | 'é' | 'ê' | 'ë' => Some("e"),
        'ì' | 'í' | 'î' | 'ï' => Some("i"),
        'ñ' => Some("n"),
        'ò' | 'ó' | 'ô' | 'ö' | 'õ' => Some("o"),
        'ù' | 'ú' | 'û' | 'ü' => Some("u"),
        'ý' | 'ÿ' => Some("y"),
        'æ' => Some("ae"),
        'œ' => Some("oe"),
        _ => None,
    }
}

/// Construit un code tenant unique et conforme (`^[a-z0-9][a-z0-9-]*[a-z0-9]$`,
/// 2 à 63 caractères) à partir du nom et d'un suffixe aléatoire de l'UUIDv7.
fn code_tenant_depuis_nom(nom: &str, tenant_id: Uuid) -> String {
    let mut slug = String::new();
    let mut dernier_tiret = false;
    for original in nom.chars() {
        for caractere in original.to_lowercase() {
            if let Some(remplacement) = replier_caractere(caractere) {
                slug.push_str(remplacement);
                dernier_tiret = false;
            } else if caractere.is_ascii_alphanumeric() {
                slug.push(caractere);
                dernier_tiret = false;
            } else if !dernier_tiret && !slug.is_empty() {
                slug.push('-');
                dernier_tiret = true;
            }
        }
        if slug.len() >= 50 {
            break;
        }
    }
    let base = slug.trim_matches('-');
    let base = if base.is_empty() {
        "etablissement"
    } else {
        base
    };
    let identifiant = tenant_id.simple().to_string();
    let suffixe = &identifiant[identifiant.len() - 12..];
    format!("{base}-{suffixe}")
}

async fn charge_permissions_globales(
    state: &AppState,
    user_id: Uuid,
) -> Result<Vec<String>, sqlx::Error> {
    sqlx::query_scalar("SELECT permission_code FROM iam_permissions_globales_utilisateur($1)")
        .bind(user_id)
        .fetch_all(state.pool())
        .await
}

/// Invitation du premier administrateur, qui deviendra propriétaire.
struct PremiereInvitation {
    id: Uuid,
    expires_at: String,
    /// Remis par e-mail seulement ; seul son hachage est en base.
    jeton: String,
}

impl PremiereInvitation {
    fn en_json(&self, tenant: TenantId, email: &str) -> Value {
        json!({
            "id": self.id,
            "tenant_id": tenant,
            "email": email,
            "role_code": ROLE_ADMIN_INITIAL,
            "expires_at": self.expires_at,
            "status": "pending",
            "is_initial_admin": true,
        })
    }
}

async fn inviter_premier_administrateur(
    conn: &mut PgConnection,
    tenant: TenantId,
    acteur: Uuid,
    email: &str,
    heures: i64,
) -> Result<PremiereInvitation, sqlx::Error> {
    let (jeton, jeton_hache) = generate_invitation_token(tenant);
    let (id, expires_at): (Uuid, String) = sqlx::query_as(
        "INSERT INTO tenant_invitations
             (id, tenant_id, email, role_code, token_hash, status, invited_by, expires_at,
              is_initial_admin)
         VALUES ($1, $2, $3, $4, $5, 'pending', $6,
                 now() + make_interval(hours => $7::int), true)
         RETURNING id,
                   to_char(expires_at AT TIME ZONE 'UTC', 'YYYY-MM-DD\"T\"HH24:MI:SS\"Z\"')",
    )
    .bind(Uuid::now_v7())
    .bind(tenant.as_uuid())
    .bind(email)
    .bind(ROLE_ADMIN_INITIAL)
    .bind(&jeton_hache)
    .bind(acteur)
    .bind(heures)
    .fetch_one(conn)
    .await?;
    Ok(PremiereInvitation {
        id,
        expires_at,
        jeton,
    })
}

/// Inscrit l'invitation au journal de l'école, adresse masquée. `revoquees` :
/// invitations que celle-ci remplace.
async fn auditer_premiere_invitation(
    conn: &mut PgConnection,
    contexte: &ContexteAudit<'_>,
    invitation: &PremiereInvitation,
    email: &str,
    revoquees: u64,
) -> Result<(), sqlx::Error> {
    let metadata = json!({
        "email_masked": masquer_email(email),
        "role_code": ROLE_ADMIN_INITIAL,
        "expires_at": invitation.expires_at,
        "is_initial_admin": true,
        "invitations_revoked": revoquees,
    });
    let apres = json!({
        "status": "pending",
        "role_code": ROLE_ADMIN_INITIAL,
        "expires_at": invitation.expires_at,
        "is_initial_admin": true,
    });
    ecrire_evenement(
        conn,
        contexte,
        EntreeAudit {
            action: crate::audit_matrice::ACTION_INVITATION_CREATED,
            ressource_type: "tenant_invitation",
            ressource_id: Some(invitation.id),
            avant: None,
            apres: Some(&apres),
            metadata: &metadata,
        },
    )
    .await
}

/// Envoie le lien après la validation de la transaction : un échec n'annule rien,
/// l'invitation reste en attente et se renvoie.
async fn envoyer_premiere_invitation(
    state: &AppState,
    context: &RequestContext,
    email: &str,
    etablissement: &str,
    invitation: &PremiereInvitation,
    heures: i64,
) -> bool {
    let message = construire_message_invitation(email, etablissement, &invitation.jeton, heures);
    match expedier(&state.mailer, message).await {
        Ok(()) => true,
        Err(err) => {
            tracing::warn!(
                request_id = %context.request_id,
                error = %err,
                "plateforme_invitation_admin_email_send_failed"
            );
            false
        }
    }
}

/// Établissement à créer, saisie déjà contrôlée.
pub(crate) struct NouvelEtablissement {
    pub nom: String,
    /// Tiré du nom quand personne ne l'a choisi.
    pub code: Option<String>,
    pub type_etablissement: String,
    pub pays: String,
    pub domaine: String,
    pub email_admin: String,
    /// Durée de validité de l'invitation.
    pub heures: i64,
}

/// Établissement créé « en configuration », et l'invitation de son premier
/// administrateur.
pub(crate) struct EtablissementCree {
    tenant: TenantId,
    code: String,
    saisie: NouvelEtablissement,
    invitation: PremiereInvitation,
}

impl NouvelEtablissement {
    /// Crée l'établissement, invite son premier administrateur et inscrit les deux à son
    /// journal, dans la transaction de l'appelant, ouverte dans le contexte de `tenant`.
    /// Le journal ne reçoit ni jeton ni adresse en clair.
    pub(crate) async fn creer(
        self,
        conn: &mut PgConnection,
        contexte: &RequestContext,
        acteur: Uuid,
        tenant: TenantId,
    ) -> Result<EtablissementCree, ErreurApi> {
        let code = self
            .code
            .clone()
            .unwrap_or_else(|| code_tenant_depuis_nom(&self.nom, tenant.as_uuid()));
        let autorise: bool =
            sqlx::query_scalar("SELECT iam_creer_tenant_plateforme($1, $2, $3, $4, $5, $6, $7)")
                .bind(tenant.as_uuid())
                .bind(&code)
                .bind(&self.nom)
                .bind(&self.type_etablissement)
                .bind(&self.pays)
                .bind(&self.domaine)
                .bind(acteur)
                .fetch_one(&mut *conn)
                .await
                .map_err(|erreur| {
                    ErreurApi::contrainte(
                        erreur,
                        &[
                            (
                                "tenants_domain_unique",
                                "DOMAIN_ALREADY_USED",
                                MESSAGE_DOMAINE_UTILISE,
                            ),
                            (
                                "tenants_code_unique",
                                "CODE_ALREADY_USED",
                                "Ce code est déjà celui d'un autre établissement.",
                            ),
                        ],
                    )
                })?;
        if !autorise {
            return Err(ErreurApi::nouvelle(
                StatusCode::FORBIDDEN,
                "FORBIDDEN",
                MESSAGE_PERMISSION_REFUSEE,
            ));
        }
        let invitation =
            inviter_premier_administrateur(conn, tenant, acteur, &self.email_admin, self.heures)
                .await?;

        let contexte_audit =
            ContexteAudit::depuis_requete(tenant.as_uuid(), Some(acteur), contexte);
        let metadata = json!({
            "establishment_type": self.type_etablissement,
            "country": self.pays,
            "domain": self.domaine,
            "initial_admin_email_masked": masquer_email(&self.email_admin),
            "initial_admin_role_code": ROLE_ADMIN_INITIAL,
            "invitation_expires_at": invitation.expires_at,
        });
        let apres = json!({
            "code": code,
            "name": self.nom,
            "status": "configuration",
            "establishment_type": self.type_etablissement,
            "country": self.pays,
            "domain": self.domaine,
        });
        ecrire_evenement(
            conn,
            &contexte_audit,
            EntreeAudit {
                action: crate::audit_matrice::ACTION_TENANT_PROVISIONED,
                ressource_type: "tenant",
                ressource_id: Some(tenant.as_uuid()),
                avant: None,
                apres: Some(&apres),
                metadata: &metadata,
            },
        )
        .await?;
        auditer_premiere_invitation(conn, &contexte_audit, &invitation, &self.email_admin, 0)
            .await?;
        Ok(EtablissementCree {
            tenant,
            code,
            saisie: self,
            invitation,
        })
    }
}

impl EtablissementCree {
    /// Une fois la transaction validée : envoie l'invitation, et rend l'établissement avec
    /// elle.
    pub(crate) async fn annoncer(&self, state: &AppState, context: &RequestContext) -> Value {
        let saisie = &self.saisie;
        let envoyee = envoyer_premiere_invitation(
            state,
            context,
            &saisie.email_admin,
            &saisie.nom,
            &self.invitation,
            saisie.heures,
        )
        .await;
        let corps = json!({
            "tenant": {
                "id": self.tenant,
                "code": self.code,
                "name": saisie.nom,
                "status": "configuration",
                "establishment_type": saisie.type_etablissement,
                "country": saisie.pays,
                "domain": saisie.domaine,
            },
            "invitation": self.invitation.en_json(self.tenant, &saisie.email_admin),
            "invitation_email_sent": envoyee,
        });
        crate::iam::avec_jeton_de_test(corps, &self.invitation.jeton)
    }
}

/// `POST /api/v1/platform/tenants` — provisionne un tenant en état
/// « en configuration » et invite son administrateur initial.
pub async fn creer_tenant(
    State(state): State<AppState>,
    Extension(context): Extension<RequestContext>,
    headers: HeaderMap,
    Json(payload): Json<Value>,
) -> Response {
    let session = match valider_bearer(&state, &context, &headers).await {
        Ok(session) => session,
        Err(reponse) => return reponse,
    };
    let acteur = session.user_id;

    // Permission globale SaaS : lue dans les rôles globaux du compte actif,
    // jamais dans les rôles de tenant de la session.
    let permissions = match charge_permissions_globales(&state, acteur).await {
        Ok(permissions) => permissions,
        Err(err) => return erreur_interne(&context, &err),
    };
    if !permissions
        .iter()
        .any(|permission| permission == PERMISSION_PLATEFORME_CREER_TENANT)
    {
        return reponse_erreur(
            &context,
            StatusCode::FORBIDDEN,
            "FORBIDDEN",
            MESSAGE_PERMISSION_REFUSEE,
            vec![],
        );
    }

    let mut details = Vec::new();
    let nom = match texte_obligatoire(&payload, "name") {
        Some(brut) => {
            let valeur = brut.trim().to_string();
            if (2..=200).contains(&valeur.chars().count()) {
                Some(valeur)
            } else {
                details.push(
                    "name : Le nom de l'établissement doit contenir entre 2 et 200 caractères."
                        .to_string(),
                );
                None
            }
        }
        None => {
            details.push("name : Le nom de l'établissement est obligatoire.".to_string());
            None
        }
    };
    let type_etablissement = match texte_obligatoire(&payload, "establishment_type") {
        Some(brut) => {
            let valeur = brut.trim().to_ascii_lowercase();
            if TYPES_ETABLISSEMENT.contains(&valeur.as_str()) {
                Some(valeur)
            } else {
                details.push(
                    "establishment_type : Le type d'établissement doit être maternelle, primaire, \
                     secondaire ou mixte."
                        .to_string(),
                );
                None
            }
        }
        None => {
            details
                .push("establishment_type : Le type d'établissement est obligatoire.".to_string());
            None
        }
    };
    let pays = match texte_obligatoire(&payload, "country") {
        Some(brut) => {
            let valeur = brut.trim().to_ascii_uppercase();
            if valeur.len() == 2 && valeur.bytes().all(|b| b.is_ascii_uppercase()) {
                Some(valeur)
            } else {
                details.push(
                    "country : Le pays doit être un code ISO à deux lettres (par exemple CD)."
                        .to_string(),
                );
                None
            }
        }
        None => {
            details.push("country : Le pays est obligatoire.".to_string());
            None
        }
    };
    let domaine = match texte_obligatoire(&payload, "domain") {
        Some(brut) => match normaliser_domaine(&brut) {
            Some(domaine) => Some(domaine),
            None => {
                details.push(
                    "domain : Le domaine doit être un nom de domaine valide (par exemple \
                     ecole-exemple.cd)."
                        .to_string(),
                );
                None
            }
        },
        None => {
            details.push("domain : Le domaine est obligatoire.".to_string());
            None
        }
    };
    let email_admin = match texte_obligatoire(&payload, "initial_admin_email") {
        Some(brut) => match normalize_email(&brut) {
            Ok(email) => Some(email),
            Err(err) => {
                details.push(format!("initial_admin_email : {err}"));
                None
            }
        },
        None => {
            details.push(
                "initial_admin_email : L'adresse e-mail de l'administrateur initial est \
                 obligatoire."
                    .to_string(),
            );
            None
        }
    };
    let expires_in_hours = match payload.get("expires_in_hours") {
        None | Some(Value::Null) => Some(DEFAULT_EXPIRATION_HOURS),
        Some(valeur) => match valeur.as_i64() {
            Some(heures) if (MIN_EXPIRATION_HOURS..=MAX_EXPIRATION_HOURS).contains(&heures) => {
                Some(heures)
            }
            _ => {
                details.push(format!(
                    "expires_in_hours : La durée de validité doit être un entier entre \
                     {MIN_EXPIRATION_HOURS} et {MAX_EXPIRATION_HOURS} heures."
                ));
                None
            }
        },
    };
    if !details.is_empty() {
        return reponse_erreur(
            &context,
            StatusCode::UNPROCESSABLE_ENTITY,
            "VALIDATION_ERROR",
            MESSAGE_VALIDATION,
            details,
        );
    }
    let (
        Some(nom),
        Some(type_etablissement),
        Some(pays),
        Some(domaine),
        Some(email_admin),
        Some(expires_in_hours),
    ) = (
        nom,
        type_etablissement,
        pays,
        domaine,
        email_admin,
        expires_in_hours,
    )
    else {
        return reponse_erreur(
            &context,
            StatusCode::UNPROCESSABLE_ENTITY,
            "VALIDATION_ERROR",
            MESSAGE_VALIDATION,
            vec![],
        );
    };

    let tenant = TenantId::new();
    let nouveau = NouvelEtablissement {
        nom,
        code: None,
        type_etablissement,
        pays,
        domaine,
        email_admin,
        heures: expires_in_hours,
    };
    let creation = async {
        let mut tx = state
            .tenant_db
            .begin(tenant, Some(UserId::from_uuid(acteur)))
            .await?;
        let cree = nouveau.creer(&mut tx, &context, acteur, tenant).await?;
        tx.commit().await?;
        Ok::<_, ErreurApi>(cree)
    };
    match creation.await {
        Ok(cree) => {
            let corps = cree.annoncer(&state, &context).await;
            (StatusCode::CREATED, Json(corps)).into_response()
        }
        Err(erreur) => erreur.into_response(),
    }
}

#[derive(Debug, Deserialize)]
pub struct RenvoiInvitation {
    /// Adresse corrigée ; sans elle, l'invitation repart à la dernière adresse.
    email: Option<String>,
}

/// `POST /api/v1/platform/tenants/{tenant_id}/invitation` — renvoie l'invitation du
/// premier administrateur (`saas.tenant.approve`). Refusé dès que l'établissement a
/// un propriétaire actif : c'est alors à lui d'inviter.
pub async fn renvoyer_premiere_invitation(
    acteur: Acteur,
    State(etat): State<AppState>,
    Path(tenant_id): Path<Uuid>,
    Corps(saisie): Corps<RenvoiInvitation>,
) -> Resultat {
    let contexte = &acteur.contexte;
    exiger_permission_globale(
        &etat,
        contexte,
        acteur.user_id(),
        PERMISSION_PLATEFORME_CREER_TENANT,
        "Vous n'avez pas la permission de plateforme requise pour inviter l'administrateur d'un \
         établissement.",
    )
    .await?;
    let refus_adresse = |raison: String| ErreurApi::validation(vec![format!("email : {raison}")]);
    let corrigee = match saisie.email.as_deref().map(str::trim) {
        None | Some("") => None,
        Some(brute) => {
            Some(normalize_email(brute).map_err(|erreur| refus_adresse(erreur.to_string()))?)
        }
    };

    let tenant = TenantId::from_uuid(tenant_id);
    let mut tx = etat
        .tenant_db
        .begin(tenant, Some(UserId::from_uuid(acteur.user_id())))
        .await?;
    let identite: Option<(String, String)> =
        sqlx::query_as("SELECT name, status FROM tenant_courant()")
            .fetch_optional(&mut *tx)
            .await?;
    let Some((nom, statut)) = identite else {
        return Err(ErreurApi::nouvelle(
            StatusCode::NOT_FOUND,
            "TENANT_NOT_FOUND",
            MESSAGE_TENANT_INTROUVABLE,
        ));
    };
    if !matches!(statut.as_str(), "configuration" | "active") {
        return Err(ErreurApi::conflit(
            "TENANT_STATE_INVALID",
            "Cet établissement est fermé : personne ne pourrait accepter l'invitation.",
        ));
    }
    // Une invitation acceptée au même instant est attendue ici : son auteur est alors
    // propriétaire, et la suite le voit.
    let derniere: Option<String> = sqlx::query_scalar(
        "SELECT email FROM tenant_invitations
         WHERE tenant_id = $1 AND is_initial_admin
         ORDER BY created_at DESC, id DESC LIMIT 1
         FOR UPDATE",
    )
    .bind(tenant_id)
    .fetch_optional(&mut *tx)
    .await?;
    let possede: bool = sqlx::query_scalar(
        "SELECT EXISTS (SELECT 1 FROM tenant_memberships
                         WHERE tenant_id = $1 AND is_owner AND status = 'active')",
    )
    .bind(tenant_id)
    .fetch_one(&mut *tx)
    .await?;
    if possede {
        return Err(ErreurApi::conflit(
            "OWNER_ALREADY_ACTIVE",
            "Cet établissement a déjà un propriétaire. C'est à lui d'inviter ses utilisateurs.",
        ));
    }
    let Some(email) = corrigee.or(derniere) else {
        return Err(refus_adresse(
            "indiquez l'adresse du premier administrateur.".to_string(),
        ));
    };

    let revoquees = sqlx::query(
        "UPDATE tenant_invitations
         SET status = 'revoked', revoked_at = now(), updated_at = now(), version = version + 1
         WHERE tenant_id = $1 AND status = 'pending' AND (is_initial_admin OR email = $2)",
    )
    .bind(tenant_id)
    .bind(&email)
    .execute(&mut *tx)
    .await?
    .rows_affected();
    let invitation = inviter_premier_administrateur(
        &mut tx,
        tenant,
        acteur.user_id(),
        &email,
        DEFAULT_EXPIRATION_HOURS,
    )
    .await?;
    auditer_premiere_invitation(
        &mut tx,
        &ContexteAudit::depuis_requete(tenant_id, Some(acteur.user_id()), contexte),
        &invitation,
        &email,
        revoquees,
    )
    .await?;
    tx.commit().await?;

    let envoyee = envoyer_premiere_invitation(
        &etat,
        contexte,
        &email,
        &nom,
        &invitation,
        DEFAULT_EXPIRATION_HOURS,
    )
    .await;
    let corps = json!({
        "invitation": invitation.en_json(tenant, &email),
        "invitation_email_sent": envoyee,
    });
    let corps = crate::iam::avec_jeton_de_test(corps, &invitation.jeton);
    Ok((StatusCode::CREATED, Json(corps)).into_response())
}

/// Ligne retournée par `iam_lister_tenants_plateforme` :
/// `(tenant_id, code, name, status, establishment_type, country, domain,
///   activated_at, suspended_at, archived_at, created_at, updated_at)`.
type LigneTenant = (
    Uuid,
    String,
    String,
    String,
    Option<String>,
    Option<String>,
    Option<String>,
    Option<String>,
    Option<String>,
    Option<String>,
    String,
    String,
);

/// Ligne retournée par `iam_transitionner_tenant_plateforme` :
/// `(resultat, tenant_id, tenant_code, tenant_name, establishment_type,
///   country, domain, statut_avant, statut_apres, sessions_revoquees, motif,
///   activated_at, suspended_at, archived_at, created_at, updated_at)`.
type LigneTransition = (
    String,
    Option<Uuid>,
    Option<String>,
    Option<String>,
    Option<String>,
    Option<String>,
    Option<String>,
    Option<String>,
    Option<String>,
    Option<i32>,
    Option<String>,
    Option<String>,
    Option<String>,
    Option<String>,
    Option<String>,
    Option<String>,
);

/// Établissement exposé par l'API de plateforme (liste et transitions).
struct EtablissementPlateforme {
    id: Uuid,
    code: String,
    name: String,
    status: String,
    establishment_type: Option<String>,
    country: Option<String>,
    domain: Option<String>,
    activated_at: Option<String>,
    suspended_at: Option<String>,
    archived_at: Option<String>,
    created_at: String,
    updated_at: String,
}

impl EtablissementPlateforme {
    fn depuis_ligne(
        (
            id,
            code,
            name,
            status,
            establishment_type,
            country,
            domain,
            activated_at,
            suspended_at,
            archived_at,
            created_at,
            updated_at,
        ): LigneTenant,
    ) -> Self {
        Self {
            id,
            code,
            name,
            status,
            establishment_type,
            country,
            domain,
            activated_at,
            suspended_at,
            archived_at,
            created_at,
            updated_at,
        }
    }

    fn en_json(&self) -> Value {
        json!({
            "id": self.id,
            "code": self.code,
            "name": self.name,
            "status": self.status,
            "establishment_type": self.establishment_type,
            "country": self.country,
            "domain": self.domain,
            "activated_at": self.activated_at,
            "suspended_at": self.suspended_at,
            "archived_at": self.archived_at,
            "created_at": self.created_at,
            "updated_at": self.updated_at,
        })
    }
}

/// Transition de cycle de vie d'un établissement depuis la plateforme.
#[derive(Clone, Copy)]
enum TransitionTenant {
    Activer,
    Suspendre,
    Reactiver,
    Archiver,
}

impl TransitionTenant {
    fn nom_api(self) -> &'static str {
        match self {
            Self::Activer => "activate",
            Self::Suspendre => "suspend",
            Self::Reactiver => "reactivate",
            Self::Archiver => "archive",
        }
    }

    fn permission(self) -> &'static str {
        match self {
            Self::Activer => PERMISSION_PLATEFORME_CREER_TENANT,
            Self::Suspendre | Self::Reactiver => PERMISSION_PLATEFORME_SUSPENDRE_TENANT,
            Self::Archiver => PERMISSION_PLATEFORME_ARCHIVER_TENANT,
        }
    }

    /// Titre et texte envoyés à la direction de l'école.
    fn annonce(self, motif: &str) -> (&'static str, String) {
        let motif = motif_en_phrase(motif);
        match self {
            Self::Activer => (
                "Votre établissement est ouvert",
                "Vous pouvez maintenant vous connecter avec votre adresse.".to_string(),
            ),
            Self::Suspendre => (
                "Accès de l'établissement suspendu",
                format!(
                    "La plateforme a suspendu l'accès de votre établissement. Motif : {motif}. Vos \
                     données sont conservées : le propriétaire peut encore en demander une copie, \
                     à la page de connexion du site."
                ),
            ),
            Self::Reactiver => (
                "Accès de l'établissement rétabli",
                "Vous pouvez de nouveau vous connecter.".to_string(),
            ),
            Self::Archiver => (
                "Établissement archivé",
                format!(
                    "Plus personne ne peut se connecter à votre établissement. Motif : {motif}. Vos \
                     données sont conservées : le propriétaire peut encore en demander une copie, \
                     à la page de connexion du site."
                ),
            ),
        }
    }

    fn action_audit(self) -> &'static str {
        match self {
            Self::Activer => crate::audit_matrice::ACTION_TENANT_ACTIVATED,
            Self::Suspendre => crate::audit_matrice::ACTION_TENANT_SUSPENDED,
            Self::Reactiver => crate::audit_matrice::ACTION_TENANT_REACTIVATED,
            Self::Archiver => crate::audit_matrice::ACTION_TENANT_ARCHIVED,
        }
    }
}

pub(crate) async fn exiger_permission_globale(
    state: &AppState,
    context: &RequestContext,
    acteur: Uuid,
    permission: &str,
    message: &'static str,
) -> Result<(), Response> {
    let permissions = match charge_permissions_globales(state, acteur).await {
        Ok(permissions) => permissions,
        Err(err) => return Err(erreur_interne(context, &err)),
    };
    if permissions
        .iter()
        .any(|permission_acteur| permission_acteur == permission)
    {
        Ok(())
    } else {
        Err(reponse_erreur(
            context,
            StatusCode::FORBIDDEN,
            "FORBIDDEN",
            message,
            vec![],
        ))
    }
}

/// États d'un établissement acceptés par `?status=`.
const STATUTS_TENANT: [&str; 6] = [
    "configuration",
    "pending",
    "active",
    "past_due",
    "suspended",
    "archived",
];

/// Filtres de `GET /platform/tenants`.
#[derive(Debug, Deserialize)]
pub struct FiltresTenants {
    /// Mots du nom, du code ou du domaine.
    q: Option<String>,
    status: Option<String>,
    /// `name` ou `created_at`, précédé de `-` pour décroître.
    sort: Option<String>,
}

const TRIS_TENANT: [&str; 4] = ["name", "-name", "created_at", "-created_at"];

macro_rules! tenants_filtres {
    () => {
        concat!(
            " FROM iam_lister_tenants_plateforme($1) t
              WHERE ($2::text IS NULL OR t.status = $2) AND ",
            contient_les_mots!(
                "t.name || ' ' || t.code || ' ' || coalesce(t.domain, '')",
                "$3"
            )
        )
    };
}

/// `GET /api/v1/platform/tenants` — établissements de la plateforme (`saas.tenant.read`),
/// le plus récent d'abord sans tri demandé.
pub async fn lister_tenants(
    acteur: Acteur,
    State(etat): State<AppState>,
    Query(filtres): Query<FiltresTenants>,
    Query(pagination): Query<PaginationLarge>,
) -> Resultat {
    exiger_permission_globale(
        &etat,
        &acteur.contexte,
        acteur.user_id(),
        PERMISSION_PLATEFORME_LIRE_TENANTS,
        MESSAGE_PERMISSION_REFUSEE_CYCLE_VIE,
    )
    .await?;
    let statut = filtres.status.filter(|statut| !statut.is_empty());
    if statut
        .as_deref()
        .is_some_and(|statut| !STATUTS_TENANT.contains(&statut))
    {
        return Err(ErreurApi::validation(vec![
            "status : statut inconnu.".into(),
        ]));
    }
    let tri = filtres.sort.unwrap_or_default();
    if !tri.is_empty() && !TRIS_TENANT.contains(&tri.as_str()) {
        return Err(ErreurApi::validation(vec!["sort : tri inconnu.".into()]));
    }
    let mots = mots_recherche(filtres.q.as_deref());
    let pagination = Pagination::from(pagination);
    let total: i64 = sqlx::query_scalar(concat!("SELECT count(*)", tenants_filtres!()))
        .bind(acteur.user_id())
        .bind(&statut)
        .bind(&mots)
        .fetch_one(etat.pool())
        .await?;
    let lignes: Vec<LigneTenant> = sqlx::query_as(concat!(
        "SELECT t.tenant_id, t.code, t.name, t.status, t.establishment_type, t.country, t.domain,
                t.activated_at, t.suspended_at, t.archived_at, t.created_at, t.updated_at",
        tenants_filtres!(),
        " ORDER BY CASE $4 WHEN 'name' THEN lower(t.name) WHEN 'created_at' THEN t.created_at END,
                   CASE $4 WHEN '-name' THEN lower(t.name) END DESC,
                   t.created_at DESC, t.tenant_id LIMIT $5 OFFSET $6"
    ))
    .bind(acteur.user_id())
    .bind(&statut)
    .bind(&mots)
    .bind(tri)
    .bind(pagination.limite())
    .bind(pagination.decalage())
    .fetch_all(etat.pool())
    .await?;
    let mut invitations = premieres_invitations(&etat, &acteur, &lignes).await?;
    let tenants = lignes
        .into_iter()
        .map(|ligne| {
            let etablissement = EtablissementPlateforme::depuis_ligne(ligne);
            let mut json = etablissement.en_json();
            json["first_invitation"] = invitations.remove(&etablissement.id).into();
            json
        })
        .collect();
    Ok(Json(page(tenants, total, &pagination)).into_response())
}

/// `(tenant_id, statut, email, expire_le, owned)`.
type LignePremiereInvitation = (Uuid, Option<String>, Option<String>, Option<String>, bool);

/// Où en est l'invitation du premier administrateur de ces établissements. L'adresse
/// n'est rendue que tant qu'elle peut encore être corrigée.
async fn premieres_invitations(
    etat: &AppState,
    acteur: &Acteur,
    etablissements: &[LigneTenant],
) -> Result<HashMap<Uuid, Value>, sqlx::Error> {
    let ids: Vec<Uuid> = etablissements.iter().map(|ligne| ligne.0).collect();
    let lignes: Vec<LignePremiereInvitation> = sqlx::query_as(
        "SELECT tenant_id, statut, email, expire_le, owned
         FROM iam_premieres_invitations($1, $2)",
    )
    .bind(acteur.user_id())
    .bind(&ids)
    .fetch_all(etat.pool())
    .await?;
    Ok(lignes
        .into_iter()
        .map(|(tenant_id, statut, email, expire_le, owned)| {
            let invitation = json!({
                "status": statut,
                "email": email,
                "expires_at": expire_le,
                "owner_active": owned,
            });
            (tenant_id, invitation)
        })
        .collect())
}

/// `POST /api/v1/platform/tenants/{tenant_id}/activate`.
pub async fn activer_tenant(
    State(state): State<AppState>,
    Extension(context): Extension<RequestContext>,
    headers: HeaderMap,
    Path(tenant_id): Path<String>,
    Json(payload): Json<Value>,
) -> Response {
    transitionner_tenant(
        &state,
        &context,
        &headers,
        &tenant_id,
        TransitionTenant::Activer,
        payload,
    )
    .await
}

/// `POST /api/v1/platform/tenants/{tenant_id}/suspend`.
pub async fn suspendre_tenant(
    State(state): State<AppState>,
    Extension(context): Extension<RequestContext>,
    headers: HeaderMap,
    Path(tenant_id): Path<String>,
    Json(payload): Json<Value>,
) -> Response {
    transitionner_tenant(
        &state,
        &context,
        &headers,
        &tenant_id,
        TransitionTenant::Suspendre,
        payload,
    )
    .await
}

/// `POST /api/v1/platform/tenants/{tenant_id}/reactivate`.
pub async fn reactiver_tenant(
    State(state): State<AppState>,
    Extension(context): Extension<RequestContext>,
    headers: HeaderMap,
    Path(tenant_id): Path<String>,
    Json(payload): Json<Value>,
) -> Response {
    transitionner_tenant(
        &state,
        &context,
        &headers,
        &tenant_id,
        TransitionTenant::Reactiver,
        payload,
    )
    .await
}

/// `POST /api/v1/platform/tenants/{tenant_id}/archive`.
pub async fn archiver_tenant(
    State(state): State<AppState>,
    Extension(context): Extension<RequestContext>,
    headers: HeaderMap,
    Path(tenant_id): Path<String>,
    Json(payload): Json<Value>,
) -> Response {
    transitionner_tenant(
        &state,
        &context,
        &headers,
        &tenant_id,
        TransitionTenant::Archiver,
        payload,
    )
    .await
}

async fn transitionner_tenant(
    state: &AppState,
    context: &RequestContext,
    headers: &HeaderMap,
    tenant_id_brut: &str,
    transition: TransitionTenant,
    payload: Value,
) -> Response {
    let session = match valider_bearer(state, context, headers).await {
        Ok(session) => session,
        Err(reponse) => return reponse,
    };
    let acteur = session.user_id;
    if let Err(reponse) = exiger_permission_globale(
        state,
        context,
        acteur,
        transition.permission(),
        MESSAGE_PERMISSION_REFUSEE_CYCLE_VIE,
    )
    .await
    {
        return reponse;
    }

    let Some(tenant_id) = Uuid::parse_str(tenant_id_brut.trim()).ok() else {
        return reponse_erreur(
            context,
            StatusCode::NOT_FOUND,
            "TENANT_NOT_FOUND",
            MESSAGE_TENANT_INTROUVABLE,
            vec![],
        );
    };
    // Une session de plateforme passe elle-même par un établissement : le fermer
    // couperait l'accès de l'acteur, et peut-être celui de toute la plateforme.
    if tenant_id == session.tenant_id
        && matches!(
            transition,
            TransitionTenant::Suspendre | TransitionTenant::Archiver
        )
    {
        return reponse_erreur(
            context,
            StatusCode::CONFLICT,
            "OWN_TENANT",
            "Votre session passe par cet établissement : vous ne pouvez pas le fermer.",
            vec![],
        );
    }

    let mut details = Vec::new();
    let motif = match payload.get("reason").and_then(Value::as_str) {
        Some(brut) => {
            let valeur = brut.trim().to_string();
            if (TAILLE_MOTIF_MIN..=TAILLE_MOTIF_MAX).contains(&valeur.chars().count()) {
                Some(valeur)
            } else {
                details.push(format!(
                    "reason : Le motif du changement d'état doit contenir entre \
                     {TAILLE_MOTIF_MIN} et {TAILLE_MOTIF_MAX} caractères."
                ));
                None
            }
        }
        None => {
            details.push("reason : Le motif du changement d'état est obligatoire.".to_string());
            None
        }
    };
    if !details.is_empty() {
        return reponse_erreur(
            context,
            StatusCode::UNPROCESSABLE_ENTITY,
            "VALIDATION_ERROR",
            MESSAGE_MOTIF_INVALIDE,
            details,
        );
    }
    let Some(motif) = motif else {
        return reponse_erreur(
            context,
            StatusCode::UNPROCESSABLE_ENTITY,
            "VALIDATION_ERROR",
            MESSAGE_MOTIF_INVALIDE,
            vec![],
        );
    };

    let mut tx = match state
        .tenant_db
        .begin(
            TenantId::from_uuid(tenant_id),
            Some(UserId::from_uuid(acteur)),
        )
        .await
    {
        Ok(tx) => tx,
        Err(err) => return erreur_interne(context, &err),
    };

    let resultat: Result<LigneTransition, sqlx::Error> = sqlx::query_as(
        "SELECT resultat, tenant_id, tenant_code, tenant_name, establishment_type,
                country, domain, statut_avant, statut_apres, sessions_revoquees,
                motif, activated_at, suspended_at, archived_at, created_at, updated_at
         FROM iam_transitionner_tenant_plateforme($1, $2, $3, $4)",
    )
    .bind(tenant_id)
    .bind(transition.nom_api())
    .bind(&motif)
    .bind(acteur)
    .fetch_one(&mut *tx)
    .await;
    let (
        resultat,
        opt_id,
        opt_code,
        opt_name,
        opt_type,
        opt_pays,
        opt_domaine,
        opt_avant,
        opt_apres,
        opt_revoquees,
        _opt_motif,
        opt_activated,
        opt_suspended,
        opt_archived,
        opt_created,
        opt_updated,
    ) = match resultat {
        Ok(ligne) => ligne,
        Err(err) => {
            let _ = tx.rollback().await;
            return erreur_interne(context, &err);
        }
    };

    match resultat.as_str() {
        "ok" => {
            let (
                Some(id),
                Some(code),
                Some(name),
                Some(statut_avant),
                Some(statut_apres),
                Some(created_at),
                Some(updated_at),
            ) = (
                opt_id,
                opt_code,
                opt_name,
                opt_avant,
                opt_apres,
                opt_created,
                opt_updated,
            )
            else {
                let _ = tx.rollback().await;
                return erreur_interne(context, &"réponse de transition incomplète");
            };
            let sessions_revoquees = opt_revoquees.unwrap_or(0);
            let etablissement = EtablissementPlateforme {
                id,
                code,
                name,
                status: statut_apres.clone(),
                establishment_type: opt_type,
                country: opt_pays,
                domain: opt_domaine,
                activated_at: opt_activated,
                suspended_at: opt_suspended,
                archived_at: opt_archived,
                created_at,
                updated_at,
            };

            let contexte_audit = crate::journal_audit::ContexteAudit::depuis_requete(
                tenant_id,
                Some(acteur),
                context,
            );
            let avant_audit = json!({ "status": &statut_avant });
            let apres_audit = json!({
                "code": &etablissement.code,
                "name": &etablissement.name,
                "status": &etablissement.status,
                "establishment_type": &etablissement.establishment_type,
                "country": &etablissement.country,
                "domain": &etablissement.domain,
                "activated_at": &etablissement.activated_at,
                "suspended_at": &etablissement.suspended_at,
                "archived_at": &etablissement.archived_at,
            });
            let metadata_audit = json!({
                "transition": transition.nom_api(),
                "previous_status": &statut_avant,
                "new_status": &statut_apres,
                "reason": &motif,
                "sessions_revoked": sessions_revoquees,
            });
            let audit = crate::journal_audit::ecrire_evenement(
                &mut tx,
                &contexte_audit,
                crate::journal_audit::EntreeAudit {
                    action: transition.action_audit(),
                    ressource_type: "tenant",
                    ressource_id: Some(tenant_id),
                    avant: Some(&avant_audit),
                    apres: Some(&apres_audit),
                    metadata: &metadata_audit,
                },
            )
            .await;
            if let Err(err) = audit {
                let _ = tx.rollback().await;
                return erreur_interne(context, &err);
            }
            let (titre, corps) = transition.annonce(&motif);
            if let Err(err) = annoncer_acces(&mut tx, tenant_id, titre, &corps).await {
                let _ = tx.rollback().await;
                return erreur_interne(context, &err);
            }
            if let Err(err) = tx.commit().await {
                return erreur_interne(context, &err);
            }
            (
                StatusCode::OK,
                Json(json!({
                    "tenant": etablissement.en_json(),
                    "previous_status": statut_avant,
                    "sessions_revoked": sessions_revoquees,
                })),
            )
                .into_response()
        }
        "permission_refusee" => {
            let _ = tx.rollback().await;
            reponse_erreur(
                context,
                StatusCode::FORBIDDEN,
                "FORBIDDEN",
                MESSAGE_PERMISSION_REFUSEE_CYCLE_VIE,
                vec![],
            )
        }
        "introuvable" => {
            let _ = tx.rollback().await;
            reponse_erreur(
                context,
                StatusCode::NOT_FOUND,
                "TENANT_NOT_FOUND",
                MESSAGE_TENANT_INTROUVABLE,
                vec![],
            )
        }
        "motif_invalide" => {
            let _ = tx.rollback().await;
            reponse_erreur(
                context,
                StatusCode::UNPROCESSABLE_ENTITY,
                "VALIDATION_ERROR",
                MESSAGE_MOTIF_INVALIDE,
                vec![format!(
                    "reason : Le motif du changement d'état doit contenir entre \
                     {TAILLE_MOTIF_MIN} et {TAILLE_MOTIF_MAX} caractères."
                )],
            )
        }
        "transition_refusee" | "transition_invalide" => {
            let _ = tx.rollback().await;
            reponse_erreur(
                context,
                StatusCode::CONFLICT,
                "TENANT_STATE_INVALID",
                MESSAGE_TRANSITION_INVALIDE,
                vec![],
            )
        }
        autre => {
            let _ = tx.rollback().await;
            let erreur = format!("résultat de transition inattendu : {autre}");
            erreur_interne(context, &erreur)
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn domaine_est_normalise_et_valide() {
        assert_eq!(
            normaliser_domaine("  Ecole-Exemple.CD. ").as_deref(),
            Some("ecole-exemple.cd")
        );
        assert_eq!(
            normaliser_domaine("lycee.saint-joseph.rdc").as_deref(),
            Some("lycee.saint-joseph.rdc")
        );
        for invalide in [
            "",
            "localhost",
            "https://ecole.cd",
            "ecole..cd",
            "-ecole.cd",
            "ecole-.cd",
            "ecole.c",
            "ecole.cd/path",
            "ecole.cd:443",
            "ecole.123",
            "école.cd",
        ] {
            assert!(
                normaliser_domaine(invalide).is_none(),
                "domaine invalide accepté : {invalide}"
            );
        }
    }

    #[test]
    fn code_tenant_est_unique_conforme_et_sans_accents() {
        let id = Uuid::now_v7();
        let code = code_tenant_depuis_nom("École Saint-Joseph / Kinshasa", id);
        assert!(code.starts_with("ecole-saint-joseph-kinshasa-"));
        assert!(code.len() <= 63);
        assert!(
            code.chars()
                .all(|c| c.is_ascii_lowercase() || c.is_ascii_digit() || c == '-')
        );
        assert!(!code.starts_with('-') && !code.ends_with('-'));

        let autre = code_tenant_depuis_nom("École Saint-Joseph / Kinshasa", Uuid::now_v7());
        assert_ne!(code, autre, "le suffixe rend le code unique");

        let vide = code_tenant_depuis_nom("!!!", id);
        assert!(vide.starts_with("etablissement-"));
    }
}
