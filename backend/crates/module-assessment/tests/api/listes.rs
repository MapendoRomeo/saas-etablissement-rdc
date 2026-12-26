//! US-25-01 : les cours se lisent page par page et se cherchent.

use axum::http::StatusCode;
use serde_json::{Value, json};

use crate::commun::{BASE, Contexte};

#[tokio::test]
#[ignore = "PostgreSQL requis"]
async fn les_evaluations_se_trient_par_leurs_colonnes() {
    let contexte = Contexte::nouveau().await;
    let ecole = &contexte.ecole;
    let directeur = &contexte.banc.directeur;
    for (rang, titre, jour, maximum) in [
        (0, "Contrôle", "2026-10-12", "10"),
        (1, "Dictée", "2026-10-05", "20"),
        (0, "Algèbre", "2026-10-19", "40"),
    ] {
        let change = json!({ "title": titre, "evaluation_date": jour, "max_score": maximum });
        contexte.creer(directeur, ecole.cours_a[rang], change).await;
    }
    for (tri, attendu) in [
        ("", ["Algèbre", "Contrôle", "Dictée"]),
        ("date", ["Dictée", "Contrôle", "Algèbre"]),
        ("title", ["Algèbre", "Contrôle", "Dictée"]),
        ("-title", ["Dictée", "Contrôle", "Algèbre"]),
        ("subject", ["Dictée", "Algèbre", "Contrôle"]),
        ("max", ["Contrôle", "Dictée", "Algèbre"]),
        ("-max", ["Algèbre", "Dictée", "Contrôle"]),
        // Un tri inconnu garde l'ordre habituel, la plus récente d'abord.
        ("e.id;--", ["Algèbre", "Contrôle", "Dictée"]),
    ] {
        let (statut, corps) = contexte
            .appeler("GET", &format!("/evaluations?sort={tri}"), directeur, None)
            .await;
        assert_eq!(statut, StatusCode::OK, "{corps}");
        let titres: Vec<&str> = corps["items"]
            .as_array()
            .expect("évaluations")
            .iter()
            .filter_map(|evaluation| evaluation["title"].as_str())
            .collect();
        assert_eq!(titres, attendu, "tri « {tri} »");
    }
}

#[tokio::test]
#[ignore = "PostgreSQL requis"]
async fn les_cours_se_lisent_page_par_page_et_se_cherchent_sans_accents() {
    let contexte = Contexte::nouveau().await;
    let (banc, ecole) = (&contexte.banc, &contexte.ecole);
    // Quatre-vingt-quinze classes de plus, d'un seul cours : cent un en tout.
    sqlx::query(
        "WITH classes_ajoutees AS (
             INSERT INTO classes (id, tenant_id, academic_year_id, grade_id, parallel_code,
                                  display_name)
             SELECT gen_random_uuid(), $1, academic_year_id, grade_id, 'P' || n,
                    'Série ' || (n % 5)
               FROM classes, generate_series(1, 95) n WHERE tenant_id = $1 AND id = $2
             RETURNING id)
         INSERT INTO class_subjects (id, tenant_id, class_id, subject_offering_id)
         SELECT gen_random_uuid(), $1, id, $3 FROM classes_ajoutees",
    )
    .bind(banc.tenant)
    .bind(ecole.classe_a)
    .bind(ecole.offres[0])
    .execute(&banc.admin)
    .await
    .expect("cours");
    let chemin = format!("{BASE}/courses");
    let cours = banc.parcourir(&chemin, &banc.directeur, 101).await;
    let classe = |cours: &Value| cours["class"]["display_name"].as_str().unwrap().to_owned();
    assert_eq!(classe(&cours[0]), "1re Électronique A");
    assert_eq!(classe(&cours[100]), "Série 4");

    let trouves = banc
        .parcourir(
            &format!("{chemin}?q=francais%20electronique"),
            &banc.directeur,
            2,
        )
        .await;
    assert!(
        trouves
            .iter()
            .all(|cours| cours["subject"]["name"] == "Français")
    );
    banc.parcourir(&format!("{chemin}?q=SERIE%203"), &banc.directeur, 19)
        .await;
    let filtre = format!("{chemin}?class_id={}", ecole.classe_a);
    banc.parcourir(&filtre, &banc.directeur, 3).await;

    // Un enseignant n'a que ses cours, et son total ne dit rien des autres.
    banc.parcourir(&chemin, &ecole.enseignant, 2).await;
    banc.parcourir(&format!("{chemin}?q=informatique"), &ecole.enseignant, 0)
        .await;
    // Titulaire de la classe B, il la voit en entier sans pouvoir y créer.
    banc.parcourir(&chemin, &ecole.enseignant_b, 4).await;
    let siens = banc
        .parcourir(&format!("{chemin}?can_create=true"), &ecole.enseignant_b, 1)
        .await;
    assert_eq!(siens[0]["class_subject_id"], json!(ecole.cours_a[2]));
    assert_eq!(siens[0]["can_create"], true);
    // Un rôle limité à une classe crée dans toute cette classe, et nulle part ailleurs.
    let limite = banc.compte_limite("PREFET_ETUDES", ecole.classe_b).await;
    for suite in ["", "?can_create=true"] {
        let visibles = banc
            .parcourir(&format!("{chemin}{suite}"), &limite, 3)
            .await;
        assert!(visibles.iter().all(|cours| cours["can_create"] == true));
    }
}
