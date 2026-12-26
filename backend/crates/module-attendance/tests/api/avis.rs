//! US-16-02 : retards signalés aux parents, justificatifs annoncés à ceux qui
//! les traitent, décisions annoncées à la famille.

use axum::http::StatusCode;
use serde_json::{Value, json};
use socle::banc::{Banc, Compte, EleveTest};
use uuid::Uuid;

use crate::{JUSTIFICATIFS, appel_valide, banc, chemin, ligne};

const ABSENCE: &str = "attendance.absence";
const RETARD: &str = "attendance.late";
const DEPOT: &str = "attendance.justification_submitted";
const DECISION: &str = "attendance.justification_reviewed";

#[tokio::test]
#[ignore = "PostgreSQL requis"]
async fn un_retard_previent_les_parents_verifies_une_fois_par_jour() {
    let (banc, ecole) = banc().await;
    let feuille = appel_valide(&banc, &ecole, "2026-10-05", &[(0, "late"), (1, "late")]).await;
    let recues = banc.notifications(&ecole.parent, RETARD).await;
    assert_eq!(recues.len(), 1, "seulement son enfant vérifié : {recues:?}");
    let (texte, lien, donnees) = &recues[0];
    assert!(
        texte.contains("Kabila Aline") && texte.contains("5 octobre 2026"),
        "{texte}"
    );
    let aline = &ecole.eleves_a[0];
    assert_eq!(
        lien.as_deref(),
        Some(format!("/famille/{}?onglet=absences", aline.id).as_str())
    );
    assert_eq!(donnees["student_id"], json!(aline.id));
    assert!(banc.notifications(&ecole.eleve, RETARD).await.is_empty());
    assert!(banc.notifications(&ecole.parent, ABSENCE).await.is_empty());

    // Corrigé en absence puis de nouveau en retard : un message de chaque.
    for (version, statut) in [(1, "absent"), (2, "late")] {
        let mut ligne = ligne(aline, statut);
        ligne["version"] = json!(version);
        let corps = json!({ "records": [ligne], "reason": "Vérification" });
        let (statut, corps) = banc
            .appeler(
                "PUT",
                &chemin(&feuille, "/records"),
                &ecole.enseignant,
                Some(corps),
            )
            .await;
        assert_eq!(statut, StatusCode::OK, "{corps}");
    }
    assert_eq!(banc.notifications(&ecole.parent, RETARD).await.len(), 1);
    assert_eq!(banc.notifications(&ecole.parent, ABSENCE).await.len(), 1);
    appel_valide(&banc, &ecole, "2026-10-06", &[(0, "late")]).await;
    assert_eq!(banc.notifications(&ecole.parent, RETARD).await.len(), 2);
}

async fn deposer(banc: &Banc, compte: &Compte, eleve: &EleveTest, jours: (&str, &str)) -> Uuid {
    let (statut, demande) = banc
        .appeler(
            "POST",
            JUSTIFICATIFS,
            compte,
            Some(json!({
                "enrollment_id": eleve.inscription, "start_date": jours.0, "end_date": jours.1,
                "reason": "Hospitalisation d'un jour",
            })),
        )
        .await;
    assert_eq!(statut, StatusCode::CREATED, "{demande}");
    demande["id"]
        .as_str()
        .and_then(|id| id.parse().ok())
        .expect("identifiant")
}

async fn traiter(banc: &Banc, compte: &Compte, id: Uuid, corps: Value) -> StatusCode {
    banc.appeler(
        "POST",
        &format!("{JUSTIFICATIFS}/{id}/review"),
        compte,
        Some(corps),
    )
    .await
    .0
}

#[tokio::test]
#[ignore = "PostgreSQL requis"]
async fn un_justificatif_est_annonce_a_ceux_qui_le_traitent_puis_a_la_famille() {
    let (banc, ecole) = banc().await;
    let (auteur, collegue, autre_classe) = (
        banc.compte("DIRECTEUR_DISCIPLINES").await,
        banc.compte("DIRECTEUR_DISCIPLINES").await,
        banc.compte("DIRECTEUR_DISCIPLINES").await,
    );
    sqlx::query(
        "INSERT INTO membership_role_scopes (id, tenant_id, assignment_id, scope_type, scope_id)
         SELECT gen_random_uuid(), tenant_id, id, 'class', $2
         FROM membership_role_assignments WHERE membership_id = $1",
    )
    .bind(autre_classe.membership_id)
    .bind(ecole.classe_b)
    .execute(&banc.admin)
    .await
    .expect("portée");
    let (aline, benoit) = (&ecole.eleves_a[0], &ecole.eleves_a[1]);
    let demande = deposer(&banc, &auteur, aline, ("2026-10-12", "2026-10-14")).await;
    for traitant in [&banc.directeur, &collegue] {
        let recues = banc.notifications(traitant, DEPOT).await;
        assert_eq!(recues.len(), 1, "{recues:?}");
        let (texte, lien, _) = &recues[0];
        assert!(
            !texte.contains("Hospitalisation") && !texte.contains("Kabila"),
            "{texte}"
        );
        assert_eq!(
            lien.as_deref(),
            Some("/scolarite/presences?onglet=justificatifs&status=pending")
        );
    }
    for autre in [&auteur, &autre_classe, &ecole.enseignant, &ecole.parent] {
        assert!(banc.notifications(autre, DEPOT).await.is_empty());
    }

    let refus = json!({ "status": "rejected", "note": "Certificat médical illisible" });
    assert_eq!(
        traiter(&banc, &collegue, demande, refus.clone()).await,
        StatusCode::OK
    );
    assert_eq!(
        traiter(&banc, &collegue, demande, refus).await,
        StatusCode::CONFLICT,
        "déjà traité"
    );
    let recues = banc.notifications(&ecole.parent, DECISION).await;
    assert_eq!(recues.len(), 1, "{recues:?}");
    let texte = &recues[0].0;
    assert!(
        texte.starts_with("Justificatif refusé")
            && texte.contains("Kabila Aline")
            && texte.contains("du 12 octobre 2026 au 14 octobre 2026"),
        "{texte}"
    );
    assert!(
        !texte.contains("médical"),
        "la note reste dans l'application"
    );
    assert!(banc.notifications(&ecole.eleve, DECISION).await.is_empty());

    // Le lien du parent avec Benoît n'est pas vérifié.
    let demande = deposer(&banc, &auteur, benoit, ("2026-10-12", "2026-10-12")).await;
    assert_eq!(
        traiter(&banc, &auteur, demande, json!({ "status": "accepted" })).await,
        StatusCode::OK
    );
    assert_eq!(banc.notifications(&ecole.parent, DECISION).await.len(), 1);
}
