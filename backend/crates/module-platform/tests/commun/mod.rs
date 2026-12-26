//! Préparation partagée : administrateurs de la plateforme, clients, offres.

use axum::http::StatusCode;
use serde_json::{Value, json};
use socle::banc::{Banc, Compte};
use uuid::Uuid;

pub struct Plateforme {
    pub banc: Banc,
    /// SUPER_ADMIN : offres, abonnements, support ; il lit la facturation sans l'écrire.
    pub admin: Compte,
    /// SUPER_COMPTABLE : facturation, lecture des abonnements.
    pub comptable: Compte,
}

/// Établissement abonné, avec son propriétaire.
pub struct Client {
    pub id: Uuid,
    pub direction: Compte,
}

impl Plateforme {
    pub async fn nouvelle() -> Self {
        let banc = Banc::nouveau(module_platform::routes()).await;
        let admin = banc.compte_sans_role().await;
        let comptable = banc.compte_sans_role().await;
        donner_role_global(&banc, &admin, "SUPER_ADMIN").await;
        donner_role_global(&banc, &comptable, "SUPER_COMPTABLE").await;
        Self {
            banc,
            admin,
            comptable,
        }
    }

    pub async fn client(&self) -> Client {
        let (id, direction) = self.banc.autre_etablissement().await;
        Client { id, direction }
    }

    /// Offre mensuelle à 100,00 USD, 10 jours pour payer, 5 de grâce.
    pub async fn offre(&self, modifications: Value) -> Value {
        let mut saisie = saisie_offre();
        for (cle, valeur) in modifications.as_object().expect("objet") {
            saisie[cle] = valeur.clone();
        }
        let (statut, offre) = self
            .banc
            .appeler("POST", "/api/v1/platform/plans", &self.admin, Some(saisie))
            .await;
        assert_eq!(statut, StatusCode::CREATED, "{offre}");
        offre
    }

    pub async fn abonner(&self, client: &Client, offre: &Value, essai: bool) -> Value {
        let (statut, abonnement) = self
            .souscrire(json!({
                "tenant_id": client.id, "plan_id": offre["id"], "trial": essai, "auto_renew": true,
            }))
            .await;
        assert_eq!(statut, StatusCode::CREATED, "{abonnement}");
        abonnement
    }

    pub async fn souscrire(&self, saisie: Value) -> (StatusCode, Value) {
        self.banc
            .appeler(
                "POST",
                "/api/v1/platform/subscriptions",
                &self.admin,
                Some(saisie),
            )
            .await
    }

    pub async fn lire(&self, abonnement: &Value) -> Value {
        let (statut, corps) = self
            .banc
            .appeler("GET", &chemin(abonnement, ""), &self.admin, None)
            .await;
        assert_eq!(statut, StatusCode::OK, "{corps}");
        corps
    }

    /// Applique une décision avec la version courante.
    pub async fn decider(
        &self,
        abonnement: &Value,
        transition: &str,
        immediat: bool,
    ) -> (StatusCode, Value) {
        let version = self.lire(abonnement).await["version"].clone();
        self.banc
            .appeler(
                "POST",
                &chemin(abonnement, &format!("/{transition}")),
                &self.admin,
                Some(json!({
                    "reason": "Décision du test", "version": version, "immediate": immediat,
                })),
            )
            .await
    }

    pub async fn traiter_echeances(&self) -> Value {
        let (statut, bilan) = self
            .banc
            .appeler(
                "POST",
                "/api/v1/platform/subscriptions/run-due",
                &self.admin,
                None,
            )
            .await;
        assert_eq!(statut, StatusCode::OK, "{bilan}");
        bilan
    }

    pub async fn factures(&self, client: &Client) -> Vec<Value> {
        let (statut, corps) = self
            .banc
            .appeler(
                "GET",
                &format!(
                    "/api/v1/platform/invoices?tenant_id={}&page_size=100",
                    client.id
                ),
                &self.comptable,
                None,
            )
            .await;
        assert_eq!(statut, StatusCode::OK, "{corps}");
        corps["items"].as_array().expect("factures").clone()
    }

    pub async fn encaisser(
        &self,
        facture: &Value,
        cle: &str,
        saisie: Value,
    ) -> (StatusCode, Value) {
        self.banc
            .appeler_avec(
                "POST",
                &format!(
                    "/api/v1/platform/invoices/{}/payments",
                    texte(&facture["id"])
                ),
                &self.comptable,
                Some(saisie),
                &[("idempotency-key", cle)],
            )
            .await
    }

    pub async fn statut_etablissement(&self, client: &Client) -> String {
        sqlx::query_scalar("SELECT status FROM tenants WHERE id = $1")
            .bind(client.id)
            .fetch_one(&self.banc.admin)
            .await
            .expect("établissement")
    }

    pub async fn audits(&self, client: &Client, action: &str) -> i64 {
        sqlx::query_scalar("SELECT count(*) FROM audit_events WHERE tenant_id = $1 AND action = $2")
            .bind(client.id)
            .bind(action)
            .fetch_one(&self.banc.admin)
            .await
            .expect("audit")
    }

    pub async fn notifications(&self, client: &Client, type_code: &str) -> i64 {
        sqlx::query_scalar(
            "SELECT count(*) FROM notifications
             WHERE tenant_id = $1 AND notification_type = $2 AND recipient_user_id = $3",
        )
        .bind(client.id)
        .bind(type_code)
        .bind(client.direction.user_id)
        .fetch_one(&self.banc.admin)
        .await
        .expect("notifications")
    }

    /// Recule des dates enregistrées, pour simuler le temps qui passe. Les
    /// déclencheurs d'immuabilité sont neutralisés dans cette seule transaction,
    /// ce que seul le propriétaire de la base peut faire.
    pub async fn vieillir(&self, sql: &'static str, id: Uuid) {
        let mut tx = self.banc.admin.begin().await.expect("transaction");
        sqlx::query("SET LOCAL session_replication_role = 'replica'")
            .execute(&mut *tx)
            .await
            .expect("neutralisation");
        let touchees = sqlx::query(sql)
            .bind(id)
            .execute(&mut *tx)
            .await
            .expect(sql)
            .rows_affected();
        assert!(touchees > 0, "aucune ligne : {sql}");
        tx.commit().await.expect("validation");
    }
}

pub fn saisie_offre() -> Value {
    json!({
        "code": format!("T-{}", &Uuid::now_v7().simple().to_string()[20..]),
        "name": "Offre du test", "description": null, "billing_interval": "monthly",
        "price_minor": 10_000, "currency": "USD", "max_students": 300, "trial_days": 30,
        "payment_terms_days": 10, "grace_days": 5, "reminder_days": 7, "active": true,
        "modules": ["attendance", "finance"],
    })
}

pub fn chemin(abonnement: &Value, suite: &str) -> String {
    format!(
        "/api/v1/platform/subscriptions/{}{suite}",
        texte(&abonnement["id"])
    )
}

pub fn texte(valeur: &Value) -> &str {
    valeur.as_str().expect("texte")
}

pub fn uuid(valeur: &Value) -> Uuid {
    texte(valeur).parse().expect("uuid")
}

pub fn cle() -> String {
    Uuid::now_v7().to_string()
}

/// Date du jour à Kinshasa, comme la base la calcule.
pub fn aujourdhui() -> chrono::NaiveDate {
    (chrono::Utc::now() + chrono::Duration::hours(1)).date_naive()
}

pub async fn donner_role_global(banc: &Banc, compte: &Compte, role: &str) {
    sqlx::query("INSERT INTO global_role_assignments (user_id, role_code) VALUES ($1, $2)")
        .bind(compte.user_id)
        .bind(role)
        .execute(&banc.admin)
        .await
        .expect("rôle global");
}
