//! Catalogue, rattachements aux contrats et avances (US-14-01, FR-HR-007).

use axum::http::StatusCode;
use chrono::Days;
use serde_json::json;
use uuid::Uuid;

use crate::outils::{AVANCES, Paie, RUBRIQUES, uuid};

#[tokio::test]
#[ignore = "PostgreSQL requis"]
async fn une_rubrique_se_cree_se_modifie_et_garde_sa_version() {
    let paie = Paie::nouvelle().await;
    let saisie = json!({
        "code": "transp", "name": "  Transport ", "kind": "earning",
        "calculation_type": "fixed", "default_amount_minor": 3_000, "currency": "USD",
        "mandatory": true,
    });
    let (statut, creee) = paie
        .poster(RUBRIQUES, &paie.comptable, saisie.clone())
        .await;
    assert_eq!(statut, StatusCode::CREATED, "{creee}");
    assert_eq!(creee["code"], "TRANSP");
    assert_eq!(creee["name"], "Transport");
    assert_eq!(creee["default_amount_minor"], 3_000);
    assert_eq!(
        (&creee["mandatory"], &creee["used"]),
        (&json!(true), &json!(false))
    );

    let (statut, corps) = paie.poster(RUBRIQUES, &paie.comptable, saisie).await;
    assert_eq!(
        (statut, &corps["code"]),
        (StatusCode::CONFLICT, &json!("COMPONENT_CODE_EXISTS"))
    );

    let chemin = format!("{RUBRIQUES}/{}", creee["id"].as_str().expect("id"));
    let modification = json!({
        "code": "TRANSP", "name": "Transport", "kind": "earning", "calculation_type": "fixed",
        "default_amount_minor": 4_000, "currency": "USD", "version": 1,
    });
    let (statut, corps) = paie
        .banc
        .appeler("PUT", &chemin, &paie.comptable, Some(modification.clone()))
        .await;
    assert_eq!(statut, StatusCode::OK, "{corps}");
    assert_eq!(
        (&corps["version"], &corps["default_amount_minor"]),
        (&json!(2), &json!(4_000))
    );
    let (statut, corps) = paie
        .banc
        .appeler("PUT", &chemin, &paie.comptable, Some(modification))
        .await;
    assert_eq!(
        (statut, &corps["code"]),
        (StatusCode::CONFLICT, &json!("VERSION_CONFLICT"))
    );

    assert_eq!(
        paie.voir(RUBRIQUES).await["items"].as_array().map(Vec::len),
        Some(1)
    );
    assert_eq!(paie.banc.audits("payroll.component_saved").await, 2);
}

#[tokio::test]
#[ignore = "PostgreSQL requis"]
async fn les_erreurs_de_saisie_d_une_rubrique_sont_signalees_ensemble() {
    let paie = Paie::nouvelle().await;
    let (statut, corps) = paie
        .poster(
            RUBRIQUES,
            &paie.comptable,
            json!({
                "code": "é", "name": "", "kind": "earning", "calculation_type": "percentage",
                "base": "gross", "default_percentage": "120",
            }),
        )
        .await;
    assert_eq!(statut, StatusCode::UNPROCESSABLE_ENTITY);
    let details = corps["details"].to_string();
    for champ in ["code :", "name :", "base :", "default_percentage :"] {
        assert!(details.contains(champ), "{champ} absent de {details}");
    }
}

#[tokio::test]
#[ignore = "PostgreSQL requis"]
async fn une_rubrique_utilisee_ne_change_plus_de_nature() {
    let paie = Paie::nouvelle().await;
    let (_, contrat) = paie.salarie("Kabila", 40_000).await;
    let id = paie.pourcentage(contrat, "RET", "deduction", "5").await;
    let (statut, corps) = paie
        .banc
        .appeler(
            "PUT",
            &format!("{RUBRIQUES}/{id}"),
            &paie.comptable,
            Some(json!({
                "code": "RET", "name": "Rubrique RET", "kind": "earning",
                "calculation_type": "percentage", "default_percentage": "5", "version": 1,
            })),
        )
        .await;
    assert_eq!(
        (statut, &corps["code"]),
        (StatusCode::CONFLICT, &json!("PAYROLL_COMPONENT_USED"))
    );
}

#[tokio::test]
#[ignore = "PostgreSQL requis"]
async fn les_rubriques_d_un_contrat_sont_datees_et_se_remplacent_sans_effacer_l_historique() {
    let paie = Paie::nouvelle().await;
    let (_, contrat) = paie.salarie("Kabila", 40_000).await;
    let id = paie.pourcentage(contrat, "RET", "deduction", "5").await;
    let chemin = format!("/api/v1/payroll/contracts/{contrat}/components");

    let suite = json!({
        "component_id": id, "percentage": "6.5", "effective_from": paie.debut,
        "reason": "Nouveau taux du conseil",
    });
    let (statut, corps) = paie.poster(&chemin, &paie.comptable, suite.clone()).await;
    assert_eq!(
        (statut, &corps["code"]),
        (StatusCode::CONFLICT, &json!("PAYROLL_COMPONENT_OVERLAP"))
    );
    let mut remplacement = suite;
    remplacement["replace_current"] = json!(true);
    let nouvelle = paie.rattacher(contrat, remplacement).await;
    assert_eq!(nouvelle["percentage"], "6.5");

    let corps = paie.voir(&chemin).await;
    let lignes = corps["items"].as_array().expect("lignes");
    assert_eq!(lignes.len(), 2);
    let veille = paie.debut - Days::new(1);
    assert_eq!(lignes[1]["effective_to"], json!(veille));
    assert_eq!(
        lignes[1]["percentage"], "5",
        "l'ancienne valeur reste lisible"
    );

    // Fin puis suppression d'un rattachement jamais payé.
    let ligne = nouvelle["id"].as_str().expect("id");
    let (statut, corps) = paie
        .poster(
            &format!("{chemin}/{ligne}/end"),
            &paie.comptable,
            json!({ "effective_to": paie.fin }),
        )
        .await;
    assert_eq!(
        (statut, &corps["effective_to"]),
        (StatusCode::OK, &json!(paie.fin))
    );
    let (statut, _) = paie
        .banc
        .appeler(
            "DELETE",
            &format!("{chemin}/{ligne}"),
            &paie.comptable,
            None,
        )
        .await;
    assert_eq!(statut, StatusCode::NO_CONTENT);
    assert_eq!(
        paie.banc.audits("payroll.contract_component_saved").await,
        4
    );
}

#[tokio::test]
#[ignore = "PostgreSQL requis"]
async fn un_montant_fixe_suit_la_devise_du_contrat() {
    let paie = Paie::nouvelle().await;
    let employe = paie.employe("Mbuyi", "Benoît", None).await;
    let contrat = paie.contrat(employe, 900_000, "CDF").await;
    let id = paie
        .rubrique(json!({
            "code": "TRANSP", "name": "Transport", "kind": "earning",
            "calculation_type": "fixed", "default_amount_minor": 3_000, "currency": "USD",
        }))
        .await;
    let chemin = format!("/api/v1/payroll/contracts/{contrat}/components");
    let saisie = json!({
        "component_id": id, "effective_from": paie.debut, "reason": "Transport du personnel",
    });
    let (statut, corps) = paie.poster(&chemin, &paie.comptable, saisie).await;
    assert_eq!(
        (statut, &corps["code"]),
        (
            StatusCode::UNPROCESSABLE_ENTITY,
            &json!("PAYROLL_CURRENCY_MISMATCH")
        )
    );
    let ligne = paie
        .rattacher(
            contrat,
            json!({ "component_id": id, "amount_minor": 80_000, "effective_from": paie.debut }),
        )
        .await;
    assert_eq!(
        (&ligne["amount_minor"], &ligne["currency"]),
        (&json!(80_000), &json!("CDF"))
    );
}

#[tokio::test]
#[ignore = "PostgreSQL requis"]
async fn une_rubrique_s_applique_a_tous_les_contrats_a_partir_d_une_date() {
    let paie = Paie::nouvelle().await;
    let (_, premier) = paie.salarie("Kabila", 40_000).await;
    let (_, second) = paie.salarie("Mbuyi", 60_000).await;
    let francs = paie.employe("Ngoy", "Henri", None).await;
    paie.contrat(francs, 900_000, "CDF").await;
    let retenue = paie.pourcentage(premier, "RET", "deduction", "5").await;

    let chemin = format!("{RUBRIQUES}/{retenue}/apply");
    let saisie = json!({
        "effective_from": paie.debut, "percentage": "7", "reason": "Nouveau taux du conseil",
    });
    let (statut, corps) = paie.poster(&chemin, &paie.comptable, saisie.clone()).await;
    assert_eq!(statut, StatusCode::OK, "{corps}");
    assert_eq!(
        (&corps["applied"], &corps["unchanged"]),
        (&json!(3), &json!(0))
    );
    let (_, corps) = paie.poster(&chemin, &paie.comptable, saisie).await;
    assert_eq!(
        (&corps["applied"], &corps["unchanged"]),
        (&json!(0), &json!(3)),
        "sans doublon"
    );

    let lignes = paie
        .voir(&format!("/api/v1/payroll/contracts/{premier}/components"))
        .await;
    let taux: Vec<_> = lignes["items"]
        .as_array()
        .expect("lignes")
        .iter()
        .map(|ligne| ligne["percentage"].clone())
        .collect();
    assert_eq!(taux, [json!("7"), json!("5")]);

    // Un montant fixe ne touche que les contrats de sa devise.
    let transport = paie
        .rubrique(json!({
            "code": "TRANSP", "name": "Transport", "kind": "earning",
            "calculation_type": "fixed", "default_amount_minor": 3_000, "currency": "USD",
        }))
        .await;
    let (statut, corps) = paie
        .poster(
            &format!("{RUBRIQUES}/{transport}/apply"),
            &paie.comptable,
            json!({ "effective_from": paie.debut, "reason": "Transport du personnel" }),
        )
        .await;
    assert_eq!(statut, StatusCode::OK, "{corps}");
    assert_eq!(
        (&corps["applied"], &corps["other_currency"]),
        (&json!(2), &json!(1))
    );
    let corps = paie
        .voir(&format!("/api/v1/payroll/contracts/{second}/components"))
        .await;
    assert_eq!(corps["items"].as_array().map(Vec::len), Some(2));
}

#[tokio::test]
#[ignore = "PostgreSQL requis"]
async fn une_avance_exige_deux_personnes_et_la_devise_du_contrat() {
    let paie = Paie::nouvelle().await;
    let (employe, _) = paie.salarie("Kabila", 40_000).await;
    let sans_contrat = paie.employe("Mbuyi", "Benoît", None).await;
    let demande = |employe: Uuid, devise: &str| {
        json!({
            "employee_id": employe, "amount_minor": 10_000, "currency": devise,
            "installment_minor": 2_500, "reason": "Loyer",
        })
    };
    for (corps, code) in [
        (demande(employe, "CDF"), "PAYROLL_CURRENCY_MISMATCH"),
        (demande(sans_contrat, "USD"), "NO_ACTIVE_CONTRACT"),
        (demande(Uuid::now_v7(), "USD"), "VALIDATION_ERROR"),
    ] {
        let (statut, corps) = paie.poster(AVANCES, &paie.comptable, corps).await;
        assert_eq!(
            (statut, &corps["code"]),
            (StatusCode::UNPROCESSABLE_ENTITY, &json!(code))
        );
    }

    // Le propriétaire a les deux permissions : seule la séparation l'arrête.
    let (statut, avance) = paie
        .poster(AVANCES, &paie.banc.directeur, demande(employe, "USD"))
        .await;
    assert_eq!(statut, StatusCode::CREATED, "{avance}");
    assert_eq!(
        (&avance["status"], &avance["can_approve"]),
        (&json!("requested"), &json!(false))
    );
    let chemin = format!("{AVANCES}/{}/approve", avance["id"].as_str().expect("id"));
    let (statut, corps) = paie.poster(&chemin, &paie.banc.directeur, json!({})).await;
    assert_eq!(
        (statut, &corps["code"]),
        (StatusCode::CONFLICT, &json!("SEPARATION_OF_DUTIES"))
    );
    let (statut, corps) = paie.poster(&chemin, &paie.directeur, json!({})).await;
    assert_eq!(
        (statut, &corps["status"]),
        (StatusCode::OK, &json!("approved"))
    );
    let (statut, corps) = paie.poster(&chemin, &paie.directeur, json!({})).await;
    assert_eq!(
        (statut, &corps["code"]),
        (StatusCode::CONFLICT, &json!("ADVANCE_ALREADY_PROCESSED"))
    );
    assert_eq!(paie.banc.audits("payroll.advance_requested").await, 1);
    assert_eq!(paie.banc.audits("payroll.advance_approved").await, 1);
}

#[tokio::test]
#[ignore = "PostgreSQL requis"]
async fn nul_n_approuve_sa_propre_avance() {
    let paie = Paie::nouvelle().await;
    let employe = paie
        .employe("Kalala", "Grâce", Some(paie.directeur.user_id))
        .await;
    paie.contrat(employe, 60_000, "USD").await;
    let (_, avance) = paie
        .poster(
            AVANCES,
            &paie.comptable,
            json!({
                "employee_id": employe, "amount_minor": 10_000, "currency": "USD",
                "reason": "Loyer",
            }),
        )
        .await;
    let chemin = format!("{AVANCES}/{}/approve", avance["id"].as_str().expect("id"));
    let (statut, corps) = paie.poster(&chemin, &paie.directeur, json!({})).await;
    assert_eq!(
        (statut, &corps["code"]),
        (StatusCode::CONFLICT, &json!("SEPARATION_OF_DUTIES"))
    );
}

#[tokio::test]
#[ignore = "PostgreSQL requis"]
async fn une_avance_retenue_par_une_paie_approuvee_ne_s_annule_plus() {
    let paie = Paie::nouvelle().await;
    let (employe, _) = paie.salarie("Kabila", 40_000).await;
    let libre = paie.avance(employe, 1_000).await;
    let annuler = |id: Uuid| format!("{AVANCES}/{id}/cancel");
    let motif = json!({ "reason": "Demande retirée par l'employé" });
    let (statut, _) = paie
        .poster(&annuler(libre), &paie.comptable, motif.clone())
        .await;
    assert_eq!(
        statut,
        StatusCode::FORBIDDEN,
        "revenir sur un accord revient à l'approbateur"
    );
    let (statut, corps) = paie
        .poster(&annuler(libre), &paie.directeur, motif.clone())
        .await;
    assert_eq!(
        (statut, &corps["status"]),
        (StatusCode::OK, &json!("cancelled"))
    );

    let retenue = paie.avance(employe, 5_000).await;
    let cycle = paie.cycle().await;
    paie.calculer(cycle).await;
    paie.approuver(cycle).await;
    let (statut, corps) = paie.poster(&annuler(retenue), &paie.directeur, motif).await;
    assert_eq!(
        (statut, &corps["code"]),
        (StatusCode::CONFLICT, &json!("ADVANCE_ALREADY_USED"))
    );
    assert_eq!(paie.reste(retenue).await, (5_000, "approved".into()));
    let corps = paie.voir(&format!("{AVANCES}?status=approved")).await;
    assert_eq!(uuid(&corps["items"][0]["id"]), retenue);
    assert_eq!(corps["items"][0]["reserved_minor"], 5_000);
    assert_eq!(paie.banc.audits("payroll.advance_cancelled").await, 1);
}
