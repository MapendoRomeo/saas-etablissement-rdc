//! Tests d'intégration du module finance : taux, frais, remises, factures et
//! soldes. Exigent PostgreSQL (`DATABASE_URL`, rôle propriétaire).

use axum::http::StatusCode;
use chrono::{DateTime, Days, NaiveDate, Utc};
use serde_json::{Value, json};
use socle::banc::{Banc, Compte, Ecole};
use uuid::Uuid;

#[path = "api/annee_close.rs"]
mod annee_close;
#[path = "api/avoirs.rs"]
mod avoirs;
#[path = "api/echeanciers.rs"]
mod echeanciers;
#[path = "api/frais.rs"]
mod frais;
#[path = "api/impayes.rs"]
mod impayes;
#[path = "api/reglages.rs"]
mod reglages;
#[path = "api/relances.rs"]
mod relances;
#[path = "api/remises.rs"]
mod remises;
#[path = "api/retards.rs"]
mod retards;

const TAUX: &str = "/api/v1/finance/exchange-rates";
const FRAIS: &str = "/api/v1/finance/fees";
const REMISES: &str = "/api/v1/finance/discounts";
const FACTURES: &str = "/api/v1/finance/invoices";
const LOT: &str = "/api/v1/finance/invoices/batch";
const APERCU: &str = "/api/v1/finance/invoices/batch/preview";
const SOLDES: &str = "/api/v1/finance/balances";

struct Contexte {
    banc: Banc,
    ecole: Ecole,
    comptable: Compte,
    jour: NaiveDate,
}

/// L'année du jeu scolaire est recentrée sur aujourd'hui : les tests ne
/// dépendent pas de la date d'exécution.
async fn contexte() -> Contexte {
    let banc = Banc::nouveau(module_finance::routes()).await;
    let ecole = banc.ecole().await;
    let comptable = banc.compte("COMPTABLE").await;
    let jour: NaiveDate = sqlx::query_scalar(
        "UPDATE academic_years SET start_date = d.jour - 100, end_date = d.jour + 200
         FROM (SELECT (now() AT TIME ZONE 'Africa/Kinshasa')::date AS jour) d
         WHERE tenant_id = $1 AND id = $2 RETURNING d.jour",
    )
    .bind(banc.tenant)
    .bind(ecole.annee)
    .fetch_one(&banc.admin)
    .await
    .expect("année recentrée");
    Contexte {
        banc,
        ecole,
        comptable,
        jour,
    }
}

impl Contexte {
    /// Écriture d'un compte qui a confirmé son identité.
    async fn poster(&self, chemin: &str, compte: &Compte, corps: Value) -> (StatusCode, Value) {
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

    async fn lire(&self, chemin: &str, compte: &Compte) -> (StatusCode, Value) {
        self.banc.appeler("GET", chemin, compte, None).await
    }

    /// Écriture idempotente avec une clé neuve.
    async fn facturer(&self, chemin: &str, corps: Value) -> (StatusCode, Value) {
        self.facturer_avec(chemin, corps, &Uuid::now_v7().to_string())
            .await
    }

    async fn facturer_avec(&self, chemin: &str, corps: Value, cle: &str) -> (StatusCode, Value) {
        self.banc
            .appeler_avec(
                "POST",
                chemin,
                &self.comptable,
                Some(corps),
                &[("Idempotency-Key", cle)],
            )
            .await
    }

    /// Comptable dont le rôle est limité à la classe B.
    async fn comptable_limite(&self) -> Compte {
        let limite = self.banc.compte("COMPTABLE").await;
        sqlx::query(
            "INSERT INTO membership_role_scopes (id, tenant_id, assignment_id, scope_type, scope_id)
             SELECT gen_random_uuid(), tenant_id, id, 'class', $2
             FROM membership_role_assignments WHERE membership_id = $1",
        )
        .bind(limite.membership_id)
        .bind(self.ecole.classe_b)
        .execute(&self.banc.admin)
        .await
        .expect("portée");
        limite
    }

    /// Donne un rôle personnalisé, pour une classe ou pour toute l'école.
    async fn donner_role(&self, compte: &Compte, permissions: &[&str], classe: Option<Uuid>) {
        sqlx::query(
            "WITH role AS (
                 INSERT INTO custom_roles
                     (id, tenant_id, code, name, description, created_by, updated_by)
                 VALUES ($1, $2, 'R' || upper(replace($1::text, '-', '')), 'Essai', 'Essai', $3,
                         $3)),
             droits AS (
                 INSERT INTO custom_role_permissions (id, tenant_id, role_id, permission_code)
                 SELECT gen_random_uuid(), $2, $1, unnest($4::text[])),
             attribution AS (
                 INSERT INTO membership_role_assignments
                     (id, tenant_id, membership_id, role_kind, custom_role_id, assigned_by)
                 VALUES ($5, $2, $6, 'custom', $1, $3))
             INSERT INTO membership_role_scopes (id, tenant_id, assignment_id, scope_type, scope_id)
             SELECT gen_random_uuid(), $2, $5, 'class', classe FROM unnest($7::uuid[]) classe",
        )
        .bind(Uuid::now_v7())
        .bind(self.banc.tenant)
        .bind(self.banc.directeur.user_id)
        .bind(permissions)
        .bind(Uuid::now_v7())
        .bind(compte.membership_id)
        .bind(classe.into_iter().collect::<Vec<_>>())
        .execute(&self.banc.admin)
        .await
        .expect("rôle personnalisé");
    }

    fn dans(&self, jours: i64) -> NaiveDate {
        let ecart = Days::new(jours.unsigned_abs());
        if jours < 0 {
            self.jour - ecart
        } else {
            self.jour + ecart
        }
    }

    fn saisie_frais(&self, code: &str, devise: &str, tranches: &[(i64, i64)]) -> Value {
        json!({
            "code": code, "name": format!("Frais {code}"), "fee_type": "tuition",
            "amount_minor": tranches.iter().map(|(_, montant)| montant).sum::<i64>(),
            "currency": devise,
            "installments": tranches.iter().enumerate().map(|(rang, (jours, montant))| json!({
                "label": format!("Tranche {}", rang + 1),
                "due_date": self.dans(*jours), "amount_minor": montant,
            })).collect::<Vec<_>>(),
        })
    }

    async fn creer_frais(&self, saisie: Value) -> Value {
        let (statut, frais) = self.poster(FRAIS, &self.comptable, saisie).await;
        assert_eq!(statut, StatusCode::CREATED, "{frais}");
        frais
    }

    async fn frais_simple(&self, code: &str, devise: &str, montant: i64) -> Value {
        self.creer_frais(self.saisie_frais(code, devise, &[(30, montant)]))
            .await
    }

    /// Remise demandée par le comptable et approuvée par le propriétaire.
    async fn remise_approuvee(&self, mut saisie: Value) -> Value {
        saisie["reason"] = json!("Fratrie de trois enfants");
        let (statut, remise) = self.poster(REMISES, &self.comptable, saisie).await;
        assert_eq!(statut, StatusCode::CREATED, "{remise}");
        let chemin = format!("{REMISES}/{}/approve", id(&remise));
        let (statut, remise) = self.poster(&chemin, &self.banc.directeur, json!({})).await;
        assert_eq!(statut, StatusCode::OK, "{remise}");
        remise
    }

    async fn facture_emise(&self, eleve: Uuid) -> Value {
        let (statut, facture) = self
            .facturer(FACTURES, json!({ "student_id": eleve, "issue": true }))
            .await;
        assert_eq!(statut, StatusCode::CREATED, "{facture}");
        facture
    }

    /// Encaissement écrit comme le ferait la caisse : paiement, affectation,
    /// puis recalcul en base.
    async fn encaisser(&self, facture: &Value, montant: i64) {
        let (tenant, admin) = (self.banc.tenant, &self.banc.admin);
        let mode = Uuid::now_v7();
        sqlx::query(
            "INSERT INTO payment_methods (id, tenant_id, code, name, kind)
             VALUES ($1, $2, $3, 'Espèces', 'cash')",
        )
        .bind(mode)
        .bind(tenant)
        .bind(mode.to_string())
        .execute(admin)
        .await
        .expect("mode de paiement");
        let paiement = Uuid::now_v7();
        sqlx::query(
            "INSERT INTO payments
                 (id, tenant_id, academic_year_id, number, student_id, payer_name, amount_minor,
                  currency, payment_method_id, base_currency, base_amount_minor, cashier_user_id)
             VALUES ($1, $2, $3, $4, $5, 'Irène Kabila', $6, $7, $8, $7, $6, $9)",
        )
        .bind(paiement)
        .bind(tenant)
        .bind(self.ecole.annee)
        .bind(paiement.to_string())
        .bind(uuid(&facture["student"]["id"]))
        .bind(montant)
        .bind(facture["currency"].as_str())
        .bind(mode)
        .bind(self.comptable.user_id)
        .execute(admin)
        .await
        .expect("paiement");
        sqlx::query(
            "INSERT INTO payment_allocations
                 (id, tenant_id, payment_id, invoice_id, amount_payment_minor,
                  amount_invoice_minor, amount_base_minor)
             VALUES ($1, $2, $3, $4, $5, $5, $5)",
        )
        .bind(Uuid::now_v7())
        .bind(tenant)
        .bind(paiement)
        .bind(id(facture))
        .bind(montant)
        .execute(admin)
        .await
        .expect("affectation");
        sqlx::query("SELECT finance_recalculer_facture($1, $2)")
            .bind(tenant)
            .bind(id(facture))
            .execute(admin)
            .await
            .expect("recalcul");
    }

    /// Facture émise il y a deux mois, première tranche échue. L'émission passe
    /// par la base : l'API date toujours une facture du jour.
    async fn facture_ancienne(&self, eleve: Uuid) -> Value {
        let (statut, brouillon) = self
            .facturer(FACTURES, json!({ "student_id": eleve }))
            .await;
        assert_eq!(statut, StatusCode::CREATED, "{brouillon}");
        sqlx::query(
            "UPDATE invoice_installments SET due_date = $3
              WHERE tenant_id = $1 AND invoice_id = $2 AND sequence = 1",
        )
        .bind(self.banc.tenant)
        .bind(id(&brouillon))
        .bind(self.dans(-10))
        .execute(&self.banc.admin)
        .await
        .expect("échéance passée");
        sqlx::query(
            "UPDATE invoices SET status = 'issued', number = $3, issue_date = $4, issued_by = $5
              WHERE tenant_id = $1 AND id = $2",
        )
        .bind(self.banc.tenant)
        .bind(id(&brouillon))
        .bind(format!("ANC-{}", id(&brouillon)))
        .bind(self.dans(-60))
        .bind(self.comptable.user_id)
        .execute(&self.banc.admin)
        .await
        .expect("émission antérieure");
        brouillon
    }
}

fn uuid(valeur: &Value) -> Uuid {
    valeur
        .as_str()
        .and_then(|texte| texte.parse().ok())
        .unwrap_or_else(|| panic!("identifiant attendu : {valeur}"))
}

fn id(ressource: &Value) -> Uuid {
    uuid(&ressource["id"])
}

fn somme(liste: &Value, champ: &str) -> i64 {
    liste
        .as_array()
        .expect("tableau")
        .iter()
        .map(|element| element[champ].as_i64().expect("montant"))
        .sum()
}

fn taille(liste: &Value) -> usize {
    liste.as_array().expect("tableau").len()
}

/// Une facture est équilibrée : lignes, remises et échéances égalent le total.
fn verifier_equilibre(facture: &Value) {
    let total = facture["total_minor"].as_i64().expect("total");
    assert_eq!(somme(&facture["lines"], "total_minor"), total, "{facture}");
    assert_eq!(
        somme(&facture["installments"], "amount_minor"),
        total,
        "{facture}"
    );
    assert_eq!(
        somme(&facture["lines"], "discount_minor"),
        facture["discount_minor"].as_i64().expect("remise"),
        "{facture}"
    );
    assert_eq!(
        facture["subtotal_minor"].as_i64().expect("brut")
            - facture["discount_minor"].as_i64().expect("remise"),
        total
    );
}

// --- Taux de change -------------------------------------------------------

#[tokio::test]
#[ignore = "PostgreSQL requis"]
async fn un_taux_est_saisi_corrige_valide_puis_ne_change_plus() {
    let c = contexte().await;
    let (statut, vide) = c
        .lire(&format!("{TAUX}/current?from=USD&to=CDF"), &c.comptable)
        .await;
    assert_eq!((statut, &vide["rate"]), (StatusCode::OK, &Value::Null));

    let effet = Utc::now() - chrono::TimeDelta::hours(2);
    let saisie =
        |taux: &str| json!({ "rate": taux, "source": "Banque centrale", "effective_at": effet });
    let (statut, taux) = c.poster(TAUX, &c.comptable, saisie("28500")).await;
    assert_eq!(statut, StatusCode::CREATED, "{taux}");
    assert_eq!(
        (&taux["status"], &taux["from_currency"]),
        (&json!("draft"), &json!("USD"))
    );
    let chemin = format!("{TAUX}/{}", id(&taux));
    let (statut, refus) = c.poster(TAUX, &c.comptable, saisie("2850")).await;
    assert_eq!(
        (statut, &refus["code"]),
        (StatusCode::CONFLICT, &json!("RATE_ALREADY_ENTERED"))
    );

    // Une faute de frappe se corrige tant que le taux n'est pas validé, et deux
    // personnes ne s'écrasent pas.
    let corriger = |taux: &str, version: i64| {
        let mut corps = saisie(taux);
        corps["version"] = json!(version);
        corps
    };
    let (statut, corrige) = c
        .banc
        .appeler("PUT", &chemin, &c.comptable, Some(corriger("2850.5", 1)))
        .await;
    assert_eq!((statut, &corrige["version"]), (StatusCode::OK, &json!(2)));
    let (statut, refus) = c
        .banc
        .appeler("PUT", &chemin, &c.comptable, Some(corriger("9", 1)))
        .await;
    assert_eq!(
        (statut, &refus["code"]),
        (StatusCode::CONFLICT, &json!("VERSION_CONFLICT"))
    );
    let (_, courant) = c.lire(&format!("{TAUX}/current"), &c.comptable).await;
    assert_eq!(
        courant["rate"],
        Value::Null,
        "un brouillon n'est jamais en vigueur"
    );

    let (statut, valide) = c
        .poster(&format!("{chemin}/validate"), &c.comptable, json!({}))
        .await;
    assert_eq!(statut, StatusCode::OK, "{valide}");
    assert_eq!(
        (&valide["status"], &valide["is_current"]),
        (&json!("validated"), &json!(true))
    );
    let (_, courant) = c.lire(&format!("{TAUX}/current"), &c.comptable).await;
    assert_eq!(courant["id"], taux["id"]);
    assert!(
        courant["rate"]
            .as_str()
            .expect("taux")
            .starts_with("2850.5")
    );

    let (statut, refus) = c
        .banc
        .appeler("PUT", &chemin, &c.comptable, Some(saisie("9")))
        .await;
    assert_eq!(
        (statut, &refus["code"]),
        (StatusCode::CONFLICT, &json!("RATE_VALIDATED"))
    );
    let (statut, _) = c
        .poster(&format!("{chemin}/validate"), &c.comptable, json!({}))
        .await;
    assert_eq!(statut, StatusCode::CONFLICT);
    // Même en écrivant directement en base, un taux validé est immuable.
    let force = sqlx::query("UPDATE exchange_rates SET rate = 1 WHERE tenant_id = $1 AND id = $2")
        .bind(c.banc.tenant)
        .bind(id(&taux))
        .execute(&c.banc.admin)
        .await;
    assert!(force.is_err());
    assert_eq!(c.banc.audits("exchange_rate.entered").await, 2);
    assert_eq!(c.banc.audits("exchange_rate.validated").await, 1);
}

#[tokio::test]
#[ignore = "PostgreSQL requis"]
async fn le_taux_courant_est_le_dernier_valide_dont_la_date_d_effet_est_passee() {
    let c = contexte().await;
    for (heures, taux) in [(-48, "2700"), (-24, "2800"), (24, "9999")] {
        let effet: DateTime<Utc> = Utc::now() + chrono::TimeDelta::hours(heures);
        let corps = json!({ "rate": taux, "source": "Direction", "effective_at": effet });
        let (_, cree) = c.poster(TAUX, &c.comptable, corps).await;
        c.poster(
            &format!("{TAUX}/{}/validate", id(&cree)),
            &c.comptable,
            json!({}),
        )
        .await;
    }
    let (_, courant) = c.lire(&format!("{TAUX}/current"), &c.ecole.parent).await;
    assert!(courant["rate"].as_str().expect("taux").starts_with("2800"));
    assert_eq!(
        courant["validated_by"],
        Value::Null,
        "une famille ne voit pas l'auteur"
    );
    let (_, liste) = c.lire(TAUX, &c.comptable).await;
    assert_eq!(liste["total"], 3);
    assert_eq!(
        liste["items"]
            .as_array()
            .expect("liste")
            .iter()
            .filter(|t| t["is_current"] == true)
            .count(),
        1
    );

    let (statut, refus) = c
        .poster(
            TAUX,
            &c.comptable,
            json!({ "rate": "-1", "source": "", "to_currency": "USD" }),
        )
        .await;
    assert_eq!(statut, StatusCode::UNPROCESSABLE_ENTITY);
    assert_eq!(taille(&refus["details"]), 3, "{refus}");
    for compte in [&c.ecole.parent, &c.ecole.enseignant] {
        let (statut, _) = c
            .poster(TAUX, compte, json!({ "rate": "1", "source": "x" }))
            .await;
        assert!(matches!(
            statut,
            StatusCode::FORBIDDEN | StatusCode::UNPROCESSABLE_ENTITY
        ));
        let (statut, _) = c
            .poster(TAUX, compte, json!({ "rate": "2800", "source": "Marché" }))
            .await;
        assert_eq!(statut, StatusCode::FORBIDDEN);
    }
}

// --- Frais ----------------------------------------------------------------

#[tokio::test]
#[ignore = "PostgreSQL requis"]
async fn un_frais_se_cree_se_modifie_et_s_archive() {
    let c = contexte().await;
    let mut saisie = c.saisie_frais("minerval", "USD", &[(60, 4_000), (10, 6_001)]);
    saisie["applicabilities"] =
        json!([{ "grade_id": c.ecole.grade, "section_id": c.ecole.section }]);
    let frais = c.creer_frais(saisie.clone()).await;
    assert_eq!(frais["code"], "MINERVAL");
    assert_eq!(
        frais["applicabilities"][0]["grade"]["name"],
        "1re année secondaire"
    );
    // Les échéances sont rangées par date, quel que soit l'ordre de saisie.
    assert_eq!(frais["installments"][0]["amount_minor"], 6_001);
    assert_eq!(
        (&frais["used_by_invoices"], &frais["mandatory"]),
        (&json!(0), &json!(true))
    );

    let (statut, refus) = c.poster(FRAIS, &c.comptable, saisie.clone()).await;
    assert_eq!(
        (statut, &refus["code"]),
        (StatusCode::CONFLICT, &json!("FEE_CODE_EXISTS"))
    );

    let chemin = format!("{FRAIS}/{}", id(&frais));
    saisie["name"] = json!("Minerval annuel");
    saisie["version"] = json!(1);
    saisie["applicabilities"] = json!([]);
    let (statut, modifie) = c
        .banc
        .appeler("PUT", &chemin, &c.comptable, Some(saisie.clone()))
        .await;
    assert_eq!(statut, StatusCode::OK, "{modifie}");
    assert_eq!(
        (&modifie["name"], &modifie["version"]),
        (&json!("Minerval annuel"), &json!(2))
    );
    assert_eq!(taille(&modifie["applicabilities"]), 0);
    let (statut, refus) = c
        .banc
        .appeler("PUT", &chemin, &c.comptable, Some(saisie.clone()))
        .await;
    assert_eq!(
        (statut, &refus["code"]),
        (StatusCode::CONFLICT, &json!("VERSION_CONFLICT"))
    );

    let (statut, archive) = c
        .poster(&format!("{chemin}/archive"), &c.comptable, json!({}))
        .await;
    assert_eq!(
        (statut, &archive["active"]),
        (StatusCode::OK, &json!(false))
    );
    let (statut, _) = c
        .poster(&format!("{chemin}/archive"), &c.comptable, json!({}))
        .await;
    assert_eq!(statut, StatusCode::CONFLICT);
    let (_, actifs) = c.lire(&format!("{FRAIS}?active=true"), &c.comptable).await;
    assert_eq!(taille(&actifs["items"]), 0);
    let (_, tous) = c.lire(FRAIS, &c.comptable).await;
    assert_eq!(taille(&tous["items"]), 1);
    let (_, famille) = c.lire(FRAIS, &c.ecole.parent).await;
    assert_eq!(
        taille(&famille["items"]),
        0,
        "une famille ne voit que la grille en vigueur"
    );
    for (action, attendu) in [("fee.created", 1), ("fee.updated", 1), ("fee.archived", 1)] {
        assert_eq!(c.banc.audits(action).await, attendu, "{action}");
    }
}

#[tokio::test]
#[ignore = "PostgreSQL requis"]
async fn un_frais_incoherent_est_refuse_avec_toutes_ses_erreurs() {
    let c = contexte().await;
    let (_, etranger) = c.banc.autre_etablissement().await;
    let mut saisie = c.saisie_frais("EX", "USD", &[(10, 500), (10, 400)]);
    saisie["amount_minor"] = json!(1_000);
    saisie["fee_type"] = json!("cadeau");
    let (statut, refus) = c.poster(FRAIS, &c.comptable, saisie).await;
    assert_eq!(
        (statut, &refus["code"]),
        (StatusCode::UNPROCESSABLE_ENTITY, &json!("VALIDATION_ERROR"))
    );
    // Type inconnu, dates en double, somme différente du montant.
    assert_eq!(taille(&refus["details"]), 3, "{refus}");

    let mut saisie = c.saisie_frais("EX", "USD", &[(10, 500)]);
    saisie["applicabilities"] = json!([{ "grade_id": Uuid::now_v7() }, {}]);
    let (statut, _) = c.poster(FRAIS, &c.comptable, saisie.clone()).await;
    assert_eq!(statut, StatusCode::UNPROCESSABLE_ENTITY);
    saisie["applicabilities"] = json!([{ "grade_id": Uuid::now_v7() }]);
    let (_, refus) = c.poster(FRAIS, &c.comptable, saisie).await;
    assert_eq!(refus["details"][0], "applicabilities : grade introuvable.");

    let frais = c.frais_simple("EX", "USD", 500).await;
    let chemin = format!("{FRAIS}/{}/archive", id(&frais));
    let (statut, _) = c.poster(&chemin, &etranger, json!({})).await;
    assert_eq!(statut, StatusCode::NOT_FOUND);
    let (statut, _) = c.poster(&chemin, &c.ecole.parent, json!({})).await;
    assert_eq!(statut, StatusCode::FORBIDDEN);
    let (statut, corps) = c.lire(FRAIS, &etranger).await;
    assert_eq!(
        (statut, &corps["code"]),
        (StatusCode::CONFLICT, &json!("NO_ACTIVE_YEAR"))
    );
    sqlx::query("UPDATE academic_years SET status = 'closed' WHERE tenant_id = $1")
        .bind(c.banc.tenant)
        .execute(&c.banc.admin)
        .await
        .expect("clôture");
    let mut saisie = c.saisie_frais("EY", "USD", &[(10, 500)]);
    saisie["year_id"] = json!(c.ecole.annee);
    let (statut, refus) = c.poster(FRAIS, &c.comptable, saisie).await;
    assert_eq!(
        (statut, &refus["code"]),
        (StatusCode::CONFLICT, &json!("YEAR_CLOSED"))
    );
}

#[tokio::test]
#[ignore = "PostgreSQL requis"]
async fn l_applicabilite_suit_grade_section_categorie_et_campus() {
    let c = contexte().await;
    let (categorie, campus) = (Uuid::now_v7(), Uuid::now_v7());
    let eleve = &c.ecole.eleves_a[0];
    for (sql, nouvel_id) in [
        (
            "INSERT INTO student_categories (id, tenant_id, code, name) VALUES ($1, $2, 'INT', 'Internes')",
            categorie,
        ),
        (
            "INSERT INTO campuses (id, tenant_id, code, name) VALUES ($1, $2, 'GOM', 'Gombe')",
            campus,
        ),
    ] {
        sqlx::query(sql)
            .bind(nouvel_id)
            .bind(c.banc.tenant)
            .execute(&c.banc.admin)
            .await
            .expect("référentiel");
    }
    sqlx::query("UPDATE students SET category_id = $2 WHERE id = $1")
        .bind(eleve.id)
        .bind(categorie)
        .execute(&c.banc.admin)
        .await
        .expect("catégorie");
    sqlx::query("UPDATE classes SET campus_id = $2 WHERE id = $1")
        .bind(c.ecole.classe_b)
        .bind(campus)
        .execute(&c.banc.admin)
        .await
        .expect("campus");
    for (code, criteres) in [
        ("TOUS", json!([])),
        (
            "GRADE",
            json!([{ "grade_id": c.ecole.grade, "section_id": c.ecole.section }]),
        ),
        ("INTERNES", json!([{ "student_category_id": categorie }])),
        ("GOMBE", json!([{ "campus_id": campus }])),
        // Tous les critères d'une ligne doivent correspondre ; une ligne suffit.
        (
            "MIXTE",
            json!([{ "student_category_id": categorie, "campus_id": campus }]),
        ),
    ] {
        let mut saisie = c.saisie_frais(code, "USD", &[(20, 1_000)]);
        saisie["applicabilities"] = criteres;
        c.creer_frais(saisie).await;
    }
    let (statut, apercu) = c
        .poster(APERCU, &c.comptable, json!({ "grade_id": c.ecole.grade }))
        .await;
    assert_eq!(statut, StatusCode::OK, "{apercu}");
    let codes = |eleve: Uuid| -> Vec<String> {
        let ligne = apercu["students"]
            .as_array()
            .expect("élèves")
            .iter()
            .find(|ligne| uuid(&ligne["student"]["id"]) == eleve)
            .expect("élève présent")
            .clone();
        let mut codes: Vec<String> = ligne["invoices"][0]["lines"]
            .as_array()
            .expect("lignes")
            .iter()
            .map(|ligne| {
                ligne["description"]
                    .as_str()
                    .expect("libellé")
                    .replace("Frais ", "")
            })
            .collect();
        codes.sort();
        codes
    };
    assert_eq!(codes(eleve.id), ["GRADE", "INTERNES", "TOUS"]);
    assert_eq!(codes(c.ecole.eleves_a[1].id), ["GRADE", "TOUS"]);
    assert_eq!(codes(c.ecole.eleves_b[0].id), ["GOMBE", "GRADE", "TOUS"]);
    assert_eq!(apercu["student_count"], 6);
}

// --- Remises --------------------------------------------------------------

#[tokio::test]
#[ignore = "PostgreSQL requis"]
async fn une_remise_est_decidee_par_une_autre_personne() {
    let c = contexte().await;
    let eleve = c.ecole.eleves_a[0].id;
    let saisie = json!({
        "student_id": eleve, "discount_type": "percentage", "percentage": "25", "reason": "Orphelin de père",
    });
    let (statut, remise) = c.poster(REMISES, &c.comptable, saisie.clone()).await;
    assert_eq!(statut, StatusCode::CREATED, "{remise}");
    assert_eq!(
        (&remise["status"], &remise["fee"]),
        (&json!("pending"), &Value::Null)
    );
    let chemin = format!("{REMISES}/{}", id(&remise));
    let (statut, refus) = c
        .poster(&format!("{chemin}/approve"), &c.comptable, json!({}))
        .await;
    assert_eq!(
        (statut, &refus["code"]),
        (
            StatusCode::UNPROCESSABLE_ENTITY,
            &json!("SELF_APPROVAL_FORBIDDEN")
        )
    );
    let force = sqlx::query(
        "UPDATE discounts SET status = 'approved', decided_by = requested_by WHERE id = $1",
    )
    .bind(id(&remise))
    .execute(&c.banc.admin)
    .await;
    assert!(
        force.is_err(),
        "la séparation des tâches est aussi garantie en base"
    );

    // La famille ne voit que les décisions.
    let (_, famille) = c.lire(REMISES, &c.ecole.parent).await;
    assert_eq!(famille["total"], 0);
    let (statut, approuvee) = c
        .poster(&format!("{chemin}/approve"), &c.banc.directeur, json!({}))
        .await;
    assert_eq!(
        (statut, &approuvee["status"]),
        (StatusCode::OK, &json!("approved"))
    );
    let (_, famille) = c.lire(REMISES, &c.ecole.parent).await;
    assert_eq!(
        (&famille["total"], &famille["items"][0]["requested_by"]),
        (&json!(1), &Value::Null)
    );
    let (statut, _) = c
        .poster(&format!("{chemin}/reject"), &c.banc.directeur, json!({}))
        .await;
    assert_eq!(statut, StatusCode::CONFLICT);

    let autre = c.banc.compte("COMPTABLE").await;
    let (_, seconde) = c.poster(REMISES, &c.comptable, saisie).await;
    let (statut, refusee) = c
        .poster(
            &format!("{REMISES}/{}/reject", id(&seconde)),
            &autre,
            json!({}),
        )
        .await;
    assert_eq!(
        (statut, &refusee["status"]),
        (StatusCode::OK, &json!("rejected"))
    );
    for (action, attendu) in [
        ("discount.requested", 2),
        ("discount.approved", 1),
        ("discount.rejected", 1),
    ] {
        assert_eq!(c.banc.audits(action).await, attendu, "{action}");
    }
    let avis: i64 = sqlx::query_scalar(
        "SELECT count(*) FROM notifications WHERE tenant_id = $1 AND recipient_user_id = $2
            AND notification_type = 'discount.decided'",
    )
    .bind(c.banc.tenant)
    .bind(c.comptable.user_id)
    .fetch_one(&c.banc.admin)
    .await
    .expect("avis");
    assert_eq!(avis, 2);
}

#[tokio::test]
#[ignore = "PostgreSQL requis"]
async fn une_remise_invalide_ou_hors_perimetre_est_refusee() {
    let c = contexte().await;
    let frais = c.frais_simple("CDF", "CDF", 50_000).await;
    let eleve = c.ecole.eleves_a[0].id;
    for (saisie, detail) in [
        (
            json!({ "discount_type": "percentage", "percentage": "100.01" }),
            "percentage",
        ),
        (
            json!({ "discount_type": "percentage", "percentage": 0 }),
            "percentage",
        ),
        (
            json!({ "discount_type": "fixed", "amount_minor": 10 }),
            "currency",
        ),
        (
            json!({ "discount_type": "fixed", "amount_minor": 10, "currency": "USD", "fee_id": id(&frais) }),
            "currency",
        ),
        (
            json!({ "discount_type": "fixed", "amount_minor": 50_001, "currency": "CDF", "fee_id": id(&frais) }),
            "amount_minor",
        ),
        (
            json!({ "discount_type": "percentage", "percentage": 10, "fee_id": Uuid::now_v7() }),
            "fee_id",
        ),
    ] {
        let mut saisie = saisie;
        saisie["student_id"] = json!(eleve);
        saisie["reason"] = json!("Motif valable");
        let (statut, refus) = c.poster(REMISES, &c.comptable, saisie).await;
        assert_eq!(statut, StatusCode::UNPROCESSABLE_ENTITY, "{refus}");
        assert!(
            refus["details"][0]
                .as_str()
                .expect("détail")
                .starts_with(detail),
            "{refus}"
        );
    }
    let saisie = |eleve: Uuid| {
        json!({
            "student_id": eleve, "discount_type": "percentage", "percentage": 10, "reason": "Motif valable",
        })
    };
    let (statut, _) = c
        .poster(REMISES, &c.comptable, saisie(Uuid::now_v7()))
        .await;
    assert_eq!(statut, StatusCode::NOT_FOUND);
    for compte in [&c.ecole.parent, &c.ecole.enseignant] {
        let (statut, _) = c.poster(REMISES, compte, saisie(eleve)).await;
        assert_eq!(statut, StatusCode::FORBIDDEN);
    }
    let (_, etranger) = c.banc.autre_etablissement().await;
    let (_, remise) = c.poster(REMISES, &c.comptable, saisie(eleve)).await;
    let (statut, _) = c
        .poster(
            &format!("{REMISES}/{}/approve", id(&remise)),
            &etranger,
            json!({}),
        )
        .await;
    assert_eq!(statut, StatusCode::NOT_FOUND);
}

#[tokio::test]
#[ignore = "PostgreSQL requis"]
async fn une_remise_ne_touche_que_les_factures_suivantes_et_reste_exacte() {
    let c = contexte().await;
    let eleve = c.ecole.eleves_a[0].id;
    // Valeurs choisies pour tomber mal : tiers, demi-centimes, tranches inégales.
    c.creer_frais(c.saisie_frais("A", "USD", &[(10, 3_333), (40, 3_333), (70, 3_334)]))
        .await;
    c.creer_frais(c.saisie_frais("B", "USD", &[(10, 777), (55, 1)]))
        .await;
    let avant = c.facture_emise(eleve).await;
    assert_eq!(
        (&avant["discount_minor"], &avant["total_minor"]),
        (&json!(0), &json!(10_778))
    );

    c.remise_approuvee(
        json!({ "student_id": eleve, "discount_type": "percentage", "percentage": "33.33" }),
    )
    .await;
    let fixe = c
        .remise_approuvee(json!({
            "student_id": eleve, "discount_type": "fixed", "amount_minor": 5_000, "currency": "USD",
        }))
        .await;
    let (_, relue) = c
        .lire(&format!("{FACTURES}/{}", id(&avant)), &c.comptable)
        .await;
    assert_eq!(
        relue["discount_minor"], 0,
        "la facture déjà émise ne change pas"
    );

    c.creer_frais(c.saisie_frais("C", "USD", &[(15, 1_001), (45, 1_002), (75, 998)]))
        .await;
    c.creer_frais(c.saisie_frais("D", "USD", &[(15, 667)]))
        .await;
    let suivante = c.facture_emise(eleve).await;
    // 36,68 $ : 33,33 % font 12,2254… → 12,23 $ ; la remise fixe absorbe le reste.
    assert_eq!(suivante["subtotal_minor"], 3_668);
    assert_eq!(
        (&suivante["total_minor"], &suivante["status"]),
        (&json!(0), &json!("paid"))
    );
    verifier_equilibre(&suivante);

    // Reste de la remise fixe : 50,00 − 24,45 = 25,55 $, imputés une seule fois.
    let (_, liste) = c
        .lire(&format!("{REMISES}?student_id={eleve}"), &c.comptable)
        .await;
    let reste = liste["items"]
        .as_array()
        .expect("remises")
        .iter()
        .find(|r| r["id"] == fixe["id"])
        .expect("remise");
    assert_eq!(reste["remaining_minor"], 2_555, "{reste}");
    c.creer_frais(c.saisie_frais("E", "USD", &[(20, 7_001), (50, 3_000)]))
        .await;
    let derniere = c.facture_emise(eleve).await;
    // 100,01 $ − 33,33 $ (33,33 %) − 25,55 $.
    assert_eq!(derniere["total_minor"], 10_001 - 3_333 - 2_555);
    verifier_equilibre(&derniere);
    let trace = &derniere["lines"][0]["discounts"];
    assert_eq!(somme(trace, "amount_minor"), 3_333 + 2_555);

    // Annulée, la facture rend sa part de remise et ses frais à facturer.
    let (statut, _) = c
        .poster(
            &format!("{FACTURES}/{}/void", id(&derniere)),
            &c.comptable,
            json!({ "reason": "Erreur de frais" }),
        )
        .await;
    assert_eq!(statut, StatusCode::OK);
    let refaite = c.facture_emise(eleve).await;
    assert_eq!(refaite["total_minor"], derniere["total_minor"]);
}

// --- Factures -------------------------------------------------------------

#[tokio::test]
#[ignore = "PostgreSQL requis"]
async fn une_facture_passe_du_brouillon_a_l_emission_puis_devient_immuable() {
    let c = contexte().await;
    let eleve = &c.ecole.eleves_a[0];
    c.creer_frais(c.saisie_frais("MIN", "USD", &[(-20, 5_000), (40, 5_001)]))
        .await;
    let (statut, brouillon) = c
        .facturer(FACTURES, json!({ "student_id": eleve.id }))
        .await;
    assert_eq!(statut, StatusCode::CREATED, "{brouillon}");
    assert_eq!(
        (&brouillon["status"], &brouillon["number"]),
        (&json!("draft"), &Value::Null)
    );
    verifier_equilibre(&brouillon);
    let chemin = format!("{FACTURES}/{}", id(&brouillon));
    let (statut, _) = c.lire(&chemin, &c.ecole.parent).await;
    assert_eq!(
        statut,
        StatusCode::NOT_FOUND,
        "une famille ne voit pas un brouillon"
    );

    let (statut, emise) = c
        .poster(&format!("{chemin}/issue"), &c.comptable, json!({}))
        .await;
    assert_eq!(statut, StatusCode::OK, "{emise}");
    let annee = c.jour.format("%Y");
    assert_eq!(emise["number"], format!("FAC-{annee}-00001"));
    assert_eq!(
        (&emise["status"], &emise["overdue"]),
        (&json!("issued"), &json!(false))
    );
    // Une échéance déjà passée devient exigible le jour de l'émission.
    assert_eq!(emise["installments"][0]["due_date"], json!(c.jour));
    assert_eq!(emise["due_date"], json!(c.dans(40)));
    assert_eq!(emise["class"]["id"], json!(c.ecole.classe_a));
    let (statut, _) = c
        .poster(&format!("{chemin}/issue"), &c.comptable, json!({}))
        .await;
    assert_eq!(statut, StatusCode::CONFLICT);

    for sql in [
        "UPDATE invoices SET total_minor = 1, subtotal_minor = 1 WHERE id = $1",
        "UPDATE invoice_lines SET description = 'autre' WHERE invoice_id = $1",
        "DELETE FROM invoice_installments WHERE invoice_id = $1",
        "DELETE FROM invoices WHERE id = $1",
    ] {
        let force = sqlx::query(sql)
            .bind(id(&emise))
            .execute(&c.banc.admin)
            .await;
        assert!(force.is_err(), "{sql}");
    }
    let (statut, vue) = c.lire(&chemin, &c.ecole.parent).await;
    assert_eq!(
        (statut, &vue["total_minor"]),
        (StatusCode::OK, &json!(10_001))
    );
    assert_eq!(vue.get("created_by"), None, "les auteurs restent internes");

    // Le parent est prévenu, sans aucun montant ; l'élève, sans accès aux
    // factures, ne l'est pas.
    let avis: Vec<(Uuid, String, String, String)> = sqlx::query_as(
        "SELECT recipient_user_id, title, body, link FROM notifications
         WHERE tenant_id = $1 AND notification_type = 'invoice.issued'",
    )
    .bind(c.banc.tenant)
    .fetch_all(&c.banc.admin)
    .await
    .expect("avis");
    let [(destinataire, titre, corps, lien)] = avis.as_slice() else {
        panic!("un seul avis attendu : {avis:?}");
    };
    assert_eq!(*destinataire, c.ecole.parent.user_id);
    assert_eq!(*lien, format!("/famille/{}?onglet=paiements", eleve.id));
    assert!(!format!("{titre}{corps}").contains(|x: char| x.is_ascii_digit()));
    assert_eq!(c.banc.audits("invoice.created").await, 1);
    assert_eq!(c.banc.audits("invoice.issued").await, 1);
}

#[tokio::test]
#[ignore = "PostgreSQL requis"]
async fn une_facture_ne_s_annule_que_sans_encaissement_et_avec_un_motif() {
    let c = contexte().await;
    c.frais_simple("MIN", "USD", 10_000).await;
    let payee = c.facture_emise(c.ecole.eleves_a[0].id).await;
    c.encaisser(&payee, 2_500).await;
    let chemin = format!("{FACTURES}/{}/void", id(&payee));
    let (statut, refus) = c
        .poster(
            &chemin,
            &c.comptable,
            json!({ "reason": "Doublon de saisie" }),
        )
        .await;
    assert_eq!(
        (statut, &refus["code"]),
        (StatusCode::CONFLICT, &json!("INVOICE_HAS_PAYMENTS"))
    );
    let (_, relue) = c
        .lire(&format!("{FACTURES}/{}", id(&payee)), &c.comptable)
        .await;
    assert_eq!(
        (&relue["status"], &relue["balance_minor"]),
        (&json!("partially_paid"), &json!(7_500))
    );
    assert_eq!(
        (
            &relue["payments"][0]["amount_invoice_minor"],
            &relue["payments"][0]["method"]
        ),
        (&json!(2_500), &json!("Espèces"))
    );

    let facture = c.facture_emise(c.ecole.eleves_a[1].id).await;
    let chemin = format!("{FACTURES}/{}/void", id(&facture));
    let (statut, refus) = c
        .poster(&chemin, &c.comptable, json!({ "reason": "  " }))
        .await;
    assert_eq!(
        (statut, &refus["code"]),
        (StatusCode::UNPROCESSABLE_ENTITY, &json!("VALIDATION_ERROR"))
    );
    // Une session ouverte ne suffit pas : l'identité se confirme.
    let (statut, refus) = c
        .banc
        .appeler(
            "POST",
            &chemin,
            &c.comptable,
            Some(json!({ "reason": "Mauvais grade" })),
        )
        .await;
    assert_eq!(
        (statut, &refus["code"]),
        (StatusCode::UNAUTHORIZED, &json!("STEP_UP_REQUIRED"))
    );
    let (statut, annulee) = c
        .poster(&chemin, &c.comptable, json!({ "reason": "Mauvais grade" }))
        .await;
    assert_eq!(
        (statut, &annulee["status"]),
        (StatusCode::OK, &json!("void"))
    );
    assert_eq!(annulee["void_reason"], "Mauvais grade");
    assert_eq!(
        annulee["number"], facture["number"],
        "le numéro reste attribué"
    );
    let (statut, _) = c
        .poster(
            &chemin,
            &c.comptable,
            json!({ "reason": "Encore une fois" }),
        )
        .await;
    assert_eq!(statut, StatusCode::CONFLICT);
    assert_eq!(c.banc.audits("invoice.voided").await, 1);

    // Les numéros se suivent sans trou, annulation comprise.
    let nouvelle = c.facture_emise(c.ecole.eleves_a[1].id).await;
    assert!(
        nouvelle["number"]
            .as_str()
            .expect("numéro")
            .ends_with("00003"),
        "{nouvelle}"
    );
}

#[tokio::test]
#[ignore = "PostgreSQL requis"]
async fn un_frais_n_est_facture_qu_une_fois_et_une_devise_par_facture() {
    let c = contexte().await;
    let eleve = c.ecole.eleves_a[0].id;
    let (statut, refus) = c.facturer(FACTURES, json!({ "student_id": eleve })).await;
    assert_eq!(
        (statut, &refus["code"]),
        (
            StatusCode::UNPROCESSABLE_ENTITY,
            &json!("NO_APPLICABLE_FEE")
        )
    );
    let dollars = c.frais_simple("USD", "USD", 10_000).await;
    c.frais_simple("CDF", "CDF", 75_000).await;
    let (statut, refus) = c.facturer(FACTURES, json!({ "student_id": eleve })).await;
    assert_eq!(
        (statut, &refus["code"]),
        (StatusCode::UNPROCESSABLE_ENTITY, &json!("MIXED_CURRENCIES"))
    );
    let (statut, facture) = c
        .facturer(FACTURES, json!({ "student_id": eleve, "currency": "USD" }))
        .await;
    assert_eq!(
        (statut, &facture["total_minor"]),
        (StatusCode::CREATED, &json!(10_000))
    );
    let (statut, refus) = c
        .facturer(
            FACTURES,
            json!({ "student_id": eleve, "fee_ids": [id(&dollars)] }),
        )
        .await;
    assert_eq!(
        (statut, &refus["code"]),
        (StatusCode::CONFLICT, &json!("ALREADY_INVOICED"))
    );

    let (statut, _) = c
        .facturer(
            FACTURES,
            json!({ "student_id": eleve, "fee_ids": [Uuid::now_v7()] }),
        )
        .await;
    assert_eq!(statut, StatusCode::UNPROCESSABLE_ENTITY);
    let (statut, _) = c
        .facturer(FACTURES, json!({ "student_id": Uuid::now_v7() }))
        .await;
    assert_eq!(statut, StatusCode::NOT_FOUND);
    let (statut, refus) = c
        .poster(FACTURES, &c.comptable, json!({ "student_id": eleve }))
        .await;
    assert_eq!(
        (statut, &refus["code"]),
        (StatusCode::BAD_REQUEST, &json!("IDEMPOTENCY_KEY_REQUIRED"))
    );
}

#[tokio::test]
#[ignore = "PostgreSQL requis"]
async fn la_facture_se_telecharge_en_pdf_dans_son_seul_perimetre() {
    let c = contexte().await;
    c.creer_frais(c.saisie_frais("MIN", "USD", &[(10, 6_667), (60, 3_334)]))
        .await;
    let eleve = c.ecole.eleves_a[0].id;
    c.remise_approuvee(
        json!({ "student_id": eleve, "discount_type": "percentage", "percentage": 50 }),
    )
    .await;
    let facture = c.facture_emise(eleve).await;
    let autre = c.facture_emise(c.ecole.eleves_a[1].id).await;
    for (cible, compte, attendu) in [
        (&facture, &c.comptable, StatusCode::OK),
        (&facture, &c.ecole.parent, StatusCode::OK),
        (&autre, &c.ecole.parent, StatusCode::NOT_FOUND),
        (&facture, &c.ecole.eleve, StatusCode::FORBIDDEN),
    ] {
        let chemin = format!("{FACTURES}/{}/pdf", id(cible));
        let (statut, entetes, octets) = c
            .banc
            .appeler_brut("GET", &chemin, Some(compte), None, &[])
            .await;
        assert_eq!(statut, attendu);
        if attendu == StatusCode::OK {
            assert_eq!(entetes["content-type"], "application/pdf");
            assert_eq!(entetes["cache-control"], "no-store");
            assert!(octets.starts_with(b"%PDF-") && octets.len() > 1_500);
            if let Ok(dossier) = std::env::var("FACTURE_PDF_DOSSIER") {
                std::fs::write(format!("{dossier}/facture.pdf"), &octets).expect("copie");
            }
        }
    }
    // Seuls les deux fichiers réellement servis sont tracés.
    assert_eq!(c.banc.audits("invoice.downloaded").await, 2);
}

#[tokio::test]
#[ignore = "PostgreSQL requis"]
async fn la_facture_imprimee_porte_le_logo_de_l_ecole() {
    let c = contexte().await;
    c.creer_frais(c.saisie_frais("MIN", "USD", &[(10, 6_667), (60, 3_334)]))
        .await;
    let facture = c.facture_emise(c.ecole.eleves_a[0].id).await;
    let chemin = format!("{FACTURES}/{}/pdf", id(&facture));
    let images = || async {
        let (statut, _, octets) = c
            .banc
            .appeler_brut("GET", &chemin, Some(&c.comptable), None, &[])
            .await;
        assert_eq!(statut, StatusCode::OK);
        let motif = b"/Subtype /Image";
        octets
            .windows(motif.len())
            .filter(|fenetre| fenetre == motif)
            .count()
    };
    assert_eq!(images().await, 0);
    sqlx::query(
        "WITH logo AS (
             INSERT INTO school_images (id, tenant_id, kind, mime_type, content, sha256, width,
                                        height, uploaded_by)
             VALUES (gen_random_uuid(), $1, 'logo', 'image/png', decode('iVBORw0KGgoAAAANSUhEUgAAACgAAAAoCAIAAAADnC86AAAAMUlEQVR42u3NMQ0AAAgDsDnAIBrwf2KChKdJ/6Z6XkQsFovFYrFYLBaLxWKxWCy+ixd9Y0yM4+5LRQAAAABJRU5ErkJggg==', 'base64'),
                     '-', 40, 40, $2)
             RETURNING id)
         INSERT INTO schools (id, tenant_id, name, logo_image_id)
         SELECT gen_random_uuid(), $1, 'Institut Lumière', id FROM logo",
    )
    .bind(c.banc.tenant)
    .bind(c.banc.directeur.user_id)
    .execute(&c.banc.admin)
    .await
    .expect("logo");
    assert_eq!(images().await, 1);
}

// --- Facturation en lot ---------------------------------------------------

#[tokio::test]
#[ignore = "PostgreSQL requis"]
async fn le_lot_suit_son_apercu_et_ne_cree_jamais_de_doublon() {
    let c = contexte().await;
    c.creer_frais(c.saisie_frais("MIN", "USD", &[(10, 6_667), (60, 3_334)]))
        .await;
    c.frais_simple("CARTE", "CDF", 12_500).await;
    let mut transport = c.saisie_frais("BUS", "USD", &[(10, 9_000)]);
    transport["mandatory"] = json!(false);
    c.creer_frais(transport).await;
    c.remise_approuvee(json!({
        "student_id": c.ecole.eleves_a[1].id, "discount_type": "percentage", "percentage": 50,
    }))
    .await;

    let demande = json!({ "class_id": c.ecole.classe_a });
    let (statut, apercu) = c.poster(APERCU, &c.comptable, demande.clone()).await;
    assert_eq!(statut, StatusCode::OK, "{apercu}");
    assert_eq!(
        (&apercu["student_count"], &apercu["to_invoice_count"]),
        (&json!(4), &json!(4))
    );
    // 3 × 100,01 $ et une demi-facture de 50,00 $ ; le transport est facultatif.
    let totaux = json!([
        { "currency": "USD", "invoice_count": 4, "total_minor": 35_003 },
        { "currency": "CDF", "invoice_count": 4, "total_minor": 43_750 },
    ]);
    assert_eq!(apercu["totals"], totaux);
    let (_, liste) = c.lire(FACTURES, &c.comptable).await;
    assert_eq!(liste["total"], 0, "un aperçu n'écrit rien");

    let perime = json!({
        "class_id": c.ecole.classe_a,
        "expected_totals": [{ "currency": "USD", "invoice_count": 4, "total_minor": 1 }],
    });
    let (statut, refus) = c.facturer(LOT, perime).await;
    assert_eq!(
        (statut, &refus["code"]),
        (StatusCode::CONFLICT, &json!("PREVIEW_STALE"))
    );

    let mut accepte = demande.clone();
    accepte["expected_totals"] = totaux.clone();
    let (statut, lot) = c
        .facturer_avec(LOT, accepte.clone(), "lot-classe-a-1")
        .await;
    assert_eq!(statut, StatusCode::CREATED, "{lot}");
    assert_eq!(
        (&lot["created_count"], &lot["issued"]),
        (&json!(8), &json!(true))
    );
    let (statut, rejeu) = c.facturer_avec(LOT, accepte, "lot-classe-a-1").await;
    assert_eq!(
        (statut, &rejeu),
        (StatusCode::CREATED, &lot),
        "même clé : même réponse"
    );
    let (statut, _) = c
        .facturer_avec(LOT, demande.clone(), "lot-classe-a-1")
        .await;
    assert_eq!(statut, StatusCode::CONFLICT, "même clé, autre demande");
    let (statut, second) = c.facturer(LOT, demande.clone()).await;
    assert_eq!(
        (statut, &second["created_count"]),
        (StatusCode::OK, &json!(0))
    );
    assert_eq!(second["up_to_date_count"], 4);

    let (_, liste) = c
        .lire(
            &format!("{FACTURES}?class_id={}", c.ecole.classe_a),
            &c.comptable,
        )
        .await;
    assert_eq!(liste["total"], 8);
    let mut numeros: Vec<&str> = liste["items"]
        .as_array()
        .expect("factures")
        .iter()
        .map(|facture| facture["number"].as_str().expect("numéro"))
        .collect();
    numeros.sort_unstable();
    let attendus: Vec<String> = (1..=8)
        .map(|rang| format!("FAC-{}-{rang:05}", c.jour.format("%Y")))
        .collect();
    assert_eq!(numeros, attendus, "numérotation continue");
    for facture in liste["items"].as_array().expect("factures") {
        let (_, detail) = c
            .lire(&format!("{FACTURES}/{}", id(facture)), &c.comptable)
            .await;
        verifier_equilibre(&detail);
    }

    // Le grade complète seulement la classe B.
    let (_, grade) = c
        .facturer(LOT, json!({ "grade_id": c.ecole.grade, "issue": false }))
        .await;
    assert_eq!(
        (&grade["created_count"], &grade["issued"]),
        (&json!(4), &json!(false))
    );
    let (_, brouillons) = c
        .lire(&format!("{FACTURES}?status=draft"), &c.comptable)
        .await;
    assert_eq!(brouillons["total"], 4);
    let (statut, _) = c
        .facturer(
            LOT,
            json!({ "class_id": c.ecole.classe_a, "grade_id": c.ecole.grade }),
        )
        .await;
    assert_eq!(statut, StatusCode::UNPROCESSABLE_ENTITY);
}

#[tokio::test]
#[ignore = "PostgreSQL requis"]
async fn deux_facturations_simultanees_ne_creent_aucun_doublon() {
    let c = contexte().await;
    c.frais_simple("MIN", "USD", 10_000).await;
    let classe = json!({ "class_id": c.ecole.classe_a });
    let grade = json!({ "grade_id": c.ecole.grade });
    let resultats = tokio::join!(
        c.facturer(LOT, classe.clone()),
        c.facturer(LOT, grade.clone()),
        c.facturer(LOT, classe),
        c.facturer(LOT, grade),
    );
    let crees: i64 = [&resultats.0, &resultats.1, &resultats.2, &resultats.3]
        .iter()
        .map(|(statut, corps)| {
            assert!(statut.is_success(), "{corps}");
            corps["created_count"].as_i64().expect("nombre")
        })
        .sum();
    assert_eq!(crees, 6, "six élèves, une facture chacun");
    let (doublons, dernier): (i64, i64) = sqlx::query_as(
        "SELECT (SELECT count(*) FROM (
                    SELECT 1 FROM invoices i JOIN invoice_lines l ON l.invoice_id = i.id
                    WHERE i.tenant_id = $1 AND i.status <> 'void'
                    GROUP BY i.student_id, l.fee_id HAVING count(*) > 1) d),
                (SELECT last_number FROM document_sequences
                  WHERE tenant_id = $1 AND document_type = 'invoice')",
    )
    .bind(c.banc.tenant)
    .fetch_one(&c.banc.admin)
    .await
    .expect("contrôle");
    assert_eq!((doublons, dernier), (0, 6));
}

// --- Périmètre et isolation -----------------------------------------------

#[tokio::test]
#[ignore = "PostgreSQL requis"]
async fn un_parent_ne_lit_que_les_factures_de_ses_enfants() {
    let c = contexte().await;
    c.frais_simple("MIN", "USD", 10_000).await;
    c.facturer(LOT, json!({ "class_id": c.ecole.classe_a }))
        .await;
    let (_, toutes) = c.lire(FACTURES, &c.comptable).await;
    assert_eq!(toutes["total"], 4);
    let (statut, vues) = c.lire(FACTURES, &c.ecole.parent).await;
    assert_eq!((statut, &vues["total"]), (StatusCode::OK, &json!(1)));
    assert_eq!(
        uuid(&vues["items"][0]["student"]["id"]),
        c.ecole.eleves_a[0].id
    );
    // Le lien avec le deuxième élève n'est pas vérifié : 404, pas 403.
    let autre = toutes["items"]
        .as_array()
        .expect("factures")
        .iter()
        .find(|f| uuid(&f["student"]["id"]) == c.ecole.eleves_a[1].id)
        .expect("facture du second élève");
    let (statut, _) = c
        .lire(&format!("{FACTURES}/{}", id(autre)), &c.ecole.parent)
        .await;
    assert_eq!(statut, StatusCode::NOT_FOUND);
    let (statut, _) = c
        .lire(
            &format!("{SOLDES}/students/{}", c.ecole.eleves_a[1].id),
            &c.ecole.parent,
        )
        .await;
    assert_eq!(statut, StatusCode::NOT_FOUND);
    let (_, soldes) = c.lire(SOLDES, &c.ecole.parent).await;
    assert_eq!(soldes["total"], 1);
    let (_, synthese) = c.lire(&format!("{SOLDES}/overview"), &c.ecole.parent).await;
    assert_eq!(synthese["currency_totals"][0]["balance_minor"], 10_000);
    assert_eq!(synthese["pending"], Value::Null);
    for compte in [&c.ecole.enseignant, &c.ecole.eleve] {
        let (statut, _) = c.lire(FACTURES, compte).await;
        assert_eq!(statut, StatusCode::FORBIDDEN);
    }
    for (chemin, corps) in [
        (format!("{FACTURES}/{}/issue", id(autre)), json!({})),
        (
            format!("{FACTURES}/{}/void", id(autre)),
            json!({ "reason": "Tentative" }),
        ),
        (APERCU.to_string(), json!({ "class_id": c.ecole.classe_a })),
    ] {
        let (statut, _) = c.poster(&chemin, &c.ecole.parent, corps).await;
        assert_eq!(statut, StatusCode::FORBIDDEN, "{chemin}");
    }
}

#[tokio::test]
#[ignore = "PostgreSQL requis"]
async fn un_autre_etablissement_ne_voit_ni_ne_modifie_rien() {
    let c = contexte().await;
    c.frais_simple("MIN", "USD", 10_000).await;
    let facture = c.facture_emise(c.ecole.eleves_a[0].id).await;
    let (tenant, etranger) = c.banc.autre_etablissement().await;
    sqlx::query(
        "INSERT INTO academic_years (id, tenant_id, name, start_date, end_date, status)
         VALUES ($1, $2, 'Autre', current_date - 10, current_date + 10, 'active')",
    )
    .bind(Uuid::now_v7())
    .bind(tenant)
    .execute(&c.banc.admin)
    .await
    .expect("année étrangère");
    let (statut, liste) = c.lire(FACTURES, &etranger).await;
    assert_eq!((statut, &liste["total"]), (StatusCode::OK, &json!(0)));
    let base = format!("{FACTURES}/{}", id(&facture));
    let (statut, _) = c.lire(&base, &etranger).await;
    assert_eq!(statut, StatusCode::NOT_FOUND);
    for (chemin, corps) in [
        (format!("{base}/issue"), json!({})),
        (format!("{base}/void"), json!({ "reason": "Tentative" })),
        (APERCU.to_string(), json!({ "class_id": c.ecole.classe_a })),
        (APERCU.to_string(), json!({ "grade_id": c.ecole.grade })),
        (
            APERCU.to_string(),
            json!({ "student_id": c.ecole.eleves_a[0].id }),
        ),
    ] {
        let (statut, _) = c.poster(&chemin, &etranger, corps).await;
        assert_eq!(statut, StatusCode::NOT_FOUND, "{chemin}");
    }
    let (statut, _) = c
        .lire(
            &format!("{SOLDES}/students/{}", c.ecole.eleves_a[0].id),
            &etranger,
        )
        .await;
    assert_eq!(statut, StatusCode::NOT_FOUND);
    let traces: i64 =
        sqlx::query_scalar("SELECT count(*) FROM invoice_line_discounts WHERE tenant_id = $1")
            .bind(tenant)
            .fetch_one(&c.banc.admin)
            .await
            .expect("traces");
    assert_eq!(traces, 0);
}

#[tokio::test]
#[ignore = "PostgreSQL requis"]
async fn un_joker_saisi_dans_la_recherche_reste_un_caractere() {
    let c = contexte().await;
    c.frais_simple("MIN", "USD", 10_000).await;
    c.facture_emise(c.ecole.eleves_a[0].id).await;
    for (saisie, attendues) in [
        ("kabila", 1),
        ("fac-", 1),
        ("%25", 0),
        ("_", 0),
        ("k%25a", 0),
    ] {
        let (_, liste) = c
            .lire(&format!("{FACTURES}?q={saisie}"), &c.comptable)
            .await;
        assert_eq!(liste["total"], attendues, "{saisie} : {liste}");
    }
    for (saisie, attendus) in [("kabila", 1), ("k%25a", 0)] {
        let (_, liste) = c.lire(&format!("{SOLDES}?q={saisie}"), &c.comptable).await;
        assert_eq!(liste["total"], attendus, "{saisie} : {liste}");
    }
}

#[tokio::test]
#[ignore = "PostgreSQL requis"]
async fn une_portee_de_classe_limite_aussi_la_facturation() {
    let c = contexte().await;
    c.frais_simple("MIN", "USD", 10_000).await;
    c.facturer(LOT, json!({ "grade_id": c.ecole.grade })).await;
    let limite = c.comptable_limite().await;
    let (_, liste) = c.lire(FACTURES, &limite).await;
    assert_eq!(liste["total"], 2, "{liste}");
    let (statut, _) = c
        .poster(APERCU, &limite, json!({ "class_id": c.ecole.classe_a }))
        .await;
    assert_eq!(statut, StatusCode::NOT_FOUND);
    let (_, apercu) = c
        .poster(APERCU, &limite, json!({ "grade_id": c.ecole.grade }))
        .await;
    assert_eq!(apercu["student_count"], 2);
}

#[tokio::test]
#[ignore = "PostgreSQL requis"]
async fn emettre_et_lire_un_paiement_suivent_la_portee_de_leur_propre_role() {
    let c = contexte().await;
    c.frais_simple("MIN", "USD", 10_000).await;
    let en_a = c.facture_emise(c.ecole.eleves_a[0].id).await;
    c.encaisser(&en_a, 4_000).await;
    // Lit et crée des factures partout ; n'émet et ne voit les paiements qu'en B.
    let compte = c.banc.compte_sans_role().await;
    c.donner_role(&compte, &["invoice.read", "invoice.create"], None)
        .await;
    c.donner_role(
        &compte,
        &["invoice.update", "payment.read"],
        Some(c.ecole.classe_b),
    )
    .await;
    let facturer = async |chemin: &str, corps: Value| {
        let cle = Uuid::now_v7().to_string();
        c.banc
            .appeler_avec(
                "POST",
                chemin,
                &compte,
                Some(corps),
                &[("Idempotency-Key", &cle)],
            )
            .await
    };
    let paiements = async |facture: &Value| {
        let (statut, vue) = c
            .lire(&format!("{FACTURES}/{}", id(facture)), &compte)
            .await;
        assert_eq!(statut, StatusCode::OK, "{vue}");
        let (_, synthese) = c.lire(&format!("{SOLDES}/overview"), &compte).await;
        let recents = synthese["recent"].as_array().expect("mouvements");
        let encaisses = recents.iter().filter(|m| m["kind"] == "payment_recorded");
        (taille(&vue["payments"]), encaisses.count())
    };

    assert_eq!(paiements(&en_a).await, (0, 0));
    for (chemin, corps) in [
        (LOT, json!({ "class_id": c.ecole.classe_a })),
        (
            FACTURES,
            json!({ "student_id": c.ecole.eleves_a[1].id, "issue": true }),
        ),
    ] {
        let (statut, corps) = facturer(chemin, corps).await;
        assert_eq!(statut, StatusCode::FORBIDDEN, "{corps}");
    }
    // Rien n'a été écrit : les brouillons restent à créer.
    let brouillons = json!({ "class_id": c.ecole.classe_a, "issue": false });
    let (statut, lot) = facturer(LOT, brouillons).await;
    assert_eq!(statut, StatusCode::CREATED, "{lot}");
    assert_eq!(lot["created_count"], 3);

    let (statut, lot) = facturer(LOT, json!({ "class_id": c.ecole.classe_b })).await;
    assert_eq!(statut, StatusCode::CREATED, "{lot}");
    assert_eq!(lot["issued"], true);
    let en_b = &lot["invoices"][0];
    c.encaisser(en_b, 1_000).await;
    assert_eq!(paiements(en_b).await, (1, 1));
}

#[tokio::test]
#[ignore = "PostgreSQL requis"]
async fn un_role_limite_lit_les_frais_et_les_taux_sans_les_changer() {
    let c = contexte().await;
    let limite = c.comptable_limite().await;
    let frais = c.frais_simple("MIN", "USD", 10_000).await;
    let taux = |valeur: &str| json!({ "rate": valeur, "source": "Banque centrale" });
    let (statut, brouillon) = c.poster(TAUX, &c.comptable, taux("2850")).await;
    assert_eq!(statut, StatusCode::CREATED, "{brouillon}");
    // Encaisser suppose de lire les frais et le taux.
    for chemin in [
        FRAIS.to_string(),
        TAUX.to_string(),
        format!("{TAUX}/current"),
    ] {
        let (statut, corps) = c.lire(&chemin, &limite).await;
        assert_eq!(statut, StatusCode::OK, "{chemin} : {corps}");
    }
    let (un_frais, un_taux) = (
        format!("{FRAIS}/{}", id(&frais)),
        format!("{TAUX}/{}", id(&brouillon)),
    );
    let mut modifie = c.saisie_frais("MIN", "USD", &[(30, 99_000)]);
    modifie["version"] = frais["version"].clone();
    // Un frais ou un taux vaut pour toute l'école, donc aussi hors de sa classe.
    for (methode, chemin, corps) in [
        (
            "POST",
            FRAIS.to_string(),
            c.saisie_frais("NEUF", "USD", &[(30, 1_000)]),
        ),
        ("PUT", un_frais.clone(), modifie),
        ("POST", format!("{un_frais}/archive"), json!({})),
        ("POST", TAUX.to_string(), taux("9")),
        ("PUT", un_taux.clone(), taux("9")),
        ("POST", format!("{un_taux}/validate"), json!({})),
    ] {
        let (statut, reponse) = c.banc.appeler(methode, &chemin, &limite, Some(corps)).await;
        assert_eq!(
            statut,
            StatusCode::FORBIDDEN,
            "{methode} {chemin} : {reponse}"
        );
    }
    // Une remise vise un élève : elle suit la portée du rôle, comme avant.
    let (statut, _) = c
        .poster(
            REMISES,
            &limite,
            json!({ "student_id": c.ecole.eleves_a[0].id, "reason": "Fratrie",
                    "discount_type": "percentage", "percentage": "10" }),
        )
        .await;
    assert_ne!(statut, StatusCode::CREATED, "élève d'une autre classe");
}

// --- Soldes ---------------------------------------------------------------

#[tokio::test]
#[ignore = "PostgreSQL requis"]
async fn le_retard_se_lit_sur_les_echeances_et_les_devises_restent_separees() {
    let c = contexte().await;
    let (retardataire, a_jour) = (c.ecole.eleves_a[0].id, c.ecole.eleves_a[1].id);
    c.creer_frais(c.saisie_frais("MIN", "USD", &[(5, 6_000), (90, 4_000)]))
        .await;
    let ancienne = c.facture_ancienne(retardataire).await;
    c.facture_emise(a_jour).await;
    c.frais_simple("CARTE", "CDF", 20_000).await;
    let francs = c.facture_emise(a_jour).await;
    c.encaisser(&francs, 5_000).await;

    // En retard sur la 1re tranche, alors que l'échéance finale est à venir.
    let (_, en_retard) = c
        .lire(&format!("{FACTURES}?overdue=true"), &c.comptable)
        .await;
    assert_eq!(en_retard["total"], 1, "{en_retard}");
    let facture = &en_retard["items"][0];
    assert_eq!(
        (id(facture), &facture["overdue_minor"]),
        (id(&ancienne), &json!(6_000))
    );
    assert_eq!(facture["next_due_date"], json!(c.dans(-10)));
    let (_, liste) = c.lire(FACTURES, &c.comptable).await;
    assert_eq!(
        liste["totals"],
        json!([
            { "currency": "USD", "invoice_count": 2, "total_minor": 20_000, "credited_minor": 0, "balance_minor": 20_000, "overdue_minor": 6_000 },
            { "currency": "CDF", "invoice_count": 1, "total_minor": 20_000, "credited_minor": 0, "balance_minor": 15_000, "overdue_minor": 0 },
        ])
    );

    let (_, soldes) = c.lire(SOLDES, &c.comptable).await;
    assert_eq!(soldes["total"], 2);
    assert_eq!(
        uuid(&soldes["items"][0]["student"]["id"]),
        retardataire,
        "retards d'abord"
    );
    assert_eq!(taille(&soldes["items"][1]["currency_totals"]), 2);
    let (_, retards) = c
        .lire(
            &format!(
                "{SOLDES}?overdue=true&class_id={}&q=kabila",
                c.ecole.classe_a
            ),
            &c.comptable,
        )
        .await;
    assert_eq!(retards["total"], 1);
    let (_, aucun) = c
        .lire(
            &format!("{SOLDES}?class_id={}", c.ecole.classe_b),
            &c.comptable,
        )
        .await;
    assert_eq!(aucun["total"], 0);

    let (_, avant) = c.lire(&format!("{SOLDES}/overview"), &c.comptable).await;
    assert_eq!(avant["overdue_students"], 1);

    // La tranche échue une fois réglée, la facture n'est plus en retard.
    c.encaisser(&ancienne, 6_000).await;
    let (_, releve) = c
        .lire(
            &format!("{SOLDES}/students/{retardataire}"),
            &c.ecole.parent,
        )
        .await;
    assert_eq!(
        releve["currency_totals"],
        json!([{ "currency": "USD", "invoiced_minor": 10_000, "credited_minor": 0, "paid_minor": 6_000, "balance_minor": 4_000, "overdue_minor": 0 }])
    );
    assert_eq!(
        (taille(&releve["invoices"]), taille(&releve["credits"])),
        (1, 0)
    );

    let (statut, synthese) = c.lire(&format!("{SOLDES}/overview"), &c.comptable).await;
    assert_eq!(statut, StatusCode::OK, "{synthese}");
    assert_eq!(synthese["currency_totals"][0]["balance_minor"], 14_000);
    assert_eq!(synthese["currency_totals"][1]["open_invoices"], 1);
    assert_eq!(synthese["overdue_students"], 0);
    assert_eq!(
        synthese["pending"],
        json!({ "draft_invoices": 0, "pending_discounts": 0, "draft_rates": 0 })
    );
    assert_eq!(synthese["current_rate"], Value::Null);
    let genres: Vec<&str> = synthese["recent"]
        .as_array()
        .expect("opérations")
        .iter()
        .map(|operation| operation["kind"].as_str().expect("genre"))
        .collect();
    assert_eq!(
        genres
            .iter()
            .filter(|genre| **genre == "payment_recorded")
            .count(),
        2,
        "{synthese}"
    );
    assert_eq!(
        genres
            .iter()
            .filter(|genre| **genre == "invoice_issued")
            .count(),
        3
    );
}
