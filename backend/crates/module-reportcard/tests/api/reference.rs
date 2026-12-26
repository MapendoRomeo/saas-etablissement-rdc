//! Bulletin de référence (§ 14.1, FR-RCP-010 et 016) : totaux de l'année, paysage,
//! empreinte du modèle, dates de signature et cours sans note.

use axum::http::StatusCode;
use module_reportcard::instantane::empreinte;
use serde_json::{Value, json};
use socle::banc::textes_du_pdf;
use uuid::Uuid;

use crate::jeu::{Jeu, chemin, notes};

async fn regler(jeu: &Jeu, reglages: Value) -> Value {
    let modele = jeu.reussir("GET", "/template", None).await;
    let mut complets = modele["settings"].clone();
    for (cle, valeur) in reglages.as_object().expect("réglages") {
        complets[cle] = valeur.clone();
    }
    let corps = json!({
        "annual_aggregation": modele["annual_aggregation"], "settings": complets,
        "version": modele["version"],
    });
    jeu.reussir("PUT", "/template", Some(corps)).await
}

async fn imprimer(jeu: &Jeu, route: &str, nom: &str) -> Vec<u8> {
    let (statut, _, pdf) = jeu
        .banc
        .appeler_brut(
            "GET",
            &format!("/api/v1/report-cards{route}"),
            Some(&jeu.banc.directeur),
            None,
            &[],
        )
        .await;
    assert_eq!(statut, StatusCode::OK, "{route}");
    if let Ok(dossier) = std::env::var("DOSSIER_BULLETINS") {
        std::fs::write(format!("{dossier}/{nom}.pdf"), &pdf).expect("copie");
    }
    pdf
}

/// Largeur des pages d'un fichier, en points.
fn largeurs(pdf: &[u8]) -> Vec<String> {
    let texte = String::from_utf8_lossy(pdf);
    texte
        .split("/MediaBox [0 0 ")
        .skip(1)
        .filter_map(|suite| Some(suite.split_whitespace().next()?.to_string()))
        .collect()
}

/// Classe A avec ses deux semestres clos, et ses bulletins annuels générés.
async fn annee_complete(jeu: &Jeu) -> Vec<Value> {
    for eleve in &jeu.ecole.eleves_a {
        for cours in jeu.ecole.cours_a {
            jeu.resultat(eleve, cours, 1, notes("8", "9", "15")).await;
        }
    }
    jeu.cloturer(1).await;
    let classe = json!({ "class_id": jeu.ecole.classe_a });
    jeu.reussir("POST", "/generate", Some(classe)).await;
    let liste = format!("?class_id={}&type=annual", jeu.ecole.classe_a);
    let annuels = jeu.reussir("GET", &liste, None).await;
    annuels["items"]
        .as_array()
        .expect("bulletins")
        .iter()
        .map(|bulletin| bulletin["id"].clone())
        .collect()
}

#[tokio::test]
#[ignore = "PostgreSQL requis"]
async fn le_bulletin_annuel_imprime_les_maxima_generaux_et_les_totaux_de_l_annee() {
    let jeu = Jeu::complet().await;
    let ids = annee_complete(&jeu).await;
    // Kabila : 30/40 partout au premier semestre, 32/40 au second ; coefficients 2, 1 et
    // 1,5, donc 135 / 180 puis 144 / 180, et 279 / 360 sur l'année.
    let route = format!("{}/pdf", chemin(&ids[1]));
    let pdf = imprimer(&jeu, &route, "annuel-portrait").await;
    assert!(
        largeurs(&pdf)
            .iter()
            .all(|largeur| largeur.starts_with("595"))
    );
    let textes = textes_du_pdf(&pdf).join(" | ");
    for attendu in [
        "SYNTHÈSE ANNUELLE",
        "Maxima généraux",
        "Total des points pondérés",
        "Semestre 1",
        "Semestre 2",
        "135,0",
        "144,0",
        "279,0",
        "360,0",
        "77,5 %",
        "Date : ....",
    ] {
        assert!(textes.contains(attendu), "{attendu} absent de {textes}");
    }

    // Paysage : une ligne par cours, les semestres côte à côte, les mêmes chiffres.
    regler(&jeu, json!({ "annual_landscape": true })).await;
    let classe = json!({ "class_id": jeu.ecole.classe_a });
    let resume = jeu.reussir("POST", "/generate", Some(classe)).await;
    assert_eq!(resume["updated"], 4, "le modèle a changé : {resume}");
    let pdf = imprimer(&jeu, &route, "annuel-paysage").await;
    let pages = largeurs(&pdf);
    assert!(!pages.is_empty(), "taille de page introuvable");
    assert!(
        pages.iter().all(|largeur| largeur.starts_with("841")),
        "{pages:?}"
    );
    let textes = textes_du_pdf(&pdf).join(" | ");
    for attendu in [
        "MAXIMA GÉNÉRAUX",
        "TOTAL 1",
        "TOTAL 2",
        "EXAMEN 1",
        "EXAMEN 2",
        "ANNÉE",
        "135 / 180",
        "144 / 180",
        "279 / 360",
        "Règle annuelle : pourcentage pondéré annuel.",
    ] {
        assert!(
            textes.contains(attendu) || textes.contains(&attendu.replace(" / ", ",0 / ")),
            "{attendu} absent de {textes}"
        );
    }
    // Le réglage ne touche que l'année.
    jeu.generer().await;
    let semestre = jeu.ids().await;
    let route = format!("{}/pdf", chemin(&semestre[1]));
    let pdf = imprimer(&jeu, &route, "semestre").await;
    assert!(
        largeurs(&pdf)
            .iter()
            .all(|largeur| largeur.starts_with("595"))
    );
    // Toute la classe dans un fichier, au même format.
    let route = format!("/pdf?class_id={}", jeu.ecole.classe_a);
    let pdf = imprimer(&jeu, &route, "annuels").await;
    assert!(
        largeurs(&pdf)
            .iter()
            .all(|largeur| largeur.starts_with("841"))
    );
}

#[tokio::test]
#[ignore = "PostgreSQL requis"]
async fn l_empreinte_du_modele_reste_dans_l_instantane() {
    let jeu = Jeu::complet().await;
    let modele = regler(&jeu, json!({ "head_title": "Le Préfet" })).await;
    let empreinte_modele = modele["checksum"].as_str().expect("empreinte");
    assert_eq!(empreinte_modele.len(), 64);
    let ids = jeu.tout_publier().await;
    let detail = jeu.reussir("GET", &chemin(&ids[0]), None).await;
    assert_eq!(detail["snapshot"]["template_checksum"], modele["checksum"]);
    let suivant = regler(&jeu, json!({ "head_title": "La Préfète" })).await;
    assert_ne!(suivant["checksum"], modele["checksum"]);
    let detail = jeu.reussir("GET", &chemin(&ids[0]), None).await;
    assert_eq!(detail["snapshot"]["template_checksum"], modele["checksum"]);
}

/// Remet un bulletin en préparation dans la forme qu'il avait avant cette version.
async fn rajeunir(jeu: &Jeu, id: &Value) -> Value {
    let mut contenu: Value =
        sqlx::query_scalar("SELECT snapshot FROM report_cards WHERE id = $1::uuid")
            .bind(id.as_str())
            .fetch_one(&jeu.banc.admin)
            .await
            .expect("instantané");
    let objet = contenu.as_object_mut().expect("objet");
    objet.remove("template_checksum").expect("empreinte");
    for case in objet["signatures"].as_array_mut().expect("signatures") {
        case.as_object_mut().expect("case").remove("dated");
    }
    sqlx::query("UPDATE report_cards SET snapshot = $2, checksum = $3 WHERE id = $1::uuid")
        .bind(id.as_str())
        .bind(&contenu)
        .bind(empreinte(&contenu))
        .execute(&jeu.banc.admin)
        .await
        .expect("écriture");
    contenu
}

#[tokio::test]
#[ignore = "PostgreSQL requis"]
async fn un_bulletin_compose_avant_cette_version_garde_sa_mise_en_page() {
    let jeu = Jeu::complet().await;
    let ids = annee_complete(&jeu).await;
    for id in &ids {
        rajeunir(&jeu, id).await;
    }
    let route = format!("{}/pdf", chemin(&ids[1]));
    let textes = textes_du_pdf(&imprimer(&jeu, &route, "annuel-ancien").await).join(" | ");
    assert!(textes.contains("SYNTHÈSE ANNUELLE"), "{textes}");
    assert!(!textes.contains("Maxima généraux"), "{textes}");
    assert!(!textes.contains("Date :"), "{textes}");
    // Déjà relu, il se publie sans être régénéré : ses résultats n'ont pas changé.
    let lot = json!({ "ids": ids });
    jeu.reussir("POST", "/review", Some(lot.clone())).await;
    let resume = jeu.reussir("POST", "/publish", Some(lot)).await;
    assert_eq!(resume["published"], 4);
    let detail = jeu.reussir("GET", &chemin(&ids[1]), None).await;
    assert_eq!(detail["checksum_valid"], true);
    assert!(detail["snapshot"].get("template_checksum").is_none());
}

/// Photo carrée d'un élève, telle que le module Élèves la garde.
async fn photographier(jeu: &Jeu, eleve: usize) {
    let mut octets: Vec<u8> = vec![0xFF, 0xD8, 0xFF, 0xC0, 0x00, 0x0B, 0x08];
    octets.extend([0x01, 0xE0, 0x01, 0xE0, 0x01, 0x01, 0x11, 0x00]);
    octets.extend([0xFF, 0xDA, 0x00, 0x02, 0x01, 0xFF, 0xD9]);
    sqlx::query(
        "INSERT INTO student_photos
             (id, tenant_id, student_id, content, sha256, side, uploaded_by)
         VALUES (gen_random_uuid(), $1, $2, $3, encode(sha256($3), 'hex'), 480, $4)",
    )
    .bind(jeu.banc.tenant)
    .bind(jeu.ecole.eleves_a[eleve].id)
    .bind(octets)
    .bind(jeu.banc.directeur.user_id)
    .execute(&jeu.banc.admin)
    .await
    .expect("photo");
}

/// Une vraie classe a quinze cours : son année tient sur une feuille, même signée, avec le
/// code de vérification et la photo.
#[tokio::test]
#[ignore = "PostgreSQL requis"]
async fn quinze_cours_et_une_photo_tiennent_sur_une_feuille_en_paysage() {
    let jeu = Jeu::complet().await;
    jeu.douze_cours_de_plus().await;
    let cours: Vec<Uuid> = sqlx::query_scalar("SELECT id FROM class_subjects WHERE class_id = $1")
        .bind(jeu.ecole.classe_a)
        .fetch_all(&jeu.banc.admin)
        .await
        .expect("cours");
    assert_eq!(cours.len(), 15);
    for eleve in &jeu.ecole.eleves_a {
        for cours in &cours {
            jeu.resultat(eleve, *cours, 0, notes("7", "8", "15")).await;
        }
    }
    photographier(&jeu, 0).await;
    regler(
        &jeu,
        json!({ "annual_landscape": true, "student_photo": true }),
    )
    .await;
    jeu.generer().await;
    jeu.tout_publier().await;
    for eleve in &jeu.ecole.eleves_a {
        for cours in &cours {
            jeu.resultat(eleve, *cours, 1, notes("8", "9", "15")).await;
        }
    }
    jeu.cloturer(1).await;
    let classe = json!({ "class_id": jeu.ecole.classe_a });
    jeu.reussir("POST", "/generate", Some(classe)).await;
    let liste = format!("?class_id={}&type=annual", jeu.ecole.classe_a);
    let annuels = jeu.reussir("GET", &liste, None).await;
    let ids: Vec<Value> = (0..4)
        .map(|rang| annuels["items"][rang]["id"].clone())
        .collect();
    jeu.publier(&ids).await;
    let route = format!("{}/pdf", chemin(&ids[1]));
    let pdf = imprimer(&jeu, &route, "annuel-quinze-cours").await;
    assert_eq!(largeurs(&pdf).len(), 1, "une seule feuille");
    assert_eq!(images(&pdf), 1);
    // La classe : une feuille par élève.
    let classe = format!("/pdf?class_id={}", jeu.ecole.classe_a);
    let pdf = imprimer(&jeu, &classe, "annuels-quinze-cours").await;
    assert_eq!(largeurs(&pdf).len(), 4);
}

/// Images posées dans un fichier.
fn images(pdf: &[u8]) -> usize {
    let motif = b"/Subtype /Image";
    pdf.windows(motif.len()).filter(|f| f == motif).count()
}

#[tokio::test]
#[ignore = "PostgreSQL requis"]
async fn la_photo_de_l_eleve_ne_s_imprime_que_si_l_ecole_le_veut_et_se_retire() {
    let jeu = Jeu::complet().await;
    photographier(&jeu, 0).await;
    let modele = jeu.reussir("GET", "/template", None).await;
    assert_eq!(modele["settings"]["student_photo"], false, "par défaut");
    jeu.generer().await;
    let ids = jeu.ids().await;
    let route = format!("{}/pdf", chemin(&ids[1]));
    assert_eq!(images(&imprimer(&jeu, &route, "sans-photo").await), 0);
    let detail = jeu.reussir("GET", &chemin(&ids[1]), None).await;
    assert!(detail["snapshot"].get("student_photo").is_none());

    regler(&jeu, json!({ "student_photo": true })).await;
    assert_eq!(jeu.generer().await["updated"], 4);
    jeu.publier(&ids).await;
    assert_eq!(images(&imprimer(&jeu, &route, "avec-photo").await), 1);
    // Mbuyi n'a pas de photo : son bulletin s'imprime comme avant.
    let sans = format!("{}/pdf", chemin(&ids[2]));
    assert_eq!(images(&imprimer(&jeu, &sans, "eleve-sans-photo").await), 0);
    let classe = format!("/pdf{}", jeu.cible());
    assert_eq!(images(&imprimer(&jeu, &classe, "classe-photos").await), 1);

    // Retirée de la fiche, l'image d'un enfant ne reste pas dans ses bulletins publiés,
    // et leur contenu, lui, n'a pas bougé.
    sqlx::query("DELETE FROM student_photos WHERE tenant_id = $1")
        .bind(jeu.banc.tenant)
        .execute(&jeu.banc.admin)
        .await
        .expect("retrait");
    assert_eq!(images(&imprimer(&jeu, &route, "photo-retiree").await), 0);
    let detail = jeu.reussir("GET", &chemin(&ids[1]), None).await;
    assert_eq!(detail["checksum_valid"], true);
    assert_eq!(detail["snapshot"]["student_photo"], true);
}

async fn effacer_resultat(jeu: &Jeu, cours: Uuid) {
    sqlx::query(
        "DELETE FROM subject_results
         WHERE tenant_id = $1 AND enrollment_id = $2 AND class_subject_id = $3",
    )
    .bind(jeu.banc.tenant)
    .bind(jeu.ecole.eleves_a[2].inscription)
    .bind(cours)
    .execute(&jeu.banc.admin)
    .await
    .expect("résultat");
}

#[tokio::test]
#[ignore = "PostgreSQL requis"]
async fn un_cours_obligatoire_sans_note_peut_interdire_la_publication() {
    let jeu = Jeu::complet().await;
    let [maths, _, informatique] = jeu.ecole.cours_a;
    // Optionnel, un cours sans note n'arrête jamais un bulletin.
    effacer_resultat(&jeu, informatique).await;
    regler(&jeu, json!({ "ungraded_subjects": "block" })).await;
    jeu.generer().await;
    let bloquants = async || {
        let controles = jeu
            .reussir("GET", &format!("/checks{}", jeu.cible()), None)
            .await;
        controles["blocking"].as_array().expect("contrôles").clone()
    };
    assert!(bloquants().await.is_empty());

    effacer_resultat(&jeu, maths).await;
    jeu.generer().await;
    let controles = bloquants().await;
    assert_eq!(controles.len(), 1, "{controles:?}");
    assert_eq!(controles[0]["code"], "SUBJECT_UNGRADED");
    assert!(
        controles[0]["message"]
            .as_str()
            .is_some_and(|message| message.contains("Mathématiques"))
    );
    assert_eq!(
        controles[0]["students"][0]["display_name"],
        "Ilunga Chantal"
    );
    let ids = jeu.ids().await;
    jeu.reussir("POST", "/review", Some(json!({ "ids": ids })))
        .await;
    let lot = json!({ "ids": ids, "accept_incomplete": true });
    let refus = jeu
        .refuser(
            "POST",
            "/publish",
            Some(lot),
            (409, "REPORTCARD_SUBJECT_UNGRADED"),
        )
        .await;
    assert_eq!(refus["data"]["count"], 1);
    assert_eq!(
        refus["data"]["report_cards"][0]["subjects"],
        json!(["Mathématiques"])
    );
    assert_eq!(jeu.banc.audits("reportcard.published").await, 0);

    // Règle de toujours : un tiret, exclu des totaux, et la direction peut publier.
    regler(&jeu, json!({ "ungraded_subjects": "exclude" })).await;
    jeu.generer().await;
    assert!(bloquants().await.is_empty());
    let ids = jeu.ids().await;
    jeu.reussir("POST", "/review", Some(json!({ "ids": ids })))
        .await;
    let lot = json!({ "ids": ids, "accept_incomplete": true });
    let resume = jeu.reussir("POST", "/publish", Some(lot)).await;
    assert_eq!(resume["published"], 4);
}
