//! US-12-06 : qui voit quoi, PDF, isolation entre établissements.

use axum::http::{StatusCode, header};
use serde_json::{Value, json};
use socle::banc::{Banc, Compte, textes_du_pdf};
use uuid::Uuid;

use crate::jeu::{Jeu, chemin};

async fn pdf(jeu: &Jeu, compte: &Compte, id: &Value) -> (StatusCode, Vec<u8>) {
    let chemin = format!("/api/v1/report-cards{}/pdf", chemin(id));
    let (statut, entetes, octets) = jeu
        .banc
        .appeler_brut("GET", &chemin, Some(compte), None, &[])
        .await;
    if statut == StatusCode::OK {
        assert_eq!(entetes[header::CONTENT_TYPE], "application/pdf");
        assert_eq!(entetes[header::CACHE_CONTROL], "no-store");
        assert!(octets.starts_with(b"%PDF-1.7"));
    }
    (statut, octets)
}

#[tokio::test]
#[ignore = "PostgreSQL requis"]
async fn un_parent_ne_lit_que_les_bulletins_publies_de_ses_enfants() {
    let jeu = Jeu::complet().await;
    let parent = &jeu.ecole.parent;
    jeu.generer().await;
    let ids = jeu.ids().await;
    let (kabila, mbuyi) = (&ids[1], &ids[2]);
    let liste = |eleve: usize| format!("?student_id={}", jeu.ecole.eleves_a[eleve].id);

    // Non publié : il n'existe pas pour la famille.
    let (_, vide) = jeu.appeler("GET", &liste(0), parent, None).await;
    assert_eq!(vide["items"], json!([]));
    assert_eq!(
        jeu.appeler("GET", &chemin(kabila), parent, None).await.0,
        StatusCode::NOT_FOUND
    );
    assert_eq!(pdf(&jeu, parent, kabila).await.0, StatusCode::NOT_FOUND);
    assert_eq!(jeu.banc.audits("reportcard.downloaded").await, 0);

    jeu.publier(&ids).await;
    for compte in [parent, &jeu.ecole.eleve] {
        let (statut, liste_visible) = jeu.appeler("GET", &liste(0), compte, None).await;
        assert_eq!(statut, StatusCode::OK);
        assert_eq!(liste_visible["items"].as_array().map(Vec::len), Some(1));
        let (statut, detail) = jeu.appeler("GET", &chemin(kabila), compte, None).await;
        assert_eq!(statut, StatusCode::OK);
        assert_eq!(
            detail["actions"],
            json!({ "appraise": false, "review": false, "publish": false, "amend": false })
        );
        assert_eq!(pdf(&jeu, compte, kabila).await.0, StatusCode::OK);
        // Lien non vérifié, ou simple camarade de classe.
        let (_, camarade) = jeu.appeler("GET", &liste(1), compte, None).await;
        assert_eq!(camarade["items"], json!([]));
        assert_eq!(
            jeu.appeler("GET", &chemin(mbuyi), compte, None).await.0,
            StatusCode::NOT_FOUND
        );
        assert_eq!(pdf(&jeu, compte, mbuyi).await.0, StatusCode::NOT_FOUND);
        // Demander toute la classe ne donne que son enfant.
        let (_, classe) = jeu.appeler("GET", &jeu.cible(), compte, None).await;
        assert_eq!(classe["items"].as_array().map(Vec::len), Some(1));
    }
    // Le portail Famille en déduit « bulletin non lu » : une trace par compte.
    let ouvertures: Vec<(Uuid, Uuid)> = sqlx::query_as(
        "SELECT actor_user_id, resource_id FROM audit_events
         WHERE tenant_id = $1 AND action = 'reportcard.downloaded' ORDER BY actor_user_id",
    )
    .bind(jeu.banc.tenant)
    .fetch_all(&jeu.banc.admin)
    .await
    .expect("audit");
    let mut attendues = vec![
        (
            parent.user_id,
            kabila.as_str().expect("id").parse().expect("uuid"),
        ),
        (
            jeu.ecole.eleve.user_id,
            kabila.as_str().expect("id").parse().expect("uuid"),
        ),
    ];
    attendues.sort_unstable();
    assert_eq!(ouvertures, attendues);
}

/// Fait d'un membre du personnel le tuteur vérifié d'un élève, sans lui donner
/// le rôle PARENT : c'est ce que fait le rattachement d'un compte existant.
async fn rendre_parent(jeu: &Jeu, compte: &Compte, eleve: Uuid) {
    let personne = jeu
        .banc
        .personne("Ilunga", "Rose", Some(compte.user_id))
        .await;
    let tuteur = Uuid::now_v7();
    sqlx::query("INSERT INTO guardians (id, tenant_id, person_id) VALUES ($1, $2, $3)")
        .bind(tuteur)
        .bind(jeu.banc.tenant)
        .bind(personne)
        .execute(&jeu.banc.admin)
        .await
        .expect("tuteur");
    sqlx::query(
        "INSERT INTO guardian_students
             (id, tenant_id, guardian_id, student_id, verified_by, relationship_type, verified_at)
         VALUES (gen_random_uuid(), $1, $2, $3, $4, 'mother', now())",
    )
    .bind(jeu.banc.tenant)
    .bind(tuteur)
    .bind(eleve)
    .bind(jeu.banc.directeur.user_id)
    .execute(&jeu.banc.admin)
    .await
    .expect("lien vérifié");
}

#[tokio::test]
#[ignore = "PostgreSQL requis"]
async fn un_agent_aussi_parent_ouvre_le_bulletin_de_son_enfant() {
    let jeu = Jeu::complet().await;
    jeu.generer().await;
    let ids = jeu.ids().await;
    let (ilunga, kabila) = (&ids[0], &ids[1]);
    // L'enseignant détient `reportcard.read` pour sa classe, la comptable non.
    let agents = [
        (jeu.banc.compte("ENSEIGNANT").await, StatusCode::NOT_FOUND),
        (jeu.banc.compte("COMPTABLE").await, StatusCode::FORBIDDEN),
    ];
    for (agent, refus) in &agents {
        rendre_parent(&jeu, agent, jeu.ecole.eleves_a[2].id).await;
        assert_eq!(pdf(&jeu, agent, ilunga).await.0, *refus, "non publié");
    }
    jeu.publier(&ids).await;
    for (agent, refus) in &agents {
        assert_eq!(pdf(&jeu, agent, ilunga).await.0, StatusCode::OK);
        assert_eq!(pdf(&jeu, agent, kabila).await.0, *refus, "autre élève");
    }
}

#[tokio::test]
#[ignore = "PostgreSQL requis"]
async fn un_enseignant_ne_voit_que_les_bulletins_de_sa_classe_titulaire() {
    let jeu = Jeu::complet().await;
    let ids = jeu.tout_publier().await;
    // Il enseigne en classe A sans en être titulaire : un bulletin contient les
    // notes des autres cours.
    for enseignant in [&jeu.ecole.enseignant, &jeu.ecole.enseignant_b] {
        let (statut, liste) = jeu.appeler("GET", &jeu.cible(), enseignant, None).await;
        assert_eq!((statut, &liste["items"]), (StatusCode::OK, &json!([])));
        assert_eq!(
            jeu.appeler("GET", &chemin(&ids[0]), enseignant, None)
                .await
                .0,
            StatusCode::NOT_FOUND
        );
    }
    sqlx::query("UPDATE homeroom_assignments SET class_id = $2 WHERE tenant_id = $1")
        .bind(jeu.banc.tenant)
        .bind(jeu.ecole.classe_a)
        .execute(&jeu.banc.admin)
        .await
        .expect("titulaire");
    let titulaire = &jeu.ecole.enseignant_b;
    let (_, liste) = jeu.appeler("GET", &jeu.cible(), titulaire, None).await;
    assert_eq!(liste["items"].as_array().map(Vec::len), Some(4));
    assert_eq!(pdf(&jeu, titulaire, &ids[0]).await.0, StatusCode::OK);
}

#[tokio::test]
#[ignore = "PostgreSQL requis"]
async fn chaque_operation_exige_sa_permission() {
    let jeu = Jeu::complet().await;
    let ids = jeu.tout_publier().await;
    let lot = json!({ "ids": ids });
    let appreciation = json!({ "conduct": "B", "version": 1 });
    let parent = &jeu.ecole.parent;
    let comptable = jeu.banc.compte("COMPTABLE").await;
    let un = chemin(&ids[1]);
    for compte in [parent, &comptable, &jeu.ecole.enseignant] {
        for (methode, chemin, corps) in [
            ("GET", format!("/checks{}", jeu.cible()), None),
            ("POST", "/generate".to_owned(), Some(jeu.semestre())),
            ("POST", "/review".to_owned(), Some(lot.clone())),
            ("POST", "/publish".to_owned(), Some(lot.clone())),
            (
                "POST",
                format!("{un}/amend"),
                Some(json!({ "reason": "Erreur de saisie" })),
            ),
            ("PUT", format!("{un}/appraisal"), Some(appreciation.clone())),
            (
                "GET",
                format!("/annual?class_id={}", jeu.ecole.classe_a),
                None,
            ),
            ("GET", "/template".to_owned(), None),
            (
                "PUT",
                "/template".to_owned(),
                Some(json!({
                    "annual_aggregation": "annual_weighted_percentage", "settings": {}, "version": 1,
                })),
            ),
        ] {
            let (statut, reponse) = jeu.appeler(methode, &chemin, compte, corps).await;
            assert_eq!(
                statut,
                StatusCode::FORBIDDEN,
                "{methode} {chemin} : {reponse}"
            );
        }
    }
    // Sans `reportcard.read`, même la lecture est refusée ; sans session aussi.
    let (statut, _) = jeu.appeler("GET", &un, &comptable, None).await;
    assert_eq!(statut, StatusCode::FORBIDDEN);
    let (statut, _, _) = jeu
        .banc
        .appeler_brut(
            "GET",
            &format!("/api/v1/report-cards{un}/pdf"),
            None,
            None,
            &[],
        )
        .await;
    assert_eq!(statut, StatusCode::UNAUTHORIZED);
}

#[tokio::test]
#[ignore = "PostgreSQL requis"]
async fn un_autre_etablissement_ne_voit_ni_bulletin_ni_classe() {
    let jeu = Jeu::complet().await;
    let ids = jeu.tout_publier().await;
    let (_, etranger) = jeu.banc.autre_etablissement().await;
    let un = chemin(&ids[0]);
    for (methode, chemin, corps) in [
        ("GET", un.clone(), None),
        ("GET", format!("/checks{}", jeu.cible()), None),
        (
            "GET",
            format!("/annual?class_id={}", jeu.ecole.classe_a),
            None,
        ),
        ("POST", "/generate".to_owned(), Some(jeu.semestre())),
        ("POST", "/publish".to_owned(), Some(json!({ "ids": ids }))),
        (
            "POST",
            format!("{un}/amend"),
            Some(json!({ "reason": "Erreur de saisie" })),
        ),
        (
            "PUT",
            format!("{un}/appraisal"),
            Some(json!({ "conduct": "B", "version": 1 })),
        ),
    ] {
        let (statut, reponse) = jeu.appeler(methode, &chemin, &etranger, corps).await;
        assert_eq!(
            statut,
            StatusCode::NOT_FOUND,
            "{methode} {chemin} : {reponse}"
        );
    }
    let (_, liste) = jeu.appeler("GET", &jeu.cible(), &etranger, None).await;
    assert_eq!(liste["items"], json!([]));
    assert_eq!(pdf(&jeu, &etranger, &ids[0]).await.0, StatusCode::NOT_FOUND);
}

#[tokio::test]
#[ignore = "PostgreSQL requis"]
async fn le_pdf_se_regenere_a_l_identique_et_refuse_un_contenu_altere() {
    let jeu = Jeu::complet().await;
    jeu.generer().await;
    let ids = jeu.ids().await;
    let directeur = &jeu.banc.directeur;
    let (_, brouillon) = pdf(&jeu, directeur, &ids[0]).await;
    jeu.publier(&ids).await;
    let (_, publie) = pdf(&jeu, directeur, &ids[0]).await;
    assert_ne!(brouillon, publie);

    // Le nom de l'élève, les notes et le modèle changent : le bulletin publié
    // reste celui du jour de sa publication, à l'octet près.
    sqlx::query("UPDATE persons SET last_name = 'Autre' WHERE id = $1")
        .bind(jeu.ecole.eleves_a[2].personne)
        .execute(&jeu.banc.admin)
        .await
        .expect("personne");
    sqlx::query("DELETE FROM subject_results WHERE tenant_id = $1")
        .bind(jeu.banc.tenant)
        .execute(&jeu.banc.admin)
        .await
        .expect("résultats");
    let (_, encore) = pdf(&jeu, directeur, &ids[0]).await;
    assert_eq!(publie, encore);

    // Toute la classe dans un fichier, une trace par bulletin.
    let avant = jeu.banc.audits("reportcard.downloaded").await;
    let (statut, _, classe) = jeu
        .banc
        .appeler_brut(
            "GET",
            &format!("/api/v1/report-cards/pdf{}", jeu.cible()),
            Some(directeur),
            None,
            &[],
        )
        .await;
    assert_eq!(statut, StatusCode::OK);
    assert!(classe.len() > publie.len());
    assert_eq!(jeu.banc.audits("reportcard.downloaded").await, avant + 4);

    // Altération directe en base, protections contournées par le propriétaire.
    let mut tx = jeu.banc.admin.begin().await.expect("transaction");
    sqlx::query("ALTER TABLE report_cards DISABLE TRIGGER report_cards_immuables")
        .execute(&mut *tx)
        .await
        .expect("déclencheur");
    sqlx::query(
        "UPDATE report_cards SET snapshot = jsonb_set(snapshot, '{result,percentage}', '\"99\"')
         WHERE id = $1::uuid",
    )
    .bind(ids[0].as_str())
    .execute(&mut *tx)
    .await
    .expect("altération");
    sqlx::query("ALTER TABLE report_cards ENABLE TRIGGER report_cards_immuables")
        .execute(&mut *tx)
        .await
        .expect("déclencheur");
    tx.commit().await.expect("validation");
    let detail = jeu.reussir("GET", &chemin(&ids[0]), None).await;
    assert_eq!(detail["checksum_valid"], false);
    assert_eq!(pdf(&jeu, directeur, &ids[0]).await.0, StatusCode::CONFLICT);
}

const LOGO: &str = "iVBORw0KGgoAAAANSUhEUgAAACgAAAAoCAIAAAADnC86AAAAMUlEQVR42u3NMQ0AAAgDsDnAIBrwf2KChKdJ/6Z6XkQsFovFYrFYLBaLxWKxWCy+ixd9Y0yM4+5LRQAAAABJRU5ErkJggg==";
const AUTRE_LOGO: &str = "iVBORw0KGgoAAAANSUhEUgAAACgAAAAUCAIAAABwJOjsAAAAJElEQVR42mM4YSMyIIhh1OJRi0ctHrV41OJRi0ctHrV45FgMAOxqay6PteVSAAAAAElFTkSuQmCC";
/// Avec transparence : l'image et son masque, deux objets dans le fichier.
const SIGNATURE: &str = "iVBORw0KGgoAAAANSUhEUgAAADwAAAAUCAYAAADRA14pAAAAMklEQVR42u3PQREAAAQAMBGk8NK/HjmcPRZgkdXzSQgLCwsLCwsLCwsLCwsLCwsLXw8vWbZ3C1PnEB4AAAAASUVORK5CYII=";

/// Images contenues dans un fichier PDF.
fn images(pdf: &[u8]) -> usize {
    let motif = b"/Subtype /Image";
    pdf.windows(motif.len())
        .filter(|fenetre| fenetre == motif)
        .count()
}

/// Enregistre un logo et une signature, comme le ferait le module École. Le nom
/// tient sur deux lignes.
async fn illustrer(banc: &Banc, logo: &str) {
    sqlx::query(
        "WITH logo AS (
             INSERT INTO school_images (id, tenant_id, kind, mime_type, content, sha256, width,
                                        height, uploaded_by)
             VALUES (gen_random_uuid(), $1, 'logo', 'image/png', decode($2, 'base64'), '-', 40,
                     40, $4)
             RETURNING id),
         signature AS (
             INSERT INTO school_images (id, tenant_id, kind, mime_type, content, sha256, width,
                                        height, uploaded_by)
             VALUES (gen_random_uuid(), $1, 'signature', 'image/png', decode($3, 'base64'), '-',
                     60, 20, $4)
             RETURNING id)
         INSERT INTO schools (id, tenant_id, name, logo_image_id, signature_image_id,
                              signatory_name, signatory_title)
         SELECT gen_random_uuid(), $1, 'Institut Lumière', logo.id, signature.id,
                'Mukendi wa Kabongo Jean-Baptiste Emmanuel', 'Préfet des études'
         FROM logo, signature
         ON CONFLICT (tenant_id) DO UPDATE
         SET logo_image_id = excluded.logo_image_id,
             signature_image_id = excluded.signature_image_id,
             signatory_name = excluded.signatory_name, signatory_title = excluded.signatory_title",
    )
    .bind(banc.tenant)
    .bind(logo)
    .bind(SIGNATURE)
    .bind(banc.directeur.user_id)
    .execute(&banc.admin)
    .await
    .expect("logo et signature");
}

#[tokio::test]
#[ignore = "PostgreSQL requis"]
async fn un_bulletin_porte_le_nom_l_adresse_et_les_contacts_de_l_ecole() {
    let jeu = Jeu::complet().await;
    sqlx::query(
        "INSERT INTO schools (id, tenant_id, name, address, commune, phone, email)
         VALUES (gen_random_uuid(), $1, 'Institut du Fleuve', '12, avenue des Palmiers',
                 'Limete', '+243 810 000 000', 'contact@fleuve.test')
         ON CONFLICT (tenant_id) DO UPDATE
         SET name = excluded.name, address = excluded.address, commune = excluded.commune,
             phone = excluded.phone, email = excluded.email",
    )
    .bind(jeu.banc.tenant)
    .execute(&jeu.banc.admin)
    .await
    .expect("identité de l'école");
    let ids = jeu.tout_publier().await;
    let (statut, fichier) = pdf(&jeu, &jeu.banc.directeur, &ids[0]).await;
    assert_eq!(statut, StatusCode::OK);
    let imprime = textes_du_pdf(&fichier).join(" ");
    for attendu in [
        "Institut du Fleuve",
        "12, avenue des Palmiers",
        "Limete",
        "+243 810 000 000",
        "contact@fleuve.test",
    ] {
        assert!(imprime.contains(attendu), "{attendu} absent de : {imprime}");
    }
}

#[tokio::test]
#[ignore = "PostgreSQL requis"]
async fn un_bulletin_publie_garde_le_logo_et_la_signature_du_jour() {
    let jeu = Jeu::complet().await;
    let directeur = &jeu.banc.directeur;
    jeu.generer().await;
    let ids = jeu.ids().await;
    assert_eq!(images(&pdf(&jeu, directeur, &ids[0]).await.1), 0);

    // L'identité a changé : le bulletin déjà généré se régénère.
    illustrer(&jeu.banc, LOGO).await;
    assert_eq!(jeu.generer().await["updated"], 4);
    let (_, brouillon) = pdf(&jeu, directeur, &ids[0]).await;
    assert_eq!(images(&brouillon), 1, "un brouillon n'est pas signé");
    jeu.publier(&ids).await;
    let (_, publie) = pdf(&jeu, directeur, &ids[0]).await;
    assert_eq!(images(&publie), 3, "logo, signature et son masque");
    if let Ok(dossier) = std::env::var("DOSSIER_BULLETINS") {
        std::fs::write(format!("{dossier}/bulletin-signe.pdf"), &publie).expect("copie");
    }

    // L'instantané cite les images, sans leurs octets, avec qui a signé.
    let detail = jeu.reussir("GET", &chemin(&ids[0]), None).await;
    let instantane = &detail["snapshot"];
    assert!(instantane["school"]["logo_image_id"].is_string());
    let signature = &instantane["signatures"][1];
    assert_eq!(
        (&signature["name"], &signature["title"]),
        (
            &json!("Mukendi wa Kabongo Jean-Baptiste Emmanuel"),
            &json!("Préfet des études")
        )
    );
    assert!(!instantane.to_string().contains("iVBOR"));

    // Un nouveau logo, puis plus aucune image : le bulletin émis ne bouge pas.
    illustrer(&jeu.banc, AUTRE_LOGO).await;
    assert_eq!(pdf(&jeu, directeur, &ids[0]).await.1, publie);
    sqlx::query(
        "UPDATE schools SET logo_image_id = NULL, signature_image_id = NULL,
                signatory_name = NULL, signatory_title = NULL WHERE tenant_id = $1",
    )
    .bind(jeu.banc.tenant)
    .execute(&jeu.banc.admin)
    .await
    .expect("retrait");
    assert_eq!(pdf(&jeu, directeur, &ids[0]).await.1, publie);

    // Toute la classe : chaque image n'est écrite qu'une fois.
    let (_, _, classe) = jeu
        .banc
        .appeler_brut(
            "GET",
            &format!("/api/v1/report-cards/pdf{}", jeu.cible()),
            Some(directeur),
            None,
            &[],
        )
        .await;
    assert_eq!(images(&classe), 3);
}

#[tokio::test]
#[ignore = "PostgreSQL requis"]
async fn un_bulletin_publie_avant_le_logo_se_reimprime_sans() {
    let jeu = Jeu::complet().await;
    let directeur = &jeu.banc.directeur;
    let ids = jeu.tout_publier().await;
    let (_, publie) = pdf(&jeu, directeur, &ids[0]).await;
    let detail = jeu.reussir("GET", &chemin(&ids[0]), None).await;
    assert!(detail["snapshot"]["school"].get("logo_image_id").is_none());
    assert!(
        detail["snapshot"]["signatures"][1]
            .get("image_id")
            .is_none()
    );
    illustrer(&jeu.banc, LOGO).await;
    assert_eq!(pdf(&jeu, directeur, &ids[0]).await.1, publie);
}

#[tokio::test]
#[ignore = "PostgreSQL requis"]
async fn la_liste_exige_un_eleve_ou_une_classe_et_une_periode() {
    let jeu = Jeu::nouveau().await;
    jeu.refuser("GET", "", None, (422, "VALIDATION_ERROR"))
        .await;
    let toute_l_annee = format!("?class_id={}", jeu.ecole.classe_a);
    jeu.refuser("GET", &toute_l_annee, None, (422, "VALIDATION_ERROR"))
        .await;
    let cible = format!("{}&type=final", jeu.cible());
    jeu.refuser("GET", &cible, None, (422, "VALIDATION_ERROR"))
        .await;
}

#[tokio::test]
#[ignore = "PostgreSQL requis"]
async fn chaque_consultation_a_l_ecran_laisse_une_trace_nominative() {
    let jeu = Jeu::complet().await;
    sqlx::query("UPDATE homeroom_assignments SET class_id = $2 WHERE tenant_id = $1")
        .bind(jeu.banc.tenant)
        .bind(jeu.ecole.classe_a)
        .execute(&jeu.banc.admin)
        .await
        .expect("titulaire");
    jeu.generer().await;
    let ids = jeu.ids().await;
    let kabila = &ids[1];
    let traces = async || -> Vec<Uuid> {
        sqlx::query_scalar(
            "SELECT actor_user_id FROM audit_events
             WHERE tenant_id = $1 AND action = 'reportcard.viewed'
               AND resource_type = 'report_card' AND resource_id = $2::uuid
             ORDER BY created_at, id",
        )
        .bind(jeu.banc.tenant)
        .bind(kabila.as_str())
        .fetch_all(&jeu.banc.admin)
        .await
        .expect("audit")
    };
    let ouvrir = async |compte: &Compte| jeu.appeler("GET", &chemin(kabila), compte, None).await.0;
    let (directeur, titulaire, comptable) = (
        &jeu.banc.directeur,
        &jeu.ecole.enseignant_b,
        jeu.banc.compte("COMPTABLE").await,
    );

    // La liste de la classe et un refus n'ouvrent aucun bulletin.
    jeu.appeler("GET", &jeu.cible(), directeur, None).await;
    assert_eq!(ouvrir(titulaire).await, StatusCode::NOT_FOUND, "brouillon");
    assert_eq!(ouvrir(&comptable).await, StatusCode::FORBIDDEN);
    let (_, voisin) = jeu.banc.autre_etablissement().await;
    assert_eq!(ouvrir(&voisin).await, StatusCode::NOT_FOUND);
    assert!(traces().await.is_empty());

    // Brouillon par la direction, puis bulletin publié par le titulaire, deux
    // fois : trois consultations, trois traces.
    assert_eq!(ouvrir(directeur).await, StatusCode::OK);
    jeu.publier(&ids).await;
    for _ in 0..2 {
        assert_eq!(ouvrir(titulaire).await, StatusCode::OK);
    }
    assert_eq!(
        traces().await,
        [directeur.user_id, titulaire.user_id, titulaire.user_id]
    );
    // Consulter n'est pas télécharger : la famille garde son « non lu ».
    assert_eq!(jeu.banc.audits("reportcard.viewed").await, 3);
    assert_eq!(jeu.banc.audits("reportcard.downloaded").await, 0);
}
