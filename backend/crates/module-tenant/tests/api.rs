//! Tests d'intégration du module École et calendrier (contrats § 4.1 et § 6).

use axum::http::StatusCode;
use base64::Engine;
use base64::engine::general_purpose::STANDARD;
use serde_json::{Value, json};
use socle::banc::{Banc, Compte, Ecole};
use sqlx::types::Uuid;

const ANNEES: &str = "/api/v1/academics/years";
const PERIODES: &str = "/api/v1/academics/periods";

async fn banc() -> Banc {
    Banc::nouveau(module_tenant::routes()).await
}

/// Appel du directeur, dont le statut attendu est vérifié.
async fn ok(banc: &Banc, methode: &str, chemin: &str, corps: Option<Value>) -> Value {
    let (statut, reponse) = banc.appeler(methode, chemin, &banc.directeur, corps).await;
    assert!(
        statut.is_success(),
        "{methode} {chemin} → {statut} {reponse}"
    );
    reponse
}

async fn refus(
    banc: &Banc,
    methode: &str,
    chemin: &str,
    corps: Option<Value>,
    attendu: (u16, &str),
) -> Value {
    let (statut, reponse) = banc.appeler(methode, chemin, &banc.directeur, corps).await;
    assert_eq!(
        (
            statut.as_u16(),
            reponse["code"].as_str().unwrap_or_default()
        ),
        attendu,
        "{methode} {chemin} → {reponse}"
    );
    reponse
}

fn details(reponse: &Value) -> Vec<&str> {
    reponse["details"]
        .as_array()
        .expect("détails")
        .iter()
        .filter_map(Value::as_str)
        .collect()
}

fn identite(version: i64) -> Value {
    json!({
        "name": "Institut Lumière", "legal_name": "Complexe scolaire Lumière ASBL",
        "school_code": "KIN-0421", "approval_number": "MINEPST/CABMIN/0421/2012",
        "education_province": "Kinshasa-Lukunga", "district": "Lukunga", "commune": "Gombe",
        "address": "12, avenue des Écoles", "phone": "+243 81 234 5678",
        "email": "Direction@Lumiere.ecole.cd", "motto": "Savoir et servir", "version": version,
    })
}

/// Année 2026-2027 avec le modèle « deux semestres de deux périodes ».
async fn annee_modele(banc: &Banc) -> Value {
    let modele = ok(
        banc,
        "GET",
        &format!("{ANNEES}/template?start_date=2026-09-07&end_date=2027-07-02"),
        None,
    )
    .await;
    ok(banc, "POST", ANNEES, Some(modele)).await
}

fn periode<'a>(annee: &'a Value, nom: &str) -> &'a Value {
    annee["periods"]
        .as_array()
        .expect("périodes")
        .iter()
        .find(|periode| periode["name"] == nom)
        .unwrap_or_else(|| panic!("période {nom} absente de {annee}"))
}

fn id(ressource: &Value) -> &str {
    ressource["id"].as_str().expect("identifiant")
}

/// De quoi noter dans cette année : une classe et son cours, un barème, un élève.
async fn rendre_prete(banc: &Banc, annee: &str) {
    sqlx::query(
        "WITH cycle AS (
             INSERT INTO cycles (id, tenant_id, education_level_id, code, name)
             SELECT gen_random_uuid(), $1, id, 'ELEM', 'Degré élémentaire'
               FROM tenant_education_levels WHERE tenant_id = $1 AND level_code = 'primaire'
             RETURNING id
         ), grade AS (
             INSERT INTO grades (id, tenant_id, cycle_id, code, name)
             SELECT gen_random_uuid(), $1, id, '1P', '1re primaire' FROM cycle RETURNING id
         ), classe AS (
             INSERT INTO classes (id, tenant_id, academic_year_id, grade_id, parallel_code,
                                  display_name)
             SELECT gen_random_uuid(), $1, $2, id, 'A', '1re primaire A' FROM grade RETURNING id
         ), matiere AS (
             INSERT INTO subjects (id, tenant_id, code, name)
             VALUES (gen_random_uuid(), $1, 'FR', 'Français') RETURNING id
         ), offre AS (
             INSERT INTO subject_offerings (id, tenant_id, academic_year_id, grade_id, subject_id,
                                            coefficient)
             SELECT gen_random_uuid(), $1, $2, g.id, m.id, 1 FROM grade g, matiere m RETURNING id
         ), cours AS (
             INSERT INTO class_subjects (id, tenant_id, class_id, subject_offering_id)
             SELECT gen_random_uuid(), $1, c.id, o.id FROM classe c, offre o
         ), bareme AS (
             INSERT INTO assessment_schemes (id, tenant_id, academic_year_id, grade_id)
             SELECT gen_random_uuid(), $1, $2, id FROM grade
         ), personne AS (
             INSERT INTO persons (id, tenant_id, last_name, first_name, search_name)
             VALUES (gen_random_uuid(), $1, 'Ilunga', 'Sarah', 'ilunga sarah') RETURNING id
         ), eleve AS (
             INSERT INTO students (id, tenant_id, person_id, matricule)
             SELECT gen_random_uuid(), $1, id, 'E-1' FROM personne RETURNING id
         )
         INSERT INTO enrollments (id, tenant_id, academic_year_id, student_id, class_id,
                                  created_by, number, enrollment_date)
         SELECT gen_random_uuid(), $1, $2, e.id, c.id, $3, 'I-1', DATE '2026-09-07'
           FROM eleve e, classe c",
    )
    .bind(banc.tenant)
    .bind(annee.parse::<Uuid>().expect("uuid"))
    .bind(banc.directeur.user_id)
    .execute(&banc.admin)
    .await
    .expect("école prête à noter");
}

async fn statut_periode(banc: &Banc, periode: &str, corps: Value) -> Value {
    ok(
        banc,
        "POST",
        &format!("{PERIODES}/{periode}/status"),
        Some(corps),
    )
    .await
}

// --- Identité, devise, campus et numérotation --------------------------------

#[tokio::test]
#[ignore = "PostgreSQL requis"]
async fn l_identite_se_cree_puis_se_modifie_avec_sa_version() {
    let banc = banc().await;
    let vide = ok(&banc, "GET", "/api/v1/school", None).await;
    assert_eq!(vide["id"], Value::Null);
    assert_eq!(vide["name"], "École du banc");
    assert_eq!(
        (&vide["base_currency"], &vide["version"]),
        (&json!("USD"), &json!(0))
    );

    let creee = ok(&banc, "PUT", "/api/v1/school", Some(identite(0))).await;
    assert_eq!(creee["name"], "Institut Lumière");
    assert_eq!(creee["email"], "direction@lumiere.ecole.cd");
    assert_eq!(creee["version"], 1);
    assert_eq!(banc.audits("school.updated").await, 1);

    // Une version périmée n'écrase rien.
    refus(
        &banc,
        "PUT",
        "/api/v1/school",
        Some(identite(0)),
        (409, "VERSION_CONFLICT"),
    )
    .await;
    // Rejouer la même saisie n'écrit rien.
    let identique = ok(&banc, "PUT", "/api/v1/school", Some(identite(1))).await;
    assert_eq!(identique["version"], 1);

    let mut saisie = identite(1);
    saisie["motto"] = json!("   ");
    saisie["commune"] = json!("Kintambo");
    let modifiee = ok(&banc, "PUT", "/api/v1/school", Some(saisie)).await;
    assert_eq!(
        (&modifiee["commune"], &modifiee["motto"]),
        (&json!("Kintambo"), &Value::Null)
    );
    assert_eq!(modifiee["version"], 2);
    assert_eq!(banc.audits("school.updated").await, 2);
    let (avant, apres): (Value, Value) = sqlx::query_as(
        "SELECT before_data, after_data FROM audit_events
         WHERE tenant_id = $1 AND action = 'school.updated' ORDER BY created_at DESC LIMIT 1",
    )
    .bind(banc.tenant)
    .fetch_one(&banc.admin)
    .await
    .expect("audit");
    assert_eq!(
        (&avant["commune"], &apres["commune"]),
        (&json!("Gombe"), &json!("Kintambo"))
    );
    assert_eq!(
        apres["phone"], "••••78",
        "le téléphone est masqué dans le journal"
    );
}

#[tokio::test]
#[ignore = "PostgreSQL requis"]
async fn une_identite_invalide_est_refusee_champ_par_champ() {
    let banc = banc().await;
    let mut saisie = identite(0);
    saisie["name"] = json!(" ");
    saisie["phone"] = json!("abc");
    saisie["email"] = json!("direction@");
    saisie["base_currency"] = json!("EUR");
    let reponse = refus(
        &banc,
        "PUT",
        "/api/v1/school",
        Some(saisie),
        (422, "VALIDATION_ERROR"),
    )
    .await;
    let champs: Vec<&str> = details(&reponse)
        .iter()
        .filter_map(|detail| detail.split(" : ").next())
        .collect();
    assert_eq!(champs, ["name", "phone", "email", "base_currency"]);
    assert_eq!(banc.audits("school.updated").await, 0);
}

const LOGO: &str = "/api/v1/school/images/logo";
const SIGNATURE: &str = "/api/v1/school/images/signature";
/// PNG d'un aplat : 40 × 40, 40 × 20, et 60 × 20 avec transparence.
const PNG_CARRE: &str = "iVBORw0KGgoAAAANSUhEUgAAACgAAAAoCAIAAAADnC86AAAAMUlEQVR42u3NMQ0AAAgDsDnAIBrwf2KChKdJ/6Z6XkQsFovFYrFYLBaLxWKxWCy+ixd9Y0yM4+5LRQAAAABJRU5ErkJggg==";
const PNG_LARGE: &str = "iVBORw0KGgoAAAANSUhEUgAAACgAAAAUCAIAAABwJOjsAAAAJElEQVR42mM4YSMyIIhh1OJRi0ctHrV41OJRi0ctHrV45FgMAOxqay6PteVSAAAAAElFTkSuQmCC";
const PNG_SIGNATURE: &str = "iVBORw0KGgoAAAANSUhEUgAAADwAAAAUCAYAAADRA14pAAAAMklEQVR42u3PQREAAAQAMBGk8NK/HjmcPRZgkdXzSQgLCwsLCwsLCwsLCwsLCwsLXw8vWbZ3C1PnEB4AAAAASUVORK5CYII=";

fn signature(contenu: Option<&str>, titre: &str) -> Value {
    json!({
        "content_base64": contenu, "signatory_name": "Joseph Mbuyi", "signatory_title": titre,
    })
}

#[tokio::test]
#[ignore = "PostgreSQL requis"]
async fn le_logo_se_depose_se_relit_se_remplace_et_se_retire() {
    let banc = banc().await;
    let depot = |contenu: &str| Some(json!({ "content_base64": contenu }));
    // Sans fiche d'école, il n'y a rien à illustrer.
    refus(
        &banc,
        "PUT",
        LOGO,
        depot(PNG_CARRE),
        (409, "SCHOOL_IDENTITY_MISSING"),
    )
    .await;
    ok(&banc, "PUT", "/api/v1/school", Some(identite(0))).await;
    let vide = ok(&banc, "GET", "/api/v1/school", None).await;
    assert_eq!(
        (&vide["logo"], &vide["signature"]),
        (&json!(null), &json!(null))
    );
    let lire = |entetes: Vec<(&'static str, String)>| {
        let banc = &banc;
        async move {
            let entetes: Vec<(&str, &str)> = entetes
                .iter()
                .map(|(nom, valeur)| (*nom, valeur.as_str()))
                .collect();
            banc.appeler_brut("GET", LOGO, Some(&banc.directeur), None, &entetes)
                .await
        }
    };
    assert_eq!(lire(vec![]).await.0, StatusCode::NO_CONTENT, "aucun logo");

    let ecole = ok(&banc, "PUT", LOGO, depot(PNG_CARRE)).await;
    let premier = ecole["logo"]["id"].clone();
    assert_eq!(
        (&ecole["logo"]["width"], &ecole["logo"]["height"]),
        (&json!(40), &json!(40))
    );
    // Un formulaire d'identité déjà ouvert reste enregistrable.
    assert_eq!(ecole["version"], 1);
    let (statut, entetes, octets) = lire(vec![]).await;
    assert_eq!(statut, StatusCode::OK);
    assert_eq!(entetes["content-type"], "image/png");
    assert_eq!(entetes["cache-control"], "private, no-cache");
    assert_eq!(octets, STANDARD.decode(PNG_CARRE).expect("PNG"));
    let etag = entetes["etag"].to_str().expect("ETag").to_string();
    let (statut, _, octets) = lire(vec![("if-none-match", etag.clone())]).await;
    assert_eq!((statut, octets.len()), (StatusCode::NOT_MODIFIED, 0));

    // Le même fichier renvoyé n'écrit rien.
    let identique = ok(&banc, "PUT", LOGO, depot(PNG_CARRE)).await;
    assert_eq!(identique["logo"]["id"], premier);
    assert_eq!(banc.audits("school.logo_updated").await, 1);

    let remplace = ok(&banc, "PUT", LOGO, depot(PNG_LARGE)).await;
    assert_ne!(remplace["logo"]["id"], premier);
    assert_eq!(remplace["logo"]["height"], 20);
    let (statut, _, _) = lire(vec![("if-none-match", etag)]).await;
    assert_eq!(statut, StatusCode::OK, "l'ancienne copie est périmée");
    let (statut, _) = banc.appeler("DELETE", LOGO, &banc.directeur, None).await;
    assert_eq!(statut, StatusCode::NO_CONTENT);
    let (statut, _) = banc.appeler("DELETE", LOGO, &banc.directeur, None).await;
    assert_eq!(statut, StatusCode::NO_CONTENT, "déjà retiré");
    assert_eq!(lire(vec![]).await.0, StatusCode::NO_CONTENT);
    let ecole = ok(&banc, "GET", "/api/v1/school", None).await;
    assert_eq!(ecole["logo"], Value::Null);

    // Les documents émis citent encore ces images : aucune n'est effacée.
    let gardees: i64 =
        sqlx::query_scalar("SELECT count(*) FROM school_images WHERE tenant_id = $1")
            .bind(banc.tenant)
            .fetch_one(&banc.admin)
            .await
            .expect("images");
    assert_eq!(gardees, 2);
    let traces: Vec<(Option<Value>, Option<Value>)> = sqlx::query_as(
        "SELECT before_data, after_data FROM audit_events
         WHERE tenant_id = $1 AND action = 'school.logo_updated' ORDER BY created_at",
    )
    .bind(banc.tenant)
    .fetch_all(&banc.admin)
    .await
    .expect("audit");
    assert_eq!(traces.len(), 3, "dépôt, remplacement, retrait");
    let remplacement = (&traces[1].0, &traces[1].1);
    let hauteur = |cote: &Option<Value>| cote.as_ref().map(|image| image["height"].clone());
    assert_eq!(
        (hauteur(remplacement.0), hauteur(remplacement.1)),
        (Some(json!(40)), Some(json!(20)))
    );
    assert!(!json!(traces).to_string().contains("iVBOR"), "aucun octet");
}

#[tokio::test]
#[ignore = "PostgreSQL requis"]
async fn la_signature_porte_un_nom_et_un_titre_et_ne_se_telecharge_pas_par_tous() {
    let banc = banc().await;
    ok(&banc, "PUT", "/api/v1/school", Some(identite(0))).await;
    let reponse = refus(
        &banc,
        "PUT",
        SIGNATURE,
        Some(json!({})),
        (422, "VALIDATION_ERROR"),
    )
    .await;
    let champs: Vec<&str> = details(&reponse)
        .iter()
        .filter_map(|detail| detail.split(" : ").next())
        .collect();
    assert_eq!(
        champs,
        ["content_base64", "signatory_name", "signatory_title"]
    );

    let ecole = ok(
        &banc,
        "PUT",
        SIGNATURE,
        Some(signature(Some(PNG_SIGNATURE), "Préfet des études")),
    )
    .await;
    let image = ecole["signature"]["id"].clone();
    assert_eq!(ecole["signature"]["signatory_name"], "Joseph Mbuyi");
    assert_eq!(ecole["signature"]["signatory_title"], "Préfet des études");
    assert_eq!(ecole["logo"], Value::Null, "le logo n'a pas bougé");
    // Corriger un titre ne redemande pas le fichier.
    let corrigee = ok(
        &banc,
        "PUT",
        SIGNATURE,
        Some(signature(None, "Chef d'établissement")),
    )
    .await;
    assert_eq!(corrigee["signature"]["id"], image);
    assert_eq!(
        corrigee["signature"]["signatory_title"],
        "Chef d'établissement"
    );
    assert_eq!(banc.audits("school.signature_updated").await, 2);

    ok(
        &banc,
        "PUT",
        LOGO,
        Some(json!({ "content_base64": PNG_CARRE })),
    )
    .await;
    let enseignant = banc.compte("ENSEIGNANT").await;
    for (compte, chemin, attendu) in [
        (&enseignant, LOGO, StatusCode::OK),
        (&enseignant, SIGNATURE, StatusCode::FORBIDDEN),
        (&banc.directeur, SIGNATURE, StatusCode::OK),
    ] {
        let (statut, _, _) = banc
            .appeler_brut("GET", chemin, Some(compte), None, &[])
            .await;
        assert_eq!(statut, attendu, "{chemin}");
    }
    let (statut, _, _) = banc.appeler_brut("GET", LOGO, None, None, &[]).await;
    assert_eq!(statut, StatusCode::UNAUTHORIZED, "sans session");

    let (statut, _) = banc
        .appeler("DELETE", SIGNATURE, &banc.directeur, None)
        .await;
    assert_eq!(statut, StatusCode::NO_CONTENT);
    let ecole = ok(&banc, "GET", "/api/v1/school", None).await;
    assert_eq!(ecole["signature"], Value::Null);
    assert_eq!(banc.audits("school.signature_updated").await, 3);
}

#[tokio::test]
#[ignore = "PostgreSQL requis"]
async fn une_image_inutilisable_est_refusee_avec_son_motif() {
    let banc = banc().await;
    ok(&banc, "PUT", "/api/v1/school", Some(identite(0))).await;
    // En-tête PNG juste, mais 3 000 pixels de large.
    let mut geante = b"\x89PNG\r\n\x1a\n\0\0\0\rIHDR".to_vec();
    geante.extend([0, 0, 0x0B, 0xB8, 0, 0, 0, 10, 8, 2, 0, 0, 0]);
    for (octets, motif) in [
        (b"<svg onload='alert(1)'/>".to_vec(), "PNG ou JPEG"),
        (b"%PDF-1.7".to_vec(), "PNG ou JPEG"),
        (vec![0; 512 * 1024 + 1], "512 Ko au plus"),
        (geante, "3000 × 10 pixels"),
        (Vec::new(), "Choisissez une image."),
    ] {
        let reponse = refus(
            &banc,
            "PUT",
            LOGO,
            Some(json!({ "content_base64": STANDARD.encode(octets) })),
            (422, "VALIDATION_ERROR"),
        )
        .await;
        let detail = details(&reponse)[0].to_string();
        assert!(
            detail.starts_with("content_base64 : ") && detail.contains(motif),
            "{detail}"
        );
    }
    refus(
        &banc,
        "PUT",
        "/api/v1/school/images/cachet",
        Some(json!({ "content_base64": PNG_CARRE })),
        (404, "NOT_FOUND"),
    )
    .await;
    assert_eq!(banc.audits("school.logo_updated").await, 0);
}

#[tokio::test]
#[ignore = "PostgreSQL requis"]
async fn les_images_d_une_ecole_restent_les_siennes() {
    let banc = banc().await;
    ok(&banc, "PUT", "/api/v1/school", Some(identite(0))).await;
    ok(
        &banc,
        "PUT",
        LOGO,
        Some(json!({ "content_base64": PNG_CARRE })),
    )
    .await;
    let comptable = banc.compte("COMPTABLE").await;
    for (methode, corps) in [
        ("PUT", Some(json!({ "content_base64": PNG_LARGE }))),
        ("DELETE", None),
    ] {
        let (statut, _) = banc.appeler(methode, LOGO, &comptable, corps).await;
        assert_eq!(statut, StatusCode::FORBIDDEN, "{methode} sans permission");
    }
    let (autre, voisin) = banc.autre_etablissement().await;
    let (statut, _, octets) = banc
        .appeler_brut("GET", LOGO, Some(&voisin), None, &[])
        .await;
    assert_eq!((statut, octets.len()), (StatusCode::NO_CONTENT, 0));
    // Même par la base, une école ne peut pas citer l'image d'une autre.
    let emprunt = sqlx::query(
        "INSERT INTO schools (id, tenant_id, name, logo_image_id)
         SELECT gen_random_uuid(), $1, 'Voisine', id FROM school_images WHERE tenant_id = $2",
    )
    .bind(autre)
    .bind(banc.tenant)
    .execute(&banc.admin)
    .await
    .expect_err("image d'une autre école");
    assert!(emprunt.to_string().contains("schools_logo_image_fk"));
    // Ni la modifier, ni l'effacer : un document émis la cite peut-être.
    for ordre in [
        "UPDATE school_images SET content = '\\x00'",
        "DELETE FROM school_images",
    ] {
        let mut tx = banc
            .etat
            .tenant_db
            .begin(kernel::TenantId::from_uuid(banc.tenant), None)
            .await
            .expect("transaction applicative");
        let refus = sqlx::query(ordre)
            .execute(&mut *tx)
            .await
            .expect_err("table en ajout seul");
        assert!(refus.to_string().contains("permission denied"), "{refus}");
    }
}

#[tokio::test]
#[ignore = "PostgreSQL requis"]
async fn la_devise_change_jusqu_a_la_premiere_operation_financiere() {
    let banc = banc().await;
    let ecole = banc.ecole().await;
    let mut saisie = identite(0);
    saisie["base_currency"] = json!("CDF");
    let creee = ok(&banc, "PUT", "/api/v1/school", Some(saisie.clone())).await;
    assert_eq!(
        (&creee["base_currency"], &creee["base_currency_editable"]),
        (&json!("CDF"), &json!(true))
    );
    let devise: String = sqlx::query_scalar("SELECT base_currency FROM tenants WHERE id = $1")
        .bind(banc.tenant)
        .fetch_one(&banc.admin)
        .await
        .expect("devise");
    assert_eq!(devise, "CDF");

    sqlx::query(
        "INSERT INTO invoices
             (id, tenant_id, academic_year_id, student_id, enrollment_id, currency, created_by)
         VALUES ($1, $2, $3, $4, $5, 'CDF', $6)",
    )
    .bind(Uuid::now_v7())
    .bind(banc.tenant)
    .bind(ecole.annee)
    .bind(ecole.eleves_a[0].id)
    .bind(ecole.eleves_a[0].inscription)
    .bind(banc.directeur.user_id)
    .execute(&banc.admin)
    .await
    .expect("facture");
    assert_eq!(
        ok(&banc, "GET", "/api/v1/school", None).await["base_currency_editable"],
        false
    );
    saisie["base_currency"] = json!("USD");
    saisie["version"] = json!(1);
    refus(
        &banc,
        "PUT",
        "/api/v1/school",
        Some(saisie.clone()),
        (409, "BASE_CURRENCY_LOCKED"),
    )
    .await;
    // Le reste de l'identité reste modifiable.
    saisie["base_currency"] = json!("CDF");
    saisie["motto"] = json!("Discipline et travail");
    ok(&banc, "PUT", "/api/v1/school", Some(saisie)).await;
}

#[tokio::test]
#[ignore = "PostgreSQL requis"]
async fn les_campus_gardent_un_principal_et_un_code_unique() {
    let banc = banc().await;
    let campus = "/api/v1/school/campuses";
    let gombe = ok(
        &banc,
        "POST",
        campus,
        Some(json!({ "code": "gombe", "name": "Site de la Gombe" })),
    )
    .await;
    assert_eq!(
        (&gombe["code"], &gombe["is_main"]),
        (&json!("GOMBE"), &json!(true))
    );
    let limete = ok(
        &banc,
        "POST",
        campus,
        Some(json!({ "code": "LIM", "name": "Site de Limete", "address": "4e rue", "phone": "0812345678" })),
    )
    .await;
    assert_eq!(limete["is_main"], false);
    refus(
        &banc,
        "POST",
        campus,
        Some(json!({ "code": "LIM", "name": "Doublon" })),
        (409, "CAMPUS_CODE_TAKEN"),
    )
    .await;
    refus(
        &banc,
        "POST",
        campus,
        Some(json!({ "code": "deux mots", "name": "" })),
        (422, "VALIDATION_ERROR"),
    )
    .await;

    // Le principal ne se retire pas : on en désigne un autre.
    let chemin_gombe = format!("{campus}/{}", id(&gombe));
    let chemin_limete = format!("{campus}/{}", id(&limete));
    let mut saisie = gombe.clone();
    saisie["is_main"] = json!(false);
    refus(
        &banc,
        "PUT",
        &chemin_gombe,
        Some(saisie),
        (422, "MAIN_CAMPUS_REQUIRED"),
    )
    .await;
    let mut saisie = gombe.clone();
    saisie["active"] = json!(false);
    refus(
        &banc,
        "PUT",
        &chemin_gombe,
        Some(saisie),
        (422, "MAIN_CAMPUS_REQUIRED"),
    )
    .await;
    let mut saisie = limete.clone();
    saisie["is_main"] = json!(true);
    let limete = ok(&banc, "PUT", &chemin_limete, Some(saisie)).await;
    let liste = ok(&banc, "GET", campus, None).await;
    let principaux: Vec<&Value> = liste["items"]
        .as_array()
        .expect("campus")
        .iter()
        .filter(|c| c["is_main"] == true)
        .collect();
    assert_eq!(principaux.len(), 1);
    assert_eq!(principaux[0]["id"], limete["id"]);
    // La Gombe a changé avec la désignation : l'ancienne version est périmée.
    refus(
        &banc,
        "PUT",
        &chemin_gombe,
        Some(gombe.clone()),
        (409, "VERSION_CONFLICT"),
    )
    .await;
    assert_eq!(banc.audits("campus.created").await, 2);
    assert_eq!(banc.audits("campus.updated").await, 1);
}

/// Toute école naît « en configuration » (0018) : la base lui donne son campus.
#[tokio::test]
#[ignore = "PostgreSQL requis"]
async fn une_ecole_nait_avec_un_campus_principal() {
    let banc = banc().await;
    let ecole = Uuid::now_v7();
    sqlx::query(
        "INSERT INTO tenants (id, code, name, status, establishment_type, country, domain)
         VALUES ($1, $2, 'École neuve', 'configuration', 'secondaire', 'CD', $3)",
    )
    .bind(ecole)
    .bind(format!("neuve-{}", ecole.simple()))
    .bind(format!("neuve-{}.example.cd", ecole.simple()))
    .execute(&banc.admin)
    .await
    .expect("école neuve");
    let campus: Vec<(String, String, bool, bool)> =
        sqlx::query_as("SELECT code, name, is_main, active FROM campuses WHERE tenant_id = $1")
            .bind(ecole)
            .fetch_all(&banc.admin)
            .await
            .expect("campus");
    assert_eq!(
        campus,
        [("PRINCIPAL".to_string(), "Principal".to_string(), true, true)]
    );
}

#[tokio::test]
#[ignore = "PostgreSQL requis"]
async fn un_campus_occupe_ne_se_desactive_pas() {
    let banc = banc().await;
    let ecole = banc.ecole().await;
    let campus = "/api/v1/school/campuses";
    ok(
        &banc,
        "POST",
        campus,
        Some(json!({ "code": "A", "name": "Principal" })),
    )
    .await;
    let annexe = ok(
        &banc,
        "POST",
        campus,
        Some(json!({ "code": "B", "name": "Annexe" })),
    )
    .await;
    sqlx::query("UPDATE classes SET campus_id = $2 WHERE id = $1")
        .bind(ecole.classe_a)
        .bind(id(&annexe).parse::<Uuid>().expect("uuid"))
        .execute(&banc.admin)
        .await
        .expect("classe");
    let chemin = format!("{campus}/{}", id(&annexe));
    let mut saisie = annexe.clone();
    saisie["active"] = json!(false);
    let reponse = refus(
        &banc,
        "PUT",
        &chemin,
        Some(saisie.clone()),
        (409, "CAMPUS_IN_USE"),
    )
    .await;
    assert_eq!(reponse["data"]["class_count"], 1);
    sqlx::query("UPDATE classes SET campus_id = NULL WHERE id = $1")
        .bind(ecole.classe_a)
        .execute(&banc.admin)
        .await
        .expect("classe");
    assert_eq!(
        ok(&banc, "PUT", &chemin, Some(saisie)).await["active"],
        false
    );
}

#[tokio::test]
#[ignore = "PostgreSQL requis"]
async fn les_formats_proposes_sont_ceux_de_la_base() {
    let banc = banc().await;
    let liste = ok(&banc, "GET", "/api/v1/school/numbering", None).await;
    let items = liste["items"].as_array().expect("numérotations").clone();
    assert_eq!(items.len(), 11);
    let mut op = banc
        .etat
        .tenant_db
        .begin(kernel::TenantId::from_uuid(banc.tenant), None)
        .await
        .expect("transaction");
    let annee: i32 = sqlx::query_scalar(
        "SELECT extract(year FROM now() AT TIME ZONE timezone)::int FROM tenant_courant()",
    )
    .fetch_one(&mut *op)
    .await
    .expect("année");
    for item in &items {
        let genere: String = sqlx::query_scalar("SELECT prochain_numero($1, $2, $3)")
            .bind(banc.tenant)
            .bind(item["document_type"].as_str())
            .bind(annee)
            .fetch_one(&mut *op)
            .await
            .expect("numéro");
        assert_eq!(item["example"], json!(genere), "{}", item["document_type"]);
    }
}

#[tokio::test]
#[ignore = "PostgreSQL requis"]
async fn un_nouveau_format_ne_vaut_que_pour_les_numeros_a_venir() {
    let banc = banc().await;
    let chemin = "/api/v1/school/numbering";
    let numero = async || -> String {
        let mut op = banc
            .etat
            .tenant_db
            .begin(kernel::TenantId::from_uuid(banc.tenant), None)
            .await
            .expect("transaction");
        let numero = sqlx::query_scalar("SELECT prochain_numero($1, 'student', 2026)")
            .bind(banc.tenant)
            .fetch_one(&mut *op)
            .await
            .expect("numéro");
        op.commit().await.expect("validation");
        numero
    };
    assert_eq!(numero().await, "ELV-2026-00001");
    let format =
        json!({ "document_type": "student", "prefix": "il", "padding": 4, "per_year": true });
    ok(&banc, "PUT", chemin, Some(json!({ "items": [format] }))).await;
    // La séquence continue, seul le format change.
    assert_eq!(numero().await, "IL-2026-0002");
    let liste = ok(&banc, "GET", chemin, None).await;
    let eleves = &liste["items"][0];
    assert_eq!(
        (&eleves["prefix"], &eleves["issued_count"]),
        (&json!("IL"), &json!(2))
    );
    // Les deux séquences sont distinctes : l'aperçu reste juste si l'on bascule.
    assert_eq!(
        (&eleves["next_yearly"], &eleves["next_continuous"]),
        (&json!(3), &json!(1))
    );
    assert_eq!(banc.audits("numbering.updated").await, 1);

    // Sans changement, rien n'est écrit.
    ok(&banc, "PUT", chemin, Some(json!({ "items": [eleves] }))).await;
    assert_eq!(banc.audits("numbering.updated").await, 1);
    let mut perimee = eleves.clone();
    perimee["prefix"] = json!("XX");
    perimee["version"] = json!(99);
    refus(
        &banc,
        "PUT",
        chemin,
        Some(json!({ "items": [perimee] })),
        (409, "VERSION_CONFLICT"),
    )
    .await;
    let reponse = refus(
        &banc,
        "PUT",
        chemin,
        Some(json!({ "items": [
            { "document_type": "invoice", "prefix": "REC", "padding": 5, "per_year": true },
            { "document_type": "receipt", "prefix": "reçu", "padding": 2, "per_year": true },
            { "document_type": "badge", "prefix": "B", "padding": 5, "per_year": true },
        ] })),
        (422, "VALIDATION_ERROR"),
    )
    .await;
    assert_eq!(details(&reponse).len(), 3, "{reponse}");
    let reponse = refus(
        &banc,
        "PUT",
        chemin,
        Some(json!({ "items": [
            { "document_type": "invoice", "prefix": "REC", "padding": 5, "per_year": true },
        ] })),
        (422, "VALIDATION_ERROR"),
    )
    .await;
    assert_eq!(
        details(&reponse),
        ["items.0.prefix : Ce préfixe sert déjà pour « Reçus »."]
    );
}

// --- Années et périodes ------------------------------------------------------

#[tokio::test]
#[ignore = "PostgreSQL requis"]
async fn une_annee_se_cree_avec_deux_semestres_de_deux_periodes() {
    let banc = banc().await;
    let annee = annee_modele(&banc).await;
    assert_eq!(
        (&annee["name"], &annee["status"]),
        (&json!("2026-2027"), &json!("planned"))
    );
    let noms: Vec<&str> = annee["periods"]
        .as_array()
        .expect("périodes")
        .iter()
        .filter_map(|p| p["name"].as_str())
        .collect();
    assert_eq!(
        noms,
        [
            "1er semestre",
            "1re période",
            "2e période",
            "2e semestre",
            "3e période",
            "4e période"
        ]
    );
    let semestre = periode(&annee, "2e semestre");
    assert_eq!(
        periode(&annee, "3e période")["parent_period_id"],
        semestre["id"]
    );
    assert_eq!(periode(&annee, "4e période")["sequence"], 4);
    assert_eq!(periode(&annee, "4e période")["end_date"], "2027-07-02");
    assert_eq!(banc.audits("academic_year.created").await, 1);
    assert_eq!(banc.audits("period.created").await, 6);

    // Le modèle suivant enchaîne sur la dernière année connue.
    let suivante = ok(&banc, "GET", &format!("{ANNEES}/template"), None).await;
    assert_eq!(
        (&suivante["name"], &suivante["start_date"]),
        (&json!("2027-2028"), &json!("2027-09-06"))
    );
    let liste = ok(&banc, "GET", ANNEES, None).await;
    assert_eq!(liste["items"].as_array().map(Vec::len), Some(1));
    let detail = ok(&banc, "GET", &format!("{ANNEES}/{}", id(&annee)), None).await;
    assert_eq!(detail["periods"][1]["evaluation_count"], 0);
}

#[tokio::test]
#[ignore = "PostgreSQL requis"]
async fn une_annee_se_decoupe_en_trimestres_ou_autrement() {
    let banc = banc().await;
    let dates = "start_date=2026-09-07&end_date=2027-07-02";
    let modele = ok(
        &banc,
        "GET",
        &format!("{ANNEES}/template?{dates}&division=trimester"),
        None,
    )
    .await;
    let annee = ok(&banc, "POST", ANNEES, Some(modele)).await;
    let periodes = annee["periods"].as_array().expect("périodes");
    let trimestres: Vec<&str> = periodes
        .iter()
        .filter(|p| p["period_type"] == "trimester")
        .filter_map(|p| p["name"].as_str())
        .collect();
    assert_eq!(
        trimestres,
        ["1er trimestre", "2e trimestre", "3e trimestre"]
    );
    assert_eq!(periodes.len(), 9);
    assert_eq!(annee["gaps"], json!([]));
    // L'année d'après se propose avec le même découpage.
    let proposee = ok(&banc, "GET", &format!("{ANNEES}/template"), None).await;
    assert_eq!(proposee["periods"][0]["name"], "1er trimestre");
    let (statut, reponse) = banc
        .appeler(
            "GET",
            &format!("{ANNEES}/template?{dates}&division=quarter"),
            &banc.directeur,
            None,
        )
        .await;
    assert_eq!(statut, StatusCode::UNPROCESSABLE_ENTITY, "{reponse}");

    // « Autre » : une partie que l'école nomme, sans périodes dedans.
    let suivante = ok(
        &banc,
        "POST",
        ANNEES,
        Some(json!({
            "name": "2027-2028", "start_date": "2027-09-06", "end_date": "2028-07-02",
            "periods": [
                { "name": "Session d'automne", "period_type": "custom",
                  "start_date": "2027-09-06", "end_date": "2027-12-17" },
                { "name": "Session de printemps", "period_type": "custom",
                  "start_date": "2028-01-10", "end_date": "2028-07-02" },
            ],
        })),
    )
    .await;
    assert_eq!(
        periode(&suivante, "Session d'automne")["period_type"],
        "custom"
    );
    // Trois semaines sans période : permis, et signalé.
    let trou = json!([{
        "after": "Session d'automne", "before": "Session de printemps",
        "start_date": "2027-12-18", "end_date": "2028-01-09",
    }]);
    assert_eq!(suivante["gaps"], trou);
    let lue = ok(&banc, "GET", &format!("{ANNEES}/{}", id(&suivante)), None).await;
    assert_eq!(lue["gaps"], trou);
}

#[tokio::test]
#[ignore = "PostgreSQL requis"]
async fn une_annee_mal_saisie_n_enregistre_rien() {
    let banc = banc().await;
    let reponse = refus(
        &banc,
        "POST",
        ANNEES,
        Some(json!({ "name": "", "start_date": "2027-07-02", "end_date": "2026-09-07" })),
        (422, "VALIDATION_ERROR"),
    )
    .await;
    assert_eq!(
        details(&reponse),
        [
            "name : Nommez l'année, par exemple 2026-2027.",
            "end_date : La date de fin doit suivre la date de début.",
        ]
    );
    // Une période hors de l'année annule aussi la création de l'année.
    let reponse = refus(
        &banc,
        "POST",
        ANNEES,
        Some(json!({
            "name": "2026-2027", "start_date": "2026-09-07", "end_date": "2027-07-02",
            "periods": [{
                "name": "1er semestre", "period_type": "semester",
                "start_date": "2026-09-07", "end_date": "2027-01-30",
                "periods": [
                    { "name": "1re période", "start_date": "2026-09-01", "end_date": "2026-11-07" },
                    { "name": "2e période", "start_date": "2026-11-08", "end_date": "2027-02-10" },
                ],
            }],
        })),
        (422, "VALIDATION_ERROR"),
    )
    .await;
    assert_eq!(
        details(&reponse),
        [
            "periods.0.periods.0.start_date : L'année commence le 7 septembre 2026.",
            "periods.0.periods.0.start_date : « 1er semestre » commence le 7 septembre 2026.",
            "periods.0.periods.1.end_date : « 1er semestre » se termine le 30 janvier 2027.",
        ]
    );
    let liste = ok(&banc, "GET", ANNEES, None).await;
    assert_eq!(liste["items"], json!([]));
    assert_eq!(banc.audits("academic_year.created").await, 0);

    annee_modele(&banc).await;
    let mut doublon =
        json!({ "name": "2026-2027", "start_date": "2027-09-06", "end_date": "2028-07-02" });
    refus(
        &banc,
        "POST",
        ANNEES,
        Some(doublon.clone()),
        (409, "YEAR_NAME_TAKEN"),
    )
    .await;
    doublon["name"] = json!("Bis");
    doublon["start_date"] = json!("2027-06-01");
    let reponse = refus(&banc, "POST", ANNEES, Some(doublon), (409, "YEAR_OVERLAP")).await;
    assert_eq!(
        details(&reponse),
        ["start_date : L'année 2026-2027 va du 7 septembre 2026 au 2 juillet 2027."]
    );
}

#[tokio::test]
#[ignore = "PostgreSQL requis"]
async fn deux_creations_simultanees_ne_laissent_qu_une_annee() {
    let banc = banc().await;
    let creation = |nom: &str| {
        let corps = json!({ "name": nom, "start_date": "2026-09-07", "end_date": "2027-07-02" });
        banc.appeler("POST", ANNEES, &banc.directeur, Some(corps))
    };
    let ((a, _), (b, _)) = tokio::join!(creation("2026-2027"), creation("Année 2026"));
    let mut statuts = [a.as_u16(), b.as_u16()];
    statuts.sort_unstable();
    assert_eq!(statuts, [201, 409]);
    let liste = ok(&banc, "GET", ANNEES, None).await;
    assert_eq!(liste["items"].as_array().map(Vec::len), Some(1));
}

#[tokio::test]
#[ignore = "PostgreSQL requis"]
async fn deux_periodes_voisines_se_deplacent_ensemble() {
    let banc = banc().await;
    let annee = annee_modele(&banc).await;
    let (p1, p2) = (
        periode(&annee, "1re période"),
        periode(&annee, "2e période"),
    );
    let chemin = format!("{ANNEES}/{}", id(&annee));
    let avec_dates = |p: &Value, debut: &str, fin: &str| {
        json!({
            "id": p["id"], "version": p["version"], "name": p["name"],
            "start_date": debut, "end_date": fin,
        })
    };

    // Seule, la première chevaucherait la deuxième.
    let reponse = refus(
        &banc,
        "PUT",
        &format!("{PERIODES}/{}", id(p1)),
        Some(avec_dates(p1, "2026-09-07", "2026-12-05")),
        (409, "PERIOD_OVERLAP"),
    )
    .await;
    assert_eq!(
        details(&reponse),
        ["end_date : Chevauche « 2e période », du 23 novembre 2026 au 7 février 2027."]
    );

    // Ensemble, elles passent par la contrainte différée.
    let mut saisie = annee.clone();
    saisie["periods"] = json!([
        avec_dates(p1, "2026-09-07", "2026-12-05"),
        avec_dates(p2, "2026-12-06", "2027-02-07"),
    ]);
    let modifiee = ok(&banc, "PUT", &chemin, Some(saisie.clone())).await;
    assert_eq!(periode(&modifiee, "1re période")["end_date"], "2026-12-05");
    assert_eq!(periode(&modifiee, "2e période")["start_date"], "2026-12-06");
    assert_eq!(periode(&modifiee, "2e période")["version"], 2);
    assert_eq!(
        modifiee["version"], annee["version"],
        "l'année elle-même n'a pas changé"
    );
    assert_eq!(banc.audits("period.updated").await, 2);
    assert_eq!(banc.audits("academic_year.updated").await, 0);
    // Les versions des périodes sont contrôlées une à une.
    refus(
        &banc,
        "PUT",
        &chemin,
        Some(saisie),
        (409, "VERSION_CONFLICT"),
    )
    .await;
}

#[tokio::test]
#[ignore = "PostgreSQL requis"]
async fn l_annee_et_ses_periodes_se_decalent_en_une_fois() {
    let banc = banc().await;
    let annee = annee_modele(&banc).await;
    let chemin = format!("{ANNEES}/{}", id(&annee));
    // Raccourcir l'année sans déplacer ses périodes est refusé.
    let mut seule = annee.clone();
    seule["start_date"] = json!("2026-09-14");
    seule["periods"] = json!([]);
    let reponse = refus(
        &banc,
        "PUT",
        &chemin,
        Some(seule),
        (422, "VALIDATION_ERROR"),
    )
    .await;
    assert_eq!(
        details(&reponse),
        ["start_date : « 1er semestre » commence le 7 septembre 2026."]
    );
    let modele = ok(
        &banc,
        "GET",
        &format!("{ANNEES}/template?start_date=2026-09-14&end_date=2027-07-09"),
        None,
    )
    .await;
    let nouvelles_dates: Vec<&Value> = modele["periods"]
        .as_array()
        .expect("semestres")
        .iter()
        .flat_map(|s| std::iter::once(s).chain(s["periods"].as_array().expect("périodes")))
        .collect();
    let mut decalee = annee.clone();
    decalee["start_date"] = json!("2026-09-14");
    decalee["end_date"] = json!("2027-07-09");
    for (rang, voulue) in nouvelles_dates.iter().enumerate() {
        decalee["periods"][rang]["start_date"] = voulue["start_date"].clone();
        decalee["periods"][rang]["end_date"] = voulue["end_date"].clone();
    }
    let modifiee = ok(&banc, "PUT", &chemin, Some(decalee)).await;
    assert_eq!(
        (&modifiee["start_date"], &modifiee["version"]),
        (&json!("2026-09-14"), &json!(2))
    );
    assert_eq!(periode(&modifiee, "4e période")["end_date"], "2027-07-09");
    assert_eq!(banc.audits("academic_year.updated").await, 1);
    refus(
        &banc,
        "PUT",
        &chemin,
        Some(annee),
        (409, "VERSION_CONFLICT"),
    )
    .await;
}

#[tokio::test]
#[ignore = "PostgreSQL requis"]
async fn les_periodes_s_ajoutent_une_a_une_dans_leur_semestre() {
    let banc = banc().await;
    let annee = ok(
        &banc,
        "POST",
        ANNEES,
        Some(json!({ "name": "2026-2027", "start_date": "2026-09-07", "end_date": "2027-07-02" })),
    )
    .await;
    let chemin = format!("{ANNEES}/{}/periods", id(&annee));
    let semestre = ok(
        &banc,
        "POST",
        &chemin,
        Some(json!({
            "name": "1er semestre", "period_type": "semester",
            "start_date": "2026-09-07", "end_date": "2027-01-30",
            "grading_open_at": "2026-09-07T06:00:00Z",
        })),
    )
    .await;
    assert_eq!(
        (&semestre["sequence"], &semestre["status"]),
        (&json!(1), &json!("planned"))
    );
    let periode_1 = json!({
        "name": "1re période", "parent_period_id": semestre["id"],
        "start_date": "2026-09-07", "end_date": "2026-11-07",
    });
    let premiere = ok(&banc, "POST", &chemin, Some(periode_1.clone())).await;
    assert_eq!(premiere["period_type"], "term");
    // Une période ne se subdivise pas, ne porte pas un nom déjà pris et reste
    // dans son semestre.
    for (corps, attendu) in [
        (
            json!({ "name": "Semaine", "parent_period_id": premiere["id"],
                    "start_date": "2026-09-07", "end_date": "2026-09-12" }),
            "parent_period_id : Une période ne se subdivise pas.",
        ),
        (
            json!({ "name": "1re PÉRIODE", "parent_period_id": semestre["id"],
                    "start_date": "2026-11-08", "end_date": "2027-01-30" }),
            "name : Une autre période porte déjà ce nom.",
        ),
        (
            json!({ "name": "2e période", "parent_period_id": semestre["id"],
                    "start_date": "2026-11-08", "end_date": "2027-02-06" }),
            "end_date : « 1er semestre » se termine le 30 janvier 2027.",
        ),
        (
            json!({ "name": "Trimestre", "parent_period_id": semestre["id"], "period_type": "trimester",
                    "start_date": "2026-11-08", "end_date": "2027-01-30" }),
            "period_type : Seules des périodes se placent à l'intérieur.",
        ),
        (
            json!({ "name": "2e semestre", "start_date": "2027-02-01", "end_date": "2027-07-02" }),
            "period_type : Choisissez semestre, trimestre, période ou autre.",
        ),
    ] {
        let reponse = refus(
            &banc,
            "POST",
            &chemin,
            Some(corps),
            (422, "VALIDATION_ERROR"),
        )
        .await;
        assert_eq!(details(&reponse), [attendu]);
    }
    // Le semestre ne se referme pas sur ses périodes.
    let mut court = semestre.clone();
    court["end_date"] = json!("2026-10-31");
    let chemin_semestre = format!("{PERIODES}/{}", id(&semestre));
    let reponse = refus(
        &banc,
        "PUT",
        &chemin_semestre,
        Some(court),
        (422, "VALIDATION_ERROR"),
    )
    .await;
    assert_eq!(
        details(&reponse),
        ["end_date : « 1re période » se termine le 7 novembre 2026."]
    );
    // Un champ facultatif absent est conservé, un `null` l'efface.
    let mut renomme = json!({
        "name": "Premier semestre", "version": semestre["version"],
        "start_date": "2026-09-07", "end_date": "2027-01-30",
    });
    let conserve = ok(&banc, "PUT", &chemin_semestre, Some(renomme.clone())).await;
    assert_eq!(conserve["grading_open_at"], "2026-09-07T06:00:00Z");
    renomme["version"] = conserve["version"].clone();
    renomme["grading_open_at"] = Value::Null;
    let efface = ok(&banc, "PUT", &chemin_semestre, Some(renomme)).await;
    assert_eq!(efface["grading_open_at"], Value::Null);

    // Suppression : le semestre d'abord vidé de ses périodes.
    refus(
        &banc,
        "DELETE",
        &chemin_semestre,
        None,
        (409, "PERIOD_HAS_CHILDREN"),
    )
    .await;
    ok(
        &banc,
        "DELETE",
        &format!("{PERIODES}/{}", id(&premiere)),
        None,
    )
    .await;
    ok(&banc, "DELETE", &chemin_semestre, None).await;
    assert_eq!(banc.audits("period.deleted").await, 2);
    refus(&banc, "DELETE", &chemin_semestre, None, (404, "NOT_FOUND")).await;
}

#[tokio::test]
#[ignore = "PostgreSQL requis"]
async fn une_seule_annee_est_active_a_la_fois() {
    let banc = banc().await;
    let premiere = annee_modele(&banc).await;
    let suivante = ok(&banc, "GET", &format!("{ANNEES}/template"), None).await;
    let suivante = ok(&banc, "POST", ANNEES, Some(suivante)).await;
    let (a, b) = (
        format!("{ANNEES}/{}", id(&premiere)),
        format!("{ANNEES}/{}", id(&suivante)),
    );
    let active = ok(&banc, "POST", &format!("{a}/activate"), None).await;
    assert_eq!(active["status"], "active");
    // Un double envoi répond sans rien réécrire.
    ok(&banc, "POST", &format!("{a}/activate"), None).await;
    assert_eq!(banc.audits("academic_year.activated").await, 1);
    let reponse = refus(
        &banc,
        "POST",
        &format!("{b}/activate"),
        None,
        (409, "ACTIVE_YEAR_EXISTS"),
    )
    .await;
    assert_eq!(reponse["data"]["year"]["id"], premiere["id"]);
    refus(
        &banc,
        "POST",
        &format!("{b}/close"),
        None,
        (409, "INVALID_TRANSITION"),
    )
    .await;

    // Une période ouverte retient la clôture de l'année.
    rendre_prete(&banc, id(&premiere)).await;
    let p1 = id(periode(&premiere, "1re période")).to_string();
    let s1 = id(periode(&premiere, "1er semestre")).to_string();
    statut_periode(&banc, &p1, json!({ "status": "open" })).await;
    let reponse = refus(
        &banc,
        "POST",
        &format!("{a}/close"),
        None,
        (409, "PERIODS_STILL_OPEN"),
    )
    .await;
    assert_eq!(reponse["data"]["periods"].as_array().map(Vec::len), Some(2));
    statut_periode(&banc, &p1, json!({ "status": "closed" })).await;
    statut_periode(&banc, &s1, json!({ "status": "closed" })).await;
    let close = ok(&banc, "POST", &format!("{a}/close"), None).await;
    assert_eq!(close["status"], "closed");
    assert!(close["closed_at"].is_string());
    assert_eq!(banc.audits("academic_year.closed").await, 1);

    // Une année clôturée ne se modifie plus.
    refus(&banc, "PUT", &a, Some(close.clone()), (409, "YEAR_CLOSED")).await;
    refus(
        &banc,
        "POST",
        &format!("{a}/activate"),
        None,
        (409, "YEAR_CLOSED"),
    )
    .await;
    refus(
        &banc,
        "POST",
        &format!("{PERIODES}/{p1}/status"),
        Some(json!({ "status": "open", "reason": "Notes oubliées" })),
        (409, "YEAR_CLOSED"),
    )
    .await;

    // La réouverture est motivée, auditée, et refusée s'il y a une autre année active.
    refus(
        &banc,
        "POST",
        &format!("{a}/reopen"),
        Some(json!({})),
        (422, "VALIDATION_ERROR"),
    )
    .await;
    ok(&banc, "POST", &format!("{b}/activate"), None).await;
    let motif = json!({ "reason": "Rapport de l'inspection à compléter" });
    refus(
        &banc,
        "POST",
        &format!("{a}/reopen"),
        Some(motif.clone()),
        (409, "ACTIVE_YEAR_EXISTS"),
    )
    .await;
    ok(&banc, "POST", &format!("{b}/close"), None).await;
    let rouverte = ok(&banc, "POST", &format!("{a}/reopen"), Some(motif)).await;
    assert_eq!(
        (&rouverte["status"], &rouverte["closed_at"]),
        (&json!("active"), &Value::Null)
    );
    assert_eq!(banc.audits("academic_year.reopened").await, 1);
    let trace: Value = sqlx::query_scalar(
        "SELECT after_data FROM audit_events
         WHERE tenant_id = $1 AND action = 'academic_year.reopened'",
    )
    .bind(banc.tenant)
    .fetch_one(&banc.admin)
    .await
    .expect("audit");
    assert_eq!(trace["reason"], "Rapport de l'inspection à compléter");
}

#[tokio::test]
#[ignore = "PostgreSQL requis"]
async fn les_periodes_suivent_leurs_transitions() {
    let banc = banc().await;
    let annee = annee_modele(&banc).await;
    let p1 = id(periode(&annee, "1re période")).to_string();
    let s1 = id(periode(&annee, "1er semestre")).to_string();
    let chemin = format!("{PERIODES}/{p1}/status");
    refus(
        &banc,
        "POST",
        &chemin,
        Some(json!({ "status": "open" })),
        (409, "YEAR_NOT_ACTIVE"),
    )
    .await;
    ok(
        &banc,
        "POST",
        &format!("{ANNEES}/{}/activate", id(&annee)),
        None,
    )
    .await;
    let reponse = refus(
        &banc,
        "POST",
        &chemin,
        Some(json!({ "status": "locked" })),
        (409, "INVALID_TRANSITION"),
    )
    .await;
    assert_eq!(reponse["data"]["allowed"], json!(["open"]));
    refus(
        &banc,
        "POST",
        &chemin,
        Some(json!({ "status": "fini" })),
        (422, "VALIDATION_ERROR"),
    )
    .await;

    // L'école n'a pas encore de quoi noter : la réponse dit ce qui manque.
    let reponse = refus(
        &banc,
        "POST",
        &chemin,
        Some(json!({ "status": "open" })),
        (409, "PERIOD_NOT_READY"),
    )
    .await;
    assert_eq!(
        reponse["message"],
        "« 1re période » ne peut pas encore s'ouvrir. Il manque : une classe et ses cours, \
         un barème de notation pour une classe, des élèves inscrits."
    );
    let manques = reponse["data"]["missing"].as_array().expect("manques");
    assert_eq!(
        manques.iter().map(|m| &m["code"]).collect::<Vec<_>>(),
        ["classes", "grading", "students"]
    );
    rendre_prete(&banc, id(&annee)).await;
    // Sans élève inscrit, c'est encore trop tôt ; le reste est là.
    let inscriptions = |statut: &'static str| {
        sqlx::query("UPDATE enrollments SET status = $2 WHERE tenant_id = $1")
            .bind(banc.tenant)
            .bind(statut)
            .execute(&banc.admin)
    };
    inscriptions("completed").await.expect("élève parti");
    let reponse = refus(
        &banc,
        "POST",
        &chemin,
        Some(json!({ "status": "open" })),
        (409, "PERIOD_NOT_READY"),
    )
    .await;
    assert_eq!(
        reponse["data"]["missing"],
        json!([{
            "code": "students", "label": "Des élèves inscrits", "href": "/eleves/inscriptions",
        }])
    );
    inscriptions("active").await.expect("élève revenu");

    // Ouvrir la première période ouvre son semestre.
    assert_eq!(
        statut_periode(&banc, &p1, json!({ "status": "open" })).await["status"],
        "open"
    );
    let lue = ok(&banc, "GET", &format!("{ANNEES}/{}", id(&annee)), None).await;
    assert_eq!(periode(&lue, "1er semestre")["status"], "open");
    assert_eq!(banc.audits("period.status_changed").await, 2);
    // Le semestre ne se clôture pas avant ses périodes.
    refus(
        &banc,
        "POST",
        &format!("{PERIODES}/{s1}/status"),
        Some(json!({ "status": "closed" })),
        (409, "PERIODS_STILL_OPEN"),
    )
    .await;
    statut_periode(&banc, &p1, json!({ "status": "closed" })).await;
    // Clôturée, la période est figée.
    let figee = ok(&banc, "GET", &format!("{ANNEES}/{}", id(&annee)), None).await;
    let mut saisie = periode(&figee, "1re période").clone();
    saisie["name"] = json!("Période 1");
    refus(
        &banc,
        "PUT",
        &format!("{PERIODES}/{p1}"),
        Some(saisie),
        (409, "PERIOD_CLOSED"),
    )
    .await;
    refus(
        &banc,
        "DELETE",
        &format!("{PERIODES}/{p1}"),
        None,
        (409, "PERIOD_CLOSED"),
    )
    .await;

    // Revenir en arrière demande un motif, à chaque pas.
    refus(
        &banc,
        "POST",
        &chemin,
        Some(json!({ "status": "open" })),
        (422, "VALIDATION_ERROR"),
    )
    .await;
    let motif =
        |statut: &str| json!({ "status": statut, "reason": "Notes de français à corriger" });
    statut_periode(&banc, &p1, motif("open")).await;
    statut_periode(&banc, &p1, json!({ "status": "closed" })).await;
    statut_periode(&banc, &s1, json!({ "status": "closed" })).await;
    refus(
        &banc,
        "POST",
        &chemin,
        Some(motif("open")),
        (409, "PARENT_PERIOD_CLOSED"),
    )
    .await;
    assert_eq!(
        statut_periode(&banc, &p1, json!({ "status": "locked" })).await["status"],
        "locked"
    );
    refus(
        &banc,
        "POST",
        &chemin,
        Some(motif("open")),
        (409, "INVALID_TRANSITION"),
    )
    .await;
    refus(
        &banc,
        "POST",
        &chemin,
        Some(json!({ "status": "closed" })),
        (422, "VALIDATION_ERROR"),
    )
    .await;
    assert_eq!(
        statut_periode(&banc, &p1, motif("closed")).await["status"],
        "closed"
    );
    let motifs: i64 = sqlx::query_scalar(
        "SELECT count(*) FROM audit_events WHERE tenant_id = $1
         AND action = 'period.status_changed' AND after_data ->> 'reason' LIKE 'Notes de%'",
    )
    .bind(banc.tenant)
    .fetch_one(&banc.admin)
    .await
    .expect("audit");
    assert_eq!(motifs, 2);
}

/// FR-RCP-008 : on ne rouvre pas en silence une période que des familles tiennent déjà
/// en bulletin.
#[tokio::test]
#[ignore = "PostgreSQL requis"]
async fn rouvrir_une_periode_aux_bulletins_publies_dit_combien_avant() {
    let banc = banc().await;
    let ecole = banc.ecole().await;
    let modele = Uuid::now_v7();
    sqlx::query(
        "INSERT INTO report_card_templates (id, tenant_id, name, created_by)
         VALUES ($1, $2, 'Référence', $3)",
    )
    .bind(modele)
    .bind(banc.tenant)
    .bind(banc.directeur.user_id)
    .execute(&banc.admin)
    .await
    .expect("modèle");
    let [s1, s2] = ecole.semestres;
    // Deux bulletins publiés du semestre, un encore à relire, un d'un autre semestre.
    for (rang, periode, statut) in [
        (0, s1, "published"),
        (1, s1, "published"),
        (2, s1, "generated"),
        (0, s2, "published"),
    ] {
        sqlx::query(
            "INSERT INTO report_cards
                 (id, tenant_id, number, enrollment_id, academic_year_id, class_id, period_id,
                  report_card_type, template_id, template_version, status, subject_count,
                  general_total, general_max, general_percentage, class_size, snapshot, checksum,
                  generated_by)
             VALUES (gen_random_uuid(), $1, gen_random_uuid()::text, $2, $3, $4, $5, 'periodic',
                     $6, 1, $7, 1, 11, 20, 55, 4, '{}', 'x', $8)",
        )
        .bind(banc.tenant)
        .bind(ecole.eleves_a[rang].inscription)
        .bind(ecole.annee)
        .bind(ecole.classe_a)
        .bind(periode)
        .bind(modele)
        .bind(statut)
        .bind(banc.directeur.user_id)
        .execute(&banc.admin)
        .await
        .expect("bulletin");
    }
    let p1 = ecole.periodes[0].to_string();
    let chemin = format!("{PERIODES}/{p1}/status");
    statut_periode(&banc, &p1, json!({ "status": "closed" })).await;

    // Le motif d'abord, puis l'avertissement : rien ne bouge avant les deux.
    refus(
        &banc,
        "POST",
        &chemin,
        Some(json!({ "status": "open", "accept_published": true })),
        (422, "VALIDATION_ERROR"),
    )
    .await;
    let motif = json!({ "status": "open", "reason": "Note de français oubliée" });
    let reponse = refus(
        &banc,
        "POST",
        &chemin,
        Some(motif.clone()),
        (409, "REPORTCARDS_PUBLISHED"),
    )
    .await;
    assert_eq!(reponse["data"]["report_cards"], 2);
    assert!(
        reponse["message"]
            .as_str()
            .is_some_and(|message| message.starts_with("2 bulletins publiés s'appuient")),
        "{reponse}"
    );
    let mut confirme = motif;
    confirme["accept_published"] = json!(true);
    assert_eq!(statut_periode(&banc, &p1, confirme).await["status"], "open");
    let trace: Value = sqlx::query_scalar(
        "SELECT after_data FROM audit_events
         WHERE tenant_id = $1 AND action = 'period.status_changed'
         ORDER BY id DESC LIMIT 1",
    )
    .bind(banc.tenant)
    .fetch_one(&banc.admin)
    .await
    .expect("audit");
    assert_eq!(
        (&trace["reason"], &trace["published_report_cards"]),
        (&json!("Note de français oubliée"), &json!(2))
    );
}

/// Évaluation du cours de mathématiques de la classe A, dans la 1re période.
async fn evaluation(banc: &Banc, ecole: &Ecole) {
    let categorie = Uuid::now_v7();
    sqlx::query(
        "INSERT INTO evaluation_categories (id, tenant_id, academic_year_id, code, name, kind)
         VALUES ($1, $2, $3, 'TJ', 'Travaux journaliers', 'continuous')",
    )
    .bind(categorie)
    .bind(banc.tenant)
    .bind(ecole.annee)
    .execute(&banc.admin)
    .await
    .expect("catégorie");
    sqlx::query(
        "INSERT INTO evaluations (id, tenant_id, academic_year_id, class_subject_id, period_id,
                                  category_id, title, evaluation_date, max_score, created_by)
         VALUES ($1, $2, $3, $4, $5, $6, 'Interrogation 1', DATE '2026-10-15', 20, $7)",
    )
    .bind(Uuid::now_v7())
    .bind(banc.tenant)
    .bind(ecole.annee)
    .bind(ecole.cours_a[0])
    .bind(ecole.periodes[0])
    .bind(categorie)
    .bind(banc.directeur.user_id)
    .execute(&banc.admin)
    .await
    .expect("évaluation");
}

#[tokio::test]
#[ignore = "PostgreSQL requis"]
async fn une_periode_garde_son_emploi_du_temps() {
    let banc = banc().await;
    let ecole = banc.ecole().await;
    let chemin = format!("{PERIODES}/{}", ecole.periodes[3]);
    let emploi = Uuid::now_v7();
    sqlx::query(
        "INSERT INTO timetables (id, tenant_id, academic_year_id, class_id, academic_period_id,
                                 revision, created_by)
         VALUES ($1, $2, $3, $4, $5, 1, $6)",
    )
    .bind(emploi)
    .bind(banc.tenant)
    .bind(ecole.annee)
    .bind(ecole.classe_a)
    .bind(ecole.periodes[3])
    .bind(banc.directeur.user_id)
    .execute(&banc.admin)
    .await
    .expect("brouillon d'emploi du temps");
    let reponse = refus(&banc, "DELETE", &chemin, None, (409, "PERIOD_IN_USE")).await;
    assert_eq!(reponse["data"]["timetable_drafts"], 1);

    sqlx::query("DELETE FROM timetables WHERE tenant_id = $1 AND id = $2")
        .bind(banc.tenant)
        .bind(emploi)
        .execute(&banc.admin)
        .await
        .expect("brouillon abandonné");
    ok(&banc, "DELETE", &chemin, None).await;
}

#[tokio::test]
#[ignore = "PostgreSQL requis"]
async fn une_periode_evaluee_garde_ses_evaluations() {
    let banc = banc().await;
    let ecole = banc.ecole().await;
    evaluation(&banc, &ecole).await;
    let chemin = format!("{PERIODES}/{}", ecole.periodes[0]);
    let reponse = refus(&banc, "DELETE", &chemin, None, (409, "PERIOD_IN_USE")).await;
    assert_eq!(reponse["data"]["evaluations"], 1);
    let reponse = refus(
        &banc,
        "PUT",
        &chemin,
        Some(json!({ "name": "Période 1", "version": 1,
                     "start_date": "2026-09-07", "end_date": "2026-10-10" })),
        (409, "EVALUATIONS_OUTSIDE_PERIOD"),
    )
    .await;
    assert_eq!(
        details(&reponse),
        ["start_date : Une évaluation de cette période serait hors de ces dates."]
    );
    let detail = ok(&banc, "GET", &format!("{ANNEES}/{}", ecole.annee), None).await;
    let p1 = periode(&detail, "Période 1");
    assert_eq!(
        (&p1["evaluation_count"], &p1["unpublished_count"]),
        (&json!(1), &json!(1))
    );

    // Un appel déjà fait retient les bornes de l'année.
    sqlx::query(
        "INSERT INTO attendance_sessions (id, tenant_id, academic_year_id, class_id, session_date, taken_by)
         VALUES ($1, $2, $3, $4, DATE '2027-07-01', $5)",
    )
    .bind(Uuid::now_v7())
    .bind(banc.tenant)
    .bind(ecole.annee)
    .bind(ecole.classe_a)
    .bind(banc.directeur.user_id)
    .execute(&banc.admin)
    .await
    .expect("appel");
    let mut saisie = detail.clone();
    saisie["end_date"] = json!("2027-06-30");
    for periode in saisie["periods"].as_array_mut().expect("périodes") {
        if periode["end_date"] == "2027-07-02" {
            periode["end_date"] = json!("2027-06-30");
        }
    }
    refus(
        &banc,
        "PUT",
        &format!("{ANNEES}/{}", ecole.annee),
        Some(saisie),
        (409, "ATTENDANCE_OUTSIDE_YEAR"),
    )
    .await;
}

// --- Mise en service ---------------------------------------------------------

fn etape<'a>(mise_en_service: &'a Value, code: &str) -> &'a Value {
    mise_en_service["steps"]
        .as_array()
        .expect("étapes")
        .iter()
        .find(|etape| etape["code"] == code)
        .unwrap_or_else(|| panic!("étape {code} absente"))
}

#[tokio::test]
#[ignore = "PostgreSQL requis"]
async fn la_mise_en_service_suit_les_donnees_reelles() {
    let banc = banc().await;
    let chemin = "/api/v1/school/setup";
    let neuve = ok(&banc, "GET", chemin, None).await;
    let codes: Vec<&str> = neuve["steps"]
        .as_array()
        .expect("étapes")
        .iter()
        .filter_map(|e| e["code"].as_str())
        .collect();
    assert_eq!(
        codes,
        [
            "identity",
            "year",
            "periods",
            "structure",
            "subjects",
            "classes",
            "grading",
            "staff",
            "students",
            "fees",
            "timetable",
            "users",
            "first_period"
        ]
    );
    for etape in neuve["steps"].as_array().expect("étapes") {
        assert_eq!(etape["done"], false, "{etape}");
        assert!(
            etape["href"]
                .as_str()
                .is_some_and(|href| href.starts_with('/'))
        );
    }
    assert_eq!(
        (&neuve["completed"], &neuve["year"]),
        (&json!(false), &Value::Null)
    );

    let mut incomplete = identite(0);
    incomplete["phone"] = Value::Null;
    incomplete["address"] = Value::Null;
    ok(&banc, "PUT", "/api/v1/school", Some(incomplete)).await;
    let annee = annee_modele(&banc).await;
    let etat = ok(&banc, "GET", chemin, None).await;
    assert_eq!(
        etape(&etat, "identity")["detail"],
        "Il manque : adresse, téléphone."
    );
    assert_eq!(
        (
            &etape(&etat, "year")["done"],
            &etape(&etat, "year")["count"]
        ),
        (&json!(false), &json!(1))
    );
    assert_eq!(
        (
            &etape(&etat, "periods")["done"],
            &etape(&etat, "periods")["count"]
        ),
        (&json!(true), &json!(4))
    );
    ok(&banc, "PUT", "/api/v1/school", Some(identite(1))).await;
    ok(
        &banc,
        "POST",
        &format!("{ANNEES}/{}/activate", id(&annee)),
        None,
    )
    .await;
    let etat = ok(&banc, "GET", chemin, None).await;
    assert_eq!(etape(&etat, "identity")["done"], true);
    assert_eq!(etape(&etat, "year")["done"], true);
    assert_eq!(etat["year"]["name"], "2026-2027");

    // Des périodes existent : la première n'est pas ouverte pour autant.
    let premiere = etape(&etat, "first_period");
    assert_eq!(
        (&premiere["done"], &premiere["detail"]),
        (
            &json!(false),
            &json!("« 1re période » attend d'être ouverte à la saisie des notes.")
        )
    );
    rendre_prete(&banc, id(&annee)).await;
    let p1 = id(periode(&annee, "1re période")).to_string();
    statut_periode(&banc, &p1, json!({ "status": "open" })).await;
    let etat = ok(&banc, "GET", chemin, None).await;
    let premiere = etape(&etat, "first_period");
    assert_eq!(
        (&premiere["done"], &premiere["count"], &premiere["detail"]),
        (&json!(true), &json!(1), &Value::Null)
    );
    // Un élève sans parent ne suffit pas à l'étape, et elle le dit.
    let eleves = etape(&etat, "students");
    assert_eq!(
        (&eleves["done"], &eleves["count"], &eleves["detail"]),
        (
            &json!(false),
            &json!(1),
            &json!("Un élève n'a pas encore de parent enregistré.")
        )
    );
    // Close, une période a été ouverte : l'étape reste faite.
    statut_periode(&banc, &p1, json!({ "status": "closed" })).await;
    let etat = ok(&banc, "GET", chemin, None).await;
    assert_eq!(etape(&etat, "first_period")["done"], true);
}

#[tokio::test]
#[ignore = "PostgreSQL requis"]
async fn la_mise_en_service_signale_classes_sans_cours_et_grades_sans_bareme() {
    let banc = banc().await;
    let ecole = banc.ecole().await;
    ok(&banc, "PUT", "/api/v1/school", Some(identite(0))).await;
    let chemin = "/api/v1/school/setup";
    let etat = ok(&banc, "GET", chemin, None).await;
    for (code, fait, nombre) in [
        ("structure", true, 1),
        ("subjects", true, 3),
        ("classes", true, 2),
        ("grading", false, 0),
        ("staff", true, 2),
        ("students", true, 6),
        ("fees", false, 0),
        ("timetable", false, 0),
        ("users", true, 5),
        ("first_period", true, 2),
    ] {
        let etape = etape(&etat, code);
        assert_eq!(
            (&etape["done"], &etape["count"]),
            (&json!(fait), &json!(nombre)),
            "{etape}"
        );
    }
    for (code, precision) in [
        ("staff", "3 cours n'ont pas encore d'enseignant."),
        (
            "students",
            "4 élèves n'ont pas encore de parent enregistré.",
        ),
    ] {
        assert_eq!(etape(&etat, code)["detail"], precision);
    }
    sqlx::query("UPDATE class_subjects SET active = false WHERE class_id = $1")
        .bind(ecole.classe_b)
        .execute(&banc.admin)
        .await
        .expect("cours");
    let etat = ok(&banc, "GET", chemin, None).await;
    assert_eq!(etape(&etat, "classes")["done"], false);
    assert_eq!(
        etape(&etat, "classes")["detail"],
        "Une classe n'a encore aucun cours."
    );

    // Barème, frais et cours rétablis : tout est fait.
    sqlx::query("UPDATE class_subjects SET active = true WHERE class_id = $1")
        .bind(ecole.classe_b)
        .execute(&banc.admin)
        .await
        .expect("cours");
    sqlx::query(
        "INSERT INTO assessment_schemes (id, tenant_id, academic_year_id, grade_id, section_id)
         VALUES ($1, $2, $3, $4, $5)",
    )
    .bind(Uuid::now_v7())
    .bind(banc.tenant)
    .bind(ecole.annee)
    .bind(ecole.grade)
    .bind(ecole.section)
    .execute(&banc.admin)
    .await
    .expect("barème");
    sqlx::query(
        "INSERT INTO fees (id, tenant_id, academic_year_id, code, name, fee_type, amount_minor, currency)
         VALUES ($1, $2, $3, 'MINERVAL', 'Minerval', 'tuition', 15000, 'USD')",
    )
    .bind(Uuid::now_v7())
    .bind(banc.tenant)
    .bind(ecole.annee)
    .execute(&banc.admin)
    .await
    .expect("frais");
    let etat = ok(&banc, "GET", chemin, None).await;
    assert_eq!(etat["completed"], false, "aucun emploi du temps publié");
    sqlx::query(
        "INSERT INTO timetables (id, tenant_id, academic_year_id, class_id, revision, status,
                                 created_by)
         VALUES ($1, $2, $3, $4, 1, 'published', $5)",
    )
    .bind(Uuid::now_v7())
    .bind(banc.tenant)
    .bind(ecole.annee)
    .bind(ecole.classe_a)
    .bind(banc.directeur.user_id)
    .execute(&banc.admin)
    .await
    .expect("emploi du temps");
    let etat = ok(&banc, "GET", chemin, None).await;
    assert_eq!(etat["completed"], true, "{etat}");
    assert_eq!(
        etape(&etat, "timetable")["detail"],
        "Une classe n'a pas encore le sien."
    );
}

/// Une étape dont l'abonnement n'a pas le module ne se terminerait jamais : elle n'est
/// pas demandée.
#[tokio::test]
#[ignore = "PostgreSQL requis"]
async fn la_mise_en_service_ignore_les_modules_hors_abonnement() {
    let banc = banc().await;
    let (offre, abonnement) = (Uuid::now_v7(), Uuid::now_v7());
    sqlx::query(
        "INSERT INTO saas_plans (id, code, name, billing_interval, price_minor, currency, trial_days,
                                 payment_terms_days, grace_days, reminder_days, created_by)
         VALUES ($1, 'T' || upper(right(replace($1::text, '-', ''), 12)), 'Offre limitée',
                 'yearly', 50000, 'USD', 0, 30, 15, 15, $2)",
    )
    .bind(offre)
    .bind(banc.directeur.user_id)
    .execute(&banc.admin)
    .await
    .expect("offre");
    sqlx::query(
        "INSERT INTO saas_subscriptions (id, tenant_id, plan_id, status, billing_interval, price_minor,
                                         currency, payment_terms_days, grace_days, reminder_days,
                                         start_date, anchor_date, current_period_start,
                                         current_period_end, auto_renew, created_by)
         VALUES ($1, $2, $3, 'active', 'yearly', 50000, 'USD', 30, 15, 15, current_date, current_date,
                 current_date, current_date + 364, true, $4)",
    )
    .bind(abonnement)
    .bind(banc.tenant)
    .bind(offre)
    .bind(banc.directeur.user_id)
    .execute(&banc.admin)
    .await
    .expect("abonnement");
    sqlx::query(
        "INSERT INTO saas_subscription_modules (subscription_id, module_code) VALUES ($1, 'finance')",
    )
    .bind(abonnement)
    .execute(&banc.admin)
    .await
    .expect("module souscrit");
    let etat = ok(&banc, "GET", "/api/v1/school/setup", None).await;
    let codes: Vec<&str> = etat["steps"]
        .as_array()
        .expect("étapes")
        .iter()
        .filter_map(|e| e["code"].as_str())
        .collect();
    assert_eq!(
        codes,
        [
            "identity",
            "year",
            "periods",
            "structure",
            "subjects",
            "classes",
            "staff",
            "students",
            "fees",
            "users"
        ]
    );

    // Sans les notes, un barème ne manque pas pour ouvrir une période.
    let annee = annee_modele(&banc).await;
    ok(
        &banc,
        "POST",
        &format!("{ANNEES}/{}/activate", id(&annee)),
        None,
    )
    .await;
    let reponse = refus(
        &banc,
        "POST",
        &format!("{PERIODES}/{}/status", id(periode(&annee, "1re période"))),
        Some(json!({ "status": "open" })),
        (409, "PERIOD_NOT_READY"),
    )
    .await;
    let manques = reponse["data"]["missing"].as_array().expect("manques");
    assert_eq!(
        manques.iter().map(|m| &m["code"]).collect::<Vec<_>>(),
        ["classes", "students"]
    );
}

// --- Droits et isolation -----------------------------------------------------

#[tokio::test]
#[ignore = "PostgreSQL requis"]
async fn chaque_endpoint_exige_sa_permission() {
    let banc = banc().await;
    let ecole = banc.ecole().await;
    let annee = format!("{ANNEES}/{}", ecole.annee);
    let periode = format!("{PERIODES}/{}", ecole.periodes[2]);
    let saisie_annee = json!({ "name": "X", "start_date": "2027-09-06", "end_date": "2028-07-02" });
    let lectures = [
        ("GET", "/api/v1/school".to_string(), None),
        ("GET", "/api/v1/school/setup".to_string(), None),
        ("GET", "/api/v1/school/campuses".to_string(), None),
        ("GET", "/api/v1/school/numbering".to_string(), None),
    ];
    let ecritures = [
        ("PUT", "/api/v1/school".to_string(), Some(identite(0))),
        (
            "POST",
            "/api/v1/school/campuses".to_string(),
            Some(json!({ "code": "X", "name": "X" })),
        ),
        (
            "PUT",
            format!("/api/v1/school/campuses/{}", ecole.annee),
            Some(json!({ "code": "X", "name": "X" })),
        ),
        (
            "PUT",
            "/api/v1/school/numbering".to_string(),
            Some(json!({ "items": [] })),
        ),
        ("GET", format!("{ANNEES}/template"), None),
        ("POST", ANNEES.to_string(), Some(saisie_annee.clone())),
        ("PUT", annee.clone(), Some(saisie_annee.clone())),
        ("POST", format!("{annee}/activate"), None),
        ("POST", format!("{annee}/close"), None),
        (
            "POST",
            format!("{annee}/reopen"),
            Some(json!({ "reason": "Sans droit" })),
        ),
        (
            "POST",
            format!("{annee}/periods"),
            Some(saisie_annee.clone()),
        ),
        ("PUT", periode.clone(), Some(saisie_annee)),
        ("DELETE", periode.clone(), None),
        (
            "POST",
            format!("{periode}/status"),
            Some(json!({ "status": "open" })),
        ),
    ];
    for compte in [&ecole.enseignant, &ecole.parent, &ecole.eleve] {
        for (methode, chemin, corps) in lectures.iter().chain(&ecritures) {
            let (statut, _) = banc.appeler(methode, chemin, compte, corps.clone()).await;
            assert_eq!(statut, StatusCode::FORBIDDEN, "{methode} {chemin}");
        }
    }
    // Le comptable consulte les paramètres sans pouvoir les modifier.
    let comptable = banc.compte("COMPTABLE").await;
    for (methode, chemin, corps) in &lectures {
        let (statut, _) = banc
            .appeler(methode, chemin, &comptable, corps.clone())
            .await;
        assert_eq!(statut, StatusCode::OK, "{methode} {chemin}");
    }
    for (methode, chemin, corps) in &ecritures {
        let (statut, _) = banc
            .appeler(methode, chemin, &comptable, corps.clone())
            .await;
        assert_eq!(statut, StatusCode::FORBIDDEN, "{methode} {chemin}");
    }
    // L'enseignant lit le calendrier, sans les compteurs de la direction ; le
    // parent n'a pas accès aux classes de l'école.
    let (statut, lue) = banc.appeler("GET", &annee, &ecole.enseignant, None).await;
    assert_eq!(statut, StatusCode::OK);
    assert!(lue["periods"][0].get("evaluation_count").is_none());
    let (statut, _) = banc.appeler("GET", ANNEES, &ecole.parent, None).await;
    assert_eq!(statut, StatusCode::FORBIDDEN);
    let (statut, _, _) = banc.appeler_brut("GET", ANNEES, None, None, &[]).await;
    assert_eq!(statut, StatusCode::UNAUTHORIZED);
}

#[tokio::test]
#[ignore = "PostgreSQL requis"]
async fn un_role_limite_a_une_classe_ne_touche_pas_a_l_annee_de_tous() {
    let banc = banc().await;
    let ecole = banc.ecole().await;
    let prefet = banc.compte("PREFET_ETUDES").await;
    let directeur = banc.compte("DIRECTEUR").await;
    sqlx::query(
        "INSERT INTO membership_role_scopes (id, tenant_id, assignment_id, scope_type, scope_id)
         SELECT gen_random_uuid(), tenant_id, id, 'class', $3
         FROM membership_role_assignments WHERE tenant_id = $1 AND membership_id = ANY($2)",
    )
    .bind(banc.tenant)
    .bind([prefet.membership_id, directeur.membership_id])
    .bind(ecole.classe_a)
    .execute(&banc.admin)
    .await
    .expect("portée");
    let annee = format!("{ANNEES}/{}", ecole.annee);
    let p1 = format!("{PERIODES}/{}", ecole.periodes[0]);
    for (compte, methode, chemin, corps) in [
        (
            &prefet,
            "POST",
            format!("{p1}/status"),
            json!({ "status": "closed" }),
        ),
        (&prefet, "DELETE", p1.clone(), Value::Null),
        (&prefet, "POST", format!("{annee}/close"), Value::Null),
        (&directeur, "PUT", "/api/v1/school".to_string(), identite(0)),
        (
            &directeur,
            "POST",
            "/api/v1/school/campuses".to_string(),
            json!({ "code": "ANN", "name": "Annexe" }),
        ),
    ] {
        let corps = (!corps.is_null()).then_some(corps);
        let (statut, reponse) = banc.appeler(methode, &chemin, compte, corps).await;
        assert_eq!(statut.as_u16(), 403, "{methode} {chemin} : {reponse}");
    }
    // Lire l'année reste possible : tous les écrans en dépendent.
    let (statut, _) = banc.appeler("GET", &annee, &prefet, None).await;
    assert_eq!(statut.as_u16(), 200);
}

#[tokio::test]
#[ignore = "PostgreSQL requis"]
async fn un_autre_etablissement_ne_voit_ni_ne_touche_rien() {
    let banc = banc().await;
    let ecole = banc.ecole().await;
    ok(&banc, "PUT", "/api/v1/school", Some(identite(0))).await;
    let campus = ok(
        &banc,
        "POST",
        "/api/v1/school/campuses",
        Some(json!({ "code": "A", "name": "Principal" })),
    )
    .await;
    let (_, intrus) = banc.autre_etablissement().await;
    let absent = |statut: StatusCode, corps: &Value, chemin: &str| {
        assert_eq!(statut, StatusCode::NOT_FOUND, "{chemin} → {corps}");
        assert_eq!(corps["code"], "NOT_FOUND");
    };
    let annee = format!("{ANNEES}/{}", ecole.annee);
    let periode = format!("{PERIODES}/{}", ecole.periodes[0]);
    let dates =
        json!({ "name": "X", "version": 1, "start_date": "2026-09-07", "end_date": "2027-07-02" });
    for (methode, chemin, corps) in [
        ("GET", annee.clone(), None),
        ("PUT", annee.clone(), Some(dates.clone())),
        ("POST", format!("{annee}/activate"), None),
        ("POST", format!("{annee}/close"), None),
        (
            "POST",
            format!("{annee}/reopen"),
            Some(json!({ "reason": "Intrusion" })),
        ),
        ("POST", format!("{annee}/periods"), Some(dates.clone())),
        ("PUT", periode.clone(), Some(dates.clone())),
        ("DELETE", periode.clone(), None),
        (
            "POST",
            format!("{periode}/status"),
            Some(json!({ "status": "closed" })),
        ),
        (
            "PUT",
            format!("/api/v1/school/campuses/{}", id(&campus)),
            Some(json!({ "code": "Z", "name": "Z", "version": 1 })),
        ),
        ("GET", format!("{ANNEES}/pas-un-uuid"), None),
    ] {
        let (statut, reponse) = banc.appeler(methode, &chemin, &intrus, corps).await;
        absent(statut, &reponse, &chemin);
    }
    let lire =
        async |compte: &Compte, chemin: &str| banc.appeler("GET", chemin, compte, None).await.1;
    assert_eq!(lire(&intrus, ANNEES).await["items"], json!([]));
    assert_eq!(
        lire(&intrus, "/api/v1/school/campuses").await["items"],
        json!([])
    );
    assert_eq!(lire(&intrus, "/api/v1/school").await["id"], Value::Null);
    assert_eq!(
        etape(&lire(&intrus, "/api/v1/school/setup").await, "structure")["count"],
        0
    );

    // Une période d'une autre école ne peut pas servir de semestre.
    let (statut, sienne) = banc
        .appeler(
            "POST",
            ANNEES,
            &intrus,
            Some(json!({ "name": "2026-2027", "start_date": "2026-09-07", "end_date": "2027-07-02" })),
        )
        .await;
    assert_eq!(statut, StatusCode::CREATED);
    let (statut, reponse) = banc
        .appeler(
            "POST",
            &format!("{ANNEES}/{}/periods", id(&sienne)),
            &intrus,
            Some(json!({ "name": "P", "parent_period_id": ecole.semestres[0],
                         "start_date": "2026-09-07", "end_date": "2026-10-07" })),
        )
        .await;
    assert_eq!(statut, StatusCode::UNPROCESSABLE_ENTITY);
    assert_eq!(
        details(&reponse),
        ["parent_period_id : Cette partie de l'année n'existe pas."]
    );
}
