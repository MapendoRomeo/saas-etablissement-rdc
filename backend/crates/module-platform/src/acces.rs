//! Opération de plateforme : permission globale `saas.*`, transaction dans le
//! contexte de l'établissement concerné, audit et notifications chez lui.

use kernel::{TenantId, UserId};
use serde_json::{Value, json};
use socle::journal_audit::{ContexteAudit, EntreeAudit, ecrire_evenement};
use socle::notifier::{Notification, comptes_avec_roles, notifier};
use socle::observability::RequestContext;
use socle::plateforme::RESPONSABLES;
use socle::{Acteur, AppState, ErreurApi};
use sqlx::postgres::PgArguments;
use sqlx::query::QueryScalar;
use sqlx::{PgConnection, Postgres};
use tenant_db::{TenantDb, TenantTx};
use uuid::Uuid;

/// Ressource dont l'établissement est résolu en base avant d'ouvrir la
/// transaction.
#[derive(Debug, Clone, Copy)]
pub enum Cible {
    Etablissement(Uuid),
    Abonnement(Uuid),
    Facture(Uuid),
    Reglement(Uuid),
    Support(Uuid),
}

impl Cible {
    const fn cle(self) -> (&'static str, Uuid) {
        match self {
            Self::Etablissement(id) => ("tenant", id),
            Self::Abonnement(id) => ("subscription", id),
            Self::Facture(id) => ("invoice", id),
            Self::Reglement(id) => ("payment", id),
            Self::Support(id) => ("support", id),
        }
    }
}

pub struct OperationPlateforme<'a> {
    tx: TenantTx<'a>,
    etablissement: Uuid,
    auteur: Option<Uuid>,
    contexte: RequestContext,
}

impl<'a> OperationPlateforme<'a> {
    /// Données sans établissement (offres, taux, listes) : contexte de
    /// l'établissement de rattachement de l'acteur, où ses actes sont audités.
    pub async fn ouvrir(
        etat: &'a AppState,
        acteur: &Acteur,
        permissions: &[&str],
    ) -> Result<Self, ErreurApi> {
        exiger_permission(etat, acteur.user_id(), permissions).await?;
        Self::commencer(
            &etat.tenant_db,
            acteur.tenant_id(),
            Some(acteur.user_id()),
            acteur.contexte.clone(),
        )
        .await
    }

    /// Transaction dans le contexte de l'établissement concerné par `cible`.
    pub async fn ouvrir_pour(
        etat: &'a AppState,
        acteur: &Acteur,
        permissions: &[&str],
        cible: Cible,
    ) -> Result<Self, ErreurApi> {
        exiger_permission(etat, acteur.user_id(), permissions).await?;
        let (type_cible, id) = cible.cle();
        let etablissement: Uuid =
            sqlx::query_scalar("SELECT saas_etablissement_concerne($1, $2, $3)")
                .bind(acteur.user_id())
                .bind(type_cible)
                .bind(id)
                .fetch_one(etat.pool())
                .await
                .map_err(traduire)?;
        Self::commencer(
            &etat.tenant_db,
            etablissement,
            Some(acteur.user_id()),
            acteur.contexte.clone(),
        )
        .await
    }

    /// Ce que la plateforme fait pour elle-même (dépenses, réglages, comptes) :
    /// contexte de son espace technique, où l'acte est audité. Avant que cet espace
    /// n'existe, celui de la session.
    pub async fn ouvrir_espace(
        etat: &'a AppState,
        acteur: &Acteur,
        permissions: &[&str],
    ) -> Result<Self, ErreurApi> {
        exiger_permission(etat, acteur.user_id(), permissions).await?;
        let espace: Option<Uuid> = sqlx::query_scalar("SELECT saas_espace_plateforme()")
            .fetch_one(etat.pool())
            .await?;
        Self::commencer(
            &etat.tenant_db,
            espace.unwrap_or_else(|| acteur.tenant_id()),
            Some(acteur.user_id()),
            acteur.contexte.clone(),
        )
        .await
    }

    /// `auteur` absent : traitement automatique du worker.
    pub async fn commencer(
        base: &'a TenantDb,
        etablissement: Uuid,
        auteur: Option<Uuid>,
        contexte: RequestContext,
    ) -> Result<Self, ErreurApi> {
        let tx = base
            .begin(
                TenantId::from_uuid(etablissement),
                auteur.map(UserId::from_uuid),
            )
            .await?;
        Ok(Self {
            tx,
            etablissement,
            auteur,
            contexte,
        })
    }

    pub fn connexion(&mut self) -> &mut PgConnection {
        &mut self.tx
    }

    pub const fn etablissement(&self) -> Uuid {
        self.etablissement
    }

    /// Exécute une fonction de la migration 0029 qui renvoie un objet JSON.
    pub async fn appeler(
        &mut self,
        requete: QueryScalar<'_, Postgres, Value, PgArguments>,
    ) -> Result<Value, ErreurApi> {
        requete.fetch_one(&mut *self.tx).await.map_err(traduire)
    }

    pub async fn auditer(
        &mut self,
        action: &str,
        ressource_type: &str,
        ressource_id: Option<Uuid>,
        avant: Option<&Value>,
        apres: Option<&Value>,
    ) -> Result<(), ErreurApi> {
        let contexte =
            ContexteAudit::depuis_requete(self.etablissement, self.auteur, &self.contexte);
        ecrire_evenement(
            &mut self.tx,
            &contexte,
            EntreeAudit {
                action,
                ressource_type,
                ressource_id,
                avant,
                apres,
                metadata: &json!({}),
            },
        )
        .await?;
        Ok(())
    }

    /// Prévient la direction et la comptabilité de l'établissement ; rend le nombre de
    /// personnes prévenues.
    pub async fn notifier(&mut self, notification: &Notification<'_>) -> Result<u64, ErreurApi> {
        let comptes = comptes_avec_roles(&mut self.tx, self.etablissement, RESPONSABLES).await?;
        Ok(notifier(&mut self.tx, self.etablissement, &comptes, notification).await?)
    }

    /// Réglages de la plateforme (`saas_settings`).
    pub async fn parametres(&mut self) -> Result<Value, ErreurApi> {
        self.appeler(sqlx::query_scalar("SELECT saas_parametres()"))
            .await
    }

    pub async fn valider(self) -> Result<(), ErreurApi> {
        Ok(self.tx.commit().await?)
    }
}

/// Refuse avant toute lecture de la saisie. Les fonctions SQL revérifient la
/// même permission : ce contrôle ne sert qu'à répondre `403` d'abord.
async fn exiger_permission(
    etat: &AppState,
    acteur: Uuid,
    permissions: &[&str],
) -> Result<(), ErreurApi> {
    let detenue: bool = sqlx::query_scalar(
        "SELECT EXISTS (SELECT 1 FROM iam_permissions_globales_utilisateur($1) p
                         WHERE p.permission_code = ANY ($2))",
    )
    .bind(acteur)
    .bind(permissions)
    .fetch_one(etat.pool())
    .await?;
    if detenue {
        Ok(())
    } else {
        Err(ErreurApi::interdit())
    }
}

/// Convertit un refus métier de la migration 0029 (classe `SA`) : le code
/// stable est dans CONSTRAINT, le texte dans MESSAGE.
pub fn traduire(erreur: sqlx::Error) -> ErreurApi {
    use axum::http::StatusCode;

    let refus = erreur.as_database_error().and_then(|bd| {
        let statut = match bd.code()?.as_ref() {
            "SA403" => StatusCode::FORBIDDEN,
            "SA404" => StatusCode::NOT_FOUND,
            "SA409" => StatusCode::CONFLICT,
            "SA422" => StatusCode::UNPROCESSABLE_ENTITY,
            _ => return None,
        };
        Some((
            statut,
            bd.constraint().unwrap_or("RULE_VIOLATION").to_string(),
            bd.message().to_string(),
        ))
    });
    match refus {
        Some((statut, code, message)) => ErreurApi::nouvelle(statut, code, message),
        None => erreur.into(),
    }
}
