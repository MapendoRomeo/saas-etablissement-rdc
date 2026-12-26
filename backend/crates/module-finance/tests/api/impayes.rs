//! FR-FIN-016 : impayés par niveau, classe, élève et période, et leur export.

use axum::http::StatusCode;
use serde_json::{Value, json};
use socle::banc::textes_du_pdf;

use crate::{Contexte, SOLDES, contexte, id, taille};

const EXPORT: &str = "/api/v1/finance/balances/export";

impl Contexte {
    async fn impayes(&self, filtres: &str) -> Value {
        let (statut, page) = self
            .lire(&format!("{SOLDES}?{filtres}"), &self.comptable)
            .await;
        assert_eq!(statut, StatusCode::OK, "{page}");
        page
    }

    /// Aline (classe A) et Esther (classe B) : 60 USD en retard de dix jours et
    /// 40 USD à venir chacune.
    async fn deux_retards(&self) -> (Value, Value) {
        self.creer_frais(self.saisie_frais("MIN", "USD", &[(5, 6_000), (90, 4_000)]))
            .await;
        (
            self.facture_ancienne(self.ecole.eleves_a[0].id).await,
            self.facture_ancienne(self.ecole.eleves_b[0].id).await,
        )
    }
}

#[tokio::test]
#[ignore = "PostgreSQL requis"]
async fn les_impayes_se_filtrent_par_niveau_classe_eleve_et_periode() {
    let c = contexte().await;
    c.deux_retards().await;
    let tous = c.impayes("").await;
    assert_eq!(
        (&tous["total"], &tous["items"][0]["level"]),
        (&json!(2), &json!("secondaire"))
    );
    assert_eq!(
        tous["totals"],
        json!([{ "currency": "USD", "balance_minor": 20_000, "overdue_minor": 12_000 }])
    );

    assert_eq!(c.impayes("level=secondaire").await["total"], 2);
    assert_eq!(c.impayes("level=primaire").await["total"], 0);
    let (statut, _) = c.lire(&format!("{SOLDES}?level=lycee"), &c.comptable).await;
    assert_eq!(statut, StatusCode::UNPROCESSABLE_ENTITY);

    let aline = c.ecole.eleves_a[0].id;
    for filtre in [
        format!("class_id={}", c.ecole.classe_a),
        format!("student_id={aline}"),
        "q=kabila".to_string(),
    ] {
        let page = c.impayes(&filtre).await;
        assert_eq!(page["total"], 1, "{filtre} : {page}");
        assert_eq!(page["items"][0]["student"]["id"], json!(aline));
    }

    // Une période ne compte que les échéances qui tombent dedans.
    let passee = c
        .impayes(&format!("from={}&to={}", c.dans(-15), c.dans(-1)))
        .await;
    assert_eq!(
        passee["totals"],
        json!([{ "currency": "USD", "balance_minor": 12_000, "overdue_minor": 12_000 }])
    );
    let future = c.impayes(&format!("from={}", c.dans(1))).await;
    assert_eq!(
        future["items"][0]["currency_totals"][0]["balance_minor"],
        4_000
    );
    assert_eq!(future["totals"][0]["overdue_minor"], 0);
    assert_eq!(
        c.impayes(&format!("from={}&to={}", c.dans(100), c.dans(120)))
            .await["total"],
        0
    );
    let (statut, _) = c
        .lire(
            &format!("{SOLDES}?from={}&to={}", c.dans(5), c.dans(1)),
            &c.comptable,
        )
        .await;
    assert_eq!(statut, StatusCode::UNPROCESSABLE_ENTITY);
}

#[tokio::test]
#[ignore = "PostgreSQL requis"]
async fn les_impayes_et_les_factures_se_trient_dans_les_deux_sens() {
    let c = contexte().await;
    c.deux_retards().await;
    let noms = |page: &Value| -> Vec<String> {
        page["items"]
            .as_array()
            .expect("items")
            .iter()
            .map(|ligne| {
                ligne["student"]["display_name"]
                    .as_str()
                    .expect("nom")
                    .to_string()
            })
            .collect()
    };
    let croissant = noms(&c.impayes("sort=student").await);
    let mut inverse = noms(&c.impayes("sort=-student").await);
    inverse.reverse();
    assert_eq!(croissant, inverse);
    assert_ne!(croissant[0], croissant[1]);
    for tri in ["student", "class", "total", "balance", "due", "number"] {
        let mut listes = Vec::new();
        for sens in ["", "-"] {
            let (statut, page) = c
                .lire(
                    &format!("{}?sort={sens}{tri}", crate::FACTURES),
                    &c.comptable,
                )
                .await;
            assert_eq!(statut, StatusCode::OK, "{tri} : {page}");
            assert_eq!(page["total"], 2);
            listes.push(noms(&page));
        }
        if tri == "student" {
            assert_eq!(listes[0], croissant);
            assert_ne!(listes[0], listes[1]);
        }
    }
}

#[tokio::test]
#[ignore = "PostgreSQL requis"]
async fn les_impayes_s_exportent_en_tableur_et_en_pdf_avec_leurs_filtres() {
    let c = contexte().await;
    c.deux_retards().await;
    let telecharger = async |format: &str, filtres: &str| {
        c.banc
            .appeler_brut(
                "GET",
                &format!("{EXPORT}?format={format}&{filtres}"),
                Some(&c.comptable),
                None,
                &[],
            )
            .await
    };
    let (statut, entetes, csv) = telecharger("csv", "").await;
    assert_eq!(statut, StatusCode::OK);
    let nom = entetes["content-disposition"].to_str().expect("nom");
    assert!(nom.contains("impayes-") && nom.contains(".csv"), "{nom}");
    let csv = String::from_utf8(csv).expect("UTF-8");
    let lignes: Vec<&str> = csv.trim_start_matches('\u{FEFF}').lines().collect();
    assert_eq!(lignes.len(), 3, "{csv}");
    assert!(lignes[0].starts_with("Élève;Matricule;Niveau;Classe;"));
    let aline = lignes
        .iter()
        .find(|ligne| ligne.contains("Kabila Aline"))
        .expect("Aline");
    assert!(
        aline.contains(";Secondaire;") && aline.contains(";60,00;100,00;0;0;"),
        "{aline}"
    );

    let classe = format!("class_id={}", c.ecole.classe_a);
    let (statut, _, classeur) = telecharger("xlsx", &classe).await;
    assert_eq!(statut, StatusCode::OK);
    assert!(classeur.starts_with(b"PK"));

    let (statut, _, pdf) = telecharger("pdf", &classe).await;
    assert_eq!(statut, StatusCode::OK);
    if let Ok(dossier) = std::env::var("DOSSIER_RECUS") {
        std::fs::write(format!("{dossier}/impayes.pdf"), &pdf).expect("écriture");
    }
    let textes = textes_du_pdf(&pdf).join(" ");
    assert!(
        textes.contains("Kabila Aline") && textes.contains("1 élève"),
        "{textes}"
    );

    let (statut, _, _) = telecharger("doc", "").await;
    assert_eq!(statut, StatusCode::UNPROCESSABLE_ENTITY);
    let (statut, _, refus) = telecharger("csv", "level=primaire").await;
    assert_eq!(statut, StatusCode::UNPROCESSABLE_ENTITY);
    assert!(String::from_utf8_lossy(&refus).contains("REPORT_EMPTY"));
    assert_eq!(c.banc.audits("balances.exported").await, 3);

    // Un parent lit ses factures, il n'exporte pas celles de l'école.
    let (statut, _) = c.lire(EXPORT, &c.ecole.parent).await;
    assert_eq!(statut, StatusCode::FORBIDDEN);
}

#[tokio::test]
#[ignore = "PostgreSQL requis"]
async fn des_brouillons_gardes_s_emettent_ensemble_une_seule_fois() {
    let c = contexte().await;
    c.frais_simple("MIN", "USD", 10_000).await;
    let (statut, lot) = c
        .facturer(
            crate::LOT,
            json!({ "class_id": c.ecole.classe_a, "issue": false }),
        )
        .await;
    assert_eq!(statut, StatusCode::CREATED, "{lot}");
    assert_eq!(lot["issued"], false);
    assert!(
        c.banc
            .notifications(&c.ecole.parent, "invoice.issued")
            .await
            .is_empty()
    );
    let ids: Vec<Value> = lot["invoices"]
        .as_array()
        .expect("factures")
        .iter()
        .map(|facture| facture["id"].clone())
        .collect();
    assert!(ids.len() > 1 && lot["invoices"][0]["number"].is_null());

    let chemin = format!("{}/issue", crate::LOT);
    let emettre = |compte| c.poster(&chemin, compte, json!({ "invoice_ids": ids }));
    assert_eq!(emettre(&c.ecole.parent).await.0, StatusCode::FORBIDDEN);
    let (statut, emises) = emettre(&c.comptable).await;
    assert_eq!(statut, StatusCode::OK, "{emises}");
    assert_eq!(emises["issued_count"], ids.len());
    assert_eq!(taille(&emises["invoices"]), ids.len());
    assert_eq!(
        c.banc
            .notifications(&c.ecole.parent, "invoice.issued")
            .await
            .len(),
        1
    );
    let (statut, refus) = emettre(&c.comptable).await;
    assert_eq!(
        (statut, &refus["code"]),
        (StatusCode::CONFLICT, &json!("INVOICE_NOT_DRAFT"))
    );
    let (statut, _) = c
        .poster(&chemin, &c.comptable, json!({ "invoice_ids": [] }))
        .await;
    assert_eq!(statut, StatusCode::UNPROCESSABLE_ENTITY);
    let trop: Vec<uuid::Uuid> = (0..201).map(|_| uuid::Uuid::now_v7()).collect();
    let (statut, refus) = c
        .poster(&chemin, &c.comptable, json!({ "invoice_ids": trop }))
        .await;
    assert_eq!(statut, StatusCode::UNPROCESSABLE_ENTITY);
    assert!(
        refus["message"].as_str().is_some_and(|m| m.contains("200")),
        "{refus}"
    );
}

#[tokio::test]
#[ignore = "PostgreSQL requis"]
async fn une_facture_echelonnee_puis_soldee_garde_sa_derniere_date_accordee() {
    let c = contexte().await;
    c.frais_simple("MIN", "USD", 10_000).await;
    let facture = c.facture_emise(c.ecole.eleves_a[0].id).await;
    c.echeancier(&facture, &[(15, 4_000), (75, 6_000)]).await;
    c.encaisser(&facture, 10_000).await;
    let vue = c.relire(&facture).await;
    assert_eq!(vue["status"], "paid");
    assert_eq!(vue["due_date"], json!(c.dans(75)), "{vue}");
    let (_, liste) = c.lire(crate::FACTURES, &c.comptable).await;
    assert_eq!(liste["items"][0]["due_date"], json!(c.dans(75)));
    assert_eq!(liste["items"][0]["id"], json!(id(&facture)));
}
