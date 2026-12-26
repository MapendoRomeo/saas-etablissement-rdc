//! `appliquer_mutation` : notes saisies hors ligne (contrats § 4.13).

use axum::http::StatusCode;
use serde_json::{Value, json};
use socle::banc::Compte;
use uuid::Uuid;

use crate::commun::Contexte;

fn mutation(evaluation: Uuid, inscription: Uuid, score: &str, base: Option<i64>) -> Value {
    json!({
        "client_mutation_id": Uuid::now_v7(), "type": "mark.record", "base_version": base,
        "recorded_at": "2026-10-06T08:30:00Z",
        "payload": {
            "evaluation_id": evaluation, "enrollment_id": inscription, "score": score,
            "is_absent": false,
        },
    })
}

async fn pousser(contexte: &Contexte, compte: &Compte, mutations: &[Value]) -> Vec<Value> {
    let (statut, corps) = contexte
        .banc
        .appeler(
            "POST",
            "/api/v1/essai/mutations",
            compte,
            Some(json!(mutations)),
        )
        .await;
    assert_eq!(statut, StatusCode::OK, "{corps}");
    let resultats = corps["results"].as_array().expect("résultats").clone();
    assert_eq!(resultats.len(), mutations.len(), "un résultat par mutation");
    resultats
}

async fn note(contexte: &Contexte, evaluation: Uuid, inscription: Uuid) -> Option<(String, i64)> {
    sqlx::query_as(
        "SELECT score::text, version FROM marks
         WHERE tenant_id = $1 AND evaluation_id = $2 AND enrollment_id = $3",
    )
    .bind(contexte.banc.tenant)
    .bind(evaluation)
    .bind(inscription)
    .fetch_optional(&contexte.banc.admin)
    .await
    .expect("note")
}

#[tokio::test]
#[ignore = "PostgreSQL requis"]
async fn une_mutation_s_applique_une_seule_fois() {
    let contexte = Contexte::nouveau().await;
    let enseignant = &contexte.ecole.enseignant;
    let eleve = contexte.ecole.eleves_a[0].inscription;
    let evaluation = contexte
        .creer(enseignant, contexte.ecole.cours_a[0], json!({}))
        .await;
    let saisie = mutation(evaluation, eleve, "12.5", None);
    let resultats = pousser(&contexte, enseignant, std::slice::from_ref(&saisie)).await;
    assert_eq!(
        (&resultats[0]["status"], &resultats[0]["version"]),
        (&json!("applied"), &json!(1))
    );
    assert_eq!(
        resultats[0]["client_mutation_id"],
        saisie["client_mutation_id"]
    );
    let synchronisee: (Option<Uuid>, bool) = sqlx::query_as(
        "SELECT client_mutation_id, synced_at IS NOT NULL FROM marks WHERE tenant_id = $1",
    )
    .bind(contexte.banc.tenant)
    .fetch_one(&contexte.banc.admin)
    .await
    .expect("note");
    assert_eq!(
        synchronisee.0.map(|id| id.to_string()).as_deref(),
        saisie["client_mutation_id"].as_str()
    );
    assert!(synchronisee.1);

    // Réponse perdue, puis correction en ligne : le renvoi ne réécrit rien et
    // n'est pas un conflit, la saisie avait été prise en compte.
    let (statut, _) = contexte
        .appeler(
            "PUT",
            &format!("/evaluations/{evaluation}/marks"),
            enseignant,
            Some(json!({ "marks": [{ "enrollment_id": eleve, "score": "14", "version": 1 }] })),
        )
        .await;
    assert_eq!(statut, StatusCode::OK);
    let resultats = pousser(&contexte, enseignant, std::slice::from_ref(&saisie)).await;
    assert_eq!(
        (&resultats[0]["status"], &resultats[0]["version"]),
        (&json!("duplicate"), &json!(1))
    );
    assert_eq!(
        note(&contexte, evaluation, eleve).await,
        Some(("14.00".into(), 2))
    );

    // Même valeur que le serveur, autre identifiant : déjà enregistrée.
    let resultats = pousser(
        &contexte,
        enseignant,
        &[mutation(evaluation, eleve, "14", None)],
    )
    .await;
    assert_eq!(
        (&resultats[0]["status"], &resultats[0]["version"]),
        (&json!("duplicate"), &json!(2))
    );
    // Même identifiant, autre contenu : refusé.
    let mut detournee = saisie;
    detournee["payload"]["score"] = json!("3");
    let resultats = pousser(&contexte, enseignant, &[detournee]).await;
    assert_eq!(
        (&resultats[0]["status"], &resultats[0]["code"]),
        (&json!("rejected"), &json!("MUTATION_ID_REUSED"))
    );
    assert_eq!(contexte.banc.audits("mark.recorded").await, 2);
}

#[tokio::test]
#[ignore = "PostgreSQL requis"]
async fn un_conflit_rend_la_valeur_du_serveur_et_se_resout_avec_sa_version() {
    let contexte = Contexte::nouveau().await;
    let enseignant = &contexte.ecole.enseignant;
    let eleve = contexte.ecole.eleves_a[0].inscription;
    let evaluation = contexte
        .creer(enseignant, contexte.ecole.cours_a[0], json!({}))
        .await;
    contexte
        .noter(&contexte.banc.directeur, evaluation, &["15"])
        .await;
    let mut saisie = mutation(evaluation, eleve, "9", None);
    let resultats = pousser(&contexte, enseignant, std::slice::from_ref(&saisie)).await;
    let conflit = &resultats[0];
    assert_eq!(
        (&conflit["status"], &conflit["code"], &conflit["version"]),
        (&json!("conflict"), &json!("VERSION_CONFLICT"), &json!(1))
    );
    assert_eq!(
        (&conflit["server"]["score"], &conflit["server"]["version"]),
        (&json!("15.00"), &json!(1))
    );
    assert_eq!(
        note(&contexte, evaluation, eleve).await,
        Some(("15.00".into(), 1))
    );
    // L'enseignant garde sa valeur : même identifiant, version du serveur.
    saisie["base_version"] = conflit["server"]["version"].clone();
    let resultats = pousser(&contexte, enseignant, &[saisie]).await;
    assert_eq!(resultats[0]["status"], "applied", "{}", resultats[0]);
    assert_eq!(
        note(&contexte, evaluation, eleve).await,
        Some(("9.00".into(), 2))
    );
}

#[tokio::test]
#[ignore = "PostgreSQL requis"]
async fn un_refus_n_empeche_pas_les_mutations_suivantes() {
    let contexte = Contexte::nouveau().await;
    let ecole = &contexte.ecole;
    let enseignant = &ecole.enseignant;
    let ouverte = contexte
        .creer(enseignant, ecole.cours_a[0], json!({}))
        .await;
    let publiee = contexte.publiee(ecole.cours_a[1], &["10"], json!({})).await;
    let d_un_collegue = contexte
        .creer(&ecole.enseignant_b, ecole.cours_a[2], json!({}))
        .await;
    let [kabila, mbuyi] = [ecole.eleves_a[0].inscription, ecole.eleves_a[1].inscription];
    let mut absent_avec_note = mutation(ouverte, kabila, "4", None);
    absent_avec_note["payload"]["is_absent"] = json!(true);
    let mut illisible = mutation(ouverte, kabila, "4", None);
    illisible["payload"] = json!({ "score": "4" });
    let mut autre_type = mutation(ouverte, kabila, "4", None);
    autre_type["type"] = json!("attendance.record");
    let resultats = pousser(
        &contexte,
        enseignant,
        &[
            mutation(ouverte, kabila, "20.5", None),
            mutation(publiee, kabila, "11", Some(2)),
            mutation(d_un_collegue, kabila, "11", None),
            mutation(ouverte, ecole.eleves_b[0].inscription, "11", None),
            absent_avec_note,
            illisible,
            autre_type,
            mutation(ouverte, mbuyi, "13", None),
        ],
    )
    .await;
    let codes: Vec<_> = resultats
        .iter()
        .map(|r| (r["status"].as_str().unwrap(), r["code"].as_str()))
        .collect();
    assert_eq!(
        codes,
        [
            ("rejected", Some("MARK_OUT_OF_RANGE")),
            ("rejected", Some("MARK_ALREADY_PUBLISHED")),
            ("rejected", Some("NOT_FOUND")),
            ("rejected", Some("NOT_FOUND")),
            ("rejected", Some("MARK_OUT_OF_RANGE")),
            ("rejected", Some("VALIDATION_ERROR")),
            ("rejected", Some("UNKNOWN_MUTATION")),
            ("applied", None),
        ]
    );
    assert!(
        resultats[0]["message"]
            .as_str()
            .is_some_and(|m| m.contains("entre 0 et 20"))
    );
    assert_eq!(note(&contexte, ouverte, kabila).await, None);
    assert_eq!(
        note(&contexte, ouverte, mbuyi).await,
        Some(("13.00".into(), 1))
    );
}

#[tokio::test]
#[ignore = "PostgreSQL requis"]
async fn une_periode_fermee_ou_une_permission_absente_refuse_sans_consommer_l_identifiant() {
    let contexte = Contexte::nouveau().await;
    let ecole = &contexte.ecole;
    let eleve = ecole.eleves_a[0].inscription;
    let evaluation = contexte
        .creer(&ecole.enseignant, ecole.cours_a[0], json!({}))
        .await;
    let saisie = mutation(evaluation, eleve, "12", None);
    for compte in [&ecole.parent, &ecole.eleve] {
        let resultats = pousser(&contexte, compte, std::slice::from_ref(&saisie)).await;
        assert_eq!(
            (&resultats[0]["status"], &resultats[0]["code"]),
            (&json!("rejected"), &json!("FORBIDDEN"))
        );
    }
    let periode = "UPDATE academic_periods SET status = 'closed' WHERE tenant_id = $1 AND id = $2";
    contexte.executer(periode, &[ecole.periodes[0]]).await;
    let resultats = pousser(&contexte, &ecole.enseignant, std::slice::from_ref(&saisie)).await;
    assert_eq!(
        (&resultats[0]["status"], &resultats[0]["code"]),
        (&json!("rejected"), &json!("GRADE_PERIOD_LOCKED"))
    );
    // Période rouverte : la même saisie, renvoyée, s'applique.
    contexte
        .executer(
            "UPDATE academic_periods SET status = 'open' WHERE tenant_id = $1 AND id = $2",
            &[ecole.periodes[0]],
        )
        .await;
    let resultats = pousser(&contexte, &ecole.enseignant, &[saisie]).await;
    assert_eq!(resultats[0]["status"], "applied", "{}", resultats[0]);
}
