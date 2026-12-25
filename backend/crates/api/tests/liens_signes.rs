//! Les cinq familles de PDF par lien signé (US-12-06, US-14-06, US-21-06, US-21-08,
//! US-22-06, US-22-08), sur l'application telle qu'elle est servie : mêmes contrôles
//! et même journal d'audit que la route directe, au moment où le lien s'ouvre.

#[path = "commun/abonnement.rs"]
mod abonnement;
mod commun;

use std::io::Write;
use std::sync::{Mutex, Once};

use axum::http::{HeaderMap, StatusCode};
use serde_json::{Value, json};
use socle::banc::{Banc, Compte, Ecole};
use sqlx::types::Uuid;

use abonnement::abonner;
use commun::banc;

/// Journal technique de tous les tests de ce fichier, au niveau le plus bavard.
static JOURNAL: Mutex<Vec<u8>> = Mutex::new(Vec::new());
static ECOUTE: Once = Once::new();

struct Plume;

impl Write for Plume {
    fn write(&mut self, octets: &[u8]) -> std::io::Result<usize> {
        JOURNAL.lock().expect("journal").extend_from_slice(octets);
        Ok(octets.len())
    }

    fn flush(&mut self) -> std::io::Result<()> {
        Ok(())
    }
}

/// Une école avec un document de chaque famille, produit par l'API elle-même.
struct Scene {
    banc: Banc,
    ecole: Ecole,
    comptable: Compte,
}

impl Scene {
    async fn nouvelle() -> Self {
        ECOUTE.call_once(|| {
            tracing_subscriber::fmt()
                .json()
                .with_max_level(tracing::Level::TRACE)
                .with_writer(|| Plume)
                .init();
        });
        let banc = banc().await;
        let ecole = banc.ecole().await;
        let comptable = banc.compte("COMPTABLE").await;
        // L'année du jeu est recentrée : les tests ne dépendent pas de la date.
        sqlx::query(
            "UPDATE academic_years SET start_date = current_date - 100,
                                       end_date = current_date + 200
             WHERE tenant_id = $1",
        )
        .bind(banc.tenant)
        .execute(&banc.admin)
        .await
        .expect("année recentrée");
        Self {
            banc,
            ecole,
            comptable,
        }
    }

    /// Écriture acceptée d'un compte qui a confirmé son identité.
    async fn ecrire(&self, compte: &Compte, chemin: &str, corps: Value) -> Value {
        let cle = Uuid::now_v7().to_string();
        let confirmation = self.banc.confirmation(compte);
        let entetes = [
            ("Idempotency-Key", cle.as_str()),
            ("X-Step-Up-Token", confirmation.as_str()),
        ];
        let (statut, reponse) = self
            .banc
            .appeler_avec(
                "POST",
                &format!("/api/v1{chemin}"),
                compte,
                Some(corps),
                &entetes,
            )
            .await;
        assert!(statut.is_success(), "{chemin} : {statut} {reponse}");
        reponse
    }

    /// Facture émise pour l'enfant du parent.
    async fn facture(&self) -> Value {
        let echeance: String = sqlx::query_scalar("SELECT (current_date + 30)::text")
            .fetch_one(&self.banc.admin)
            .await
            .expect("échéance");
        let frais = json!({
            "code": "MIN", "name": "Minerval", "fee_type": "tuition", "amount_minor": 10_000,
            "currency": "USD",
            "installments": [{
                "label": "Tranche 1", "due_date": echeance, "amount_minor": 10_000,
            }],
        });
        self.ecrire(&self.comptable, "/finance/fees", frais).await;
        let demande = json!({ "student_id": self.ecole.eleves_a[0].id, "issue": true });
        self.ecrire(&self.comptable, "/finance/invoices", demande)
            .await
    }

    async fn avoir(&self, facture: &Value) -> Uuid {
        let corps = json!({
            "amount_minor": 1_000, "reason": "Transport abandonné", "version": facture["version"],
        });
        let chemin = format!("/finance/invoices/{}/credit-notes", id(&facture["id"]));
        let corrigee = self.ecrire(&self.comptable, &chemin, corps).await;
        id(&corrigee["credit_notes"][0]["id"])
    }

    /// Reçu d'un encaissement, et le mode de paiement employé.
    async fn recu(&self, facture: &Value) -> (Uuid, Uuid) {
        let caissier = &self.comptable;
        let mode = json!({ "name": "Espèces", "kind": "cash" });
        let mode = self
            .ecrire(caissier, "/finance/payment-methods", mode)
            .await;
        let caisse = json!({ "name": "Guichet", "currency": "USD" });
        let caisse = self
            .ecrire(caissier, "/finance/cash-registers", caisse)
            .await;
        let ouverture = json!({ "cash_register_id": caisse["id"], "opening_balance_minor": 0 });
        self.ecrire(caissier, "/finance/cash-sessions/open", ouverture)
            .await;
        let encaissement = json!({
            "student_id": self.ecole.eleves_a[0].id, "amount_minor": 4_000, "currency": "USD",
            "payment_method_id": mode["id"], "cash_register_id": caisse["id"],
            "payer_name": "Irène Kabila",
            "allocations": [{ "invoice_id": facture["id"], "amount_invoice_minor": 4_000 }],
        });
        let paiement = self
            .ecrire(caissier, "/finance/payments", encaissement)
            .await;
        (id(&paiement["receipt"]["id"]), id(&mode["id"]))
    }

    /// Bulletin publié de l'enfant du parent. Une seule note suffit.
    async fn bulletin(&self) -> Uuid {
        let (tenant, admin, semestre) =
            (self.banc.tenant, &self.banc.admin, self.ecole.semestres[0]);
        let notes = json!([{
            "category_id": Uuid::now_v7(), "code": "TJ", "name": "Travaux journaliers",
            "kind": "continuous", "period_id": self.ecole.periodes[0], "score": "15",
            "max_score": "20", "counted": true, "missing": 0,
        }]);
        sqlx::query(
            "INSERT INTO subject_results
                 (id, tenant_id, enrollment_id, class_subject_id, period_id, category_totals,
                  total, max_total, percentage, coefficient, weighted_points, weighted_max,
                  missing_marks)
             VALUES (gen_random_uuid(), $1, $2, $3, $4, $5, 15, 20, 75, 2, 30, 40, 0)",
        )
        .bind(tenant)
        .bind(self.ecole.eleves_a[0].inscription)
        .bind(self.ecole.cours_a[0])
        .bind(semestre)
        .bind(notes)
        .execute(admin)
        .await
        .expect("résultat");
        sqlx::query(
            "UPDATE academic_periods SET status = 'closed'
             WHERE tenant_id = $1 AND (id = $2 OR parent_period_id = $2)",
        )
        .bind(tenant)
        .bind(semestre)
        .execute(admin)
        .await
        .expect("semestre clôturé");
        sqlx::query(
            "INSERT INTO decision_rules
                 (id, tenant_id, academic_year_id, name, pass_percentage, conditions,
                  decision_labels)
             VALUES (gen_random_uuid(), $1, $2, 'Règle d''essai', 50, '{}', $3)",
        )
        .bind(tenant)
        .bind(self.ecole.annee)
        .bind(json!({ "passed": "Admis", "failed": "Ajourné", "conditional": "À revoir" }))
        .execute(admin)
        .await
        .expect("règle de décision");

        let directeur = &self.banc.directeur;
        let classe = json!({ "class_id": self.ecole.classe_a, "period_id": semestre });
        self.ecrire(directeur, "/report-cards/generate", classe)
            .await;
        let bulletin: Uuid = sqlx::query_scalar("SELECT id FROM report_cards WHERE tenant_id = $1")
            .bind(tenant)
            .fetch_one(admin)
            .await
            .expect("un seul bulletin");
        let lot = json!({ "ids": [bulletin], "accept_incomplete": true });
        self.ecrire(directeur, "/report-cards/review", lot.clone())
            .await;
        self.ecrire(directeur, "/report-cards/publish", lot).await;
        bulletin
    }

    /// Fiche de l'enseignant, d'une paie calculée, approuvée puis versée par trois
    /// personnes.
    async fn fiche_de_paie(&self, mode: Uuid) -> Uuid {
        sqlx::query(
            "WITH genre AS (
                 INSERT INTO contract_types (id, tenant_id, code, name)
                 VALUES (gen_random_uuid(), $1, 'CDI', 'Durée indéterminée') RETURNING id)
             INSERT INTO contracts
                 (id, tenant_id, employee_id, contract_type_id, start_date, base_salary_minor,
                  currency, status, created_by)
             SELECT gen_random_uuid(), $1, e.id, genre.id, DATE '2025-01-01', 40000, 'USD',
                    'active', $2
             FROM employees e, genre WHERE e.tenant_id = $1",
        )
        .bind(self.banc.tenant)
        .bind(self.banc.directeur.user_id)
        .execute(&self.banc.admin)
        .await
        .expect("contrats");
        let (debut, fin): (String, String) = sqlx::query_as(
            "SELECT (date_trunc('month', now()) - interval '1 month')::date::text,
                    (date_trunc('month', now()) - interval '1 day')::date::text",
        )
        .fetch_one(&self.banc.admin)
        .await
        .expect("mois écoulé");
        let payeuse = self.banc.compte("COMPTABLE").await;
        let mois = json!({ "period_start": debut, "period_end": fin });
        let cycle = self.ecrire(&self.comptable, "/payroll/runs", mois).await;
        let etape = |nom: &str| format!("/payroll/runs/{}/{nom}", id(&cycle["id"]));
        let calcule = self
            .ecrire(&self.comptable, &etape("calculate"), json!({}))
            .await;
        let version = json!({ "version": calcule["version"] });
        let approuve = self
            .ecrire(&self.banc.directeur, &etape("approve"), version)
            .await;
        let versement = json!({
            "version": approuve["version"], "payment_method_id": mode, "reference": "VIR-0042",
        });
        self.ecrire(&payeuse, &etape("pay"), versement).await;
        let (_, fiches) = self
            .banc
            .appeler(
                "GET",
                "/api/v1/payroll/me/payslips",
                &self.ecole.enseignant,
                None,
            )
            .await;
        id(&fiches["items"][0]["id"])
    }

    async fn lien(&self, compte: &Compte, chemin: &str) -> String {
        let (statut, lien) = self
            .banc
            .appeler(
                "POST",
                "/api/v1/downloads",
                compte,
                Some(json!({ "path": chemin })),
            )
            .await;
        assert_eq!(statut, StatusCode::CREATED, "{chemin} : {lien}");
        lien["url"].as_str().expect("adresse").to_string()
    }

    /// Ouvre un lien sans session, depuis un autre appareil que celui du compte.
    async fn ouvrir(&self, lien: &str) -> (StatusCode, HeaderMap, Vec<u8>) {
        let entetes = [
            ("X-Forwarded-For", "203.0.113.7"),
            ("User-Agent", "Mozilla/5.0 (Linux; Android 14) Chrome/130.0"),
        ];
        self.banc
            .appeler_brut("GET", lien, None, None, &entetes)
            .await
    }

    /// Statut et code du refus d'un lien.
    async fn refus(&self, lien: &str) -> (u16, String) {
        let (statut, _, octets) = self.ouvrir(lien).await;
        let corps: Value = serde_json::from_slice(&octets).expect("un refus, pas un PDF");
        (
            statut.as_u16(),
            corps["code"].as_str().unwrap_or_default().to_string(),
        )
    }

    /// Change en base ce dont dépend le droit de `cible`.
    async fn changer(&self, requete: &'static str, cible: Uuid) {
        let touchees = sqlx::query(requete)
            .bind(self.banc.tenant)
            .bind(cible)
            .execute(&self.banc.admin)
            .await
            .expect(requete)
            .rows_affected();
        assert!(touchees > 0, "sans effet : {requete}");
    }
}

fn id(valeur: &Value) -> Uuid {
    valeur
        .as_str()
        .and_then(|texte| texte.parse().ok())
        .unwrap_or_else(|| panic!("identifiant attendu : {valeur}"))
}

fn pdf(famille: &str, id: Uuid) -> String {
    format!("/api/v1/{famille}/{id}/pdf")
}

/// En-têtes d'une réponse, sans ceux qui nomment la requête.
fn communs(mut entetes: HeaderMap) -> HeaderMap {
    for propre in ["x-request-id", "x-trace-id", "traceparent"] {
        entetes.remove(propre);
    }
    entetes
}

#[tokio::test]
#[ignore = "PostgreSQL requis"]
async fn chaque_famille_de_pdf_s_ouvre_par_un_lien_au_nom_de_la_personne() {
    let scene = Scene::nouvelle().await;
    let facture = scene.facture().await;
    let avoir = scene.avoir(&facture).await;
    let (recu, mode) = scene.recu(&facture).await;
    let bulletin = scene.bulletin().await;
    let fiche = scene.fiche_de_paie(mode).await;
    let (parent, salarie) = (&scene.ecole.parent, &scene.ecole.enseignant);

    for (famille, document, compte, action) in [
        ("report-cards", bulletin, parent, "reportcard.downloaded"),
        ("payroll/payslips", fiche, salarie, "payslip.downloaded"),
        ("finance/receipts", recu, parent, "receipt.downloaded"),
        (
            "finance/invoices",
            id(&facture["id"]),
            parent,
            "invoice.downloaded",
        ),
        (
            "finance/credit-notes",
            avoir,
            parent,
            "credit_note.downloaded",
        ),
    ] {
        let chemin = pdf(famille, document);
        let (statut, entetes, octets) = scene
            .banc
            .appeler_brut("GET", &chemin, Some(compte), None, &[])
            .await;
        assert_eq!(statut, StatusCode::OK, "{famille}");
        assert!(octets.starts_with(b"%PDF-"), "{famille}");

        let lien = scene.lien(compte, &chemin).await;
        assert_eq!(scene.banc.audits(action).await, 1, "demander n'ouvre rien");
        let (statut, entetes_du_lien, octets_du_lien) = scene.ouvrir(&lien).await;
        assert_eq!(statut, StatusCode::OK, "{famille}");
        assert!(octets_du_lien == octets, "{famille} : même document");
        let requete = entetes_du_lien["x-request-id"]
            .to_str()
            .expect("référence")
            .to_string();
        assert_eq!(communs(entetes_du_lien), communs(entetes), "{famille}");

        // L'accès par le lien : la personne, le document, l'appareil qui l'a ouvert.
        let trace: (Uuid, Uuid, String, String) = sqlx::query_as(
            "SELECT actor_user_id, resource_id, host(ip_address), device FROM audit_events
             WHERE tenant_id = $1 AND action = $2 AND request_id = $3",
        )
        .bind(scene.banc.tenant)
        .bind(action)
        .bind(&requete)
        .fetch_one(&scene.banc.admin)
        .await
        .expect("une trace de cet accès");
        assert_eq!((trace.0, trace.1), (compte.user_id, document), "{famille}");
        assert_eq!(trace.2, "203.0.113.7", "{famille}");
        assert!(trace.3.contains("Android"), "{famille} : {}", trace.3);
        assert_eq!(scene.banc.audits(action).await, 2, "{famille}");
    }
}

#[tokio::test]
#[ignore = "PostgreSQL requis"]
async fn un_lien_deja_emis_suit_le_droit_du_moment() {
    let scene = Scene::nouvelle().await;
    let facture = scene.facture().await;
    let avoir = scene.avoir(&facture).await;
    let (recu, _) = scene.recu(&facture).await;
    let bulletin = scene.bulletin().await;
    let facture = pdf("finance/invoices", id(&facture["id"]));
    let parent = &scene.ecole.parent;
    let mut liens = Vec::new();
    for chemin in [
        pdf("report-cards", bulletin),
        pdf("finance/receipts", recu),
        pdf("finance/credit-notes", avoir),
        facture.clone(),
    ] {
        let lien = scene.lien(parent, &chemin).await;
        assert_eq!(scene.ouvrir(&lien).await.0, StatusCode::OK, "{chemin}");
        liens.push((chemin, lien));
    }

    // Un parent dont le lien avec l'enfant est rompu reçoit le refus de la route directe.
    scene
        .changer(
            "UPDATE guardian_students SET status = 'ended'
             WHERE tenant_id = $1 AND guardian_id = $2",
            scene.ecole.tuteur_id,
        )
        .await;
    for (chemin, lien) in &liens {
        let (statut, direct) = scene.banc.appeler("GET", chemin, parent, None).await;
        assert!(matches!(statut.as_u16(), 403 | 404), "{chemin} : {statut}");
        let code = direct["code"].as_str().expect("code").to_string();
        assert_eq!(scene.refus(lien).await, (statut.as_u16(), code), "{chemin}");
    }

    // Un comptable qui perd son rôle.
    let lien = scene.lien(&scene.comptable, &facture).await;
    assert_eq!(scene.ouvrir(&lien).await.0, StatusCode::OK);
    scene
        .changer(
            "DELETE FROM membership_role_assignments WHERE tenant_id = $1 AND membership_id = $2",
            scene.comptable.membership_id,
        )
        .await;
    assert_eq!(scene.refus(&lien).await, (403, "FORBIDDEN".into()));

    // Une école qui n'est plus abonnée au module.
    let lien = scene.lien(&scene.banc.directeur, &facture).await;
    assert_eq!(scene.ouvrir(&lien).await.0, StatusCode::OK);
    abonner(&scene.banc, &["attendance"]).await;
    assert_eq!(
        scene.refus(&lien).await,
        (403, "MODULE_NOT_SUBSCRIBED".into())
    );
}

#[tokio::test]
#[ignore = "PostgreSQL requis"]
async fn un_lien_n_ouvre_jamais_le_document_d_un_autre() {
    let scene = Scene::nouvelle().await;
    let facture = pdf("finance/invoices", id(&scene.facture().await["id"]));
    // Demander un lien n'apprend rien : seule l'ouverture répond, comme la route directe.
    let (_, etranger) = scene.banc.autre_etablissement().await;
    let lien = scene.lien(&etranger, &facture).await;
    assert_eq!(scene.refus(&lien).await, (404, "NOT_FOUND".into()));
    let lien = scene.lien(&scene.ecole.enseignant, &facture).await;
    assert_eq!(scene.refus(&lien).await, (403, "FORBIDDEN".into()));
    assert_eq!(scene.banc.audits("invoice.downloaded").await, 0);
}

#[tokio::test]
#[ignore = "PostgreSQL requis"]
async fn un_lien_ne_laisse_son_jeton_nulle_part() {
    let scene = Scene::nouvelle().await;
    let facture = pdf("finance/invoices", id(&scene.facture().await["id"]));
    let lien = scene.lien(&scene.ecole.parent, &facture).await;
    let jeton = lien.rsplit('/').next().expect("jeton");
    let signature = jeton.rsplit('.').next().expect("signature");
    assert_eq!(scene.ouvrir(&lien).await.0, StatusCode::OK);
    let altere = format!("{lien}A");
    assert_eq!(scene.ouvrir(&altere).await.0, StatusCode::UNAUTHORIZED);

    let (_, _, mesures) = scene
        .banc
        .appeler_brut("GET", "/metrics", None, None, &[])
        .await;
    let audit: String = sqlx::query_scalar(
        "SELECT string_agg(to_jsonb(a)::text, ' ') FROM audit_events a WHERE tenant_id = $1",
    )
    .bind(scene.banc.tenant)
    .fetch_one(&scene.banc.admin)
    .await
    .expect("journal d'audit");
    let journal = JOURNAL.lock().expect("journal").clone();
    for (lieu, texte, attendu) in [
        (
            "journal technique",
            journal,
            r#""route":"/api/v1/downloads/{token}""#,
        ),
        ("mesures", mesures, r#"route="/api/v1/downloads/{token}""#),
        ("audit", audit.into_bytes(), "invoice.downloaded"),
    ] {
        let texte = String::from_utf8(texte).expect("UTF-8");
        assert!(texte.contains(attendu), "{lieu} : l'accès y figure");
        // « eyJ » commence tout jeton signé, celui de l'accès interne compris.
        for secret in [jeton, signature, "eyJ"] {
            assert!(!texte.contains(secret), "{lieu} : jeton écrit en clair");
        }
    }
}
