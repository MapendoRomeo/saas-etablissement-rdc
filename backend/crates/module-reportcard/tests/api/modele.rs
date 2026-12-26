//! US-12-01 : modèle, versions et échelles d'appréciation.

use serde_json::{Value, json};

use crate::jeu::{Jeu, chemin};

fn saisie(modele: &Value, reglages: Value) -> Option<Value> {
    let mut complets = modele["settings"].clone();
    for (cle, valeur) in reglages.as_object().expect("réglages") {
        complets[cle] = valeur.clone();
    }
    Some(json!({
        "annual_aggregation": modele["annual_aggregation"], "settings": complets,
        "version": modele["version"],
    }))
}

#[tokio::test]
#[ignore = "PostgreSQL requis"]
async fn un_modele_utilise_ne_change_plus_une_nouvelle_version_le_remplace() {
    let jeu = Jeu::complet().await;
    let reference = jeu.reussir("GET", "/template", None).await;
    assert_eq!(
        (&reference["id"], &reference["format_code"]),
        (&Value::Null, &json!("RDC-REF-V1"))
    );

    // Avant tout usage, l'enregistrement modifie le modèle sur place.
    let premier = jeu
        .reussir(
            "PUT",
            "/template",
            saisie(&reference, json!({ "head_title": "Le Préfet" })),
        )
        .await;
    let second = jeu
        .reussir(
            "PUT",
            "/template",
            saisie(&premier, json!({ "head_name": "M. Essai" })),
        )
        .await;
    assert_eq!(second["id"], premier["id"]);
    assert_eq!(
        (&second["template_version"], &second["version"]),
        (&json!(1), &json!(2))
    );
    // Deux administrateurs en même temps : le second est prévenu.
    jeu.refuser(
        "PUT",
        "/template",
        saisie(&premier, json!({})),
        (409, "VERSION_CONFLICT"),
    )
    .await;

    let ids = jeu.tout_publier().await;
    let utilise = jeu.reussir("GET", "/template", None).await;
    assert!(utilise["used_at"].is_string());
    let suivant = jeu
        .reussir(
            "PUT",
            "/template",
            saisie(&utilise, json!({ "show_rank": false })),
        )
        .await;
    assert_ne!(suivant["id"], utilise["id"]);
    assert_eq!(
        (&suivant["template_version"], &suivant["used_at"]),
        (&json!(2), &Value::Null)
    );

    // Le bulletin publié garde son modèle ; l'avenant prend le nouveau.
    let publie = jeu.reussir("GET", &chemin(&ids[0]), None).await;
    assert_eq!(publie["snapshot"]["template_version"], 1);
    assert_eq!(publie["snapshot"]["signatures"][1]["title"], "Le Préfet");
    assert_eq!(publie["rank"], 3);
    let avenant = jeu
        .reussir(
            "POST",
            &format!("{}/amend", chemin(&ids[0])),
            Some(json!({ "reason": "Nouveau règlement" })),
        )
        .await;
    assert_eq!(avenant["snapshot"]["template_version"], 2);
    assert_eq!(
        (&avenant["rank"], &avenant["snapshot"]["result"]["rank"]),
        (&Value::Null, &Value::Null)
    );
    assert_eq!(jeu.banc.audits("reportcard.template_saved").await, 3);
}

#[tokio::test]
#[ignore = "PostgreSQL requis"]
async fn les_reglages_invalides_sont_refuses_champ_par_champ() {
    let jeu = Jeu::nouveau().await;
    let modele = jeu.reussir("GET", "/template", None).await;
    let mut corps = saisie(
        &modele,
        json!({
            "ministry": "  ",
            "conduct_scale": [{ "code": "B", "label": "Bonne" }, { "code": "b", "label": "Bis" }],
        }),
    )
    .expect("saisie");
    corps["annual_aggregation"] = json!("au_hasard");
    let refus = jeu
        .refuser("PUT", "/template", Some(corps), (422, "VALIDATION_ERROR"))
        .await;
    let champs: Vec<&str> = refus["details"]
        .as_array()
        .expect("détails")
        .iter()
        .filter_map(|detail| detail.as_str()?.split(" :").next())
        .collect();
    assert_eq!(
        champs,
        [
            "annual_aggregation",
            "settings.ministry",
            "settings.conduct_scale"
        ]
    );
}

#[tokio::test]
#[ignore = "PostgreSQL requis"]
async fn la_conduite_suit_l_echelle_et_remet_le_bulletin_a_relire() {
    let jeu = Jeu::complet().await;
    let modele = jeu.reussir("GET", "/template", None).await;
    let echelle =
        json!([{ "code": "B", "label": "Bonne" }, { "code": "TB", "label": "Très bonne" }]);
    jeu.reussir(
        "PUT",
        "/template",
        saisie(
            &modele,
            json!({ "conduct_scale": echelle, "application_scale": echelle }),
        ),
    )
    .await;
    jeu.generer().await;
    let ids = jeu.ids().await;
    jeu.reussir("POST", "/review", Some(json!({ "ids": ids })))
        .await;
    let bulletin = jeu.reussir("GET", &chemin(&ids[0]), None).await;
    assert_eq!(bulletin["status"], "reviewed");
    let appreciation = format!("{}/appraisal", chemin(&ids[0]));

    let hors_echelle = json!({ "conduct": "Moyenne", "version": bulletin["version"] });
    let refus = jeu
        .refuser(
            "PUT",
            &appreciation,
            Some(hors_echelle),
            (422, "VALIDATION_ERROR"),
        )
        .await;
    assert!(
        refus["details"][0]
            .as_str()
            .is_some_and(|d| d.starts_with("conduct :"))
    );

    let corps = json!({ "conduct": "B", "application": "TB", "version": bulletin["version"] });
    let modifie = jeu.reussir("PUT", &appreciation, Some(corps.clone())).await;
    assert_eq!(
        (&modifie["status"], &modifie["conduct"]),
        (&json!("generated"), &json!("B"))
    );
    assert_eq!(modifie["snapshot"]["conduct"], "B (Bonne)");
    assert_eq!(modifie["checksum_valid"], true);
    assert_ne!(modifie["checksum"], bulletin["checksum"]);
    // L'ancienne version de l'écran ne peut plus écraser la saisie.
    jeu.refuser("PUT", &appreciation, Some(corps), (409, "VERSION_CONFLICT"))
        .await;
    // Une saisie acceptée, une trace ; les refus n'en laissent aucune.
    assert_eq!(jeu.banc.audits("reportcard.appraised").await, 1);
    // Relu puis modifié : à relire avant de publier.
    jeu.refuser(
        "POST",
        "/publish",
        Some(json!({ "ids": ids })),
        (409, "REPORTCARD_NOT_REVIEWED"),
    )
    .await;
}

#[tokio::test]
#[ignore = "PostgreSQL requis"]
async fn le_modele_de_l_ecole_se_regle_avec_un_role_d_ecole_entiere() {
    let jeu = Jeu::nouveau().await;
    let modele = jeu.reussir("GET", "/template", None).await;
    let limite = jeu
        .banc
        .compte_limite("PREFET_ETUDES", jeu.ecole.classe_a)
        .await;
    let prefet = jeu.banc.compte("PREFET_ETUDES").await;
    let corps = saisie(&modele, json!({ "head_title": "Le Préfet" }));
    let (statut, refus) = jeu
        .appeler("PUT", "/template", &limite, corps.clone())
        .await;
    assert_eq!(
        (statut.as_u16(), &refus["code"]),
        (403, &json!("FORBIDDEN"))
    );
    let (statut, enregistre) = jeu.appeler("PUT", "/template", &prefet, corps).await;
    assert_eq!(statut.as_u16(), 200, "{enregistre}");
}
