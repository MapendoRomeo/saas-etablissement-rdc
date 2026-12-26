//! Cycle de vie des utilisateurs d'un établissement (US-03-05, FR-IAM-001,
//! FR-IAM-011, FR-IAM-015, UX-IAM-01/02/03).
//!
//! Endpoints, tous en session authentifiée valide (`valider_bearer`) et
//! soumis à une permission du catalogue (US-03-01/03-04) :
//! - `GET /api/v1/users` (`user.read`) : membres de l'établissement courant
//!   avec leurs rôles, leur statut et leur dernière connexion, page par page,
//!   avec recherche par nom ou adresse et filtre par rôle ;
//! - `GET /api/v1/invitations` (`user.read`) : invitations en attente ou
//!   expirées sans réponse, page par page ;
//! - `GET /api/v1/users/{user_id}` (`user.read`) : fiche d'un membre ;
//! - `POST /api/v1/users/{user_id}/deactivate` (`user.disable`) : désactive
//!   l'appartenance (`suspended`), révoque immédiatement toutes ses sessions
//!   actives (raison `member_deactivated`) et les invitations en attente qu'il a
//!   envoyées ; refusé (`409 LAST_ACTIVE_ADMIN`)
//!   pour le dernier administrateur actif de l'établissement ;
//! - `POST /api/v1/users/{user_id}/archive` (`user.disable`) : archivage
//!   logique (`revoked`) — la ligne d'appartenance, le compte et l'historique
//!   (audit, invitations, sessions) sont conservés (FR-IAM-015) ; mêmes
//!   contrôles que la désactivation ;
//! - `POST /api/v1/users/{user_id}/reactivate` (`user.disable`) : rouvre un
//!   compte désactivé ou archivé avec les rôles choisis parmi ceux d'avant ; les
//!   autres sont retirés. Chacun suit les règles d'une attribution ;
//! - `POST /api/v1/users/{user_id}/password-reset` (`user.disable`, identité
//!   confirmée) : envoie à un membre actif le lien qui lui fait choisir un nouveau
//!   mot de passe (FR-IAM-011). Ni pour soi, ni pour qui a des droits que l'acteur
//!   n'a pas ;
//! - `GET /api/v1/users/{user_id}/sessions` (`user.read`) : sessions actives
//!   du membre dans l'établissement courant ;
//! - `POST /api/v1/users/{user_id}/sessions/revoke` (`user.session.revoke`) :
//!   révocation immédiate de toutes les sessions actives du membre dans
//!   l'établissement courant (raison `admin_revoked`) ;
//! - `DELETE /api/v1/users/{user_id}/sessions/{session_id}`
//!   (`user.session.revoke`) : une seule d'entre elles.
//!
//! Les lectures et écritures d'appartenance passent par `TenantDb` (RLS,
//! US-04-01) : un membre d'un autre établissement est introuvable (`404
//! USER_NOT_FOUND`). Les sessions de plateforme ne sont atteintes que par
//! les fonctions `SECURITY DEFINER` de la migration 0015, bornées par le
//! tenant du jeton de session. La garde « dernier administrateur actif »
//! verrouille les lignes des propriétaires actifs (`FOR UPDATE`, ordre
//! déterministe) pour sérialiser les désactivations concurrentes.
//!
//! Chaque désactivation, archivage, réactivation, révocation de sessions et lien
//! envoyé est audité (`iam.user_deactivated`, `iam.user_archived`,
//! `iam.user_reactivated`, `iam.user_sessions_revoked`,
//! `iam.password_reset_requested`, `resource_type = tenant_membership`) avec e-mail
//! masqué, jamais de jeton.
//!
//! Limites : le catalogue de permissions (migration 0012) ne contient pas de
//! permission `user.archive` dédiée : l'archivage exige `user.disable`. Les
//! droits effectifs proviennent de `charger_droits_acteur` (US-03-04,
//! US-03-06) : propriétaire = les 91 permissions de tenant ; autre membre =
//! union des rôles attribués (`attributions_roles`). La suppression physique
//! n'est jamais proposée (conservation de l'historique et de l'audit).

use std::collections::{BTreeSet, HashMap};

use axum::Json;
use axum::extract::{Extension, Path, Query, State};
use axum::http::{HeaderMap, StatusCode};
use axum::response::{IntoResponse, Response};
use iam::{
    PASSWORD_RESET_EXPIRATION_MINUTES, PorteeCible, generate_password_reset_token,
    libelle_appareil, validate_role_code, verifier_attribution,
};
use kernel::{TenantId, UserId};
use serde::Deserialize;
use serde_json::{Value, json};
use sqlx::PgConnection;
use uuid::Uuid;

use crate::alertes_compte::droits_modifies;
use crate::attributions_roles::{
    RegimeEcole, RoleResolu, attributions_en_json, charger_catalogue_roles_systeme,
    charger_droits_acteur, confirmer_octroi, portees_d_attribution, portees_effectives,
    refus_du_role, resoudre_role_par_code, resoudre_role_par_id,
};
use crate::contient_les_mots;
use crate::iam::{erreur_interne, masquer_email, reponse_erreur};
use crate::journal_audit::ContexteAudit;
use crate::mail::expedier;
use crate::mfa::valider_jeton_step_up;
use crate::observability::RequestContext;
use crate::password_reset::construire_message_reinitialisation;
use crate::requete::{
    Acteur, Corps, ErreurApi, Pagination, PaginationLarge, Resultat, mots_recherche, page,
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

/// Nom d'un membre `m` joint à sa personne `p` : celui de sa fiche, à défaut celui
/// qu'a donné la personne qui l'a invité. `$1` est l'établissement.
macro_rules! nom_du_membre {
    () => {
        "coalesce(
            nullif(concat_ws(' ', p.last_name, nullif(p.middle_name, ''), p.first_name), ''),
            (SELECT i.person_name FROM tenant_invitations i
              WHERE i.tenant_id = $1 AND i.accepted_by = m.user_id AND i.person_name IS NOT NULL
              ORDER BY i.accepted_at DESC LIMIT 1))"
    };
}
pub(crate) use nom_du_membre;

/// Ligne renvoyée par `iam_lister_membres_tenant` / `iam_lire_membre`, suivie du
/// nom du membre et du nombre d'invitations en attente qu'il a envoyées :
/// `(membership_id, user_id, email, statut, est_proprietaire,
/// derniere_connexion_le, rejoint_le, invite_par, cree_le, mis_a_jour_le, nom,
/// invitations_envoyees)`.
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
    i64,
);

/// Colonnes de [`LigneMembre`], pour une source `m` jointe à `persons p`. `$1` est
/// l'établissement.
macro_rules! colonnes_membre {
    () => {
        concat!(
            "SELECT m.membership_id, m.user_id, m.email, m.statut, m.est_proprietaire,
                m.derniere_connexion_le, m.rejoint_le, m.invite_par, m.cree_le, m.mis_a_jour_le, ",
            nom_du_membre!(),
            ", (SELECT count(*) FROM tenant_invitations i
                  WHERE i.tenant_id = $1 AND i.invited_by = m.user_id
                    AND i.status = 'pending' AND i.expires_at > now())"
        )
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
    invitations_envoyees: i64,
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
            invitations_envoyees,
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
            invitations_envoyees,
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
            "pending_invitations_sent": self.invitations_envoyees,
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

/// Révoque les invitations en attente qu'un membre a envoyées dans cet
/// établissement : elles ne survivent pas à son départ. Rend leur nombre.
pub async fn revoquer_invitations_envoyees(
    conn: &mut PgConnection,
    tenant_id: Uuid,
    user_id: Uuid,
) -> Result<u64, sqlx::Error> {
    Ok(sqlx::query(
        "UPDATE tenant_invitations
         SET status = 'revoked', revoked_at = now(), updated_at = now(), version = version + 1
         WHERE tenant_id = $1 AND invited_by = $2 AND status = 'pending' AND expires_at > now()",
    )
    .bind(tenant_id)
    .bind(user_id)
    .execute(conn)
    .await?
    .rows_affected())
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

/// Rôles attribués à chacun, par appartenance : de quoi reconnaître un comptable sans
/// ouvrir sa fiche.
async fn roles_par_membre(
    conn: &mut PgConnection,
    tenant_id: Uuid,
    membres: &[Uuid],
) -> Result<HashMap<Uuid, Vec<Value>>, sqlx::Error> {
    type Ligne = (Uuid, String, Option<String>, Option<String>, bool, bool);
    let lignes: Vec<Ligne> = sqlx::query_as(
        // « Toute l'école », dite en toutes lettres, n'est pas une limite (`vaut_partout`,
        // perimetre.rs) ; sans aucune cible, `bool_and` est nul et rien ne limite.
        "SELECT a.membership_id, a.role_kind, coalesce(a.role_code, r.code), r.name,
                coalesce(r.active, true),
                coalesce((SELECT bool_and(s.scope_id IS NOT NULL AND s.scope_type <> 'school')
                            FROM membership_role_scopes s
                           WHERE s.tenant_id = a.tenant_id AND s.assignment_id = a.id), false)
                OR coalesce((SELECT bool_and(c.scope_id IS NOT NULL AND c.scope_type <> 'school')
                               FROM custom_role_scopes c
                              WHERE c.tenant_id = a.tenant_id AND c.role_id = a.custom_role_id),
                            false)
         FROM membership_role_assignments a
         LEFT JOIN custom_roles r ON r.tenant_id = a.tenant_id AND r.id = a.custom_role_id
         WHERE a.tenant_id = $1 AND a.membership_id = ANY($2)
         ORDER BY a.assigned_at, a.id",
    )
    .bind(tenant_id)
    .bind(membres)
    .fetch_all(&mut *conn)
    .await?;
    let catalogue = charger_catalogue_roles_systeme(conn).await?;
    let mut roles: HashMap<Uuid, Vec<Value>> = HashMap::new();
    for (membre, kind, code, nom, active, limite) in lignes {
        let Some(code) = code else { continue };
        let nom = nom.or_else(|| catalogue.get(&code).map(|role| role.name.clone()));
        roles.entry(membre).or_default().push(json!({
            "kind": kind,
            "code": code,
            "name": nom.unwrap_or_else(|| code.clone()),
            "active": active,
            "restricted": limite,
        }));
    }
    Ok(roles)
}

/// Filtres et tri de `GET /users`.
#[derive(Debug, Deserialize)]
pub struct FiltresUtilisateurs {
    /// Mots du nom de la personne ou de son adresse.
    q: Option<String>,
    status: Option<String>,
    /// Code d'un rôle, fourni ou personnalisé ; `owner` : les propriétaires ;
    /// `member` : les autres ; `none` : les membres sans rôle.
    role: Option<String>,
    sort: Option<String>,
}

macro_rules! membres_filtres {
    () => {
        concat!(
            " FROM iam_lister_membres_tenant($1) m
              LEFT JOIN persons p ON p.tenant_id = $1 AND p.user_id = m.user_id
              WHERE ($2::text IS NULL OR m.statut = $2)
                AND CASE $3::text
                      WHEN 'owner' THEN m.est_proprietaire
                      WHEN 'member' THEN NOT m.est_proprietaire
                      WHEN 'none' THEN NOT m.est_proprietaire AND NOT EXISTS (
                           SELECT 1 FROM membership_role_assignments a
                            WHERE a.tenant_id = $1 AND a.membership_id = m.membership_id)
                      ELSE $3 IS NULL OR EXISTS (
                           SELECT 1 FROM membership_role_assignments a
                           LEFT JOIN custom_roles r
                             ON r.tenant_id = a.tenant_id AND r.id = a.custom_role_id
                            WHERE a.tenant_id = $1 AND a.membership_id = m.membership_id
                              AND coalesce(a.role_code, r.code) = $3)
                    END
                AND ",
            contient_les_mots!(
                "m.email || ' ' || coalesce(p.search_name, (
                    SELECT string_agg(i.person_name, ' ') FROM tenant_invitations i
                     WHERE i.tenant_id = $1 AND i.accepted_by = m.user_id
                       AND i.person_name IS NOT NULL), '')",
                "$4"
            )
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
    let role = filtres.role.as_deref().filter(|role| !role.is_empty());
    if role.is_some_and(|role| {
        !matches!(role, "owner" | "member" | "none") && !validate_role_code(role)
    }) {
        return Err(ErreurApi::validation(vec!["role : rôle inconnu.".into()]));
    }
    let mots = mots_recherche(filtres.q.as_deref());
    let pagination = Pagination::from(pagination);
    let total: i64 = sqlx::query_scalar(concat!("SELECT count(*)", membres_filtres!()))
        .bind(acteur.tenant_id())
        .bind(statut)
        .bind(role)
        .bind(&mots)
        .fetch_one(&mut *op)
        .await?;
    // Sans tri demandé : du premier arrivé au dernier. `name` suit ce que l'écran
    // montre : le nom de la personne, à défaut l'adresse.
    let lignes: Vec<LigneMembre> = sqlx::query_as(concat!(
        colonnes_membre!(),
        membres_filtres!(),
        " ORDER BY
              CASE $5 WHEN 'name' THEN coalesce(p.search_name, m.email)
                      WHEN 'status' THEN m.statut
                      WHEN 'last_login_at' THEN m.derniere_connexion_le END ASC NULLS LAST,
              CASE $5 WHEN '-name' THEN coalesce(p.search_name, m.email)
                      WHEN '-status' THEN m.statut
                      WHEN '-last_login_at' THEN m.derniere_connexion_le END DESC NULLS LAST,
              m.cree_le, m.membership_id
          LIMIT $6 OFFSET $7"
    ))
    .bind(acteur.tenant_id())
    .bind(statut)
    .bind(role)
    .bind(&mots)
    .bind(filtres.sort.unwrap_or_default())
    .bind(pagination.limite())
    .bind(pagination.decalage())
    .fetch_all(&mut *op)
    .await?;
    let membres: Vec<Membre> = lignes.into_iter().map(Membre::depuis_ligne).collect();
    let appartenances: Vec<Uuid> = membres.iter().map(|membre| membre.membership_id).collect();
    let mut roles = roles_par_membre(&mut op, acteur.tenant_id(), &appartenances).await?;
    op.valider().await?;
    let membres = membres
        .iter()
        .map(|membre| {
            let mut ligne = membre.en_json();
            ligne["roles"] = json!(roles.remove(&membre.membership_id).unwrap_or_default());
            ligne
        })
        .collect();
    Ok(Json(page(membres, total, &pagination)).into_response())
}

/// Recherche de `GET /invitations`.
#[derive(Debug, Deserialize)]
pub struct FiltresInvitations {
    /// Mots de l'adresse ou du nom de la personne invitée.
    q: Option<String>,
}

// Une invitation expirée reste visible tant que personne n'y a répondu : la personne
// l'attend peut-être encore. Une plus récente à la même adresse la remplace.
macro_rules! invitations_sans_reponse {
    () => {
        concat!(
            " FROM tenant_invitations i
              WHERE i.tenant_id = $1 AND i.status IN ('pending', 'expired')
                AND NOT EXISTS (SELECT 1 FROM tenant_invitations suivante
                                 WHERE suivante.tenant_id = i.tenant_id
                                   AND suivante.email = i.email
                                   AND suivante.created_at > i.created_at)
                AND ",
            contient_les_mots!("i.email || ' ' || coalesce(i.person_name, '')", "$2")
        )
    };
}

/// `GET /api/v1/invitations` — invitations sans réponse de l'établissement courant,
/// la plus récente d'abord, sans jeton (`user.read`).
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
    let total: i64 = sqlx::query_scalar(concat!("SELECT count(*)", invitations_sans_reponse!()))
        .bind(acteur.tenant_id())
        .bind(&mots)
        .fetch_one(&mut *op)
        .await?;
    let mut invitations: Vec<Value> = sqlx::query_scalar(concat!(
        "SELECT jsonb_build_object('id', i.id, 'email', i.email, 'person_name', i.person_name,
                'role_code', i.role_code, 'roles', i.role_grants,
                'expired', i.expires_at <= now(), 'version', i.version,
                'manageable', NOT i.is_initial_admin,
                'expires_at', to_char(i.expires_at AT TIME ZONE 'UTC', 'YYYY-MM-DD\"T\"HH24:MI:SS\"Z\"'),
                'created_at', to_char(i.created_at AT TIME ZONE 'UTC', 'YYYY-MM-DD\"T\"HH24:MI:SS\"Z\"'))",
        invitations_sans_reponse!(),
        " ORDER BY i.created_at DESC, i.id LIMIT $3 OFFSET $4"
    ))
    .bind(acteur.tenant_id())
    .bind(&mots)
    .bind(pagination.limite())
    .bind(pagination.decalage())
    .fetch_all(&mut *op)
    .await?;
    let noms = noms_des_roles(&mut op).await?;
    op.valider().await?;
    for invitation in &mut invitations {
        let premier = json!([{ "role_code": invitation["role_code"], "scopes": [] }]);
        let promis = match invitation["roles"].take() {
            Value::Array(roles) if !roles.is_empty() => Value::Array(roles),
            _ => premier,
        };
        let promis: Vec<Value> = promis
            .as_array()
            .into_iter()
            .flatten()
            .map(|role| {
                let code = role["role_code"].as_str().unwrap_or_default();
                json!({
                    "role_code": code,
                    "role_name": noms.get(code).map_or(code, String::as_str),
                    "scopes": role["scopes"],
                })
            })
            .collect();
        invitation["role_name"] = promis[0]["role_name"].clone();
        invitation["roles"] = Value::Array(promis);
    }
    Ok(Json(page(invitations, total, &pagination)).into_response())
}

/// Nom de chaque rôle, fourni ou personnalisé, par son code.
async fn noms_des_roles(conn: &mut PgConnection) -> Result<HashMap<String, String>, sqlx::Error> {
    let mut noms: HashMap<String, String> = charger_catalogue_roles_systeme(&mut *conn)
        .await?
        .into_iter()
        .map(|(code, role)| (code, role.name))
        .collect();
    let personnalises: Vec<(String, String)> =
        sqlx::query_as("SELECT code, name FROM custom_roles")
            .fetch_all(conn)
            .await?;
    noms.extend(personnalises);
    Ok(noms)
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

    let employe = match employe_du_compte(&mut tx, session.tenant_id, user_id).await {
        Ok(employe) => employe,
        Err(err) => {
            let _ = tx.rollback().await;
            return erreur_interne(&context, &err);
        }
    };

    if let Err(err) = tx.commit().await {
        return erreur_interne(&context, &err);
    }

    let mut fiche = membre.en_json();
    fiche["employee"] = json!(employe.map(|(id, statut)| json!({ "id": id, "status": statut })));
    (StatusCode::OK, Json(json!({ "user": fiche }))).into_response()
}

/// Fiche d'employé de la personne qui tient ce compte, avec son statut.
async fn employe_du_compte(
    conn: &mut PgConnection,
    tenant_id: Uuid,
    user_id: Uuid,
) -> Result<Option<(Uuid, String)>, sqlx::Error> {
    sqlx::query_as(
        "SELECT e.id, e.status
         FROM persons p
         JOIN employees e ON e.tenant_id = p.tenant_id AND e.person_id = p.id
         WHERE p.tenant_id = $1 AND p.user_id = $2",
    )
    .bind(tenant_id)
    .bind(user_id)
    .fetch_optional(conn)
    .await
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

    let invitations_revoquees =
        match revoquer_invitations_envoyees(&mut tx, session.tenant_id, user_id).await {
            Ok(nombre) => nombre,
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
        "invitations_revoked": invitations_revoquees,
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
            "invitations_revoked": invitations_revoquees,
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

/// Ce qu'on rend à un compte qu'on rouvre, parmi ce qu'il avait.
#[derive(Debug, Deserialize)]
pub struct Reactivation {
    /// Attributions gardées ; les autres sont retirées.
    assignment_ids: BTreeSet<Uuid>,
    /// Rend aussi la propriété de l'école à qui l'avait.
    #[serde(default)]
    owner: bool,
}

/// `POST /api/v1/users/{user_id}/reactivate` — rouvre un compte désactivé ou archivé,
/// avec les rôles choisis parmi ceux d'avant (`user.disable`). Rendre un rôle, c'est le
/// donner : mêmes règles, même confirmation d'identité.
pub async fn reactiver_utilisateur(
    acteur: Acteur,
    State(etat): State<AppState>,
    entetes: HeaderMap,
    Path(user_id): Path<String>,
    Corps(choix): Corps<Reactivation>,
) -> Resultat {
    let (contexte, tenant_id) = (&acteur.contexte, acteur.tenant_id());
    let mut op = acteur
        .ouvrir_etablissement(&etat, PERMISSION_USER_DISABLE)
        .await?;
    let user_id = parser_identifiant(&user_id).unwrap_or_default();
    let (Some((membership_id, statut, proprietaire, _)), Some(membre)) = (
        verrouiller_membre(&mut op, user_id).await?,
        lire_membre(&mut op, tenant_id, user_id).await?,
    ) else {
        return Err(reponse_utilisateur_introuvable(contexte).into());
    };
    match statut.as_str() {
        "suspended" | "revoked" => {}
        "active" => return Err(reponse_etat_invalide(contexte, "Ce compte est déjà actif.").into()),
        _ => {
            return Err(reponse_etat_invalide(
                contexte,
                "Cette personne n'a pas encore accepté son invitation.",
            )
            .into());
        }
    }
    let employe = employe_du_compte(&mut op, tenant_id, user_id).await?;
    if employe.is_some_and(|(_, statut)| statut == "suspended") {
        return Err(ErreurApi::conflit(
            "EMPLOYEE_SUSPENDED",
            "Cette personne est suspendue dans le personnel. Reprenez-la depuis sa fiche \
             d'employé : son accès se rouvre en même temps.",
        ));
    }
    let compte: Option<String> =
        sqlx::query_scalar("SELECT statut FROM iam_trouver_utilisateur($1)")
            .bind(&membre.email)
            .fetch_optional(&mut *op)
            .await?;
    if compte.as_deref() != Some("active") {
        return Err(ErreurApi::conflit(
            "ACCOUNT_DISABLED",
            "Ce compte est fermé pour toutes les écoles : l'établissement ne peut pas le rouvrir.",
        ));
    }

    let attributions: Vec<(Uuid, Option<String>, Option<Uuid>)> = sqlx::query_as(
        "SELECT id, role_code, custom_role_id FROM membership_role_assignments
         WHERE tenant_id = $1 AND membership_id = $2
         ORDER BY assigned_at, id FOR UPDATE",
    )
    .bind(tenant_id)
    .bind(membership_id)
    .fetch_all(&mut *op)
    .await?;
    let connues: BTreeSet<Uuid> = attributions.iter().map(|(id, _, _)| *id).collect();
    if !choix.assignment_ids.is_subset(&connues) {
        return Err(ErreurApi::version_perimee());
    }
    let rendre_propriete = proprietaire && choix.owner;

    let regime = RegimeEcole::charger(&mut op, tenant_id).await?;
    let mut rendus: Vec<(RoleResolu, Vec<PorteeCible>)> = Vec::new();
    let mut noms_retires: Vec<String> = Vec::new();
    for (id, role_code, custom_role_id) in &attributions {
        let role = match (role_code, custom_role_id) {
            (Some(code), _) => resoudre_role_par_code(&mut op, code).await?,
            (None, Some(id)) => resoudre_role_par_id(&mut op, *id).await?,
            (None, None) => None,
        };
        let Some(role) = role else { continue };
        if !choix.assignment_ids.contains(id) {
            noms_retires.push(role.name().to_string());
            continue;
        }
        if let Some(refus) = refus_du_role(&role, &regime) {
            return Err(ErreurApi::nouvelle(
                refus.statut,
                refus.code,
                format!("{} : {}", role.name(), refus.message),
            ));
        }
        let portees = portees_d_attribution(&mut op, tenant_id, *id).await?;
        let portees = portees_effectives(role.portees_role(), &portees).unwrap_or(portees);
        rendus.push((role, portees));
    }
    let mut permissions: Vec<String> = Vec::new();
    let mut couvert = true;
    for (role, portees) in &rendus {
        let (code, droits) = (role.code_systeme(), role.permissions());
        couvert &= verifier_attribution(op.droits(), code, droits, portees).is_ok();
        permissions.extend_from_slice(droits);
    }
    if rendre_propriete {
        let toutes: Vec<String> =
            sqlx::query_scalar("SELECT code FROM iam_lister_permissions_tenant()")
                .fetch_all(&mut *op)
                .await?;
        couvert &= verifier_attribution(op.droits(), None, &toutes, &[]).is_ok();
        permissions.extend(toutes);
    }
    let noms_rendus: Vec<&str> = rendus.iter().map(|(role, _)| role.name()).collect();
    let audit = ContexteAudit::depuis_requete(tenant_id, Some(acteur.user_id()), contexte);
    if !couvert {
        ecrire_audit_membre(
            &mut op,
            &audit,
            crate::audit_matrice::ACTION_PRIVILEGE_ESCALATION_REFUSED,
            membership_id,
            None,
            None,
            &json!({
                "operation": "reactivate",
                "user_id": user_id,
                "email_masked": masquer_email(&membre.email),
                "roles": noms_rendus,
                "owner": rendre_propriete,
            }),
        )
        .await?;
        op.valider().await?;
        return Err(ErreurApi::nouvelle(
            StatusCode::FORBIDDEN,
            "PRIVILEGE_ESCALATION",
            "Vous ne pouvez rendre que des rôles dont vous détenez tous les droits.",
        ));
    }
    confirmer_octroi(&etat, contexte, &entetes, &acteur.session, &permissions)?;

    let gardees: Vec<Uuid> = choix.assignment_ids.iter().copied().collect();
    sqlx::query(
        "DELETE FROM membership_role_assignments
         WHERE tenant_id = $1 AND membership_id = $2 AND id <> ALL($3)",
    )
    .bind(tenant_id)
    .bind(membership_id)
    .bind(&gardees)
    .execute(&mut *op)
    .await?;
    sqlx::query(
        "UPDATE tenant_memberships
         SET status = 'active', is_owner = $3, updated_at = now(), version = version + 1
         WHERE tenant_id = $1 AND id = $2",
    )
    .bind(tenant_id)
    .bind(membership_id)
    .bind(rendre_propriete)
    .execute(&mut *op)
    .await?;
    // L'accès est rendu : une invitation sans réponse à cette adresse n'a plus d'objet.
    sqlx::query(
        "UPDATE tenant_invitations
         SET status = 'revoked', revoked_at = now(), updated_at = now(), version = version + 1
         WHERE tenant_id = $1 AND email = $2 AND status IN ('pending', 'expired')",
    )
    .bind(tenant_id)
    .bind(&membre.email)
    .execute(&mut *op)
    .await?;
    ecrire_audit_membre(
        &mut op,
        &audit,
        crate::audit_matrice::ACTION_USER_REACTIVATED,
        membership_id,
        Some(&json!({ "status": statut_api(&statut), "is_owner": proprietaire })),
        Some(&json!({ "status": "active", "is_owner": rendre_propriete })),
        &json!({
            "user_id": user_id,
            "email_masked": masquer_email(&membre.email),
            "previous_status": statut_api(&statut),
            "roles_kept": noms_rendus,
            "roles_removed": noms_retires,
        }),
    )
    .await?;
    droits_modifies(
        &mut op,
        tenant_id,
        acteur.user_id(),
        &[user_id],
        "Votre accès à l'établissement est rouvert. Vous pouvez vous connecter à nouveau.",
    )
    .await?;
    let Some(membre) = lire_membre(&mut op, tenant_id, user_id).await? else {
        return Err(ErreurApi::interne(&"membre introuvable après réactivation"));
    };
    let roles = attributions_en_json(&mut op, tenant_id, membership_id).await?;
    op.valider().await?;
    Ok(Json(json!({
        "user": membre.en_json(),
        "roles": roles,
        "roles_removed": noms_retires,
    }))
    .into_response())
}

/// `POST /api/v1/users/{user_id}/password-reset` — envoie à un membre actif le lien
/// qui lui fait choisir un nouveau mot de passe (`user.disable`). Le lien part à son
/// adresse et suit les règles de celui qu'il demanderait lui-même ; qui l'envoie ne
/// voit ni lien ni mot de passe.
pub async fn envoyer_reinitialisation(
    acteur: Acteur,
    State(etat): State<AppState>,
    entetes: HeaderMap,
    Path(user_id): Path<String>,
) -> Resultat {
    let (contexte, tenant_id) = (&acteur.contexte, acteur.tenant_id());
    let mut op = acteur
        .ouvrir_etablissement(&etat, PERMISSION_USER_DISABLE)
        .await?;
    let membre = match parser_identifiant(&user_id) {
        Some(user_id) => lire_membre(&mut op, tenant_id, user_id).await?,
        None => None,
    };
    let Some(membre) = membre else {
        return Err(reponse_utilisateur_introuvable(contexte).into());
    };
    if membre.user_id == acteur.user_id() {
        return Err(ErreurApi::conflit(
            "OWN_ACCOUNT",
            "Pour votre propre compte, changez votre mot de passe depuis « Mon compte ».",
        ));
    }
    if membre.statut != "active" {
        return Err(reponse_etat_invalide(
            contexte,
            "Ce compte n'a plus accès à l'établissement : un nouveau mot de passe ne le lui \
             rendrait pas.",
        )
        .into());
    }
    // La boîte d'un membre est parfois tenue par l'école : ce lien ne doit mener
    // personne à plus de droits que les siens. Même règle que pour donner un rôle.
    let droits = charger_droits_acteur(&mut op, tenant_id, membre.user_id).await?;
    let couvert = droits.roles.iter().all(|role| {
        let permissions: Vec<String> = role.permissions.iter().cloned().collect();
        let systeme = role.role_systeme.as_deref();
        verifier_attribution(op.droits(), systeme, &permissions, &role.portees).is_ok()
    });
    if !couvert {
        return Err(ErreurApi::nouvelle(
            StatusCode::FORBIDDEN,
            "PRIVILEGE_ESCALATION",
            "Ce membre a des droits que vous n'avez pas. Il peut choisir « Mot de passe \
             oublié » sur l'écran de connexion.",
        ));
    }
    valider_jeton_step_up(&etat, contexte, &entetes, &acteur.session)?;

    let (jeton, jeton_hache) = generate_password_reset_token();
    let prepare: bool =
        sqlx::query_scalar("SELECT iam_preparer_reinitialisation_mot_de_passe($1, $2, $3)")
            .bind(membre.user_id)
            .bind(&jeton_hache)
            .bind(PASSWORD_RESET_EXPIRATION_MINUTES as i32)
            .fetch_one(&mut *op)
            .await?;
    if !prepare {
        return Err(ErreurApi::conflit(
            "PASSWORD_RESET_RECENT",
            "Un envoi vient déjà d'être demandé pour cette personne. Réessayez dans deux minutes.",
        ));
    }
    let ecole: String = sqlx::query_scalar("SELECT name FROM tenant_courant()")
        .fetch_one(&mut *op)
        .await?;
    ecrire_audit_membre(
        &mut op,
        &ContexteAudit::depuis_requete(tenant_id, Some(acteur.user_id()), contexte),
        crate::audit_matrice::ACTION_PASSWORD_RESET_REQUESTED,
        membre.membership_id,
        None,
        None,
        &json!({
            "user_id": membre.user_id,
            "email_masked": masquer_email(&membre.email),
            "reason": "sent_by_administrator",
        }),
    )
    .await?;
    op.valider().await?;

    let message = construire_message_reinitialisation(&membre.email, &jeton, Some(&ecole));
    let envoye = match expedier(&etat.mailer, message).await {
        Ok(()) => true,
        Err(erreur) => {
            tracing::warn!(
                request_id = %contexte.request_id,
                error = %erreur,
                "iam_password_reset_send_failed"
            );
            false
        }
    };
    Ok((StatusCode::CREATED, Json(json!({ "email_sent": envoye }))).into_response())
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

/// `DELETE /api/v1/users/{user_id}/sessions/{session_id}` — ferme une seule session
/// d'un membre, dans l'établissement courant (`user.session.revoke`).
pub async fn revoquer_session_membre(
    acteur: Acteur,
    State(etat): State<AppState>,
    Path((user_id, session_id)): Path<(String, String)>,
) -> Resultat {
    let (contexte, tenant_id) = (&acteur.contexte, acteur.tenant_id());
    let mut op = acteur
        .ouvrir_etablissement(&etat, PERMISSION_USER_SESSION_REVOKE)
        .await?;
    let user_id = parser_identifiant(&user_id).unwrap_or_default();
    let Some(membre) = lire_membre(&mut op, tenant_id, user_id).await? else {
        return Err(reponse_utilisateur_introuvable(contexte).into());
    };
    let session_id = parser_identifiant(&session_id).unwrap_or_default();
    // La liste est celle de cette école : une session du même compte ailleurs n'y est pas.
    let ouverte: bool = sqlx::query_scalar(
        "SELECT EXISTS (SELECT 1 FROM iam_lister_sessions_membre($1, $2, $3)
                         WHERE session_id = $4)",
    )
    .bind(tenant_id)
    .bind(user_id)
    .bind(membre.membership_id)
    .bind(session_id)
    .fetch_one(&mut *op)
    .await?;
    if !ouverte {
        return Err(ErreurApi::nouvelle(
            StatusCode::NOT_FOUND,
            "SESSION_NOT_FOUND",
            "Cette session est déjà fermée.",
        ));
    }
    sqlx::query("SELECT tenant_id FROM iam_revoquer_session($1, $2, 'admin_revoked')")
        .bind(session_id)
        .bind(user_id)
        .execute(&mut *op)
        .await?;
    ecrire_audit_membre(
        &mut op,
        &ContexteAudit::depuis_requete(tenant_id, Some(acteur.user_id()), contexte),
        crate::audit_matrice::ACTION_USER_SESSIONS_REVOKED,
        membre.membership_id,
        None,
        None,
        &json!({
            "user_id": user_id,
            "email_masked": masquer_email(&membre.email),
            "session_id": session_id,
            "sessions_revoked": 1,
            "self": acteur.user_id() == user_id,
        }),
    )
    .await?;
    op.valider().await?;
    Ok(StatusCode::NO_CONTENT.into_response())
}
