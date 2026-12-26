//! US-05-03 : offres, modules souscrits et refus côté serveur.

use axum::Router;
use axum::http::StatusCode;
use axum::middleware::from_fn_with_state;
use axum::routing::get;
use serde_json::json;

use crate::commun::{Plateforme, chemin, saisie_offre, texte};

const OFFRES: &str = "/api/v1/platform/plans";

#[tokio::test]
#[ignore = "PostgreSQL requis"]
async fn une_offre_se_cree_se_modifie_et_garde_ses_modules() {
    let p = Plateforme::nouvelle().await;
    let offre = p.offre(json!({ "name": "  Essentielle " })).await;
    assert_eq!(offre["name"], "Essentielle");
    assert_eq!(offre["version"], 1);
    // Les modules dont les autres dépendent sont toujours inclus.
    assert_eq!(
        offre["modules"],
        json!(["school", "people", "staff", "attendance", "finance"])
    );
    let acces = format!("{OFFRES}/{}", texte(&offre["id"]));
    let mut saisie = saisie_offre();
    saisie["code"] = offre["code"].clone();
    saisie["price_minor"] = json!(0);
    saisie["max_students"] = json!(null);
    saisie["modules"] = json!(["payroll"]);
    saisie["version"] = json!(1);
    let (statut, modifiee) = p
        .banc
        .appeler("PUT", &acces, &p.admin, Some(saisie.clone()))
        .await;
    assert_eq!(statut, StatusCode::OK, "{modifiee}");
    assert_eq!(modifiee["version"], 2);
    assert_eq!(modifiee["price_minor"], 0);
    assert_eq!(modifiee["max_students"], json!(null));
    assert_eq!(
        modifiee["modules"],
        json!(["school", "people", "staff", "payroll"])
    );

    let (statut, corps) = p.banc.appeler("PUT", &acces, &p.admin, Some(saisie)).await;
    assert_eq!(
        (statut, texte(&corps["code"])),
        (StatusCode::CONFLICT, "VERSION_CONFLICT")
    );

    let (statut, liste) = p.banc.appeler("GET", OFFRES, &p.comptable, None).await;
    assert_eq!(statut, StatusCode::OK);
    assert!(
        liste["items"]
            .as_array()
            .expect("offres")
            .iter()
            .any(|item| item["id"] == offre["id"] && item["version"] == 2)
    );
    let codes: Vec<&str> = liste["modules"]
        .as_array()
        .expect("modules")
        .iter()
        .map(|module| texte(&module["code"]))
        .collect();
    assert_eq!(
        codes,
        [
            "school",
            "people",
            "staff",
            "timetable",
            "attendance",
            "assessment",
            "finance",
            "payroll",
            "family",
            "documents",
            "reporting",
        ]
    );
    // Sans établissement concerné, l'acte est tracé chez l'administrateur.
    assert_eq!(p.banc.audits("subscription.plan_saved").await, 2);
}

#[tokio::test]
#[ignore = "PostgreSQL requis"]
async fn une_offre_invalide_en_double_ou_sans_permission_est_refusee() {
    let p = Plateforme::nouvelle().await;
    let (statut, corps) = p
        .banc
        .appeler(
            "POST",
            OFFRES,
            &p.admin,
            Some(json!({
                "code": "é", "name": "x", "billing_interval": "weekly", "price_minor": -1,
                "currency": "EUR", "max_students": 0, "trial_days": 400, "payment_terms_days": -1,
                "grace_days": 5, "reminder_days": 7, "modules": ["library"],
            })),
        )
        .await;
    assert_eq!(statut, StatusCode::UNPROCESSABLE_ENTITY);
    let details = corps["details"].to_string();
    for champ in [
        "code :",
        "name :",
        "billing_interval :",
        "price_minor :",
        "currency :",
        "max_students :",
        "trial_days :",
        "payment_terms_days :",
        "modules : module inconnu : library",
    ] {
        assert!(details.contains(champ), "{champ} absent de {details}");
    }

    let offre = p.offre(json!({})).await;
    let mut double = saisie_offre();
    double["code"] = json!(texte(&offre["code"]).to_lowercase());
    let (statut, corps) = p.banc.appeler("POST", OFFRES, &p.admin, Some(double)).await;
    assert_eq!(
        (statut, texte(&corps["code"])),
        (StatusCode::CONFLICT, "PLAN_CODE_USED")
    );

    // Le comptable de la plateforme lit les offres sans les modifier ; la
    // direction d'une école n'y accède pas, même avec tous les droits chez elle.
    for (methode, compte, corps, attendu) in [
        ("GET", &p.comptable, None, StatusCode::OK),
        (
            "POST",
            &p.comptable,
            Some(saisie_offre()),
            StatusCode::FORBIDDEN,
        ),
        ("GET", &p.banc.directeur, None, StatusCode::FORBIDDEN),
        (
            "POST",
            &p.banc.directeur,
            Some(saisie_offre()),
            StatusCode::FORBIDDEN,
        ),
    ] {
        let (statut, reponse) = p.banc.appeler(methode, OFFRES, compte, corps).await;
        assert_eq!(statut, attendu, "{methode} {reponse}");
    }
}

#[tokio::test]
#[ignore = "PostgreSQL requis"]
async fn un_module_non_souscrit_est_refuse_par_le_serveur() {
    let mut p = Plateforme::nouvelle().await;
    // Même assemblage que le binaire `api` : la couche entoure les modules.
    let modules = module_platform::routes()
        .merge(
            Router::new()
                .route("/api/v1/payroll/runs", get(|| async { "paie" }))
                .route("/api/v1/attendance/today", get(|| async { "presences" }))
                .route("/api/v1/students", get(|| async { "eleves" })),
        )
        .layer(from_fn_with_state(
            p.banc.etat.clone(),
            module_platform::exiger_module_souscrit,
        ));
    p.banc.app = socle::composer(p.banc.etat.clone(), modules);
    let client = p.client().await;
    let statut_de = async |chemin: &str| {
        let (statut, _, octets) = p
            .banc
            .appeler_brut("GET", chemin, Some(&client.direction), None, &[])
            .await;
        (statut, String::from_utf8(octets).expect("texte"))
    };
    let modules_ouverts = async || {
        let (statut, corps) = p
            .banc
            .appeler(
                "GET",
                "/api/v1/subscriptions/modules",
                &client.direction,
                None,
            )
            .await;
        assert_eq!(statut, StatusCode::OK, "{corps}");
        corps["modules"].as_array().expect("modules").len()
    };

    // Les tâches du worker sautent un module fermé, comme l'API le refuse.
    let parcouru = async |module: &str| {
        socle::echeances::etablissements(&p.banc.etat.tenant_db, module)
            .await
            .expect("établissements")
            .contains(&client.id)
    };

    // Sans abonnement, aucun module n'est fermé.
    assert_eq!(statut_de("/api/v1/payroll/runs").await.0, StatusCode::OK);
    assert_eq!(modules_ouverts().await, 11);
    assert!(parcouru("finance").await);

    let offre = p.offre(json!({ "modules": ["attendance"] })).await;
    let abonnement = p.abonner(&client, &offre, false).await;
    let (statut, corps) = statut_de("/api/v1/payroll/runs").await;
    assert_eq!(statut, StatusCode::FORBIDDEN);
    assert!(corps.contains("MODULE_NOT_SUBSCRIBED"), "{corps}");
    assert_eq!(
        statut_de("/api/v1/attendance/today").await.0,
        StatusCode::OK
    );
    assert_eq!(statut_de("/api/v1/students").await.0, StatusCode::OK);
    assert_eq!(modules_ouverts().await, 4);
    assert!(!parcouru("finance").await && parcouru("staff").await);

    // L'ajustement est propre à l'établissement : l'offre ne change pas.
    let saisie = json!({
        "modules": ["attendance", "payroll"], "reason": "Option paie souscrite",
        "version": abonnement["version"],
    });
    let (statut, ajuste) = p
        .banc
        .appeler(
            "PUT",
            &chemin(&abonnement, "/modules"),
            &p.admin,
            Some(saisie.clone()),
        )
        .await;
    assert_eq!(statut, StatusCode::OK, "{ajuste}");
    assert_eq!(ajuste["events"][0]["type"], "modules_changed");
    assert_eq!(ajuste["events"][0]["details"]["added"], json!(["payroll"]));
    assert_eq!(statut_de("/api/v1/payroll/runs").await.0, StatusCode::OK);
    assert_eq!(p.audits(&client, "subscription.changed").await, 1);
    let (_, corps) = p.banc.appeler("GET", OFFRES, &p.admin, None).await;
    let inchangee = corps["items"]
        .as_array()
        .expect("offres")
        .iter()
        .find(|item| item["id"] == offre["id"])
        .expect("offre");
    assert_eq!(
        inchangee["modules"],
        json!(["school", "people", "staff", "attendance"])
    );

    let (statut, corps) = p
        .banc
        .appeler(
            "PUT",
            &chemin(&abonnement, "/modules"),
            &p.admin,
            Some(saisie),
        )
        .await;
    assert_eq!(
        (statut, texte(&corps["code"])),
        (StatusCode::CONFLICT, "VERSION_CONFLICT")
    );

    // Sans session valide, la couche laisse le handler répondre 401.
    let (statut, _, _) = p
        .banc
        .appeler_brut("GET", "/api/v1/subscriptions/current", None, None, &[])
        .await;
    assert_eq!(statut, StatusCode::UNAUTHORIZED);
}
