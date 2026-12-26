use axum::http::StatusCode;
use serde_json::{Value, json};

use crate::{banc, dernier_audit, refuse};

#[tokio::test]
#[ignore = "PostgreSQL requis"]
async fn chaque_lecture_medicale_est_auditee_et_le_contenu_n_en_sort_pas() {
    let (banc, ecole) = banc().await;
    let fiche = format!("/api/v1/students/{}", ecole.eleves_a[0].id);
    let sante = format!("{fiche}/medical");
    let (statut, vide) = banc.appeler("GET", &sante, &banc.directeur, None).await;
    assert_eq!(statut, StatusCode::OK, "{vide}");
    assert_eq!(
        (&vide["version"], &vide["allergies"]),
        (&json!(0), &Value::Null)
    );
    assert_eq!(banc.audits("student.medical_read").await, 1);

    let mut saisie = json!({
        "blood_type": "O+", "allergies": "Arachides (choc)", "conditions": "Asthme",
        "emergency_contact_name": "Irène Kabila", "emergency_contact_phone": "0991234567",
        "consent": true, "version": 0,
    });
    let (statut, corps) = banc
        .appeler("PUT", &sante, &banc.directeur, Some(saisie.clone()))
        .await;
    assert_eq!(statut, StatusCode::OK, "{corps}");
    assert_eq!(corps["version"], 1);
    assert_eq!(corps["emergency_contact_phone"], "+243991234567");
    assert!(corps["consent_at"].is_string());
    refuse(
        &banc,
        "PUT",
        &sante,
        &banc.directeur,
        Some(saisie.clone()),
        (StatusCode::CONFLICT, "VERSION_CONFLICT"),
    )
    .await;
    saisie["version"] = json!(1);
    saisie["allergies"] = json!("Aucune");
    let (statut, corps) = banc
        .appeler("PUT", &sante, &banc.directeur, Some(saisie.clone()))
        .await;
    assert_eq!((statut, &corps["version"]), (StatusCode::OK, &json!(2)));

    // Le journal nomme les champs modifiés, jamais leur contenu.
    let (avant, apres) = dernier_audit(&banc, "student.medical_updated").await;
    assert_eq!(avant, None);
    assert_eq!(apres, Some(json!({ "changed_fields": ["allergies"] })));

    banc.appeler("GET", &sante, &banc.directeur, None).await;
    assert_eq!(banc.audits("student.medical_read").await, 2);
    for chemin in [fiche.as_str(), "/api/v1/students", "/api/v1/enrollments"] {
        let (_, corps) = banc.appeler("GET", chemin, &banc.directeur, None).await;
        let texte = corps.to_string();
        for interdit in ["Asthme", "Aucune", "blood_type", "allergies"] {
            assert!(!texte.contains(interdit), "{interdit} dans {chemin}");
        }
    }
    saisie["version"] = json!(2);
    saisie["blood_type"] = json!("Z");
    refuse(
        &banc,
        "PUT",
        &sante,
        &banc.directeur,
        Some(saisie),
        (StatusCode::UNPROCESSABLE_ENTITY, "VALIDATION_ERROR"),
    )
    .await;
}

#[tokio::test]
#[ignore = "PostgreSQL requis"]
async fn les_donnees_de_sante_exigent_la_permission_dediee() {
    let (banc, ecole) = banc().await;
    let sante = format!("/api/v1/students/{}/medical", ecole.eleves_a[0].id);
    let comptable = banc.compte("COMPTABLE").await;
    let interdit = (StatusCode::FORBIDDEN, "FORBIDDEN");
    for compte in [&comptable, &ecole.enseignant, &ecole.parent, &ecole.eleve] {
        refuse(&banc, "GET", &sante, compte, None, interdit).await;
        refuse(
            &banc,
            "PUT",
            &sante,
            compte,
            Some(json!({ "version": 0 })),
            interdit,
        )
        .await;
    }
    assert_eq!(banc.audits("student.medical_read").await, 0);
}
