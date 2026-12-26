//! BR-ACD-09, FR-ACD-018 : un bulletin publié garde les noms du jour de sa publication.

use axum::http::StatusCode;
use socle::banc::textes_du_pdf;

use crate::jeu::{Jeu, chemin};

/// L'école renomme sa matière, son année d'études, sa section et sa classe : seul un
/// bulletin à venir le montre.
#[tokio::test]
#[ignore = "PostgreSQL requis"]
async fn un_bulletin_publie_garde_les_noms_que_l_ecole_change_ensuite() {
    let jeu = Jeu::complet().await;
    let ids = jeu.tout_publier().await;
    let detail = format!("/api/v1/report-cards{}", chemin(&ids[0]));
    let imprime = format!("{detail}/pdf");
    let directeur = &jeu.banc.directeur;
    let lire = async || {
        let (_, bulletin) = jeu.banc.appeler("GET", &detail, directeur, None).await;
        let (statut, _, pdf) = jeu
            .banc
            .appeler_brut("GET", &imprime, Some(directeur), None, &[])
            .await;
        assert_eq!(statut, StatusCode::OK);
        assert_eq!(bulletin["checksum_valid"], true, "{bulletin}");
        (bulletin["snapshot"].clone(), pdf)
    };
    let (avant, pdf) = lire().await;
    let textes = textes_du_pdf(&pdf).join(" ");
    for nom in ["Mathématiques", "Électronique"] {
        assert!(textes.contains(nom), "{nom} : {textes}");
    }

    for ordre in [
        "UPDATE subjects SET name = 'Renommé', code = 'R-' || code WHERE tenant_id = $1",
        "UPDATE grades SET name = 'Renommé', code = 'R-' || code WHERE tenant_id = $1",
        "UPDATE sections SET name = 'Renommé', code = 'R-' || code WHERE tenant_id = $1",
        "UPDATE classes SET display_name = 'Renommé ' || parallel_code WHERE tenant_id = $1",
    ] {
        sqlx::query(ordre)
            .bind(jeu.banc.tenant)
            .execute(&jeu.banc.admin)
            .await
            .expect("renommage");
    }
    let (apres, pdf_apres) = lire().await;
    assert_eq!(avant, apres);
    assert_eq!(pdf, pdf_apres);
}
