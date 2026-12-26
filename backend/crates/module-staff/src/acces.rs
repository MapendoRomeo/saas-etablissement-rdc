//! Accès d'un employé à l'application : blocage à la suspension ou à la fin de
//! collaboration, rétablissement à la reprise (US-08-05, FR-IAM-015).
//!
//! L'appartenance est tenue par le socle, dont la désactivation ouvre sa
//! propre transaction. Ici, l'accès doit tomber dans la transaction qui change
//! le statut ; les règles sont celles de `socle::utilisateurs` : dernier
//! administrateur protégé, sessions révoquées, `iam.user_deactivated` audité.

use serde_json::json;
use socle::audit_matrice::ACTION_USER_DEACTIVATED;
use socle::iam::masquer_email;
use socle::journal_audit::{ContexteAudit, EntreeAudit, ecrire_evenement};
use socle::{ErreurApi, Operation};
use uuid::Uuid;

/// Compte de connexion rattaché à une personne.
#[derive(Debug, sqlx::FromRow)]
pub struct Compte {
    pub user_id: Uuid,
    pub membership_id: Uuid,
    pub email: String,
    pub statut: String,
    pub proprietaire: bool,
    /// Porte un rôle autre que PARENT ou ELEVE.
    pub professionnel: bool,
    /// La personne suit aussi un enfant, ou est elle-même élève.
    pub famille: bool,
    pub sessions: i64,
    /// Invitations en attente qu'il a envoyées : elles partent avec son accès.
    pub invitations: i64,
}

impl Compte {
    pub fn est_actif(&self) -> bool {
        self.statut == "active"
    }

    /// L'accès peut rester ouvert s'il ne sert plus qu'à l'espace famille.
    pub fn est_familial(&self) -> bool {
        self.famille && !self.professionnel && !self.proprietaire
    }
}

pub async fn compte_de(
    op: &mut Operation<'_>,
    personne: Uuid,
) -> Result<Option<Compte>, ErreurApi> {
    let tenant_id = op.acteur.tenant_id();
    Ok(sqlx::query_as(
        "SELECT m.user_id, m.membership_id, m.email, m.statut,
                m.est_proprietaire AS proprietaire,
                EXISTS (SELECT 1 FROM membership_role_assignments a
                         WHERE a.tenant_id = p.tenant_id AND a.membership_id = m.membership_id
                           AND (a.role_kind <> 'system'
                                OR a.role_code NOT IN ('PARENT', 'ELEVE'))) AS professionnel,
                (EXISTS (SELECT 1 FROM guardians g
                          JOIN guardian_students gs
                            ON gs.tenant_id = g.tenant_id AND gs.guardian_id = g.id
                         WHERE g.tenant_id = p.tenant_id AND g.person_id = p.id
                           AND g.status = 'active' AND gs.status = 'active'
                           AND gs.verified_at IS NOT NULL)
                 OR EXISTS (SELECT 1 FROM students s
                             WHERE s.tenant_id = p.tenant_id AND s.person_id = p.id
                               AND s.status = 'active')) AS famille,
                (SELECT count(*) FROM iam_lister_sessions_membre(
                    p.tenant_id, m.user_id, m.membership_id)) AS sessions,
                (SELECT count(*) FROM tenant_invitations i
                  WHERE i.tenant_id = p.tenant_id AND i.invited_by = m.user_id
                    AND i.status = 'pending' AND i.expires_at > now()) AS invitations
         FROM persons p
         CROSS JOIN LATERAL iam_lire_membre(p.tenant_id, p.user_id) m
         WHERE p.tenant_id = $1 AND p.id = $2 AND p.user_id IS NOT NULL",
    )
    .bind(tenant_id)
    .bind(personne)
    .fetch_optional(&mut **op)
    .await?)
}

/// Suspend l'appartenance, révoque les sessions ouvertes, dont il rend le nombre, et les
/// invitations en attente que ce membre a envoyées.
pub async fn bloquer(
    op: &mut Operation<'_>,
    compte: &Compte,
    motif: &str,
) -> Result<usize, ErreurApi> {
    let acteur = op.acteur;
    let tenant_id = acteur.tenant_id();
    if compte.proprietaire {
        // Même ordre de verrouillage que le socle : deux retraits simultanés
        // de propriétaires se suivent au lieu de se croiser.
        let proprietaires: Vec<Uuid> = sqlx::query_scalar(
            "SELECT id FROM tenant_memberships
             WHERE tenant_id = $1 AND is_owner AND status = 'active'
             ORDER BY id FOR UPDATE",
        )
        .bind(tenant_id)
        .fetch_all(&mut **op)
        .await?;
        if proprietaires.len() <= 1 {
            return Err(ErreurApi::conflit(
                "LAST_ACTIVE_ADMIN",
                "Impossible de retirer l'accès au dernier administrateur actif de l'établissement.",
            ));
        }
    }
    sqlx::query(
        "UPDATE tenant_memberships
         SET status = 'suspended', updated_at = now(), version = version + 1
         WHERE tenant_id = $1 AND id = $2 AND status = 'active'",
    )
    .bind(tenant_id)
    .bind(compte.membership_id)
    .execute(&mut **op)
    .await?;
    let sessions: Vec<Uuid> =
        sqlx::query_scalar("SELECT session_id FROM iam_revoquer_sessions_membre($1, $2, $3, $4)")
            .bind(tenant_id)
            .bind(compte.user_id)
            .bind(compte.membership_id)
            .bind(motif)
            .fetch_all(&mut **op)
            .await?;
    let invitations =
        socle::utilisateurs::revoquer_invitations_envoyees(op, tenant_id, compte.user_id).await?;
    ecrire_evenement(
        op,
        &ContexteAudit::depuis_requete(tenant_id, Some(acteur.user_id()), &acteur.contexte),
        EntreeAudit {
            action: ACTION_USER_DEACTIVATED,
            ressource_type: "tenant_membership",
            ressource_id: Some(compte.membership_id),
            avant: Some(&json!({ "status": compte.statut })),
            apres: Some(&json!({ "status": "suspended" })),
            metadata: &json!({
                "user_id": compte.user_id,
                "email_masked": masquer_email(&compte.email),
                "sessions_revoked": sessions.len(),
                "invitations_revoked": invitations,
                "self": false,
                "previous_status": compte.statut,
                "reason": motif,
            }),
        },
    )
    .await?;
    Ok(sessions.len())
}

/// Rouvre une appartenance suspendue. Un compte archivé ne se rouvre pas ici.
pub async fn retablir(op: &mut Operation<'_>, compte: &Compte) -> Result<bool, ErreurApi> {
    let tenant_id = op.acteur.tenant_id();
    Ok(sqlx::query(
        "UPDATE tenant_memberships
         SET status = 'active', updated_at = now(), version = version + 1
         WHERE tenant_id = $1 AND id = $2 AND status = 'suspended'",
    )
    .bind(tenant_id)
    .bind(compte.membership_id)
    .execute(&mut **op)
    .await?
    .rows_affected()
        == 1)
}
