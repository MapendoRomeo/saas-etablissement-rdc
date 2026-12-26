//! Motif et pièce d'une prime, d'une retenue, d'une avance, d'une absence (FR-HR-007).

use axum::http::StatusCode;
use chrono::Months;
use serde_json::{Value, json};
use uuid::Uuid;

use crate::outils::{AVANCES, Paie, VARIABLES, uuid};

/// Pièce rattachée au contrat, ou à l'école sans contrat : ce qui montre un salaire se
/// lit avec `salary.read`.
async fn piece(paie: &Paie, contrat: Option<Uuid>, statut: &'static str) -> Uuid {
    let id = Uuid::now_v7();
    sqlx::query(
        "INSERT INTO documents
             (id, tenant_id, owner_type, owner_id, category, title, original_filename, mime_type,
              size_bytes, storage_path, checksum_sha256, access_level, status, scan_result,
              scanned_at, uploaded_by)
         SELECT $1, $2, CASE WHEN $3::uuid IS NULL THEN 'school' ELSE 'contract' END, $3,
                CASE WHEN $3::uuid IS NULL THEN 'payroll_proof' ELSE 'other' END, 'Décision',
                'decision.pdf', 'application/pdf', 10, $4, repeat('0', 64), 'restricted', $6,
                CASE WHEN $6 = 'available' THEN 'clean' END,
                CASE WHEN $6 = 'available' THEN now() END, $5",
    )
    .bind(id)
    .bind(paie.banc.tenant)
    .bind(contrat)
    .bind(id.to_string())
    .bind(paie.comptable.user_id)
    .bind(statut)
    .execute(&paie.banc.admin)
    .await
    .expect("document");
    id
}

async fn piece_du_contrat(paie: &Paie, contrat: Uuid) -> Uuid {
    piece(paie, Some(contrat), "available").await
}

/// Une décision vaut pour tous les contrats. Elle se cite dès son dépôt, et ne se montre
/// qu'une fois contrôlée par l'antivirus.
#[tokio::test]
#[ignore = "PostgreSQL requis"]
async fn une_prime_appliquee_a_tous_cite_une_seule_decision() {
    let paie = Paie::nouvelle().await;
    let (_, kabila) = paie.salarie("Kabila", 40_000).await;
    let (_, mbuyi) = paie.salarie("Mbuyi", 60_000).await;
    let decision = piece(&paie, None, "uploaded").await;
    let prime = paie
        .rubrique(json!({
            "code": "PRIME", "name": "Prime de rentrée", "kind": "earning",
            "calculation_type": "percentage", "default_percentage": "5",
        }))
        .await;
    let chemin = format!("/api/v1/payroll/components/{prime}/apply");
    let mut corps = json!({
        "effective_from": paie.debut, "reason": "Décision du conseil de gestion",
        "document_id": Uuid::now_v7(),
    });
    let (statut, reponse) = paie.poster(&chemin, &paie.comptable, corps.clone()).await;
    assert_eq!(statut, StatusCode::UNPROCESSABLE_ENTITY, "{reponse}");
    corps["document_id"] = json!(decision);
    let (statut, reponse) = paie.poster(&chemin, &paie.comptable, corps).await;
    assert_eq!(statut, StatusCode::OK, "{reponse}");
    assert_eq!(reponse["applied"], 2);
    for statut in ["uploaded", "available"] {
        sqlx::query(
            "UPDATE documents SET status = $2, scan_result = CASE WHEN $2 = 'available'
                    THEN 'clean' END, scanned_at = CASE WHEN $2 = 'available' THEN now() END
             WHERE id = $1",
        )
        .bind(decision)
        .bind(statut)
        .execute(&paie.banc.admin)
        .await
        .expect("analyse");
        for contrat in [kabila, mbuyi] {
            let lignes = paie
                .voir(&format!("/api/v1/payroll/contracts/{contrat}/components"))
                .await;
            let attendue = if statut == "available" {
                json!(decision)
            } else {
                Value::Null
            };
            assert_eq!(lignes["items"][0]["document_id"], attendue, "{statut}");
        }
    }
}

#[tokio::test]
#[ignore = "PostgreSQL requis"]
async fn une_prime_et_une_retenue_disent_pourquoi_et_gardent_leur_piece() {
    let paie = Paie::nouvelle().await;
    let (_, contrat) = paie.salarie("Kabila", 40_000).await;
    let document = piece_du_contrat(&paie, contrat).await;
    let chemin = format!("/api/v1/payroll/contracts/{contrat}/components");
    let debut = json!(paie.debut - Months::new(6));
    for (code, nature, motif_exige) in [
        ("PRIME", "earning", true),
        ("RET", "deduction", true),
        ("PAT", "employer_contribution", false),
    ] {
        let rubrique = paie
            .rubrique(json!({
                "code": code, "name": format!("Rubrique {code}"), "kind": nature,
                "calculation_type": "percentage", "default_percentage": "5",
            }))
            .await;
        let mut corps = json!({ "component_id": rubrique, "effective_from": debut, "reason": " " });
        let (statut, reponse) = paie.poster(&chemin, &paie.comptable, corps.clone()).await;
        if !motif_exige {
            assert_eq!(statut, StatusCode::CREATED, "{reponse}");
            continue;
        }
        assert_eq!(statut, StatusCode::UNPROCESSABLE_ENTITY, "{code}");
        assert!(
            reponse["details"].to_string().contains("reason"),
            "{reponse}"
        );
        // Appliquée d'un coup à tous les contrats, elle le dit aussi.
        let tous = json!({ "effective_from": debut });
        let (statut, _) = paie
            .poster(
                &format!("/api/v1/payroll/components/{rubrique}/apply"),
                &paie.comptable,
                tous,
            )
            .await;
        assert_eq!(statut, StatusCode::UNPROCESSABLE_ENTITY, "{code}");

        corps["reason"] = json!("Décision du conseil de gestion");
        corps["document_id"] = json!(Uuid::now_v7());
        let (statut, reponse) = paie.poster(&chemin, &paie.comptable, corps.clone()).await;
        assert_eq!(statut, StatusCode::UNPROCESSABLE_ENTITY);
        assert!(
            reponse["details"].to_string().contains("document_id"),
            "{reponse}"
        );
        corps["document_id"] = json!(document);
        let (statut, reponse) = paie.poster(&chemin, &paie.comptable, corps).await;
        assert_eq!(statut, StatusCode::CREATED, "{reponse}");
        assert_eq!(
            (&reponse["reason"], &reponse["document_id"]),
            (&json!("Décision du conseil de gestion"), &json!(document))
        );
    }
    // Citée, la pièce ne se supprime plus.
    let (statut, corps) = paie
        .banc
        .appeler(
            "DELETE",
            &format!("/api/v1/documents/{document}"),
            &paie.banc.directeur,
            None,
        )
        .await;
    assert_eq!(
        (statut, &corps["code"]),
        (StatusCode::CONFLICT, &json!("DOCUMENT_IN_USE"))
    );
}

#[tokio::test]
#[ignore = "PostgreSQL requis"]
async fn la_piece_d_une_avance_ou_d_une_absence_ne_se_cite_qu_a_qui_voit_les_salaires() {
    let paie = Paie::nouvelle().await;
    let (employe, contrat) = paie.salarie("Kabila", 40_000).await;
    let document = piece_du_contrat(&paie, contrat).await;
    let demande = json!({
        "employee_id": employe, "amount_minor": 5_000, "currency": "USD",
        "request_date": paie.debut, "reason": "Soins de santé", "document_id": document,
    });
    let (statut, corps) = paie.poster(AVANCES, &paie.comptable, demande).await;
    assert_eq!(statut, StatusCode::CREATED, "{corps}");
    assert_eq!(corps["document_id"], json!(document));
    let (_, liste) = paie.lire(AVANCES, &paie.directeur).await;
    assert_eq!(liste["items"][0]["reason"], "Soins de santé");
    assert_eq!(
        liste["items"][0]["document_id"],
        Value::Null,
        "la direction approuve sans voir les salaires"
    );

    let absence = json!({
        "employee_id": employe, "kind": "absence", "quantity": "2", "reason": "Grève",
        "document_id": document,
    });
    let corps = paie.saisir(absence).await;
    assert_eq!(corps["document_id"], json!(document));
    let liste = paie
        .voir(&format!("{VARIABLES}?month={}", paie.mois_saisi()))
        .await;
    assert_eq!(liste["items"][0]["document_id"], json!(document));
    let inconnue = json!({
        "employee_id": employe, "kind": "absence", "quantity": "1",
        "document_id": Uuid::now_v7(),
    });
    let (statut, corps) = paie.saisie(inconnue).await;
    assert_eq!(statut, StatusCode::UNPROCESSABLE_ENTITY, "{corps}");
}

#[tokio::test]
#[ignore = "PostgreSQL requis"]
async fn une_liste_se_trie_sans_reveler_les_salaires_et_compte_au_dela_de_sa_fin() {
    let paie = Paie::nouvelle().await;
    let (kabila, _) = paie.salarie("Kabila", 60_000).await;
    let (mbuyi, _) = paie.salarie("Mbuyi", 40_000).await;
    paie.avance(kabila, 5_000).await;
    paie.avance(mbuyi, 9_000).await;
    let noms = async |chemin: String, compte| {
        let (statut, corps) = paie.lire(&chemin, compte).await;
        assert_eq!(statut, StatusCode::OK, "{corps}");
        corps["items"]
            .as_array()
            .expect("lignes")
            .iter()
            .map(|ligne| {
                let nom = ligne["display_name"].as_str();
                let nom = nom.or(ligne["employee"]["display_name"].as_str());
                nom.unwrap_or_default()
                    .split(' ')
                    .next()
                    .unwrap_or_default()
                    .to_string()
            })
            .collect::<Vec<_>>()
    };
    const EMPLOYES: &str = "/api/v1/payroll/employees";
    for (chemin, attendu) in [
        (format!("{EMPLOYES}?sort=salary"), ["Mbuyi", "Kabila"]),
        (format!("{EMPLOYES}?sort=-salary"), ["Kabila", "Mbuyi"]),
        (format!("{EMPLOYES}?sort=-name"), ["Mbuyi", "Kabila"]),
        (format!("{AVANCES}?sort=amount"), ["Kabila", "Mbuyi"]),
        (format!("{AVANCES}?sort=-remaining"), ["Mbuyi", "Kabila"]),
        (format!("{AVANCES}?sort=employee"), ["Kabila", "Mbuyi"]),
    ] {
        assert_eq!(
            noms(chemin.clone(), &paie.comptable).await,
            attendu,
            "{chemin}"
        );
    }
    // La direction ne voit pas les salaires : leur ordre les trahirait.
    let ordre = noms(format!("{EMPLOYES}?sort=salary"), &paie.directeur).await;
    assert_eq!(ordre, ["Kabila", "Mbuyi"], "ordre du nom");

    let cycle = paie.cycle_verse().await;
    for chemin in [
        EMPLOYES.to_string(),
        AVANCES.to_string(),
        "/api/v1/payroll/runs".into(),
        format!("/api/v1/payroll/runs/{cycle}/items"),
        format!("/api/v1/payroll/employees/{kabila}/payslips"),
    ] {
        let premiere = paie.voir(&chemin).await["total"].clone();
        let corps = paie.voir(&format!("{chemin}?page=9")).await;
        assert_eq!(corps["items"], json!([]), "{chemin}");
        assert_eq!(corps["total"], premiere, "{chemin} : {corps}");
        assert_ne!(premiere, json!(0), "{chemin}");
    }
    let suivant = json!({
        "period_start": paie.fin + chrono::Days::new(1),
        "period_end": paie.debut + Months::new(2) - chrono::Days::new(1),
    });
    let (_, corps) = paie
        .poster("/api/v1/payroll/runs", &paie.comptable, suivant)
        .await;
    let suivant = uuid(&corps["id"]);
    for (tri, attendu) in [("period", cycle), ("-paid_at", cycle), ("-period", suivant)] {
        let corps = paie.voir(&format!("/api/v1/payroll/runs?sort={tri}")).await;
        assert_eq!(corps["items"][0]["id"], json!(attendu), "{tri}");
    }
}
