//! Scène commune : une école, un comptable, deux caisses ouvertes, un taux
//! validé et des factures créées en SQL (elles appartiennent au module Factures).

use axum::http::StatusCode;
use serde_json::{Value, json};
use socle::banc::{Banc, Compte, Ecole};
use uuid::Uuid;

pub const MODES: &str = "/api/v1/finance/payment-methods";
pub const CAISSES: &str = "/api/v1/finance/cash-registers";
pub const SESSIONS: &str = "/api/v1/finance/cash-sessions";
pub const PAIEMENTS: &str = "/api/v1/finance/payments";
pub const RECUS: &str = "/api/v1/finance/receipts";
pub const REMBOURSEMENTS: &str = "/api/v1/finance/refunds";
pub const DEPENSES: &str = "/api/v1/finance/expenses";
pub const CATEGORIES: &str = "/api/v1/finance/expense-categories";
pub const GUICHET: &str = "/api/v1/finance/payments/counter";

pub struct Scene {
    pub banc: Banc,
    pub ecole: Ecole,
    pub comptable: Compte,
    /// Second comptable : la personne qui décide.
    pub collegue: Compte,
    pub especes: Uuid,
    pub mobile: Uuid,
    pub caisse_usd: Uuid,
    pub caisse_cdf: Uuid,
}

pub fn id(valeur: &Value) -> Uuid {
    valeur["id"]
        .as_str()
        .and_then(|texte| texte.parse().ok())
        .unwrap_or_else(|| panic!("identifiant absent : {valeur}"))
}

impl Scene {
    pub async fn nouvelle() -> Self {
        let banc = Banc::nouveau(module_cash::routes()).await;
        let ecole = banc.ecole().await;
        let comptable = banc.compte("COMPTABLE").await;
        let collegue = banc.compte("COMPTABLE").await;
        let mut scene = Self {
            banc,
            ecole,
            comptable,
            collegue,
            especes: Uuid::nil(),
            mobile: Uuid::nil(),
            caisse_usd: Uuid::nil(),
            caisse_cdf: Uuid::nil(),
        };
        scene.especes = id(&scene
            .creer(MODES, json!({ "name": "Espèces", "kind": "cash" }))
            .await);
        scene.mobile = id(&scene
            .creer(
                MODES,
                json!({ "name": "Mobile money", "kind": "mobile_money", "requires_reference": true }),
            )
            .await);
        scene.caisse_usd = scene.caisse("Guichet USD", "USD").await;
        scene.caisse_cdf = scene.caisse("Guichet CDF", "CDF").await;
        scene
    }

    /// Scène avec les deux caisses ouvertes.
    pub async fn ouverte() -> Self {
        let scene = Self::nouvelle().await;
        scene.ouvrir(scene.caisse_usd, 0).await;
        scene.ouvrir(scene.caisse_cdf, 0).await;
        scene
    }

    /// Comptable dont le rôle est limité à la classe A.
    pub async fn comptable_limite(&self) -> Compte {
        let limite = self.banc.compte("COMPTABLE").await;
        sqlx::query(
            "INSERT INTO membership_role_scopes (id, tenant_id, assignment_id, scope_type, scope_id)
             SELECT gen_random_uuid(), tenant_id, id, 'class', $3
             FROM membership_role_assignments WHERE tenant_id = $1 AND membership_id = $2",
        )
        .bind(self.banc.tenant)
        .bind(limite.membership_id)
        .bind(self.ecole.classe_a)
        .execute(&self.banc.admin)
        .await
        .expect("portée");
        limite
    }

    async fn caisse(&self, nom: &str, devise: &str) -> Uuid {
        id(&self
            .creer(CAISSES, json!({ "name": nom, "currency": devise }))
            .await)
    }

    pub async fn ouvrir(&self, caisse: Uuid, solde: i64) -> Uuid {
        id(&self
            .creer(
                &format!("{SESSIONS}/open"),
                json!({ "cash_register_id": caisse, "opening_balance_minor": solde }),
            )
            .await)
    }

    /// Écriture d'un compte qui a confirmé son identité.
    pub async fn poster(&self, chemin: &str, compte: &Compte, corps: Value) -> (StatusCode, Value) {
        let confirmation = self.banc.confirmation(compte);
        self.banc
            .appeler_avec(
                "POST",
                chemin,
                compte,
                Some(corps),
                &[("X-Step-Up-Token", &confirmation)],
            )
            .await
    }

    pub async fn lire(&self, chemin: &str, compte: &Compte) -> (StatusCode, Value) {
        self.banc.appeler("GET", chemin, compte, None).await
    }

    /// Création attendue par le comptable.
    pub async fn creer(&self, chemin: &str, corps: Value) -> Value {
        let (statut, reponse) = self.poster(chemin, &self.comptable, corps).await;
        assert_eq!(statut, StatusCode::CREATED, "{chemin} : {reponse}");
        reponse
    }

    /// Écriture idempotente avec une clé neuve.
    pub async fn poster_cle(
        &self,
        chemin: &str,
        compte: &Compte,
        corps: Value,
    ) -> (StatusCode, Value) {
        self.poster_avec(chemin, compte, corps, &Uuid::now_v7().to_string())
            .await
    }

    pub async fn poster_avec(
        &self,
        chemin: &str,
        compte: &Compte,
        corps: Value,
        cle: &str,
    ) -> (StatusCode, Value) {
        self.banc
            .appeler_avec(
                "POST",
                chemin,
                compte,
                Some(corps),
                &[
                    ("Idempotency-Key", cle),
                    ("X-Step-Up-Token", &self.banc.confirmation(compte)),
                ],
            )
            .await
    }

    pub async fn taux(&self, valeur: &str) -> Uuid {
        let taux = Uuid::now_v7();
        sqlx::query(
            "INSERT INTO exchange_rates
                 (id, tenant_id, from_currency, to_currency, rate, effective_at, source, status,
                  entered_by, validated_by, validated_at)
             VALUES ($1, $2, 'USD', 'CDF', $3::numeric, clock_timestamp(), 'Banque centrale',
                     'validated', $4, $4, now())",
        )
        .bind(taux)
        .bind(self.banc.tenant)
        .bind(valeur)
        .bind(self.banc.directeur.user_id)
        .execute(&self.banc.admin)
        .await
        .expect("taux");
        taux
    }

    /// Facture émise de `eleves_a[rang]`, en deux échéances : la première déjà
    /// passée, la seconde à venir.
    pub async fn facture(&self, rang: usize, devise: &str, total: i64) -> Uuid {
        let eleve = &self.ecole.eleves_a[rang];
        let facture = Uuid::now_v7();
        let admin = &self.banc.admin;
        sqlx::query(
            "INSERT INTO invoices (id, tenant_id, academic_year_id, student_id, enrollment_id,
                                   currency, subtotal_minor, total_minor, created_by)
             VALUES ($1, $2, $3, $4, $5, $6, $7, $7, $8)",
        )
        .bind(facture)
        .bind(self.banc.tenant)
        .bind(self.ecole.annee)
        .bind(eleve.id)
        .bind(eleve.inscription)
        .bind(devise)
        .bind(total)
        .bind(self.comptable.user_id)
        .execute(admin)
        .await
        .expect("facture");
        sqlx::query(
            "INSERT INTO invoice_lines
                 (id, tenant_id, invoice_id, description, unit_amount_minor, total_minor)
             VALUES (gen_random_uuid(), $1, $2, 'Minerval', $3, $3)",
        )
        .bind(self.banc.tenant)
        .bind(facture)
        .bind(total)
        .execute(admin)
        .await
        .expect("ligne");
        let premiere = total / 2;
        for (rang, montant, jours) in [(1, premiere, -10), (2, total - premiere, 60)] {
            sqlx::query(
                "INSERT INTO invoice_installments
                     (id, tenant_id, invoice_id, sequence, label, due_date, amount_minor)
                 VALUES (gen_random_uuid(), $1, $2, $3, 'Tranche ' || $3, current_date + $4, $5)",
            )
            .bind(self.banc.tenant)
            .bind(facture)
            .bind(rang)
            .bind(jours)
            .bind(montant)
            .execute(admin)
            .await
            .expect("échéance");
        }
        sqlx::query(
            "UPDATE invoices SET status = 'issued', issue_date = current_date,
                    due_date = current_date + 60, issued_by = created_by,
                    number = 'FAC-' || left(replace(id::text, '-', ''), 12) || right(id::text, 4)
             WHERE tenant_id = $1 AND id = $2",
        )
        .bind(self.banc.tenant)
        .bind(facture)
        .execute(admin)
        .await
        .expect("émission");
        facture
    }

    /// `(payé, solde, statut)` d'une facture.
    pub async fn etat_facture(&self, facture: Uuid) -> (i64, i64, String) {
        sqlx::query_as(
            "SELECT paid_minor, balance_minor, status FROM invoices WHERE tenant_id = $1 AND id = $2",
        )
        .bind(self.banc.tenant)
        .bind(facture)
        .fetch_one(&self.banc.admin)
        .await
        .expect("facture")
    }

    /// Corps d'un paiement en espèces de `eleves_a[0]`.
    pub fn especes(&self, montant: i64, devise: &str, parts: &[(Uuid, i64)]) -> Value {
        json!({
            "student_id": self.ecole.eleves_a[0].id,
            "amount_minor": montant,
            "currency": devise,
            "payment_method_id": self.especes,
            "cash_register_id": if devise == "USD" { self.caisse_usd } else { self.caisse_cdf },
            "payer_name": "Irène Kabila",
            "allocations": parts.iter().map(|(facture, part)| json!({
                "invoice_id": facture, "amount_invoice_minor": part,
            })).collect::<Vec<_>>(),
        })
    }

    pub async fn encaisser(&self, corps: Value) -> Value {
        let (statut, paiement) = self.poster_cle(PAIEMENTS, &self.comptable, corps).await;
        assert_eq!(statut, StatusCode::CREATED, "{paiement}");
        paiement
    }

    pub async fn compter(&self, sql: &'static str) -> i64 {
        sqlx::query_scalar(sql)
            .bind(self.banc.tenant)
            .fetch_one(&self.banc.admin)
            .await
            .expect("comptage")
    }

    /// Équilibre exact de chaque paiement validé : montant = affectations
    /// actives + crédit restant + remboursements versés.
    pub async fn verifier_equilibre(&self) {
        let ecarts: Vec<(String, i64)> = sqlx::query_as(
            "SELECT p.number, (p.amount_minor
                 - coalesce((SELECT sum(a.amount_payment_minor) FROM payment_allocations a
                              WHERE a.tenant_id = p.tenant_id AND a.payment_id = p.id
                                AND a.reversed_at IS NULL), 0)
                 - coalesce((SELECT sum(c.remaining_minor) FROM student_credits c
                              WHERE c.tenant_id = p.tenant_id AND c.source_payment_id = p.id), 0)
                 - coalesce((SELECT sum(r.amount_minor) FROM refunds r
                              WHERE r.tenant_id = p.tenant_id AND r.payment_id = p.id
                                AND r.status = 'paid'), 0))::bigint
             FROM payments p WHERE p.tenant_id = $1 AND p.status = 'validated'",
        )
        .bind(self.banc.tenant)
        .fetch_all(&self.banc.admin)
        .await
        .expect("équilibre");
        for (numero, ecart) in ecarts {
            assert_eq!(ecart, 0, "paiement {numero} déséquilibré");
        }
        let factures: i64 = self
            .compter(
                "SELECT count(*) FROM invoices i WHERE i.tenant_id = $1 AND i.paid_minor <> coalesce(
                    (SELECT sum(a.amount_invoice_minor) FROM payment_allocations a
                      WHERE a.tenant_id = i.tenant_id AND a.invoice_id = i.id
                        AND a.reversed_at IS NULL), 0)",
            )
            .await;
        assert_eq!(
            factures, 0,
            "facture dont le payé ne vient pas de ses affectations"
        );
    }
}

/// Vérifie un refus et son code stable.
pub fn refuse((statut, corps): (StatusCode, Value), attendu: StatusCode, code: &str) -> Value {
    assert_eq!(
        (statut, corps["code"].as_str()),
        (attendu, Some(code)),
        "{corps}"
    );
    corps
}
