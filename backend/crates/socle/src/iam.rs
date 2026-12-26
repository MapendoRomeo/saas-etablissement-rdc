//! Endpoints IAM — invitations et activation de compte (US-02-01, US-03-05,
//! US-03-06, FR-IAM-001, FR-IAM-002, FR-IAM-007, FR-IAM-009, UX-AUTH-07,
//! UX-IAM-02).
//!
//! - `POST /api/v1/invitations` : crée une invitation (tenant, e-mail, rôle
//!   prévu, expiration) en session authentifiée valide (`valider_bearer`) et
//!   sous la permission `user.create` (US-03-05) ; le lien d'activation est
//!   remis par e-mail après le commit (jeton brut jamais journalisé). La
//!   réponse est identique que l'e-mail corresponde ou non à un compte existant
//!   (aucune énumération de comptes) ; seul le hachage SHA-256 du jeton est
//!   stocké et le jeton brut ne part que dans l'e-mail. Le rôle prévu
//!   doit exister (rôle système ou rôle personnalisé du tenant), être actif et
//!   applicable (`422 VALIDATION_ERROR` : code inconnu, rôle désactivé, rôle
//!   `secondary_only` sans niveau `secondaire` activé, promoteur d'une école qui
//!   n'est pas privée — FR-IAM-007), et ne pas dépasser les droits de l'acteur
//!   (`403 PRIVILEGE_ESCALATION` audité, FR-IAM-006). Un rôle sensible demande une
//!   identité confirmée à l'instant (`401 STEP_UP_REQUIRED`, architecture § 7.4).
//!   `roles` promet plusieurs rôles, chacun avec sa portée ; `role_code` et
//!   `scopes` en promettent un seul. Le surveillant demande une portée.
//! - `POST /api/v1/invitations/{id}/resend` : un nouveau lien, à la même adresse ou à
//!   l'adresse corrigée. L'ancien ne vaut plus rien ; rôles et portées se
//!   revérifient avec les droits de qui renvoie.
//! - `DELETE /api/v1/invitations/{id}` : annule une invitation sans réponse. Le lien
//!   déjà parti, même à une mauvaise adresse, ne vaut plus rien.
//! - `POST /api/v1/invitations/accept` : active l'invitation, crée ou réactive
//!   le compte global avec un mot de passe conforme (Argon2id), tient l'adresse
//!   pour vérifiée (le lien n'est parti que là, migration 0055) et crée ou
//!   réactive l'appartenance au tenant, puis attribue chaque rôle promis dans la
//!   portée promise (US-03-06 ; auteur = inviteur, repli : le nouvel
//!   utilisateur) s'il est encore résolvable et applicable. Un
//!   utilisateur global peut cumuler plusieurs appartenances (un tenant
//!   différent par appartenance) ; deux appartenances actives identiques sont
//!   refusées (`409`). Un membre désactivé ou archivé revient avec ce seul rôle,
//!   et jamais par une invitation antérieure au retrait de son accès.
//!
//! Toutes les écritures métier passent par `TenantDb` (RLS, US-04-01) ; les
//! tables de plateforme `users` et `tenants` ne sont atteintes que par les
//! fonctions `SECURITY DEFINER` explicites `iam_*` (migration 0004).

use axum::Json;
use axum::extract::{Extension, Path, State};
use axum::http::{HeaderMap, StatusCode};
use axum::response::{IntoResponse, Response};
use iam::{
    DEFAULT_EXPIRATION_HOURS, EcartEscalade, MAX_EXPIRATION_HOURS, MIN_EXPIRATION_HOURS,
    PorteeCible, est_role_saas_reserve, generate_invitation_token, hash_password, hash_token,
    normalize_email, token_tenant, validate_password, validate_role_code, verifier_attribution,
};
use serde_json::{Value, json};
use uuid::Uuid;

use crate::attributions_roles::{
    RegimeEcole, RoleResolu, confirmer_octroi, enregistrer_portees_attribution, portees_effectives,
    refus_de_portee, refus_du_role, resoudre_role_par_code,
};
use crate::journal_audit::{ContexteAudit, EntreeAudit, ecrire_evenement};
use crate::mail::{MessageEmail, expedier};
use crate::observability::RequestContext;
use crate::requete::{Acteur, Corps, ErreurApi, Operation, Resultat};
use crate::roles_personnalises::{portees_en_json, valider_portees};
use crate::session::valider_bearer;
use crate::state::AppState;
use crate::utilisateurs::PERMISSION_USER_CREATE;

/// Ligne d'invitation verrouillée par `SELECT … FOR UPDATE` :
/// `(id, email, role_code, invited_by, statut, expirée, administrateur initial, rôles
/// promis)`.
type InvitationVerrouillee = (
    Uuid,
    String,
    String,
    Option<Uuid>,
    String,
    bool,
    bool,
    Value,
);

/// Rôles promis par une même invitation, au plus.
const ROLES_PAR_INVITATION: usize = 5;

const MESSAGE_INVITATION_INVALIDE: &str =
    "Cette invitation est invalide, expirée ou a déjà été utilisée.";
const MESSAGE_ESCALADE: &str =
    "Vous ne pouvez attribuer que des droits que vous détenez, dans une portée au moins égale.";
const MESSAGE_SAISIE_INVALIDE: &str = "Les données de l'invitation sont invalides.";

/// Détails génériques d'un refus d'escalade sur une invitation : seuls les
/// champs en cause sont signalés, sans détailler les droits détenus.
fn details_escalade_invitation(ecart: &EcartEscalade) -> Vec<String> {
    let mut details = Vec::new();
    if !ecart.permissions_manquantes.is_empty() {
        details.push(
            "role_code : Ce rôle contient des permissions que vous ne détenez pas.".to_string(),
        );
    }
    if ecart.portee_depassee {
        details.push(
            "scopes : La portée demandée ne peut pas dépasser la portée qui vous est attribuée."
                .to_string(),
        );
    }
    details
}

pub fn reponse_erreur(
    context: &RequestContext,
    status: StatusCode,
    code: &'static str,
    message: &'static str,
    details: Vec<String>,
) -> Response {
    (
        status,
        Json(json!({
            "code": code,
            "message": message,
            "details": details,
            "request_id": context.request_id,
            "trace_id": context.trace_id,
        })),
    )
        .into_response()
}

pub fn erreur_interne(context: &RequestContext, cause: &dyn std::fmt::Display) -> Response {
    tracing::error!(
        request_id = %context.request_id,
        trace_id = %context.trace_id,
        error = %cause,
        "iam_internal_error"
    );
    (
        StatusCode::INTERNAL_SERVER_ERROR,
        Json(crate::observability::internal_error_body(context)),
    )
        .into_response()
}

/// Masque une adresse e-mail pour le journal d'audit (`a***@ecole.rdc`).
pub fn masquer_email(email: &str) -> String {
    match email.split_once('@') {
        Some((local, domaine)) => {
            let initiale = local.chars().next().map(String::from).unwrap_or_default();
            format!("{initiale}***@{domaine}")
        }
        None => "***".to_string(),
    }
}

pub fn est_violation_unique(err: &sqlx::Error) -> bool {
    matches!(
        err,
        sqlx::Error::Database(db) if db.code().as_deref() == Some("23505")
    )
}

pub fn texte_obligatoire(payload: &Value, cle: &str) -> Option<String> {
    payload
        .get(cle)
        .and_then(Value::as_str)
        .map(|valeur| valeur.to_string())
}

/// Un rôle promis, et où il vaudra (vide : toute l'école, ou la portée du rôle).
#[derive(Debug, Clone)]
struct RolePromis {
    code: String,
    portees: Vec<PorteeCible>,
}

/// Invitation demandée, vérifiée dans sa forme.
#[derive(Debug, Clone)]
struct SaisieInvitation {
    email: String,
    nom: Option<String>,
    roles: Vec<RolePromis>,
    heures: i64,
}

fn saisie_invalide(details: Vec<String>) -> ErreurApi {
    ErreurApi::regle("VALIDATION_ERROR", MESSAGE_SAISIE_INVALIDE).avec_details(details)
}

fn extraire_email(payload: &Value, details: &mut Vec<String>) -> Option<String> {
    let Some(brut) = texte_obligatoire(payload, "email") else {
        details.push("email : L'adresse e-mail est obligatoire.".to_string());
        return None;
    };
    normalize_email(&brut)
        .map_err(|err| details.push(format!("email : {err}")))
        .ok()
}

fn extraire_code_role(payload: &Value, details: &mut Vec<String>) -> Option<String> {
    let refus = match texte_obligatoire(payload, "role_code") {
        None => "role_code : Le code de rôle prévu est obligatoire.",
        Some(role) if !validate_role_code(&role) => {
            "role_code : Le code de rôle prévu est invalide (majuscules, chiffres et underscore, \
             2 à 64 caractères)."
        }
        // FR-IAM-012 : les rôles globaux SaaS ne sont jamais des rôles de tenant et ne
        // peuvent pas être accordés par invitation.
        Some(role) if est_role_saas_reserve(&role) => {
            "role_code : Ce code de rôle est réservé à la plateforme SaaS."
        }
        Some(role) => return Some(role),
    };
    details.push(refus.to_string());
    None
}

/// Rôles d'une demande (`roles`, ou `role_code` et `scopes` pour un seul) ou d'une
/// invitation relue en base, dont la forme est la même.
fn extraire_roles(payload: &Value, details: &mut Vec<String>) -> Vec<RolePromis> {
    let demandes: Vec<&Value> = match payload.get("roles") {
        None | Some(Value::Null) => vec![payload],
        Some(Value::Array(roles)) if (1..=ROLES_PAR_INVITATION).contains(&roles.len()) => {
            roles.iter().collect()
        }
        Some(_) => {
            details.push(format!(
                "roles : Indiquez entre 1 et {ROLES_PAR_INVITATION} rôles."
            ));
            return Vec::new();
        }
    };
    let mut roles: Vec<RolePromis> = Vec::new();
    for demande in demandes {
        let portees = valider_portees(demande, details);
        let Some(code) = extraire_code_role(demande, details) else {
            continue;
        };
        if roles.iter().any(|role| role.code == code) {
            details.push("roles : Le même rôle figure deux fois.".to_string());
            continue;
        }
        roles.push(RolePromis { code, portees });
    }
    roles
}

fn extraire_nom(payload: &Value, details: &mut Vec<String>) -> Option<String> {
    let nom = texte_obligatoire(payload, "person_name")?;
    let nom = nom.split_whitespace().collect::<Vec<_>>().join(" ");
    if nom.chars().count() > 200 || nom.chars().any(char::is_control) {
        details.push("person_name : Le nom doit tenir en 200 caractères.".to_string());
        return None;
    }
    (!nom.is_empty()).then_some(nom)
}

fn extraire_duree(payload: &Value, details: &mut Vec<String>) -> Option<i64> {
    match payload.get("expires_in_hours") {
        None | Some(Value::Null) => return Some(DEFAULT_EXPIRATION_HOURS),
        Some(valeur) => {
            if let Some(heures) = valeur.as_i64()
                && (MIN_EXPIRATION_HOURS..=MAX_EXPIRATION_HOURS).contains(&heures)
            {
                return Some(heures);
            }
        }
    }
    details.push(format!(
        "expires_in_hours : La durée de validité doit être un entier entre \
         {MIN_EXPIRATION_HOURS} et {MAX_EXPIRATION_HOURS} heures."
    ));
    None
}

fn extraire_invitation(payload: &Value) -> Result<SaisieInvitation, ErreurApi> {
    let mut details = Vec::new();
    let email = extraire_email(payload, &mut details);
    let roles = extraire_roles(payload, &mut details);
    let nom = extraire_nom(payload, &mut details);
    let heures = extraire_duree(payload, &mut details);
    match (email, heures) {
        (Some(email), Some(heures)) if details.is_empty() => Ok(SaisieInvitation {
            email,
            nom,
            roles,
            heures,
        }),
        _ => Err(saisie_invalide(details)),
    }
}

/// `POST /api/v1/invitations` — crée une invitation pour le tenant de
/// l'appelant (session valide, permission `user.create`) et remet le lien
/// d'activation par e-mail.
pub async fn creer_invitation(
    State(state): State<AppState>,
    Extension(context): Extension<RequestContext>,
    headers: HeaderMap,
    Json(payload): Json<Value>,
) -> Response {
    let session = match valider_bearer(&state, &context, &headers).await {
        Ok(session) => session,
        Err(reponse) => return reponse,
    };
    let acteur = Acteur {
        session,
        contexte: context,
    };
    inviter(&state, &acteur, &headers, &payload)
        .await
        .unwrap_or_else(IntoResponse::into_response)
}

async fn inviter(
    etat: &AppState,
    acteur: &Acteur,
    entetes: &HeaderMap,
    payload: &Value,
) -> Resultat {
    let saisie = extraire_invitation(payload)?;
    let mut op = acteur.ouvrir(etat, PERMISSION_USER_CREATE).await?;
    op = verifier_roles_promis(op, etat, entetes, &saisie).await?;
    // Une seule invitation active par e-mail et par tenant : les précédentes sont
    // révoquées.
    sqlx::query(
        "UPDATE tenant_invitations
         SET status = 'revoked', revoked_at = now(), updated_at = now(), version = version + 1
         WHERE email = $1 AND status = 'pending'",
    )
    .bind(&saisie.email)
    .execute(&mut *op)
    .await?;
    let emise = enregistrer_invitation(&mut op, &saisie, None).await?;
    op.valider().await?;
    envoyer_invitation(etat, acteur, &saisie, emise).await
}

/// Chaque rôle promis existe, se donne dans cette école, avec une portée, et ne dépasse
/// pas les droits de l'acteur (FR-IAM-006, FR-IAM-007). Une tentative d'escalade reste
/// au journal : la transaction se valide avant le refus.
async fn verifier_roles_promis<'a>(
    mut op: Operation<'a>,
    etat: &AppState,
    entetes: &HeaderMap,
    saisie: &SaisieInvitation,
) -> Result<Operation<'a>, ErreurApi> {
    let acteur = op.acteur;
    let regime = RegimeEcole::charger(&mut op, acteur.tenant_id()).await?;
    let mut permissions: Vec<String> = Vec::new();
    for promis in &saisie.roles {
        let Some(role) = resoudre_role_par_code(&mut op, &promis.code).await? else {
            return Err(saisie_invalide(vec![
                "role_code : Ce code ne correspond à aucun rôle système ni à un rôle personnalisé \
                 de l'établissement."
                    .to_string(),
            ]));
        };
        if let Some(refus) =
            refus_du_role(&role, &regime).or_else(|| refus_de_portee(&role, &promis.portees))
        {
            return Err(saisie_invalide(vec![format!(
                "{} : {}",
                refus.champ, refus.message
            )]));
        }
        let portees = portees_effectives(role.portees_role(), &promis.portees)
            .unwrap_or_else(|| promis.portees.clone());
        if let Err(ecart) = verifier_attribution(
            op.droits(),
            role.code_systeme(),
            role.permissions(),
            &portees,
        ) {
            let metadata = json!({
                "email_masked": masquer_email(&saisie.email),
                "role_code": promis.code,
                "role_name": role.name(),
                "scopes": portees_en_json(&portees),
                "permissions_not_held": ecart.permissions_manquantes,
                "scope_exceeded": ecart.portee_depassee,
            });
            auditer_invitation(
                &mut op,
                crate::audit_matrice::ACTION_PRIVILEGE_ESCALATION_REFUSED,
                None,
                None,
                None,
                &metadata,
            )
            .await?;
            op.valider().await?;
            return Err(ErreurApi::nouvelle(
                StatusCode::FORBIDDEN,
                "PRIVILEGE_ESCALATION",
                MESSAGE_ESCALADE,
            )
            .avec_details(details_escalade_invitation(&ecart)));
        }
        permissions.extend_from_slice(role.permissions());
    }
    confirmer_octroi(
        etat,
        &acteur.contexte,
        entetes,
        &acteur.session,
        &permissions,
    )?;
    Ok(op)
}

async fn auditer_invitation(
    op: &mut Operation<'_>,
    action: &str,
    invitation: Option<Uuid>,
    avant: Option<&Value>,
    apres: Option<&Value>,
    metadata: &Value,
) -> Result<(), sqlx::Error> {
    let acteur = op.acteur;
    ecrire_evenement(
        op,
        &ContexteAudit::depuis_requete(
            acteur.tenant_id(),
            Some(acteur.user_id()),
            &acteur.contexte,
        ),
        EntreeAudit {
            action,
            ressource_type: "tenant_invitation",
            ressource_id: invitation,
            avant,
            apres,
            metadata,
        },
    )
    .await
}

fn roles_promis_en_json(roles: &[RolePromis]) -> Value {
    roles
        .iter()
        .map(|role| json!({ "role_code": role.code, "scopes": portees_en_json(&role.portees) }))
        .collect()
}

/// Invitation écrite, son lien pas encore envoyé.
struct InvitationEmise {
    id: Uuid,
    expires_at: String,
    jeton: String,
}

async fn enregistrer_invitation(
    op: &mut Operation<'_>,
    saisie: &SaisieInvitation,
    remplace: Option<Uuid>,
) -> Result<InvitationEmise, ErreurApi> {
    let acteur = op.acteur;
    let tenant_id = acteur.tenant_id();
    let (jeton, jeton_hache) = generate_invitation_token(kernel::TenantId::from_uuid(tenant_id));
    let roles = roles_promis_en_json(&saisie.roles);
    let role_code = &saisie.roles[0].code;
    let (id, expires_at): (Uuid, String) = sqlx::query_as(
        "INSERT INTO tenant_invitations
             (id, tenant_id, email, role_code, token_hash, status, invited_by, expires_at,
              role_grants, person_name)
         VALUES ($1, $2, $3, $4, $5, 'pending', $6, now() + make_interval(hours => $7::int),
                 $8, $9)
         RETURNING id,
                   to_char(expires_at AT TIME ZONE 'UTC', 'YYYY-MM-DD\"T\"HH24:MI:SS\"Z\"')",
    )
    .bind(Uuid::now_v7())
    .bind(tenant_id)
    .bind(&saisie.email)
    .bind(role_code)
    .bind(&jeton_hache)
    .bind(acteur.user_id())
    .bind(saisie.heures)
    .bind(&roles)
    .bind(&saisie.nom)
    .fetch_one(&mut **op)
    .await?;
    // Audit (FR-AUD-002) : e-mail masqué, jamais le jeton, son hachage ni le nom.
    auditer_invitation(
        op,
        crate::audit_matrice::ACTION_INVITATION_CREATED,
        Some(id),
        None,
        Some(&json!({
            "status": "pending",
            "role_code": role_code,
            "roles": roles,
            "expires_at": expires_at,
        })),
        &json!({
            "email_masked": masquer_email(&saisie.email),
            "role_code": role_code,
            "roles": roles,
            "expires_at": expires_at,
            "replaces": remplace,
        }),
    )
    .await?;
    Ok(InvitationEmise {
        id,
        expires_at,
        jeton,
    })
}

/// Remet le lien après la validation (aucun appel externe dans une transaction ouverte,
/// architecture § 4.3). Un échec d'envoi n'annule pas l'invitation : elle attend, et se
/// renvoie.
async fn envoyer_invitation(
    etat: &AppState,
    acteur: &Acteur,
    saisie: &SaisieInvitation,
    emise: InvitationEmise,
) -> Resultat {
    let mut message = construire_message_invitation(
        &saisie.email,
        &acteur.session.tenant_name,
        &emise.jeton,
        saisie.heures,
    );
    if let Some(nom) = &saisie.nom {
        message.corps_texte =
            message
                .corps_texte
                .replacen("Bonjour,", &format!("Bonjour {nom},"), 1);
    }
    let envoyee = match expedier(&etat.mailer, message).await {
        Ok(()) => true,
        Err(err) => {
            tracing::warn!(
                request_id = %acteur.contexte.request_id,
                error = %err,
                "iam_invitation_email_send_failed"
            );
            false
        }
    };
    let corps = json!({
        "invitation": {
            "id": emise.id,
            "tenant_id": acteur.tenant_id(),
            "email": saisie.email,
            "person_name": saisie.nom,
            "role_code": saisie.roles[0].code,
            "roles": roles_promis_en_json(&saisie.roles),
            "expires_at": emise.expires_at,
            "status": "pending",
        },
        "invitation_email_sent": envoyee,
    });
    Ok((
        StatusCode::CREATED,
        Json(avec_jeton_de_test(corps, &emise.jeton)),
    )
        .into_response())
}

/// Invitation sans réponse, verrouillée. Celle du premier administrateur appartient à la
/// plateforme : elle ne se gère pas d'ici.
#[derive(sqlx::FromRow)]
struct InvitationSansReponse {
    id: Uuid,
    email: String,
    role_code: String,
    role_grants: Value,
    person_name: Option<String>,
}

async fn verrouiller_invitation(
    op: &mut Operation<'_>,
    id: &str,
) -> Result<InvitationSansReponse, ErreurApi> {
    let tenant_id = op.acteur.tenant_id();
    let id = Uuid::parse_str(id.trim()).unwrap_or_default();
    sqlx::query_as(
        "SELECT id, email, role_code, role_grants, person_name FROM tenant_invitations
         WHERE tenant_id = $1 AND id = $2 AND status IN ('pending', 'expired')
           AND NOT is_initial_admin
         FOR UPDATE",
    )
    .bind(tenant_id)
    .bind(id)
    .fetch_optional(&mut **op)
    .await?
    .ok_or_else(|| {
        ErreurApi::nouvelle(
            StatusCode::NOT_FOUND,
            "INVITATION_NOT_FOUND",
            "Cette invitation a déjà été acceptée, annulée ou remplacée.",
        )
    })
}

/// Ferme une invitation : son lien ne vaut plus rien, où qu'il soit parti.
async fn revoquer_invitation(
    op: &mut Operation<'_>,
    invitation: &InvitationSansReponse,
    raison: &str,
) -> Result<(), ErreurApi> {
    let tenant_id = op.acteur.tenant_id();
    sqlx::query(
        "UPDATE tenant_invitations
         SET status = 'revoked', revoked_at = now(), updated_at = now(), version = version + 1
         WHERE tenant_id = $1 AND id = $2",
    )
    .bind(tenant_id)
    .bind(invitation.id)
    .execute(&mut **op)
    .await?;
    auditer_invitation(
        op,
        crate::audit_matrice::ACTION_INVITATION_REVOKED,
        Some(invitation.id),
        Some(&json!({ "status": "pending" })),
        Some(&json!({ "status": "revoked" })),
        &json!({
            "email_masked": masquer_email(&invitation.email),
            "role_code": invitation.role_code,
            "reason": raison,
        }),
    )
    .await?;
    Ok(())
}

/// `DELETE /api/v1/invitations/{id}` — annule une invitation sans réponse (`user.create`).
pub async fn annuler_invitation(
    acteur: Acteur,
    State(etat): State<AppState>,
    Path(id): Path<String>,
) -> Resultat {
    let mut op = acteur
        .ouvrir_etablissement(&etat, PERMISSION_USER_CREATE)
        .await?;
    let invitation = verrouiller_invitation(&mut op, &id).await?;
    revoquer_invitation(&mut op, &invitation, "cancelled").await?;
    op.valider().await?;
    Ok(StatusCode::NO_CONTENT.into_response())
}

/// `POST /api/v1/invitations/{id}/resend` — un nouveau lien pour la même personne, à la
/// même adresse ou à celle que `email` corrige (`user.create`).
pub async fn renvoyer_invitation(
    acteur: Acteur,
    State(etat): State<AppState>,
    entetes: HeaderMap,
    Path(id): Path<String>,
    Corps(payload): Corps<Value>,
) -> Resultat {
    let mut op = acteur
        .ouvrir_etablissement(&etat, PERMISSION_USER_CREATE)
        .await?;
    let ancienne = verrouiller_invitation(&mut op, &id).await?;
    let mut details = Vec::new();
    let email = match payload.get("email") {
        None | Some(Value::Null) => Some(ancienne.email.clone()),
        Some(_) => extraire_email(&payload, &mut details),
    };
    let heures = extraire_duree(&payload, &mut details);
    let roles = roles_promis(&ancienne.role_code, &ancienne.role_grants);
    if roles.is_empty() {
        details.push("role_code : Les rôles de cette invitation ne se lisent plus.".to_string());
    }
    let (Some(email), Some(heures), true) = (email, heures, details.is_empty()) else {
        return Err(saisie_invalide(details));
    };
    let corrigee = email != ancienne.email;
    let saisie = SaisieInvitation {
        email,
        nom: ancienne.person_name.clone(),
        roles,
        heures,
    };
    op = verifier_roles_promis(op, &etat, &entetes, &saisie).await?;
    revoquer_invitation(
        &mut op,
        &ancienne,
        if corrigee {
            "address_corrected"
        } else {
            "resent"
        },
    )
    .await?;
    // Une autre invitation à l'adresse corrigée céderait aussi sa place.
    sqlx::query(
        "UPDATE tenant_invitations
         SET status = 'revoked', revoked_at = now(), updated_at = now(), version = version + 1
         WHERE tenant_id = $1 AND email = $2 AND status = 'pending'",
    )
    .bind(acteur.tenant_id())
    .bind(&saisie.email)
    .execute(&mut *op)
    .await?;
    let emise = enregistrer_invitation(&mut op, &saisie, Some(ancienne.id)).await?;
    // La fiche qui attendait l'ancienne (parent, élève, employé) attend la nouvelle : son
    // acceptation l'y rattache.
    sqlx::query(
        "UPDATE persons SET invitation_id = $3, updated_at = now()
         WHERE tenant_id = $1 AND invitation_id = $2 AND user_id IS NULL",
    )
    .bind(acteur.tenant_id())
    .bind(ancienne.id)
    .bind(emise.id)
    .execute(&mut *op)
    .await?;
    op.valider().await?;
    envoyer_invitation(&etat, &acteur, &saisie, emise).await
}

/// Rôles d'une invitation enregistrée. Celles d'avant la migration 0079 n'en nomment
/// qu'un, dans toute l'école. Une promesse illisible n'en donne aucun : la deviner
/// rendrait l'école entière à qui n'attendait que deux classes.
fn roles_promis(role_code: &str, promis: &Value) -> Vec<RolePromis> {
    if promis.as_array().is_none_or(Vec::is_empty) {
        return vec![RolePromis {
            code: role_code.to_string(),
            portees: Vec::new(),
        }];
    }
    let mut details = Vec::new();
    let roles = extraire_roles(&json!({ "roles": promis }), &mut details);
    if details.is_empty() {
        roles
    } else {
        Vec::new()
    }
}

async fn auditer_adresse_prouvee(
    state: &AppState,
    context: &RequestContext,
    user_id: Uuid,
    metadata: &Value,
) -> Result<(), String> {
    let appartenances = crate::auth::charger_appartenances(state, user_id)
        .await
        .map_err(|err| err.to_string())?;
    crate::email_verification::auditer_dans_tenants_actifs(
        state,
        context,
        user_id,
        &appartenances,
        crate::audit_matrice::ACTION_EMAIL_VERIFIED,
        metadata,
    )
    .await
}

/// Le jeton d'une invitation ne part que par e-mail. Seuls les tests, qui n'ont
/// pas de boîte à relever, le reçoivent aussi dans la réponse.
#[cfg(any(test, feature = "banc-essai"))]
pub(crate) fn avec_jeton_de_test(mut corps: Value, jeton: &str) -> Value {
    corps["invitation_token"] = json!(jeton);
    corps
}

#[cfg(not(any(test, feature = "banc-essai")))]
pub(crate) fn avec_jeton_de_test(corps: Value, _: &str) -> Value {
    corps
}

/// Construit le message e-mail d'invitation (lien `/activation?token=…`).
/// Le jeton n'apparaît que dans le lien envoyé au destinataire, jamais dans
/// les journaux ni dans l'audit.
pub fn construire_message_invitation(
    destinataire: &str,
    tenant_nom: &str,
    jeton: &str,
    expires_in_hours: i64,
) -> MessageEmail {
    let lien = format!(
        "{}/activation?token={jeton}",
        crate::email_verification::url_web_publique()
    );
    MessageEmail {
        destinataire: destinataire.to_string(),
        sujet: format!("Invitation à rejoindre {tenant_nom}"),
        corps_texte: format!(
            "Bonjour,\n\n\
             {tenant_nom} vous invite à créer votre compte sur la plateforme.\n\
             Pour activer votre invitation, ouvrez ce lien :\n{lien}\n\n\
             Ce lien est valable {expires_in_hours} heures et ne peut être utilisé qu'une seule fois.\n\
             Si vous ne vous attendiez pas à cette invitation, ignorez ce message.\n"
        ),
    }
}

/// `POST /api/v1/invitations/accept` — active une invitation et l'appartenance.
pub async fn accepter_invitation(
    State(state): State<AppState>,
    Extension(context): Extension<RequestContext>,
    Json(payload): Json<Value>,
) -> Response {
    let mut details = Vec::new();
    let jeton = match texte_obligatoire(&payload, "token") {
        Some(valeur) if !valeur.trim().is_empty() => Some(valeur),
        _ => {
            details.push("token : Le jeton d'invitation est obligatoire.".to_string());
            None
        }
    };
    let mot_de_passe = match texte_obligatoire(&payload, "password") {
        Some(valeur) if !valeur.is_empty() => Some(valeur),
        _ => {
            details.push("password : Le mot de passe est obligatoire.".to_string());
            None
        }
    };
    if !details.is_empty() {
        return reponse_erreur(
            &context,
            StatusCode::UNPROCESSABLE_ENTITY,
            "VALIDATION_ERROR",
            "Les données d'activation sont invalides.",
            details,
        );
    }
    let (Some(jeton), Some(mot_de_passe)) = (jeton, mot_de_passe) else {
        return reponse_erreur(
            &context,
            StatusCode::UNPROCESSABLE_ENTITY,
            "VALIDATION_ERROR",
            "Les données d'activation sont invalides.",
            vec![],
        );
    };

    let Some(tenant) = token_tenant(&jeton) else {
        return reponse_erreur(
            &context,
            StatusCode::NOT_FOUND,
            "INVITATION_INVALID",
            MESSAGE_INVITATION_INVALIDE,
            vec![],
        );
    };
    let jeton_hache = hash_token(jeton.trim());

    let mut tx = match state.tenant_db.begin(tenant, None).await {
        Ok(tx) => tx,
        Err(err) => return erreur_interne(&context, &err),
    };

    let invitation: Result<Option<InvitationVerrouillee>, sqlx::Error> = sqlx::query_as(
        "SELECT id, email, role_code, invited_by, status, (expires_at <= now()),
                is_initial_admin, role_grants
         FROM tenant_invitations
         WHERE token_hash = $1
         FOR UPDATE",
    )
    .bind(&jeton_hache)
    .fetch_optional(&mut *tx)
    .await;
    let (
        invitation_id,
        email,
        role_code,
        invited_by,
        statut,
        expiree,
        administrateur_initial,
        promis,
    ) = match invitation {
        Ok(Some(ligne)) => ligne,
        Ok(None) => {
            let _ = tx.rollback().await;
            return reponse_erreur(
                &context,
                StatusCode::NOT_FOUND,
                "INVITATION_INVALID",
                MESSAGE_INVITATION_INVALIDE,
                vec![],
            );
        }
        Err(err) => {
            let _ = tx.rollback().await;
            return erreur_interne(&context, &err);
        }
    };
    if statut != "pending" {
        let _ = tx.rollback().await;
        return reponse_erreur(
            &context,
            StatusCode::NOT_FOUND,
            "INVITATION_INVALID",
            MESSAGE_INVITATION_INVALIDE,
            vec![],
        );
    }
    if expiree {
        // Transition de domaine : l'invitation en retard passe à `expired`.
        let _ = sqlx::query(
            "UPDATE tenant_invitations
             SET status = 'expired', updated_at = now(), version = version + 1
             WHERE id = $1",
        )
        .bind(invitation_id)
        .execute(&mut *tx)
        .await;
        let _ = tx.commit().await;
        return reponse_erreur(
            &context,
            StatusCode::NOT_FOUND,
            "INVITATION_INVALID",
            MESSAGE_INVITATION_INVALIDE,
            vec![],
        );
    }

    if let Err(violations) = validate_password(&mot_de_passe) {
        let _ = tx.rollback().await;
        return reponse_erreur(
            &context,
            StatusCode::UNPROCESSABLE_ENTITY,
            "PASSWORD_POLICY_VIOLATION",
            "Le mot de passe ne respecte pas la politique de sécurité.",
            violations.iter().map(ToString::to_string).collect(),
        );
    }
    let mot_de_passe_hache = match hash_password(&mot_de_passe) {
        Ok(hache) => hache,
        Err(err) => {
            let _ = tx.rollback().await;
            return erreur_interne(&context, &err);
        }
    };

    // Un tenant en configuration accepte l'activation de son administrateur
    // initial (US-05-01) ; un tenant suspendu, archivé ou en attente refuse
    // toute nouvelle activation.
    let etat_tenant: Result<Option<String>, sqlx::Error> =
        sqlx::query_scalar("SELECT iam_etat_tenant($1)")
            .bind(tenant.as_uuid())
            .fetch_one(&mut *tx)
            .await;
    let etablissement_ouvert = match etat_tenant {
        Ok(Some(etat)) if etat == "active" || etat == "configuration" => etat == "active",
        Ok(_) => {
            let _ = tx.rollback().await;
            return reponse_erreur(
                &context,
                StatusCode::FORBIDDEN,
                "TENANT_INACTIVE",
                "Cet établissement n'est pas actif.",
                vec![],
            );
        }
        Err(err) => {
            let _ = tx.rollback().await;
            return erreur_interne(&context, &err);
        }
    };

    // Compte global : création (nouvel e-mail), activation (statut `invited`)
    // ou réutilisation d'un compte actif existant — un utilisateur global peut
    // cumuler plusieurs appartenances.
    let utilisateur_existant: Result<Option<(Uuid, String)>, sqlx::Error> =
        sqlx::query_as("SELECT user_id, statut FROM iam_trouver_utilisateur($1)")
            .bind(&email)
            .fetch_optional(&mut *tx)
            .await;
    let (user_id, account_created) = match utilisateur_existant {
        Ok(Some((user_id, statut))) if statut == "active" => (user_id, false),
        Ok(Some((user_id, statut))) if statut == "invited" => {
            let active: Result<bool, sqlx::Error> =
                sqlx::query_scalar("SELECT iam_activer_utilisateur($1, $2)")
                    .bind(user_id)
                    .bind(&mot_de_passe_hache)
                    .fetch_one(&mut *tx)
                    .await;
            match active {
                Ok(true) => (user_id, true),
                Ok(false) => {
                    let _ = tx.rollback().await;
                    return erreur_interne(&context, &"activation d'un compte invité refusée");
                }
                Err(err) => {
                    let _ = tx.rollback().await;
                    return erreur_interne(&context, &err);
                }
            }
        }
        Ok(Some(_)) => {
            let _ = tx.rollback().await;
            return reponse_erreur(
                &context,
                StatusCode::FORBIDDEN,
                "ACCOUNT_DISABLED",
                "Ce compte est désactivé. Contactez votre administrateur.",
                vec![],
            );
        }
        Ok(None) => {
            let nouvel_id = Uuid::now_v7();
            if let Err(err) = sqlx::query("SAVEPOINT compte").execute(&mut *tx).await {
                let _ = tx.rollback().await;
                return erreur_interne(&context, &err);
            }
            let creation = sqlx::query("SELECT iam_creer_utilisateur($1, $2, $3)")
                .bind(nouvel_id)
                .bind(&email)
                .bind(&mot_de_passe_hache)
                .execute(&mut *tx)
                .await;
            match creation {
                Ok(_) => (nouvel_id, true),
                Err(err) if est_violation_unique(&err) => {
                    // Course entre deux invitations du même e-mail : le compte
                    // vient d'être créé par l'autre transaction. Sans ce retour,
                    // la base refuserait toute autre requête de celle-ci.
                    let retour = sqlx::query("ROLLBACK TO SAVEPOINT compte")
                        .execute(&mut *tx)
                        .await;
                    if let Err(err) = retour {
                        let _ = tx.rollback().await;
                        return erreur_interne(&context, &err);
                    }
                    let relu: Result<Option<(Uuid, String)>, sqlx::Error> =
                        sqlx::query_as("SELECT user_id, statut FROM iam_trouver_utilisateur($1)")
                            .bind(&email)
                            .fetch_optional(&mut *tx)
                            .await;
                    match relu {
                        Ok(Some((user_id, statut))) if statut == "active" => (user_id, false),
                        _ => {
                            let _ = tx.rollback().await;
                            return erreur_interne(&context, &err);
                        }
                    }
                }
                Err(err) => {
                    let _ = tx.rollback().await;
                    return erreur_interne(&context, &err);
                }
            }
        }
        Err(err) => {
            let _ = tx.rollback().await;
            return erreur_interne(&context, &err);
        }
    };

    // Le lien n'est parti qu'à cette adresse : la voici prouvée. À la première
    // preuve, le compte repart sur le mot de passe choisi ici ; un compte déjà
    // vérifié ne change en rien.
    let preuve: Result<Option<(bool, i32, bool)>, sqlx::Error> = sqlx::query_as(
        "SELECT premiere_preuve, sessions_fermees, second_facteur_retire
         FROM iam_prouver_adresse_par_invitation($1, $2)",
    )
    .bind(&jeton_hache)
    .bind(&mot_de_passe_hache)
    .fetch_optional(&mut *tx)
    .await;
    let (premiere_preuve, sessions_fermees, second_facteur_retire) = match preuve {
        Ok(Some(preuve)) => preuve,
        Ok(None) => {
            let _ = tx.rollback().await;
            return erreur_interne(&context, &"adresse d'une invitation valable non prouvée");
        }
        Err(err) => {
            let _ = tx.rollback().await;
            return erreur_interne(&context, &err);
        }
    };

    // Appartenance : un utilisateur ne peut pas avoir deux appartenances
    // actives identiques (contrainte unique (tenant_id, user_id) + contrôle).
    let appartenance: Result<Option<(Uuid, String, bool)>, sqlx::Error> = sqlx::query_as(
        "SELECT m.id, m.status,
                m.updated_at > (SELECT i.created_at FROM tenant_invitations i
                                WHERE i.tenant_id = m.tenant_id AND i.id = $3)
         FROM tenant_memberships m
         WHERE m.tenant_id = $1 AND m.user_id = $2
         FOR UPDATE",
    )
    .bind(tenant.as_uuid())
    .bind(user_id)
    .bind(invitation_id)
    .fetch_optional(&mut *tx)
    .await;
    let mut roles_retires: Vec<String> = Vec::new();
    let membership_id = match appartenance {
        Ok(Some((_, statut_, _))) if statut_ == "active" => {
            let _ = tx.rollback().await;
            return reponse_erreur(
                &context,
                StatusCode::CONFLICT,
                "MEMBERSHIP_ALREADY_ACTIVE",
                "Vous êtes déjà membre actif de cet établissement.",
                vec![],
            );
        }
        // L'accès a été retiré après cette invitation : la garder de côté ne
        // permet pas de se le rendre. Il en faut une nouvelle.
        Ok(Some((_, _, true))) => {
            let _ = tx.rollback().await;
            return reponse_erreur(
                &context,
                StatusCode::NOT_FOUND,
                "INVITATION_INVALID",
                MESSAGE_INVITATION_INVALIDE,
                vec![],
            );
        }
        Ok(Some((id, _, _))) => {
            // L'accès rendu est celui que l'invitation annonce : ses droits ont
            // été contrôlés, pas ceux que la personne avait avant son départ.
            let retrait: Result<Vec<String>, sqlx::Error> = sqlx::query_scalar(
                "DELETE FROM membership_role_assignments
                 WHERE tenant_id = $1 AND membership_id = $2
                 RETURNING coalesce(role_code, custom_role_id::text)",
            )
            .bind(tenant.as_uuid())
            .bind(id)
            .fetch_all(&mut *tx)
            .await;
            roles_retires = match retrait {
                Ok(roles) => roles,
                Err(err) => {
                    let _ = tx.rollback().await;
                    return erreur_interne(&context, &err);
                }
            };
            let maj: Result<Uuid, sqlx::Error> = sqlx::query_scalar(
                "UPDATE tenant_memberships
                 SET status = 'active',
                     is_owner = $2,
                     joined_at = COALESCE(joined_at, now()),
                     updated_at = now(),
                     version = version + 1
                 WHERE id = $1
                 RETURNING id",
            )
            .bind(id)
            .bind(administrateur_initial)
            .fetch_one(&mut *tx)
            .await;
            match maj {
                Ok(id) => id,
                Err(err) => {
                    let _ = tx.rollback().await;
                    return erreur_interne(&context, &err);
                }
            }
        }
        Ok(None) => {
            let id = Uuid::now_v7();
            let insertion = sqlx::query(
                "INSERT INTO tenant_memberships
                     (id, tenant_id, user_id, status, is_owner, invited_by, joined_at)
                 VALUES ($1, $2, $3, 'active', $5, $4, now())",
            )
            .bind(id)
            .bind(tenant.as_uuid())
            .bind(user_id)
            .bind(invited_by)
            .bind(administrateur_initial)
            .execute(&mut *tx)
            .await;
            if let Err(err) = insertion {
                let _ = tx.rollback().await;
                return erreur_interne(&context, &err);
            }
            id
        }
        Err(err) => {
            let _ = tx.rollback().await;
            return erreur_interne(&context, &err);
        }
    };

    // US-03-06 : chaque rôle promis, dans la portée promise, avec pour auteur
    // l'inviteur — repli sur le nouvel utilisateur si l'invitation n'en porte pas.
    let attributions = attribuer_roles_promis(
        &mut tx,
        tenant.as_uuid(),
        membership_id,
        invited_by.unwrap_or(user_id),
        &roles_promis(&role_code, &promis),
    )
    .await;
    let attributions = match attributions {
        Ok(attributions) => attributions,
        Err(err) => {
            let _ = tx.rollback().await;
            return erreur_interne(&context, &err);
        }
    };
    let role_assignment_id = attributions.first().copied();

    let acceptation = sqlx::query(
        "UPDATE tenant_invitations
         SET status = 'accepted', accepted_at = now(), accepted_by = $1,
             updated_at = now(), version = version + 1
         WHERE id = $2",
    )
    .bind(user_id)
    .bind(invitation_id)
    .execute(&mut *tx)
    .await;
    if let Err(err) = acceptation {
        let _ = tx.rollback().await;
        return erreur_interne(&context, &err);
    }

    let metadata = json!({
        "user_id": user_id,
        "membership_id": membership_id,
        "role_code": role_code,
        "account_created": account_created,
        "password_set": premiere_preuve,
        "sessions_revoked": sessions_fermees,
        "mfa_removed": second_facteur_retire,
        "role_assigned": role_assignment_id.is_some(),
        "role_assignment_id": role_assignment_id,
        "role_assignment_ids": attributions,
        "roles_removed": roles_retires,
        "is_initial_admin": administrateur_initial,
    });
    let avant_invitation = json!({ "status": "pending" });
    let apres_invitation = json!({
        "status": "accepted",
        "role_code": role_code,
        "user_id": user_id,
        "membership_id": membership_id,
        "account_created": account_created,
        "role_assigned": role_assignment_id.is_some(),
        "is_initial_admin": administrateur_initial,
    });
    let contexte_audit = crate::journal_audit::ContexteAudit::depuis_requete(
        tenant.as_uuid(),
        Some(user_id),
        &context,
    );
    let audit = crate::journal_audit::ecrire_evenement(
        &mut tx,
        &contexte_audit,
        crate::journal_audit::EntreeAudit {
            action: crate::audit_matrice::ACTION_INVITATION_ACCEPTED,
            ressource_type: "tenant_invitation",
            ressource_id: Some(invitation_id),
            avant: Some(&avant_invitation),
            apres: Some(&apres_invitation),
            metadata: &metadata,
        },
    )
    .await;
    if let Err(err) = audit {
        let _ = tx.rollback().await;
        return erreur_interne(&context, &err);
    }

    if let Err(err) = tx.commit().await {
        return erreur_interne(&context, &err);
    }

    // Un compte est commun à toutes ses écoles : chacune en garde la trace. Un
    // échec du journal n'annule pas une activation déjà enregistrée.
    if premiere_preuve {
        let metadata = json!({
            "user_id": user_id,
            "email_masked": masquer_email(&email),
            "method": "invitation",
            "sessions_revoked": sessions_fermees,
            "mfa_removed": second_facteur_retire,
        });
        if let Err(err) = auditer_adresse_prouvee(&state, &context, user_id, &metadata).await {
            tracing::error!(
                request_id = %context.request_id,
                error = %err,
                "iam_invitation_email_verified_audit_failed"
            );
        }
    }

    (
        StatusCode::OK,
        Json(json!({
            "user_id": user_id,
            "tenant_id": tenant,
            "membership_id": membership_id,
            "role_code": role_code,
            "role_assigned": role_assignment_id.is_some(),
            "account_created": account_created,
            // Faux : le compte existait déjà et garde son mot de passe.
            "password_set": premiere_preuve,
            // Faux : la plateforme n'a pas encore ouvert l'établissement, et la
            // connexion y serait refusée.
            "tenant_active": etablissement_ouvert,
        })),
    )
        .into_response()
}

/// Attribue les rôles encore valables : un rôle supprimé, désactivé ou devenu
/// inapplicable depuis l'invitation est passé, et l'activation reste valide. Une portée
/// que le rôle personnalisé ne couvre plus aussi : elle n'ouvrirait rien.
async fn attribuer_roles_promis(
    conn: &mut sqlx::PgConnection,
    tenant_id: Uuid,
    membership_id: Uuid,
    auteur: Uuid,
    promis: &[RolePromis],
) -> Result<Vec<Uuid>, sqlx::Error> {
    let regime = RegimeEcole::charger(&mut *conn, tenant_id).await?;
    let mut attributions = Vec::new();
    for promesse in promis {
        let Some(role) = resoudre_role_par_code(&mut *conn, &promesse.code).await? else {
            continue;
        };
        if refus_du_role(&role, &regime).is_some()
            || portees_effectives(role.portees_role(), &promesse.portees).is_none()
        {
            continue;
        }
        let id = Uuid::now_v7();
        let (role_kind, role_code) = match &role {
            RoleResolu::Systeme { code, .. } => ("system", Some(code.as_str())),
            RoleResolu::Personnalise { .. } => ("custom", None),
        };
        sqlx::query(
            "INSERT INTO membership_role_assignments
                 (id, tenant_id, membership_id, role_kind, role_code, custom_role_id, assigned_by)
             VALUES ($1, $2, $3, $4, $5, $6, $7)",
        )
        .bind(id)
        .bind(tenant_id)
        .bind(membership_id)
        .bind(role_kind)
        .bind(role_code)
        .bind(role.custom_role_id())
        .bind(auteur)
        .execute(&mut *conn)
        .await?;
        enregistrer_portees_attribution(&mut *conn, tenant_id, id, &promesse.portees).await?;
        attributions.push(id);
    }
    Ok(attributions)
}
