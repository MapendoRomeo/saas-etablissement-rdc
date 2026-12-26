//! Reçus : instantané immuable, PDF reproductible, accès des familles
//! (US-13-05, US-21-08).

use axum::http::StatusCode;
use serde_json::json;
use socle::banc::{Banc, textes_du_pdf};
use uuid::Uuid;

use crate::commun::{PAIEMENTS, RECUS, Scene, id, refuse};

fn recu_de(paiement: &serde_json::Value) -> String {
    let recu = paiement["receipt"]["id"].as_str().expect("reçu");
    format!("{RECUS}/{recu}")
}

#[tokio::test]
#[ignore = "PostgreSQL requis"]
async fn le_pdf_se_reimprime_a_l_identique_depuis_l_instantane() {
    let scene = Scene::ouverte().await;
    let taux = scene.taux("2847.55").await;
    let facture = scene.facture(0, "USD", 10_000).await;
    let mut corps = scene.especes(100_000, "CDF", &[(facture, 3_500)]);
    corps["exchange_rate_id"] = json!(taux);
    let paiement = scene.encaisser(corps).await;
    let chemin = recu_de(&paiement);

    let (statut, recu) = scene.lire(&chemin, &scene.comptable).await;
    assert_eq!(statut, StatusCode::OK, "{recu}");
    let instantane = &recu["snapshot"];
    assert_eq!(instantane["amount_minor"], 100_000);
    assert_eq!(instantane["currency"], "CDF");
    assert_eq!(instantane["exchange_rate"]["rate"], "2847.55");
    assert_eq!(instantane["allocations"][0]["amount_invoice_minor"], 3_500);
    assert_eq!(instantane["allocations"][0]["balance_after_minor"], 6_500);
    assert_eq!(
        instantane["credit_minor"],
        paiement["credit"]["amount_minor"]
    );
    assert_eq!(instantane["student"]["display_name"], "Kabila Aline");
    assert_eq!(instantane["class_name"], "1re Électronique A");
    assert_eq!(instantane["payer_name"], "Irène Kabila");
    assert_eq!(instantane["method"]["name"], "Espèces");

    let imprimer = || {
        let chemin = format!("{chemin}/pdf");
        let scene = &scene;
        async move {
            let (statut, entetes, octets) = scene
                .banc
                .appeler_brut("GET", &chemin, Some(&scene.comptable), None, &[])
                .await;
            assert_eq!(statut, StatusCode::OK);
            assert_eq!(entetes["content-type"], "application/pdf");
            octets
        }
    };
    let premier = imprimer().await;
    assert!(premier.starts_with(b"%PDF-"));
    // Le solde de la facture et le nom du mode changent ; le reçu, non.
    scene
        .encaisser(scene.especes(1_000, "USD", &[(facture, 1_000)]))
        .await;
    sqlx::query("UPDATE payment_methods SET name = 'Autre nom' WHERE id = $1")
        .bind(scene.especes)
        .execute(&scene.banc.admin)
        .await
        .expect("mode renommé");
    assert_eq!(premier, imprimer().await, "mêmes octets à la réimpression");
    assert_eq!(scene.banc.audits("receipt.downloaded").await, 2);
    if let Ok(dossier) = std::env::var("DOSSIER_RECUS") {
        std::fs::write(format!("{dossier}/recu-conversion.pdf"), &premier).expect("écriture");
    }

    let (statut, _) = scene
        .poster(
            &format!("{PAIEMENTS}/{}/reverse", id(&paiement)),
            &scene.comptable,
            json!({ "reason": "Chèque sans provision" }),
        )
        .await;
    assert_eq!(statut, StatusCode::OK);
    let annule = imprimer().await;
    assert_ne!(
        premier, annule,
        "un reçu annulé porte la mention d'annulation"
    );
    if let Ok(dossier) = std::env::var("DOSSIER_RECUS") {
        std::fs::write(format!("{dossier}/recu-annule.pdf"), &annule).expect("écriture");
    }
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
async fn un_recu_porte_le_nom_l_adresse_et_les_contacts_de_l_ecole() {
    let scene = Scene::ouverte().await;
    sqlx::query(
        "INSERT INTO schools (id, tenant_id, name, address, commune, phone, email)
         VALUES (gen_random_uuid(), $1, 'Institut du Fleuve', '12, avenue des Palmiers',
                 'Limete', '+243 810 000 000', 'contact@fleuve.test')
         ON CONFLICT (tenant_id) DO UPDATE
         SET name = excluded.name, address = excluded.address, commune = excluded.commune,
             phone = excluded.phone, email = excluded.email",
    )
    .bind(scene.banc.tenant)
    .execute(&scene.banc.admin)
    .await
    .expect("identité de l'école");
    let facture = scene.facture(0, "USD", 3_000).await;
    let paiement = scene
        .encaisser(scene.especes(1_000, "USD", &[(facture, 1_000)]))
        .await;
    let chemin = format!("{}/pdf", recu_de(&paiement));
    let (statut, _, pdf) = scene
        .banc
        .appeler_brut("GET", &chemin, Some(&scene.comptable), None, &[])
        .await;
    assert_eq!(statut, StatusCode::OK);
    let imprime = textes_du_pdf(&pdf).join("\n");
    for attendu in [
        "Institut du Fleuve",
        "12, avenue des Palmiers, Limete",
        "+243 810 000 000",
        "contact@fleuve.test",
    ] {
        assert!(
            imprime.contains(attendu),
            "{attendu} absent de :\n{imprime}"
        );
    }
}

#[tokio::test]
#[ignore = "PostgreSQL requis"]
async fn un_recu_emis_garde_le_logo_et_la_signature_du_jour() {
    let scene = Scene::ouverte().await;
    let facture = scene.facture(0, "USD", 3_000).await;
    let encaisser = || async {
        let paiement = scene
            .encaisser(scene.especes(1_000, "USD", &[(facture, 1_000)]))
            .await;
        recu_de(&paiement)
    };
    let imprimer = |recu: String| {
        let scene = &scene;
        async move {
            let (statut, _, octets) = scene
                .banc
                .appeler_brut(
                    "GET",
                    &format!("{recu}/pdf"),
                    Some(&scene.comptable),
                    None,
                    &[],
                )
                .await;
            assert_eq!(statut, StatusCode::OK);
            octets
        }
    };
    let ancien = encaisser().await;
    let pdf_ancien = imprimer(ancien.clone()).await;
    assert_eq!(images(&pdf_ancien), 0);

    illustrer(&scene.banc, LOGO).await;
    let nouveau = encaisser().await;
    let pdf_nouveau = imprimer(nouveau.clone()).await;
    assert_eq!(images(&pdf_nouveau), 3, "logo, signature et son masque");
    if let Ok(dossier) = std::env::var("DOSSIER_RECUS") {
        std::fs::write(format!("{dossier}/recu-signe.pdf"), &pdf_nouveau).expect("écriture");
    }
    let (_, recu) = scene.lire(&nouveau, &scene.comptable).await;
    let ecole = &recu["snapshot"]["school"];
    assert!(ecole["logo_image_id"].is_string());
    assert_eq!(
        (&ecole["signature"]["name"], &ecole["signature"]["title"]),
        (
            &json!("Mukendi wa Kabongo Jean-Baptiste Emmanuel"),
            &json!("Préfet des études")
        )
    );
    assert!(!recu.to_string().contains("iVBOR"), "aucun octet d'image");

    // Autre logo, puis plus aucune image : les deux reçus émis ne bougent pas.
    illustrer(&scene.banc, AUTRE_LOGO).await;
    assert_eq!(imprimer(nouveau.clone()).await, pdf_nouveau);
    sqlx::query(
        "UPDATE schools SET logo_image_id = NULL, signature_image_id = NULL,
                signatory_name = NULL, signatory_title = NULL WHERE tenant_id = $1",
    )
    .bind(scene.banc.tenant)
    .execute(&scene.banc.admin)
    .await
    .expect("retrait");
    assert_eq!(imprimer(nouveau).await, pdf_nouveau);
    assert_eq!(imprimer(ancien).await, pdf_ancien);
}

#[tokio::test]
#[ignore = "PostgreSQL requis"]
async fn un_recu_ne_se_modifie_pas_et_une_alteration_bloque_l_impression() {
    let scene = Scene::ouverte().await;
    let facture = scene.facture(0, "USD", 1_000).await;
    let paiement = scene
        .encaisser(scene.especes(1_000, "USD", &[(facture, 1_000)]))
        .await;
    let mut tx = scene
        .banc
        .etat
        .tenant_db
        .begin(kernel::TenantId::from_uuid(scene.banc.tenant), None)
        .await
        .expect("transaction applicative");
    let refus = sqlx::query("UPDATE receipts SET number = 'REC-FAUX'")
        .execute(&mut *tx)
        .await
        .expect_err("l'application n'a pas le droit de modifier un reçu");
    assert!(refus.to_string().contains("permission denied"), "{refus}");
    drop(tx);
    // Altération par un administrateur de la base : l'empreinte la révèle.
    sqlx::query(
        "UPDATE receipts SET snapshot = jsonb_set(snapshot, '{amount_minor}', '900000')
         WHERE tenant_id = $1",
    )
    .bind(scene.banc.tenant)
    .execute(&scene.banc.admin)
    .await
    .expect("altération");
    let (statut, corps) = scene
        .lire(&format!("{}/pdf", recu_de(&paiement)), &scene.comptable)
        .await;
    assert_eq!(
        (statut, &corps["code"]),
        (StatusCode::INTERNAL_SERVER_ERROR, &json!("INTERNAL_ERROR"))
    );
}

#[tokio::test]
#[ignore = "PostgreSQL requis"]
async fn un_enseignant_aussi_parent_ouvre_le_recu_de_son_enfant() {
    let scene = Scene::ouverte().await;
    let mut recus = Vec::new();
    for rang in [2, 3] {
        let facture = scene.facture(rang, "USD", 1_000).await;
        let mut corps = scene.especes(1_000, "USD", &[(facture, 1_000)]);
        corps["student_id"] = json!(scene.ecole.eleves_a[rang].id);
        recus.push(format!("{}/pdf", recu_de(&scene.encaisser(corps).await)));
    }
    // Lien vérifié, sans rôle PARENT : c'est le rattachement d'un compte existant.
    let agent = &scene.ecole.enseignant;
    let tuteur = Uuid::now_v7();
    sqlx::query(
        "INSERT INTO guardians (id, tenant_id, person_id)
         SELECT $1, tenant_id, id FROM persons WHERE tenant_id = $2 AND user_id = $3",
    )
    .bind(tuteur)
    .bind(scene.banc.tenant)
    .bind(agent.user_id)
    .execute(&scene.banc.admin)
    .await
    .expect("tuteur");
    sqlx::query(
        "INSERT INTO guardian_students
             (id, tenant_id, guardian_id, student_id, verified_by, relationship_type, verified_at)
         VALUES (gen_random_uuid(), $1, $2, $3, $4, 'father', now())",
    )
    .bind(scene.banc.tenant)
    .bind(tuteur)
    .bind(scene.ecole.eleves_a[2].id)
    .bind(scene.banc.directeur.user_id)
    .execute(&scene.banc.admin)
    .await
    .expect("lien vérifié");
    for (recu, attendu) in recus.iter().zip([StatusCode::OK, StatusCode::FORBIDDEN]) {
        let (statut, _, _) = scene
            .banc
            .appeler_brut("GET", recu, Some(agent), None, &[])
            .await;
        assert_eq!(statut, attendu, "{recu}");
    }
}

#[tokio::test]
#[ignore = "PostgreSQL requis"]
async fn un_parent_n_ouvre_que_les_recus_de_ses_enfants() {
    let scene = Scene::ouverte().await;
    let sienne = scene.facture(0, "USD", 1_000).await;
    let recu_enfant = scene
        .encaisser(scene.especes(1_000, "USD", &[(sienne, 1_000)]))
        .await;
    // `eleves_a[1]` : lien parental non vérifié ; `eleves_a[2]` : aucun lien.
    let mut autres = Vec::new();
    for rang in [1, 2] {
        let facture = scene.facture(rang, "USD", 1_000).await;
        let mut corps = scene.especes(1_000, "USD", &[(facture, 1_000)]);
        corps["student_id"] = json!(scene.ecole.eleves_a[rang].id);
        autres.push(scene.encaisser(corps).await);
    }
    let parent = &scene.ecole.parent;
    for chemin in [
        recu_de(&recu_enfant),
        format!("{}/pdf", recu_de(&recu_enfant)),
    ] {
        let (statut, _, _) = scene
            .banc
            .appeler_brut("GET", &chemin, Some(parent), None, &[])
            .await;
        assert_eq!(statut, StatusCode::OK, "{chemin}");
    }
    assert_eq!(scene.banc.audits("receipt.downloaded").await, 1);
    for paiement in &autres {
        let recu = recu_de(paiement);
        for chemin in [
            recu.clone(),
            format!("{recu}/pdf"),
            format!("{PAIEMENTS}/{}", id(paiement)),
        ] {
            refuse(
                scene.lire(&chemin, parent).await,
                StatusCode::NOT_FOUND,
                "NOT_FOUND",
            );
        }
    }
    let (_, page) = scene.lire(PAIEMENTS, parent).await;
    assert_eq!(page["total"], 1);
    let (_, fiche) = scene
        .lire(&format!("{PAIEMENTS}/{}", id(&recu_enfant)), parent)
        .await;
    assert_eq!(
        fiche["cash_session"],
        json!(null),
        "donnée interne de l'école"
    );
    assert_eq!(
        scene.banc.audits("receipt.downloaded").await,
        1,
        "un refus n'est pas un téléchargement"
    );
}

/// Texte du reçu, tel que la comptable l'imprime.
async fn texte_imprime(scene: &Scene, paiement: &serde_json::Value) -> String {
    let chemin = format!("{}/pdf", recu_de(paiement));
    let (statut, _, pdf) = scene
        .banc
        .appeler_brut("GET", &chemin, Some(&scene.comptable), None, &[])
        .await;
    assert_eq!(statut, StatusCode::OK);
    if let Ok(dossier) = std::env::var("DOSSIER_RECUS") {
        std::fs::write(format!("{dossier}/recu-textes-{}.pdf", id(paiement)), &pdf)
            .expect("écriture");
    }
    textes_du_pdf(&pdf).join("\n")
}

#[tokio::test]
#[ignore = "PostgreSQL requis"]
async fn un_recu_porte_les_textes_de_l_ecole_au_jour_de_son_emission() {
    let scene = Scene::ouverte().await;
    let (tenant, admin) = (scene.banc.tenant, &scene.banc.admin);
    sqlx::query(
        "INSERT INTO schools (id, tenant_id, name, motto)
         VALUES (gen_random_uuid(), $1, 'Institut du Fleuve', 'Savoir et servir')
         ON CONFLICT (tenant_id) DO UPDATE SET motto = excluded.motto",
    )
    .bind(tenant)
    .execute(admin)
    .await
    .expect("devise");
    sqlx::query(
        "INSERT INTO finance_settings (id, tenant_id, payment_terms, bank_details, footer, updated_by)
         VALUES (gen_random_uuid(), $1, 'Aucun remboursement après le 15 octobre',
                 'Banque du Lac, compte 00123', 'Gardez ce reçu', $2)",
    )
    .bind(tenant)
    .bind(scene.comptable.user_id)
    .execute(admin)
    .await
    .expect("textes");
    let ancien = scene.encaisser(scene.especes(1_000, "USD", &[])).await;
    let paiement = scene.encaisser(scene.especes(1_000, "USD", &[])).await;
    sqlx::query("UPDATE finance_settings SET footer = 'Autre texte' WHERE tenant_id = $1")
        .bind(tenant)
        .execute(admin)
        .await
        .expect("texte changé");
    let textes = [
        "Savoir et servir",
        "Aucun remboursement",
        "Banque du Lac, compte 00123",
        "Gardez ce reçu",
    ];
    let imprime = texte_imprime(&scene, &paiement).await;
    for attendu in textes {
        assert!(
            imprime.contains(attendu),
            "{attendu} absent de :\n{imprime}"
        );
    }
    assert!(!imprime.contains("Autre texte"), "{imprime}");

    // Un reçu d'avant ces textes connaissait déjà la devise de l'école sans
    // l'imprimer : sa réimpression ne gagne pas une ligne.
    sqlx::query(
        "WITH v AS (SELECT id, (snapshot - 'mentions' - 'recorded_on') || '{\"version\": 1}' AS vu
                      FROM receipts WHERE tenant_id = $1 AND payment_id = $2)
         UPDATE receipts r
            SET snapshot = v.vu, checksum = encode(sha256(convert_to(v.vu::text, 'UTF8')), 'hex')
           FROM v WHERE r.tenant_id = $1 AND r.id = v.id",
    )
    .bind(tenant)
    .bind(id(&ancien))
    .execute(admin)
    .await
    .expect("reçu d'avant");
    let imprime = texte_imprime(&scene, &ancien).await;
    for absent in textes {
        assert!(!imprime.contains(absent), "{absent} ajouté à :\n{imprime}");
    }
}
