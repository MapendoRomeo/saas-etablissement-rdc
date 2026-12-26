//! BR-FIN-08, FR-FIN-006, DRC-006 et BR-FIN-11 : qui paie, quand l'argent est
//! arrivé, le chèque, et une année clôturée.

use axum::http::StatusCode;
use serde_json::{Value, json};
use socle::banc::textes_du_pdf;
use uuid::Uuid;

use crate::commun::{GUICHET, MODES, PAIEMENTS, RECUS, REMBOURSEMENTS, Scene, id, refuse};

impl Scene {
    fn mobile(&self, montant: i64, parts: &[(Uuid, i64)], reference: &str) -> Value {
        let mut corps = self.especes(montant, "USD", parts);
        corps["payment_method_id"] = json!(self.mobile);
        corps["cash_register_id"] = Value::Null;
        corps["reference"] = json!(reference);
        corps
    }

    async fn jour(&self, ecart: i32) -> String {
        sqlx::query_scalar("SELECT ((now() AT TIME ZONE 'Africa/Kinshasa')::date + $1)::text")
            .bind(ecart)
            .fetch_one(&self.banc.admin)
            .await
            .expect("jour")
    }

    pub async fn mettre_l_annee(&self, statut: &str) {
        sqlx::query("UPDATE academic_years SET status = $3 WHERE tenant_id = $1 AND id = $2")
            .bind(self.banc.tenant)
            .bind(self.ecole.annee)
            .bind(statut)
            .execute(&self.banc.admin)
            .await
            .expect("statut de l'année");
    }

    /// Fait commencer un taux à minuit, heure de l'école, il y a `jours` jours. Un
    /// taux validé est immuable : l'essai passe par le propriétaire.
    async fn dater_a_minuit(&self, taux: Uuid, jours: i32) {
        let mut tx = self.banc.admin.begin().await.expect("transaction");
        sqlx::query("SET LOCAL session_replication_role = 'replica'")
            .execute(&mut *tx)
            .await
            .expect("sans déclencheur");
        sqlx::query(
            "UPDATE exchange_rates SET effective_at =
                    ((now() AT TIME ZONE 'Africa/Kinshasa')::date - $2)::timestamp
                    AT TIME ZONE 'Africa/Kinshasa'
              WHERE id = $1",
        )
        .bind(taux)
        .bind(jours)
        .execute(&mut *tx)
        .await
        .expect("date d'effet");
        tx.commit().await.expect("taux daté");
    }
}

#[tokio::test]
#[ignore = "PostgreSQL requis"]
async fn un_parent_ou_un_eleve_connu_se_choisit_sinon_un_nom_libre() {
    let scene = Scene::ouverte().await;
    let eleve = scene.ecole.eleves_a[0].id;
    let (statut, guichet) = scene
        .lire(&format!("{GUICHET}?student_id={eleve}"), &scene.comptable)
        .await;
    assert_eq!(statut, StatusCode::OK, "{guichet}");
    let connus = guichet["situation"]["known_payers"]
        .as_array()
        .expect("payeurs")
        .clone();
    let types: Vec<&str> = connus.iter().filter_map(|p| p["type"].as_str()).collect();
    assert_eq!(types, ["guardian", "student"], "{guichet}");
    let parent = &connus[0];

    // Le nom d'un parent choisi vient de son dossier, pas de la saisie.
    let mut corps = scene.especes(1_000, "USD", &[]);
    corps["payer_name"] = json!("Faute de frappe");
    corps["payer_type"] = json!("guardian");
    corps["payer_person_id"] = parent["person_id"].clone();
    let paiement = scene.encaisser(corps.clone()).await;
    assert_eq!(
        (&paiement["payer_type"], &paiement["payer_name"]),
        (&json!("guardian"), &parent["name"])
    );

    corps["payer_type"] = json!("student");
    corps["payer_person_id"] = Value::Null;
    let paiement = scene.encaisser(corps.clone()).await;
    assert_eq!(
        paiement["payer_name"], connus[1]["name"],
        "l'élève lui-même"
    );

    corps["payer_type"] = json!("employee");
    corps["payer_name"] = json!("Henri Ngoy");
    let paiement = scene.encaisser(corps.clone()).await;
    assert_eq!(
        (&paiement["payer_type"], &paiement["payer_name"]),
        (&json!("employee"), &json!("Henri Ngoy"))
    );
    // Sans précision, comme avant : une autre personne.
    let paiement = scene.encaisser(scene.especes(1_000, "USD", &[])).await;
    assert_eq!(paiement["payer_type"], "other");

    // Un tuteur d'un autre élève, un type inconnu : rien n'est écrit.
    let avant = scene
        .compter("SELECT count(*) FROM payments WHERE tenant_id = $1")
        .await;
    let mut autre = scene.especes(1_000, "USD", &[]);
    autre["student_id"] = json!(scene.ecole.eleves_b[0].id);
    autre["payer_type"] = json!("guardian");
    autre["payer_person_id"] = parent["person_id"].clone();
    let mut inconnu = scene.especes(1_000, "USD", &[]);
    inconnu["payer_type"] = json!("voisin");
    for (corps, code) in [(autre, "PAYER_NOT_LINKED"), (inconnu, "VALIDATION_ERROR")] {
        refuse(
            scene.poster_cle(PAIEMENTS, &scene.comptable, corps).await,
            StatusCode::UNPROCESSABLE_ENTITY,
            code,
        );
    }
    assert_eq!(
        scene
            .compter("SELECT count(*) FROM payments WHERE tenant_id = $1")
            .await,
        avant
    );
}

#[tokio::test]
#[ignore = "PostgreSQL requis"]
async fn un_virement_saisi_apres_coup_porte_la_date_ou_l_argent_est_arrive() {
    let scene = Scene::ouverte().await;
    let facture = scene.facture(0, "USD", 10_000).await;
    let (hier, demain, ancien) = (
        scene.jour(-1).await,
        scene.jour(1).await,
        scene.jour(-400).await,
    );
    // Des espèces se comptent le jour même ; un autre jour ne s'invente pas.
    let mut especes = scene.especes(1_000, "USD", &[]);
    especes["received_on"] = json!(hier);
    let mut futur = scene.mobile(1_000, &[], "MM-FUTUR");
    futur["received_on"] = json!(demain);
    let mut lointain = scene.mobile(1_000, &[], "MM-LOIN");
    lointain["received_on"] = json!(ancien);
    for corps in [especes, futur, lointain] {
        let (statut, refus) = scene.poster_cle(PAIEMENTS, &scene.comptable, corps).await;
        assert_eq!(statut, StatusCode::UNPROCESSABLE_ENTITY, "{refus}");
        assert!(
            refus["details"][0]
                .as_str()
                .is_some_and(|d| d.starts_with("received_on"))
        );
    }

    let mut corps = scene.mobile(4_000, &[(facture, 4_000)], "MM-HIER");
    corps["received_on"] = json!(hier);
    let paiement = scene.encaisser(corps).await;
    assert_eq!(paiement["received_on"], json!(hier), "{paiement}");
    let saisi = paiement["recorded_at"].as_str().expect("saisie");
    assert_ne!(paiement["paid_at"].as_str(), Some(saisi));

    // Le journal range et filtre par la date de réception.
    let du_jour = scene.encaisser(scene.mobile(1_000, &[], "MM-JOUR")).await;
    assert_eq!(du_jour["paid_at"], du_jour["recorded_at"]);
    let (_, journal) = scene
        .lire(
            &format!("{PAIEMENTS}?from={hier}&to={hier}"),
            &scene.comptable,
        )
        .await;
    assert_eq!(
        (&journal["total"], &journal["items"][0]["id"]),
        (&json!(1), &paiement["id"])
    );
    let (_, journal) = scene
        .lire(&format!("{PAIEMENTS}?sort=paid_at"), &scene.comptable)
        .await;
    assert_eq!(journal["items"][0]["id"], paiement["id"]);

    // Le reçu dit les deux dates, sans heure inventée.
    let recu = paiement["receipt"]["id"].as_str().expect("reçu");
    let (_, piece) = scene
        .lire(&format!("{RECUS}/{recu}"), &scene.comptable)
        .await;
    assert!(piece["snapshot"]["local_time"].is_null(), "{piece}");
    let (statut, _, pdf) = scene
        .banc
        .appeler_brut(
            "GET",
            &format!("{RECUS}/{recu}/pdf"),
            Some(&scene.comptable),
            None,
            &[],
        )
        .await;
    assert_eq!(statut, StatusCode::OK);
    if let Ok(dossier) = std::env::var("DOSSIER_RECUS") {
        std::fs::write(format!("{dossier}/recu-recu-la-veille.pdf"), &pdf).expect("écriture");
    }
    let textes = textes_du_pdf(&pdf).join(" ");
    assert!(
        textes.contains("Argent reçu le") && textes.contains("Enregistré le"),
        "{textes}"
    );
}

#[tokio::test]
#[ignore = "PostgreSQL requis"]
async fn de_l_argent_recu_hier_se_convertit_au_taux_d_hier() {
    let scene = Scene::ouverte().await;
    let ancien = scene.taux("2800").await;
    scene.dater_a_minuit(ancien, 3).await;
    // Un nouveau taux commence souvent à minuit : il ne vaut pas pour la veille.
    let nouveau = scene.taux("3000").await;
    scene.dater_a_minuit(nouveau, 0).await;
    let hier = scene.jour(-1).await;
    let eleve = scene.ecole.eleves_a[0].id;
    let taux_affiche = async |suite: &str| {
        let (_, guichet) = scene
            .lire(
                &format!("{GUICHET}?student_id={eleve}{suite}"),
                &scene.comptable,
            )
            .await;
        guichet["exchange_rate"]["id"].clone()
    };
    assert_eq!(taux_affiche("").await, json!(nouveau));
    assert_eq!(
        taux_affiche(&format!("&received_on={hier}")).await,
        json!(ancien)
    );

    let mut corps = scene.mobile(280_000, &[], "MM-TAUX");
    corps["currency"] = json!("CDF");
    corps["received_on"] = json!(hier);
    corps["exchange_rate_id"] = json!(nouveau);
    refuse(
        scene
            .poster_cle(PAIEMENTS, &scene.comptable, corps.clone())
            .await,
        StatusCode::CONFLICT,
        "EXCHANGE_RATE_OUTDATED",
    );
    corps["exchange_rate_id"] = json!(ancien);
    let paiement = scene.encaisser(corps).await;
    assert_eq!(paiement["base_amount_minor"], 10_000, "{paiement}");
}

#[tokio::test]
#[ignore = "PostgreSQL requis"]
async fn un_cheque_est_un_mode_a_part_avec_son_numero() {
    let scene = Scene::nouvelle().await;
    let cheque = scene
        .creer(
            MODES,
            json!({ "name": "Chèque", "kind": "cheque", "requires_reference": true }),
        )
        .await;
    let mut corps = scene.mobile(5_000, &[], "");
    corps["payment_method_id"] = cheque["id"].clone();
    let (statut, _) = scene
        .poster_cle(PAIEMENTS, &scene.comptable, corps.clone())
        .await;
    assert_eq!(
        statut,
        StatusCode::UNPROCESSABLE_ENTITY,
        "sans numéro de chèque"
    );
    corps["reference"] = json!("CH-0042");
    let paiement = scene.encaisser(corps).await;
    assert_eq!(
        (&paiement["method"]["kind"], &paiement["reference"]),
        (&json!("cheque"), &json!("CH-0042"))
    );
}

#[tokio::test]
#[ignore = "PostgreSQL requis"]
async fn une_annee_cloturee_fige_ses_paiements_et_laisse_encaisser_un_arriere() {
    let scene = Scene::ouverte().await;
    let facture = scene.facture(0, "USD", 10_000).await;
    // 40 USD sur la facture, 10 USD d'avance.
    let paiement = scene
        .encaisser(scene.especes(5_000, "USD", &[(facture, 4_000)]))
        .await;
    let chemin = format!("{PAIEMENTS}/{}", id(&paiement));
    scene.mettre_l_annee("closed").await;

    let (_, fiche) = scene.lire(&chemin, &scene.comptable).await;
    assert_eq!(
        (
            &fiche["year"]["status"],
            &fiche["reversible"],
            &fiche["refundable_minor"]
        ),
        (&json!("closed"), &json!(false), &json!(1_000)),
        "{fiche}"
    );
    refuse(
        scene
            .poster(
                &format!("{chemin}/reverse"),
                &scene.comptable,
                json!({ "reason": "Saisi deux fois" }),
            )
            .await,
        StatusCode::CONFLICT,
        "YEAR_CLOSED",
    );
    let demande = |montant: i64| json!({ "payment_id": id(&paiement), "amount_minor": montant, "reason": "Départ de l'élève" });
    let refus = refuse(
        scene
            .poster_cle(REMBOURSEMENTS, &scene.comptable, demande(1_001))
            .await,
        StatusCode::CONFLICT,
        "YEAR_CLOSED",
    );
    assert_eq!(refus["data"]["refundable_minor"], 1_000);

    // L'arriéré s'encaisse, et l'avance jamais utilisée se rend.
    let solde = scene
        .encaisser(scene.especes(6_000, "USD", &[(facture, 6_000)]))
        .await;
    assert_eq!(solde["status"], "validated");
    assert_eq!(
        scene.etat_facture(facture).await,
        (10_000, 0, "paid".to_string())
    );
    let (statut, corps) = scene
        .poster_cle(REMBOURSEMENTS, &scene.comptable, demande(1_000))
        .await;
    assert_eq!(statut, StatusCode::CREATED, "{corps}");

    scene.mettre_l_annee("active").await;
    let (_, fiche) = scene
        .lire(&format!("{PAIEMENTS}/{}", id(&solde)), &scene.comptable)
        .await;
    assert_eq!(fiche["reversible"], true);
}
