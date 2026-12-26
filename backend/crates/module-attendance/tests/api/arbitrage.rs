//! Deux saisies différentes pour un même élève : le conflit, puis le choix de la
//! personne, se lisent au journal (BR-ATT-07).

use axum::http::StatusCode;
use serde_json::{Value, json};
use socle::banc::Banc;

use crate::{appel, banc, chemin, ligne, ouvrir, refuse};

async fn journal(banc: &Banc, action: &str) -> Vec<(Value, Value)> {
    sqlx::query_as(
        "SELECT before_data, after_data FROM audit_events
         WHERE tenant_id = $1 AND action = $2 ORDER BY created_at",
    )
    .bind(banc.tenant)
    .bind(action)
    .fetch_all(&banc.admin)
    .await
    .expect("journal")
}

#[tokio::test]
#[ignore = "PostgreSQL requis"]
async fn le_conflit_refuse_et_le_choix_de_la_personne_laissent_leur_trace() {
    let (banc, ecole) = banc().await;
    let feuille = ouvrir(&banc, &ecole.enseignant, ecole.classe_a, "2026-10-05").await;
    let saisies = chemin(&feuille, "/records");
    let (statut, _) = banc
        .appeler(
            "PUT",
            &saisies,
            &banc.directeur,
            Some(appel(&ecole.eleves_a, &[(0, "late")])),
        )
        .await;
    assert_eq!(statut, StatusCode::OK);

    // L'enseignant n'a pas vu la saisie de la direction : sa valeur est refusée.
    let mienne = ligne(&ecole.eleves_a[0], "absent");
    let refus = refuse(
        banc.appeler(
            "PUT",
            &saisies,
            &ecole.enseignant,
            Some(json!({ "records": [mienne.clone()] })),
        )
        .await,
        StatusCode::CONFLICT,
        "VERSION_CONFLICT",
    );
    assert_eq!(refus["data"]["conflicts"][0]["status"], "late");
    let conflits = journal(&banc, "attendance.conflict_detected").await;
    assert_eq!(conflits.len(), 1);
    let (garde, refuse_) = &conflits[0];
    assert_eq!(garde["records"][0]["value"]["status"], "late");
    assert_eq!(
        garde["records"][0]["recorded_by"],
        json!(banc.directeur.user_id)
    );
    assert_eq!(refuse_["records"][0]["value"]["status"], "absent");

    // Garder la valeur du serveur n'écrit rien dans l'appel, mais se dit au journal.
    let trancher = chemin(&feuille, "/conflicts");
    for decision in ["server", "client"] {
        let mut choix = mienne.clone();
        choix["decision"] = json!(decision);
        let (statut, corps) = banc
            .appeler("POST", &trancher, &ecole.enseignant, Some(choix))
            .await;
        assert_eq!(
            (statut, corps),
            (StatusCode::NO_CONTENT, Value::Null),
            "{decision}"
        );
    }
    let choix = journal(&banc, "attendance.conflict_resolved").await;
    let decisions: Vec<&Value> = choix.iter().map(|(_, apres)| &apres["decision"]).collect();
    assert_eq!(decisions, ["server", "client"]);
    assert_eq!(choix[0].0["value"]["status"], "late");
    assert_eq!(choix[0].1["value"]["status"], "absent");
    let (_, inchangee) = banc
        .appeler("GET", &chemin(&feuille, ""), &ecole.enseignant, None)
        .await;
    assert_eq!(
        crate::enregistrement(&inchangee, &ecole.eleves_a[0])["status"],
        "late"
    );

    // Hors de sa classe, sans le droit, sans statut enregistré, dans une autre école.
    let mut choix = mienne;
    choix["decision"] = json!("server");
    let (_, voisin) = banc.autre_etablissement().await;
    for (compte, attendu) in [
        (&ecole.parent, StatusCode::FORBIDDEN),
        (&voisin, StatusCode::NOT_FOUND),
    ] {
        let (statut, corps) = banc
            .appeler("POST", &trancher, compte, Some(choix.clone()))
            .await;
        assert_eq!(statut, attendu, "{corps}");
    }
    choix["enrollment_id"] = json!(ecole.eleves_b[0].inscription);
    refuse(
        banc.appeler("POST", &trancher, &ecole.enseignant, Some(choix))
            .await,
        StatusCode::NOT_FOUND,
        "NOT_FOUND",
    );
    assert_eq!(banc.audits("attendance.conflict_resolved").await, 2);
}
