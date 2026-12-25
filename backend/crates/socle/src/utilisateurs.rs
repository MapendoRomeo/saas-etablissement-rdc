//! Cycle de vie des utilisateurs d'un établissement (US-03-05, FR-IAM-001,
//! FR-IAM-011, FR-IAM-015, UX-IAM-01/02/03).
//!
//! Endpoints, tous en session authentifiée valide (`valider_bearer`) et
//! soumis à une permission du catalogue (US-03-01/03-04) :
//! - `GET /api/v1/users` (`user.read`) : membres de l'établissement courant
//!   avec leur statut, dernière connexion et indicateur propriétaire, page par
//!   page, avec recherche par nom ou adresse ;
//! - `GET /api/v1/invitations` (`user.read`) : invitations en attente, page
//!   par page ;
//! - `GET /api/v1/users/{user_id}` (`user.read`) : fiche d'un membre ;
//! - `POST /api/v1/users/{user_id}/deactivate` (`user.disable`) : désactive
//!   l'appartenance (`suspended`) et révoque immédiatement toutes ses sessions
//!   actives (raison `member_deactivated`) ; refusé (`409 LAST_ACTIVE_ADMIN`)
//!   pour le dernier administrateur actif de l'établissement ;
//! - `POST /api/v1/users/{user_id}/archive` (`user.disable`) : archivage
//!   logique (`revoked`) — la ligne d'appartenance, le compte et l'historique
//!   (audit, invitations, sessions) sont conservés (FR-IAM-015) ; mêmes
//!   contrôles que la désactivation ;
//! - `GET /api/v1/users/{user_id}/sessions` (`user.read`) : sessions actives
//!   du membre dans l'établissement courant ;
//! - `POST /api/v1/users/{user_id}/sessions/revoke` (`user.session.revoke`) :
//!   révocation immédiate de toutes les sessions actives du membre dans
//!   l'établissement courant (raison `admin_revoked`).
//!
//! Les lectures et écritures d'appartenance passent par `TenantDb` (RLS,
//! US-04-01) : un membre d'un autre établissement est introuvable (`404
//! USER_NOT_FOUND`). Les sessions de plateforme ne sont atteintes que par
//! les fonctions `SECURITY DEFINER` de la migration 0015, bornées par le
//! tenant du jeton de session. La garde « dernier administrateur actif »
//! verrouille les lignes des propriétaires actifs (`FOR UPDATE`, ordre
//! déterministe) pour sérialiser les désactivations concurrentes.
//!
//! Chaque désactivation, archivage et révocation de sessions est audité
//! (`iam.user_deactivated`, `iam.user_archived`, `iam.user_sessions_revoked`,
//! `resource_type = tenant_membership`) avec e-mail masqué, jamais de jeton.
//!
//! Limites : le catalogue de permissions (migration 0012) ne contient pas de
//! permission `user.archive` dédiée : l'archivage exige `user.disable`. Les
//! droits effectifs proviennent de `charger_droits_acteur` (US-03-04,
//! US-03-06) : propriétaire = les 91 permissions de tenant ; autre membre =
//! union des rôles attribués (`attributions_roles`). La suppression physique
//! n'est jamais proposée (conservation de l'historique et de l'audit).

use axum::Json;
use axum::extract::{Extension, Path, Query, State};
use axum::http::{HeaderMap, StatusCode};
use axum::response::{IntoResponse, Response};
use iam::libelle_appareil;
use kernel::{TenantId, UserId};
use serde::Deserialize;
use serde_json::{Value, json};
use sqlx::PgConnection;
use uuid::Uuid;

use crate::attributions_roles::charger_droits_acteur;
use crate::contient_les_mots;
use crate::iam::{erreur_interne, masquer_email, reponse_erreur};
use crate::observability::RequestContext;
use crate::requete::{
    Acteur, ErreurApi, Pagination, PaginationLarge, Resultat, mots_recherche, page,
};
use crate::session::{ContexteSession, valider_bearer};
use crate::state::AppState;

/// Permission requise pour consulter les utilisateurs et leurs sessions.
pub const PERMISSION_USER_READ: &str = "user.read";
/// Permission requise pour inviter un utilisateur (US-03-05).
pub const PERMISSION_USER_CREATE: &str = "user.create";
/// Permission requise pour désactiver ou archiver un utilisateur.
pub const PERMISSION_USER_DISABLE: &str = "user.disable";
/// Permission requise pour révoquer les sessions d'un utilisateur.
pub const PERMISSION_USER_SESSION_REVOKE: &str = "user.session.revoke";

const MESSAGE_PERMISSION_REFUSEE: &str =
    "Vous n'avez pas la permission requise pour gérer les utilisateurs de cet établissement.";
const MESSAGE_UTILISATEUR_INTROUVABLE: &str =
    "Cet utilisateur est introuvable dans cet établissement.";
const MESSAGE_DERNIER_ADMIN: &str =
    "Impossible de retirer l'accès au dernier administrateur actif de l'établissement.";

/// Ligne renvoyée par `iam_lister_membres_tenant` / `iam_lire_membre`, suivie du
/// nom de la personne rattachée au compte : `(membership_id, user_id, email,
/// statut, est_proprietaire, derniere_connexion_le, rejoint_le, invite_par,
/// cree_le, mis_a_jour_le, nom)`.
type LigneMembre = (
    Uuid,
    Uuid,
    String,
    String,
    bool,
    Option<String>,
    Option<String>,
    Option<Uuid>,
    String,
    String,
    Option<String>,
);

/// Colonnes de [`LigneMembre`], pour une source `m` jointe à `persons p`.
macro_rules! colonnes_membre {
    () => {
        "SELECT m.membership_id, m.user_id, m.email, m.statut, m.est_proprietaire,
                m.derniere_connexion_le, m.rejoint_le, m.invite_par, m.cree_le, m.mis_a_jour_le,
                nullif(concat_ws(' ', p.last_name, nullif(p.middle_name, ''), p.first_name), '')"
    };
}

/// Ligne renvoyée par `iam_lister_sessions_membre` :
/// `(session_id, creee_le, derniere_activite_le, expire_le, adresse_ip, agent)`.
type LigneSessionMembre = (Uuid, String, String, String, Option<String>, Option<String>);

/// Membre d'un établissement (appartenance + compte global).
struct Membre {
    membership_id: Uuid,
    user_id: Uuid,
    email: String,
    statut: String,
    est_proprietaire: bool,
    derniere_connexion_le: Option<String>,
    rejoint_le: Option<String>,
    invite_par: Option<Uuid>,
    cree_le: String,
    mis_a_jour_le: String,
    nom: Option<String>,
}

impl Membre {
    fn depuis_ligne(
        (
            membership_id,
            user_id,
            email,
            statut,
            est_proprietaire,
            derniere_connexion_le,
            rejoint_le,
            invite_par,
            cree_le,
            mis_a_jour_le,
            nom,
        ): LigneMembre,
    ) -> Self {
        Self {
            membership_id,
            user_id,
            email,
            statut,
            est_proprietaire,
            derniere_connexion_le,
            rejoint_le,
            invite_par,
            cree_le,
            mis_a_jour_le,
            nom,
        }
    }

    fn en_json(&self) -> Value {
        json!({
            "id": self.user_id,
            "membership_id": self.membership_id,
            "email": self.email,
            "display_name": self.nom,
            "status": statut_api(&self.statut),
            "is_owner": self.est_proprietaire,
            "last_login_at": self.derniere_connexion_le,
            "joined_at": self.rejoint_le,
            "invited_by": self.invite_par,
            "created_at": self.cree_le,
            "updated_at": self.mis_a_jour_le,
        })
    }
}

/// Traduit le statut d'appartenance en base (`active`, `suspended`, `revoked`,
/// `invited`) vers le statut exposé par l'API (US-03-05 : `revoked` = archivé).
fn statut_api(statut: &str) -> String {
    match statut {
        "revoked" => "archived".to_string(),
        autre => autre.to_string(),
    }
}

/// Comme [`acteur_detient`], pour une donnée commune à tout l'établissement : un
/// rôle limité à certaines classes n'y donne pas accès (US-03-03).
pub async fn acteur_detient_partout(
    conn: &mut PgConnection,
    session: &ContexteSession,
    permission: &str,
) -> Result<bool, sqlx::Error> {
    let perimetre =
        crate::perimetre::charger(conn, session.tenant_id, session.user_id, permission).await?;
    Ok(perimetre.complet)
}

/// Indique si l'acteur détient la permission donnée dans l'établissement
/// courant (droits résolus depuis l'appartenance active, US-03-04).
pub async fn acteur_detient(
    conn: &mut PgConnection,
    session: &ContexteSession,
    permission: &str,
) -> Result<bool, sqlx::Error> {
    let droits = charger_droits_acteur(conn, session.tenant_id, session.user_id).await?;
    Ok(droits.permissions.contains(permission))
}

fn reponse_permission_refusee(context: &RequestContext) -> Response {
    reponse_erreur(
        context,
        StatusCode::FORBIDDEN,
        "FORBIDDEN",
        MESSAGE_PERMISSION_REFUSEE,
        vec![],
    )
}

fn reponse_utilisateur_introuvable(context: &RequestContext) -> Response {
    reponse_erreur(
        context,
        StatusCode::NOT_FOUND,
        "USER_NOT_FOUND",
        MESSAGE_UTILISATEUR_INTROUVABLE,
        vec![],
    )
}

fn reponse_etat_invalide(context: &RequestContext, message: &'static str) -> Response {
    reponse_erreur(
        context,
        StatusCode::CONFLICT,
        "USER_STATE_INVALID",
        message,
        vec![],
    )
}

fn reponse_dernier_admin(context: &RequestContext) -> Response {
    reponse_erreur(
        context,
        StatusCode::CONFLICT,
        "LAST_ACTIVE_ADMIN",
        MESSAGE_DERNIER_ADMIN,
        vec![],
    )
}

fn parser_identifiant(brut: &str) -> Option<Uuid> {
    Uuid::parse_str(brut.trim()).ok()
}

#[allow(clippy::too_many_arguments)]
async fn ecrire_audit_membre(
    conn: &mut PgConnection,
    contexte: &crate::journal_audit::ContexteAudit<'_>,
    action: &str,
    membership_id: Uuid,
    avant: Option<&Value>,
    apres: Option<&Value>,
    metadata: &Value,
) -> Result<(), sqlx::Error> {
    crate::journal_audit::ecrire_evenement(
        conn,
        contexte,
        crate::journal_audit::EntreeAudit {
            action,
            ressource_type: "tenant_membership",
            ressource_id: Some(membership_id),
            avant,
            apres,
            metadata,
        },
    )
    .await
}

/// Résultat du verrouillage de l'appartenance ciblée :
/// `(membership_id, statut, est_proprietaire, proprietaires_actifs)`.
/// `proprietaires_actifs` n'est renseigné que lorsque la cible est un
/// propriétaire actif : le nombre de propriétaires actifs verrouillés permet
/// d'appliquer la garde « dernier administrateur actif » de façon sérialisée.
type MembreVerrouille = (Uuid, String, bool, Option<i64>);

async fn verrouiller_membre(
    conn: &mut PgConnection,
    user_id: Uuid,
) -> Result<Option<MembreVerrouille>, sqlx::Error> {
    let cible: Option<(Uuid, String, bool)> =
        sqlx::query_as("SELECT id, status, is_owner FROM tenant_memberships WHERE user_id = $1")
            .bind(user_id)
            .fetch_optional(&mut *conn)
            .await?;
    let Some((id, statut, est_proprietaire)) = cible else {
        return Ok(None);
    };

    if est_proprietaire && statut == "active" {
        // Verrouille tous les propriétaires actifs dans un ordre déterministe
        // avant de relire la cible : deux désactivations concurrentes de
        // propriétaires se sérialisent au lieu de se croiser.
        let proprietaires: Vec<Uuid> = sqlx::query_scalar(
            "SELECT id
             FROM tenant_memberships
             WHERE is_owner = true AND status = 'active'
             ORDER BY id
             FOR UPDATE",
        )
        .fetch_all(&mut *conn)
        .await?;
        let relu: (Uuid, String, bool) = sqlx::query_as(
            "SELECT id, status, is_owner FROM tenant_memberships WHERE id = $1 FOR UPDATE",
        )
        .bind(id)
        .fetch_one(&mut *conn)
        .await?;
        let nombre = if relu.2 && relu.1 == "active" {
            Some(proprietaires.len() as i64)
        } else {
            None
        };
        Ok(Some((relu.0, relu.1, relu.2, nombre)))
    } else {
        let relu: (Uuid, String, bool) = sqlx::query_as(
            "SELECT id, status, is_owner FROM tenant_memberships WHERE id = $1 FOR UPDATE",
        )
        .bind(id)
        .fetch_one(&mut *conn)
        .await?;
        Ok(Some((relu.0, relu.1, relu.2, None)))
    }
}

async fn lire_membre(
    conn: &mut PgConnection,
    tenant_id: Uuid,
    user_id: Uuid,
) -> Result<Option<Membre>, sqlx::Error> {
    let ligne: Option<LigneMembre> = sqlx::query_as(concat!(
        colonnes_membre!(),
        " FROM iam_lire_membre($1, $2) m
          LEFT JOIN persons p ON p.tenant_id = $1 AND p.user_id = m.user_id"
    ))
    .bind(tenant_id)
    .bind(user_id)
    .fetch_optional(&mut *conn)
    .await?;
    Ok(ligne.map(Membre::depuis_ligne))
}

/// Filtres et tri de `GET /users`.
#[derive(Debug, Deserialize)]
pub struct FiltresUtilisateurs {
    /// Mots du nom de la personne ou de son adresse.
    q: Option<String>,
    status: Option<String>,
    role: Option<String>,
    sort: Option<String>,
}

macro_rules! membres_filtres {
    () => {
        concat!(
            " FROM iam_lister_membres_tenant($1) m
              LEFT JOIN persons p ON p.tenant_id = $1 AND p.user_id = m.user_id
              WHERE ($2::text IS NULL OR m.statut = $2)
                AND ($3::boolean IS NULL OR m.est_proprietaire = $3)
                AND ",
            contient_les_mots!("m.email || ' ' || coalesce(p.search_name, '')", "$4")
        )
    };
}

/// `GET /api/v1/users` — membres de l'établissement courant (`user.read`).
pub async fn lister_utilisateurs(
    acteur: Acteur,
    State(etat): State<AppState>,
    Query(filtres): Query<FiltresUtilisateurs>,
    Query(pagination): Query<PaginationLarge>,
) -> Resultat {
    let mut op = acteur
        .ouvrir_etablissement(&etat, PERMISSION_USER_READ)
        .await?;
    let statut = match filtres.status.as_deref() {
        None | Some("") => None,
        Some("archived") => Some("revoked"),
        Some(statut @ ("invited" | "active" | "suspended")) => Some(statut),
        Some(_) => {
            return Err(ErreurApi::validation(vec![
                "status : statut inconnu.".into(),
            ]));
        }
    };
    let proprietaire = match filtres.role.as_deref() {
        None | Some("") => None,
        Some("owner") => Some(true),
        Some("member") => Some(false),
        Some(_) => return Err(ErreurApi::validation(vec!["role : rôle inconnu.".into()])),
    };
    let mots = mots_recherche(filtres.q.as_deref());
    let pagination = Pagination::from(pagination);
    let total: i64 = sqlx::query_scalar(concat!("SELECT count(*)", membres_filtres!()))
        .bind(acteur.tenant_id())
        .bind(statut)
        .bind(proprietaire)
        .bind(&mots)
        .fetch_one(&mut *op)
        .await?;
    // Sans tri demandé : du premier arrivé au dernier.
    let lignes: Vec<LigneMembre> = sqlx::query_as(concat!(
        colonnes_membre!(),
        membres_filtres!(),
        " ORDER BY
              CASE $5 WHEN 'email' THEN m.email WHEN 'status' THEN m.statut
                      WHEN 'last_login_at' THEN m.derniere_connexion_le END ASC NULLS LAST,
              CASE $5 WHEN '-email' THEN m.email WHEN '-status' THEN m.statut
                      WHEN '-last_login_at' THEN m.derniere_connexion_le END DESC NULLS LAST,
              m.cree_le, m.membership_id
          LIMIT $6 OFFSET $7"
    ))
    .bind(acteur.tenant_id())
    .bind(statut)
    .bind(proprietaire)
    .bind(&mots)
    .bind(filtres.sort.unwrap_or_default())
    .bind(pagination.limite())
    .bind(pagination.decalage())
    .fetch_all(&mut *op)
    .await?;
    op.valider().await?;
    let membres = lignes
        .into_iter()
        .map(|ligne| Membre::depuis_ligne(ligne).en_json())
        .collect();
    Ok(Json(page(membres, total, &pagination)).into_response())
}

/// Recherche de `GET /invitations`.
#[derive(Debug, Deserialize)]
pub struct FiltresInvitations {
    q: Option<String>,
}

macro_rules! invitations_en_attente {
    () => {
        concat!(
            " FROM tenant_invitations i
              WHERE i.tenant_id = $1 AND i.status = 'pending' AND i.expires_at > now() AND ",
            contient_les_mots!("i.email", "$2")
        )
    };
}

/// `GET /api/v1/invitations` — invitations en attente de l'établissement
/// courant, la plus récente d'abord, sans jeton (`user.read`).
pub async fn lister_invitations(
    acteur: Acteur,
    State(etat): State<AppState>,
    Query(filtres): Query<FiltresInvitations>,
    Query(pagination): Query<PaginationLarge>,
) -> Resultat {
    let mut op = acteur
        .ouvrir_etablissement(&etat, PERMISSION_USER_READ)
        .await?;
    let mots = mots_recherche(filtres.q.as_deref());
    let pagination = Pagination::from(pagination);
    let total: i64 = sqlx::query_scalar(concat!("SELECT count(*)", invitations_en_attente!()))
        .bind(acteur.tenant_id())
        .bind(&mots)
        .fetch_one(&mut *op)
        .await?;
    let invitations: Vec<Value> = sqlx::query_scalar(concat!(
        "SELECT jsonb_build_object('id', i.id, 'email', i.email, 'role_code', i.role_code,
                'expires_at', to_char(i.expires_at AT TIME ZONE 'UTC', 'YYYY-MM-DD\"T\"HH24:MI:SS\"Z\"'),
                'created_at', to_char(i.created_at AT TIME ZONE 'UTC', 'YYYY-MM-DD\"T\"HH24:MI:SS\"Z\"'))",
        invitations_en_attente!(),
        " ORDER BY i.created_at DESC, i.id LIMIT $3 OFFSET $4"
    ))
    .bind(acteur.tenant_id())
    .bind(&mots)
    .bind(pagination.limite())
    .bind(pagination.decalage())
    .fetch_all(&mut *op)
    .await?;
    op.valider().await?;
    Ok(Json(page(invitations, total, &pagination)).into_response())
}

/// `GET /api/v1/users/{user_id}` — fiche d'un membre (`user.read`).
pub async fn lire_utilisateur(
    State(state): State<AppState>,
    Extension(context): Extension<RequestContext>,
    headers: HeaderMap,
    Path(user_id): Path<String>,
) -> Response {
    let session = match valider_bearer(&state, &context, &headers).await {
        Ok(session) => session,
        Err(reponse) => return reponse,
    };
    let Some(user_id) = parser_identifiant(&user_id) else {
        return reponse_utilisateur_introuvable(&context);
    };

    let mut tx = match state
        .tenant_db
        .begin(
            TenantId::from_uuid(session.tenant_id),
            Some(UserId::from_uuid(session.user_id)),
        )
        .await
    {
        Ok(tx) => tx,
        Err(err) => return erreur_interne(&context, &err),
    };

    match acteur_detient_partout(&mut tx, &session, PERMISSION_USER_READ).await {
        Ok(true) => {}
        Ok(false) => {
            let _ = tx.rollback().await;
            return reponse_permission_refusee(&context);
        }
        Err(err) => {
            let _ = tx.rollback().await;
            return erreur_interne(&context, &err);
        }
    }

    let membre = match lire_membre(&mut tx, session.tenant_id, user_id).await {
        Ok(Some(membre)) => membre,
        Ok(None) => {
            let _ = tx.rollback().await;
            return reponse_utilisateur_introuvable(&context);
        }
        Err(err) => {
            let _ = tx.rollback().await;
            return erreur_interne(&context, &err);
        }
    };

    if let Err(err) = tx.commit().await {
        return erreur_interne(&context, &err);
    }

    (StatusCode::OK, Json(json!({ "user": membre.en_json() }))).into_response()
}

/// Changement d'état d'appartenance : désactivation (`suspended`, raison
/// `member_deactivated`, action `iam.user_deactivated`) ou archivage
/// (`revoked`, raison `member_archived`, action `iam.user_archived`).
enum TransitionMembre {
    Desactivation,
    Archivage,
}

async fn transition_membre(
    state: &AppState,
    context: &RequestContext,
    session: &ContexteSession,
    user_id: Uuid,
    transition: TransitionMembre,
) -> Response {
    let mut tx = match state
        .tenant_db
        .begin(
            TenantId::from_uuid(session.tenant_id),
            Some(UserId::from_uuid(session.user_id)),
        )
        .await
    {
        Ok(tx) => tx,
        Err(err) => return erreur_interne(context, &err),
    };

    match acteur_detient_partout(&mut tx, session, PERMISSION_USER_DISABLE).await {
        Ok(true) => {}
        Ok(false) => {
            let _ = tx.rollback().await;
            return reponse_permission_refusee(context);
        }
        Err(err) => {
            let _ = tx.rollback().await;
            return erreur_interne(context, &err);
        }
    }

    let (membership_id, statut, est_proprietaire, proprietaires_actifs) =
        match verrouiller_membre(&mut tx, user_id).await {
            Ok(Some(membre)) => membre,
            Ok(None) => {
                let _ = tx.rollback().await;
                return reponse_utilisateur_introuvable(context);
            }
            Err(err) => {
                let _ = tx.rollback().await;
                return erreur_interne(context, &err);
            }
        };

    let (nouveau_statut, raison_revocation, action_audit) = match transition {
        TransitionMembre::Desactivation => {
            if statut == "suspended" {
                let _ = tx.rollback().await;
                return reponse_etat_invalide(context, "Ce compte est déjà désactivé.");
            }
            if statut == "revoked" {
                let _ = tx.rollback().await;
                return reponse_etat_invalide(
                    context,
                    "Un compte archivé ne peut pas être désactivé.",
                );
            }
            (
                "suspended",
                "member_deactivated",
                crate::audit_matrice::ACTION_USER_DEACTIVATED,
            )
        }
        TransitionMembre::Archivage => {
            if statut == "revoked" {
                let _ = tx.rollback().await;
                return reponse_etat_invalide(context, "Ce compte est déjà archivé.");
            }
            (
                "revoked",
                "member_archived",
                crate::audit_matrice::ACTION_USER_ARCHIVED,
            )
        }
    };

    // Garde « dernier administrateur actif » : un propriétaire actif ne peut
    // pas perdre l'accès s'il est le seul propriétaire actif de l'établissement
    // (y compris pour soi-même).
    if est_proprietaire && statut == "active" && proprietaires_actifs.is_some_and(|n| n <= 1) {
        let _ = tx.rollback().await;
        return reponse_dernier_admin(context);
    }

    if let Err(err) = sqlx::query(
        "UPDATE tenant_memberships
         SET status = $2, updated_at = now(), version = version + 1
         WHERE id = $1",
    )
    .bind(membership_id)
    .bind(nouveau_statut)
    .execute(&mut *tx)
    .await
    {
        let _ = tx.rollback().await;
        return erreur_interne(context, &err);
    }

    let sessions_revoquees: Vec<Uuid> = match sqlx::query_scalar(
        "SELECT session_id FROM iam_revoquer_sessions_membre($1, $2, $3, $4)",
    )
    .bind(session.tenant_id)
    .bind(user_id)
    .bind(membership_id)
    .bind(raison_revocation)
    .fetch_all(&mut *tx)
    .await
    {
        Ok(sessions) => sessions,
        Err(err) => {
            let _ = tx.rollback().await;
            return erreur_interne(context, &err);
        }
    };

    let membre = match lire_membre(&mut tx, session.tenant_id, user_id).await {
        Ok(Some(membre)) => membre,
        Ok(None) => {
            let _ = tx.rollback().await;
            return erreur_interne(context, &"membre introuvable après transition");
        }
        Err(err) => {
            let _ = tx.rollback().await;
            return erreur_interne(context, &err);
        }
    };

    let metadata = json!({
        "user_id": user_id,
        "email_masked": masquer_email(&membre.email),
        "sessions_revoked": sessions_revoquees.len(),
        "self": session.user_id == user_id,
        "previous_status": statut_api(&statut),
    });
    let avant_transition = json!({ "status": statut_api(&statut) });
    let apres_transition = json!({ "status": statut_api(nouveau_statut) });
    let contexte_audit = crate::journal_audit::ContexteAudit::depuis_requete(
        session.tenant_id,
        Some(session.user_id),
        context,
    );
    if let Err(err) = ecrire_audit_membre(
        &mut tx,
        &contexte_audit,
        action_audit,
        membership_id,
        Some(&avant_transition),
        Some(&apres_transition),
        &metadata,
    )
    .await
    {
        let _ = tx.rollback().await;
        return erreur_interne(context, &err);
    }

    if let Err(err) = tx.commit().await {
        return erreur_interne(context, &err);
    }

    (
        StatusCode::OK,
        Json(json!({
            "user": membre.en_json(),
            "sessions_revoked": sessions_revoquees.len(),
        })),
    )
        .into_response()
}

/// `POST /api/v1/users/{user_id}/deactivate` — désactive un membre et révoque
/// immédiatement ses sessions (`user.disable`).
pub async fn desactiver_utilisateur(
    State(state): State<AppState>,
    Extension(context): Extension<RequestContext>,
    headers: HeaderMap,
    Path(user_id): Path<String>,
) -> Response {
    let session = match valider_bearer(&state, &context, &headers).await {
        Ok(session) => session,
        Err(reponse) => return reponse,
    };
    let Some(user_id) = parser_identifiant(&user_id) else {
        return reponse_utilisateur_introuvable(&context);
    };
    transition_membre(
        &state,
        &context,
        &session,
        user_id,
        TransitionMembre::Desactivation,
    )
    .await
}

/// `POST /api/v1/users/{user_id}/archive` — archive logiquement un membre et
/// révoque ses sessions (`user.disable`).
pub async fn archiver_utilisateur(
    State(state): State<AppState>,
    Extension(context): Extension<RequestContext>,
    headers: HeaderMap,
    Path(user_id): Path<String>,
) -> Response {
    let session = match valider_bearer(&state, &context, &headers).await {
        Ok(session) => session,
        Err(reponse) => return reponse,
    };
    let Some(user_id) = parser_identifiant(&user_id) else {
        return reponse_utilisateur_introuvable(&context);
    };
    transition_membre(
        &state,
        &context,
        &session,
        user_id,
        TransitionMembre::Archivage,
    )
    .await
}

/// `GET /api/v1/users/{user_id}/sessions` — sessions actives d'un membre dans
/// l'établissement courant (`user.read`).
pub async fn lister_sessions_membre(
    State(state): State<AppState>,
    Extension(context): Extension<RequestContext>,
    headers: HeaderMap,
    Path(user_id): Path<String>,
) -> Response {
    let session = match valider_bearer(&state, &context, &headers).await {
        Ok(session) => session,
        Err(reponse) => return reponse,
    };
    let Some(user_id) = parser_identifiant(&user_id) else {
        return reponse_utilisateur_introuvable(&context);
    };

    let mut tx = match state
        .tenant_db
        .begin(
            TenantId::from_uuid(session.tenant_id),
            Some(UserId::from_uuid(session.user_id)),
        )
        .await
    {
        Ok(tx) => tx,
        Err(err) => return erreur_interne(&context, &err),
    };

    match acteur_detient_partout(&mut tx, &session, PERMISSION_USER_READ).await {
        Ok(true) => {}
        Ok(false) => {
            let _ = tx.rollback().await;
            return reponse_permission_refusee(&context);
        }
        Err(err) => {
            let _ = tx.rollback().await;
            return erreur_interne(&context, &err);
        }
    }

    let membre = match lire_membre(&mut tx, session.tenant_id, user_id).await {
        Ok(Some(membre)) => membre,
        Ok(None) => {
            let _ = tx.rollback().await;
            return reponse_utilisateur_introuvable(&context);
        }
        Err(err) => {
            let _ = tx.rollback().await;
            return erreur_interne(&context, &err);
        }
    };

    let lignes: Vec<LigneSessionMembre> = match sqlx::query_as(
        "SELECT session_id, creee_le, derniere_activite_le, expire_le, adresse_ip, agent
         FROM iam_lister_sessions_membre($1, $2, $3)",
    )
    .bind(session.tenant_id)
    .bind(user_id)
    .bind(membre.membership_id)
    .fetch_all(&mut *tx)
    .await
    {
        Ok(lignes) => lignes,
        Err(err) => {
            let _ = tx.rollback().await;
            return erreur_interne(&context, &err);
        }
    };

    if let Err(err) = tx.commit().await {
        return erreur_interne(&context, &err);
    }

    let sessions: Vec<Value> = lignes
        .into_iter()
        .map(
            |(session_id, creee_le, derniere_activite_le, expire_le, adresse_ip, agent)| {
                json!({
                    "id": session_id,
                    "current": session_id == session.session_id,
                    "device": libelle_appareil(agent.as_deref()),
                    "agent": agent,
                    "ip_address": adresse_ip,
                    "created_at": creee_le,
                    "last_activity_at": derniere_activite_le,
                    "expires_at": expire_le,
                })
            },
        )
        .collect();

    (StatusCode::OK, Json(json!({ "sessions": sessions }))).into_response()
}

/// `POST /api/v1/users/{user_id}/sessions/revoke` — révoque immédiatement
/// toutes les sessions actives du membre dans l'établissement courant
/// (`user.session.revoke`).
pub async fn revoquer_sessions_membre(
    State(state): State<AppState>,
    Extension(context): Extension<RequestContext>,
    headers: HeaderMap,
    Path(user_id): Path<String>,
) -> Response {
    let session = match valider_bearer(&state, &context, &headers).await {
        Ok(session) => session,
        Err(reponse) => return reponse,
    };
    let Some(user_id) = parser_identifiant(&user_id) else {
        return reponse_utilisateur_introuvable(&context);
    };

    let mut tx = match state
        .tenant_db
        .begin(
            TenantId::from_uuid(session.tenant_id),
            Some(UserId::from_uuid(session.user_id)),
        )
        .await
    {
        Ok(tx) => tx,
        Err(err) => return erreur_interne(&context, &err),
    };

    match acteur_detient_partout(&mut tx, &session, PERMISSION_USER_SESSION_REVOKE).await {
        Ok(true) => {}
        Ok(false) => {
            let _ = tx.rollback().await;
            return reponse_permission_refusee(&context);
        }
        Err(err) => {
            let _ = tx.rollback().await;
            return erreur_interne(&context, &err);
        }
    }

    let membership_id: Option<Uuid> =
        match sqlx::query_scalar("SELECT id FROM tenant_memberships WHERE user_id = $1 FOR UPDATE")
            .bind(user_id)
            .fetch_optional(&mut *tx)
            .await
        {
            Ok(membership) => membership,
            Err(err) => {
                let _ = tx.rollback().await;
                return erreur_interne(&context, &err);
            }
        };
    let Some(membership_id) = membership_id else {
        let _ = tx.rollback().await;
        return reponse_utilisateur_introuvable(&context);
    };

    let membre = match lire_membre(&mut tx, session.tenant_id, user_id).await {
        Ok(Some(membre)) => membre,
        Ok(None) => {
            let _ = tx.rollback().await;
            return reponse_utilisateur_introuvable(&context);
        }
        Err(err) => {
            let _ = tx.rollback().await;
            return erreur_interne(&context, &err);
        }
    };

    let sessions_revoquees: Vec<Uuid> = match sqlx::query_scalar(
        "SELECT session_id FROM iam_revoquer_sessions_membre($1, $2, $3, 'admin_revoked')",
    )
    .bind(session.tenant_id)
    .bind(user_id)
    .bind(membership_id)
    .fetch_all(&mut *tx)
    .await
    {
        Ok(sessions) => sessions,
        Err(err) => {
            let _ = tx.rollback().await;
            return erreur_interne(&context, &err);
        }
    };

    let metadata = json!({
        "user_id": user_id,
        "email_masked": masquer_email(&membre.email),
        "sessions_revoked": sessions_revoquees.len(),
        "self": session.user_id == user_id,
    });
    let contexte_audit = crate::journal_audit::ContexteAudit::depuis_requete(
        session.tenant_id,
        Some(session.user_id),
        &context,
    );
    if let Err(err) = ecrire_audit_membre(
        &mut tx,
        &contexte_audit,
        crate::audit_matrice::ACTION_USER_SESSIONS_REVOKED,
        membership_id,
        None,
        None,
        &metadata,
    )
    .await
    {
        let _ = tx.rollback().await;
        return erreur_interne(&context, &err);
    }

    if let Err(err) = tx.commit().await {
        return erreur_interne(&context, &err);
    }

    (
        StatusCode::OK,
        Json(json!({ "sessions_revoked": sessions_revoquees.len() })),
    )
        .into_response()
}
