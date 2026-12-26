//! Photo d'un élève (FR-STD-001) : facultative, lue comme la fiche, remplacée et
//! retirée par qui tient les dossiers.

use axum::http::StatusCode;
use base64::Engine;
use base64::engine::general_purpose::STANDARD;
use serde_json::{Value, json};
use socle::banc::{Banc, Compte};
use uuid::Uuid;

use super::{banc, refuse};

/// Squelette d'un JPEG carré ; `teinte` distingue deux photos.
fn photo(cote: u16, teinte: u8) -> Value {
    let mut octets = vec![0xFF, 0xD8];
    octets.extend(*b"\xFF\xE1\x00\x0BExif\0GPS!");
    octets.extend([0xFF, 0xC0, 0x00, 0x0B, 0x08]);
    octets.extend(cote.to_be_bytes());
    octets.extend(cote.to_be_bytes());
    octets.extend([0x01, 0x01, 0x11, 0x00]);
    octets.extend([0xFF, 0xDA, 0x00, 0x02, teinte, 0xFF, 0xD9]);
    json!({ "content_base64": STANDARD.encode(octets) })
}

fn chemin(eleve: Uuid) -> String {
    format!("/api/v1/students/{eleve}/photo")
}

async fn version(banc: &Banc, compte: &Compte, eleve: Uuid) -> Value {
    let (statut, fiche) = banc
        .appeler("GET", &format!("/api/v1/students/{eleve}"), compte, None)
        .await;
    assert_eq!(statut, StatusCode::OK, "{fiche}");
    fiche["photo_version"].clone()
}

#[tokio::test]
#[ignore = "PostgreSQL requis"]
async fn la_photo_se_depose_se_remplace_et_se_retire() {
    let (banc, ecole) = banc().await;
    let eleve = ecole.eleves_a[0].id;
    let direction = &banc.directeur;
    assert_eq!(version(&banc, direction, eleve).await, Value::Null);
    let (statut, _, octets) = banc
        .appeler_brut("GET", &chemin(eleve), Some(direction), None, &[])
        .await;
    assert_eq!((statut, octets.len()), (StatusCode::NO_CONTENT, 0));

    let (statut, corps) = banc
        .appeler("PUT", &chemin(eleve), direction, Some(photo(480, 1)))
        .await;
    assert_eq!(statut, StatusCode::OK, "{corps}");
    let premiere = version(&banc, direction, eleve).await;
    assert_eq!(corps["photo_version"], premiere);
    let (statut, entetes, octets) = banc
        .appeler_brut("GET", &chemin(eleve), Some(direction), None, &[])
        .await;
    assert_eq!(statut, StatusCode::OK);
    assert_eq!(entetes["content-type"], "image/jpeg");
    assert_eq!(entetes["cache-control"], "private, no-cache");
    assert!(!octets.windows(4).any(|f| f == b"GPS!"), "lieu retiré");
    let connue = entetes["etag"].to_str().expect("étiquette").to_string();
    let (statut, _, octets) = banc
        .appeler_brut(
            "GET",
            &chemin(eleve),
            Some(direction),
            None,
            &[("if-none-match", &connue)],
        )
        .await;
    assert_eq!((statut, octets.len()), (StatusCode::NOT_MODIFIED, 0));

    // La même photo renvoyée ne change rien ; une autre la remplace, et la liste suit.
    for teinte in [1, 2] {
        let (statut, _) = banc
            .appeler("PUT", &chemin(eleve), direction, Some(photo(480, teinte)))
            .await;
        assert_eq!(statut, StatusCode::OK);
    }
    let seconde = version(&banc, direction, eleve).await;
    assert_ne!(premiere, seconde);
    let (_, liste) = banc
        .appeler(
            "GET",
            &format!("/api/v1/students?class_id={}", ecole.classe_a),
            direction,
            None,
        )
        .await;
    let versions: Vec<&Value> = liste["items"]
        .as_array()
        .expect("élèves")
        .iter()
        .map(|ligne| &ligne["photo_version"])
        .filter(|version| !version.is_null())
        .collect();
    assert_eq!(versions, [&seconde], "les autres n'en ont pas");

    for _ in 0..2 {
        let (statut, _) = banc
            .appeler("DELETE", &chemin(eleve), direction, None)
            .await;
        assert_eq!(statut, StatusCode::NO_CONTENT);
    }
    assert_eq!(version(&banc, direction, eleve).await, Value::Null);
    let gardees: i64 =
        sqlx::query_scalar("SELECT count(*) FROM student_photos WHERE student_id = $1")
            .bind(eleve)
            .fetch_one(&banc.admin)
            .await
            .expect("photos");
    assert_eq!(gardees, 0, "retirée pour de bon");
    // Dépôt, remplacement, retrait : trois traces, avec l'empreinte et sans l'image.
    let traces: Vec<(Option<Value>, Option<Value>)> = sqlx::query_as(
        "SELECT before_data, after_data FROM audit_events
          WHERE tenant_id = $1 AND action = 'student.photo_updated' ORDER BY created_at, id",
    )
    .bind(banc.tenant)
    .fetch_all(&banc.admin)
    .await
    .expect("journal");
    assert_eq!(traces.len(), 3);
    assert_eq!(traces[0].0, None);
    assert_eq!(traces[1].0, traces[0].1);
    assert_eq!(traces[2].1, None);
    let apres = traces[1].1.as_ref().expect("photo en place");
    assert_eq!(apres.as_object().expect("objet").len(), 2, "{apres}");
}

#[tokio::test]
#[ignore = "PostgreSQL requis"]
async fn la_photo_se_lit_comme_la_fiche_et_ne_se_change_qu_avec_elle() {
    let (banc, ecole) = banc().await;
    let eleve = ecole.eleves_a[0].id;
    let (statut, _) = banc
        .appeler("PUT", &chemin(eleve), &banc.directeur, Some(photo(480, 1)))
        .await;
    assert_eq!(statut, StatusCode::OK);
    // L'enseignante de sa classe, son parent et lui-même la voient, sans la changer.
    for lecteur in [&ecole.enseignant, &ecole.parent, &ecole.eleve] {
        let (statut, _, _) = banc
            .appeler_brut("GET", &chemin(eleve), Some(lecteur), None, &[])
            .await;
        assert_eq!(statut, StatusCode::OK);
        for (methode, corps) in [("PUT", Some(photo(480, 2))), ("DELETE", None)] {
            refuse(
                &banc,
                methode,
                &chemin(eleve),
                lecteur,
                corps,
                (StatusCode::FORBIDDEN, "FORBIDDEN"),
            )
            .await;
        }
    }
    // Une enseignante hors de sa classe, un parent hors de son enfant, une autre
    // école : introuvable, qu'il y ait une photo ou non.
    let voisin = ecole.eleves_b[0].id;
    let (statut, _) = banc
        .appeler("PUT", &chemin(voisin), &banc.directeur, Some(photo(480, 3)))
        .await;
    assert_eq!(statut, StatusCode::OK);
    let (_, etranger) = banc.autre_etablissement().await;
    for (lecteur, vise) in [
        (&ecole.enseignant, voisin),
        (&ecole.parent, voisin),
        (&etranger, eleve),
    ] {
        refuse(
            &banc,
            "GET",
            &chemin(vise),
            lecteur,
            None,
            (StatusCode::NOT_FOUND, "NOT_FOUND"),
        )
        .await;
    }
    refuse(
        &banc,
        "PUT",
        &chemin(eleve),
        &etranger,
        Some(photo(480, 2)),
        (StatusCode::NOT_FOUND, "NOT_FOUND"),
    )
    .await;
    assert_eq!(banc.audits("student.photo_updated").await, 2);
}

#[tokio::test]
#[ignore = "PostgreSQL requis"]
async fn une_liste_d_appel_sait_qui_a_une_photo_dans_la_classe() {
    let (banc, ecole) = banc().await;
    for (eleve, teinte) in [(ecole.eleves_a[0].id, 1), (ecole.eleves_b[0].id, 2)] {
        let (statut, _) = banc
            .appeler(
                "PUT",
                &chemin(eleve),
                &banc.directeur,
                Some(photo(240, teinte)),
            )
            .await;
        assert_eq!(statut, StatusCode::OK);
    }
    let attendue = version(&banc, &banc.directeur, ecole.eleves_a[0].id).await;
    let de = |classe: Uuid| format!("/api/v1/students/photos?class_id={classe}");
    // L'enseignante de la classe A et la direction : un seul élève en a une.
    for lecteur in [&ecole.enseignant, &banc.directeur] {
        let (statut, corps) = banc
            .appeler("GET", &de(ecole.classe_a), lecteur, None)
            .await;
        assert_eq!(statut, StatusCode::OK, "{corps}");
        assert_eq!(
            corps["items"],
            json!([{ "student_id": ecole.eleves_a[0].id, "photo_version": attendue }])
        );
    }
    // Une classe où elle n'enseigne pas, ou une famille : introuvable. Une autre
    // école n'y trouve personne.
    for (lecteur, classe) in [
        (&ecole.enseignant, ecole.classe_b),
        (&ecole.parent, ecole.classe_a),
    ] {
        refuse(
            &banc,
            "GET",
            &de(classe),
            lecteur,
            None,
            (StatusCode::NOT_FOUND, "NOT_FOUND"),
        )
        .await;
    }
    let (_, etranger) = banc.autre_etablissement().await;
    let (statut, corps) = banc
        .appeler("GET", &de(ecole.classe_a), &etranger, None)
        .await;
    assert_eq!((statut, &corps["items"]), (StatusCode::OK, &json!([])));
    refuse(
        &banc,
        "GET",
        "/api/v1/students/photos",
        &banc.directeur,
        None,
        (StatusCode::UNPROCESSABLE_ENTITY, "VALIDATION_ERROR"),
    )
    .await;
}

#[tokio::test]
#[ignore = "PostgreSQL requis"]
async fn une_photo_non_conforme_ou_une_fiche_archivee_est_refusee() {
    let (banc, ecole) = banc().await;
    let eleve = ecole.eleves_a[0].id;
    for (corps, motif) in [
        (photo(64, 1), "64 pixels"),
        (json!({ "content_base64": "PHN2Zy8+" }), "JPEG"),
    ] {
        let reponse = refuse(
            &banc,
            "PUT",
            &chemin(eleve),
            &banc.directeur,
            Some(corps),
            (StatusCode::UNPROCESSABLE_ENTITY, "VALIDATION_ERROR"),
        )
        .await;
        let detail = reponse["details"][0].as_str().expect("détail");
        assert!(
            detail.starts_with("content_base64 : ") && detail.contains(motif),
            "{detail}"
        );
    }
    sqlx::query("UPDATE students SET status = 'archived', archived_at = now() WHERE id = $1")
        .bind(eleve)
        .execute(&banc.admin)
        .await
        .expect("archivage");
    let (statut, corps) = banc
        .appeler("PUT", &chemin(eleve), &banc.directeur, Some(photo(480, 1)))
        .await;
    assert_eq!(statut, StatusCode::CONFLICT, "{corps}");
    assert_eq!(banc.audits("student.photo_updated").await, 0);
}
