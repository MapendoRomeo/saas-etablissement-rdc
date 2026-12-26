//! Notifications adressées au titulaire d'un compte (US-16-02) : sécurité
//! (mot de passe, double authentification, appareil jamais vu) et droits
//! d'accès.
//!
//! Une alerte de sécurité suit un fait acquis : si son dépôt échoue, il est
//! journalisé, sans annuler ni la connexion ni le changement de mot de passe.
//! Un changement de rôle est notifié dans la transaction qui l'écrit.

use kernel::TenantId;
use serde_json::{Value, json};
use sqlx::PgConnection;
use uuid::Uuid;

use crate::auth::{AppartenanceActive, charger_appartenances};
use crate::email_verification::auditer_dans_tenants_actifs;
use crate::notifier::{Notification, notifier};
use crate::observability::RequestContext;
use crate::state::AppState;

/// Fait de sécurité signalé au titulaire.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Alerte {
    MotDePasse,
    DoubleAuthentification,
    SecondFacteurRemplace,
    CodesSecoursRenouveles,
    /// Libellé de l'appareil : « Chrome · Windows ».
    NouvelAppareil(String),
}

impl Alerte {
    fn code(&self) -> &'static str {
        match self {
            Self::MotDePasse => "password_changed",
            Self::DoubleAuthentification => "mfa_enabled",
            Self::SecondFacteurRemplace => "mfa_replaced",
            Self::CodesSecoursRenouveles => "recovery_codes_renewed",
            Self::NouvelAppareil(_) => "new_device",
        }
    }

    fn message(&self) -> (&'static str, String) {
        match self {
            Self::MotDePasse => (
                "Mot de passe modifié",
                "Le mot de passe de votre compte vient d'être changé et vos sessions ouvertes \
                 ailleurs ont été fermées. Si ce n'est pas vous, choisissez « Mot de passe \
                 oublié » sur l'écran de connexion et prévenez votre établissement."
                    .to_string(),
            ),
            Self::DoubleAuthentification => (
                "Double authentification activée",
                "Un code à usage unique sera demandé à chaque connexion. Si ce n'est pas vous, \
                 prévenez votre établissement."
                    .to_string(),
            ),
            Self::SecondFacteurRemplace => (
                "Second facteur remplacé",
                "Un nouveau second facteur protège votre compte. L'ancien et ses codes de \
                 secours ne servent plus, et vos autres sessions ont été fermées. Si ce n'est \
                 pas vous, prévenez tout de suite votre établissement."
                    .to_string(),
            ),
            Self::CodesSecoursRenouveles => (
                "Nouveaux codes de secours",
                "Dix nouveaux codes de secours ont été créés pour votre compte. Les anciens ne \
                 servent plus. Si ce n'est pas vous, prévenez tout de suite votre établissement."
                    .to_string(),
            ),
            Self::NouvelAppareil(appareil) => (
                "Connexion depuis un nouvel appareil",
                format!(
                    "Votre compte vient d'être ouvert depuis un appareil jamais utilisé : \
                     {appareil}. Si ce n'est pas vous, fermez cette session et changez votre \
                     mot de passe."
                ),
            ),
        }
    }
}

/// Dépose l'alerte dans la boîte du compte, dans chacun de ses établissements
/// actifs. L'e-mail suit toujours : ce type ne se désactive pas.
pub async fn alerter(
    state: &AppState,
    context: &RequestContext,
    user_id: Uuid,
    appartenances: &[AppartenanceActive],
    alerte: &Alerte,
) {
    for (_, tenant_id, _, statut) in appartenances {
        if statut == "active" {
            deposer(state, context, *tenant_id, user_id, alerte).await;
        }
    }
}

/// Inscrit au journal de chaque école du compte un changement déjà fait, puis prévient
/// la personne. Un échec du journal est signalé : il n'annule pas le changement.
pub async fn consigner(
    state: &AppState,
    context: &RequestContext,
    user_id: Uuid,
    action: &'static str,
    metadata: &Value,
    alerte: &Alerte,
) {
    let appartenances = match charger_appartenances(state, user_id).await {
        Ok(appartenances) => appartenances,
        Err(erreur) => return journaliser(context, &erreur),
    };
    if let Err(erreur) =
        auditer_dans_tenants_actifs(state, context, user_id, &appartenances, action, metadata).await
    {
        tracing::error!(
            request_id = %context.request_id,
            action,
            error = %erreur,
            "changement_compte_non_journalise"
        );
    }
    alerter(state, context, user_id, &appartenances, alerte).await;
}

async fn deposer(
    state: &AppState,
    context: &RequestContext,
    tenant_id: Uuid,
    user_id: Uuid,
    alerte: &Alerte,
) {
    let depot = async {
        let mut tx = state
            .tenant_db
            .begin(TenantId::from_uuid(tenant_id), None)
            .await?;
        let (titre, corps) = alerte.message();
        notifier(
            &mut tx,
            tenant_id,
            &[user_id],
            &Notification {
                type_code: "account.security",
                titre,
                corps: &corps,
                lien: Some("/compte/sessions"),
                donnees: json!({ "event": alerte.code() }),
            },
        )
        .await?;
        tx.commit().await
    };
    if let Err(erreur) = depot.await {
        journaliser(context, &erreur);
    }
}

/// Signale la session qui vient de s'ouvrir si le compte n'avait jamais utilisé
/// cet appareil. La toute première connexion n'est pas une surprise.
pub async fn signaler_appareil(
    state: &AppState,
    context: &RequestContext,
    user_id: Uuid,
    tenant_id: Uuid,
    session_id: Uuid,
    agent: Option<&str>,
) {
    let precedents: Result<Vec<Option<String>>, sqlx::Error> =
        sqlx::query_scalar("SELECT agent FROM iam_appareils_precedents($1)")
            .bind(session_id)
            .fetch_all(state.pool())
            .await;
    match precedents {
        Ok(precedents) => {
            if let Some(appareil) = appareil_nouveau(&precedents, agent) {
                let alerte = Alerte::NouvelAppareil(appareil);
                deposer(state, context, tenant_id, user_id, &alerte).await;
            }
        }
        Err(erreur) => journaliser(context, &erreur),
    }
}

/// Libellé de l'appareil s'il ne ressemble à aucun de ceux déjà utilisés. Une
/// mise à jour du navigateur change l'agent, pas le libellé.
fn appareil_nouveau(precedents: &[Option<String>], agent: Option<&str>) -> Option<String> {
    let appareil = iam::libelle_appareil(agent);
    let connu = precedents
        .iter()
        .any(|precedent| iam::libelle_appareil(precedent.as_deref()) == appareil);
    (!precedents.is_empty() && !connu).then_some(appareil)
}

fn journaliser(context: &RequestContext, erreur: &sqlx::Error) {
    tracing::error!(
        request_id = %context.request_id,
        error = %erreur,
        "alerte_compte_non_deposee"
    );
}

/// Prévient des membres que leurs droits changent, sauf l'auteur du changement.
pub async fn droits_modifies(
    conn: &mut PgConnection,
    tenant_id: Uuid,
    auteur: Uuid,
    membres: &[Uuid],
    corps: &str,
) -> Result<(), sqlx::Error> {
    let destinataires: Vec<Uuid> = membres
        .iter()
        .copied()
        .filter(|membre| *membre != auteur)
        .collect();
    notifier(
        conn,
        tenant_id,
        &destinataires,
        &Notification {
            type_code: "account.roles_changed",
            titre: "Droits d'accès modifiés",
            corps,
            lien: Some("/espace"),
            donnees: json!({}),
        },
    )
    .await
    .map(|_| ())
}

/// Prévient tous les membres qui portent un rôle personnalisé.
pub async fn role_modifie(
    conn: &mut PgConnection,
    tenant_id: Uuid,
    auteur: Uuid,
    role_id: Uuid,
    corps: &str,
) -> Result<(), sqlx::Error> {
    let porteurs: Vec<Uuid> = sqlx::query_scalar(
        "SELECT m.user_id
         FROM membership_role_assignments a
         JOIN tenant_memberships m ON m.tenant_id = a.tenant_id AND m.id = a.membership_id
         WHERE a.tenant_id = $1 AND a.custom_role_id = $2",
    )
    .bind(tenant_id)
    .bind(role_id)
    .fetch_all(&mut *conn)
    .await?;
    droits_modifies(conn, tenant_id, auteur, &porteurs, corps).await
}

#[cfg(test)]
mod tests {
    use super::*;

    const CHROME_120: &str = "Mozilla/5.0 (Windows NT 10.0) AppleWebKit/537.36 Chrome/120.0";
    const CHROME_131: &str = "Mozilla/5.0 (Windows NT 10.0) AppleWebKit/537.36 Chrome/131.0";
    const APPLICATION: &str = "SaasEtablissement/1.0 (Android 14)";

    #[test]
    fn seul_un_appareil_jamais_vu_est_signale() {
        let connus = [Some(CHROME_120.to_string()), None];
        assert_eq!(appareil_nouveau(&connus, Some(CHROME_120)), None);
        assert_eq!(
            appareil_nouveau(&connus, Some(CHROME_131)),
            None,
            "une mise à jour du navigateur n'est pas un nouvel appareil"
        );
        assert_eq!(
            appareil_nouveau(&connus, Some(APPLICATION)).as_deref(),
            Some("Application · Android")
        );
        assert_eq!(
            appareil_nouveau(&[], Some(APPLICATION)),
            None,
            "la première connexion n'est pas signalée"
        );
    }

    #[test]
    fn chaque_alerte_tient_dans_une_notification() {
        for alerte in [
            Alerte::MotDePasse,
            Alerte::DoubleAuthentification,
            Alerte::SecondFacteurRemplace,
            Alerte::CodesSecoursRenouveles,
            Alerte::NouvelAppareil("Client HTTP · Windows".to_string()),
        ] {
            let (titre, corps) = alerte.message();
            assert!((1..=160).contains(&titre.chars().count()));
            assert!((1..=1000).contains(&corps.chars().count()));
            assert!(!corps.contains("  "), "{corps}");
        }
    }
}
