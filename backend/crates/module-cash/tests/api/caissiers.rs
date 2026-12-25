//! Caissiers d'une caisse (US-13-01) : qui peut l'ouvrir.

use std::collections::BTreeSet;
use std::time::Duration;

use axum::http::StatusCode;
use kernel::TenantId;
use serde_json::{Value, json};
use socle::banc::Compte;
use uuid::Uuid;

use crate::commun::{CAISSES, SESSIONS, Scene, id, refuse};

const SESSIONS_OUVERTES: &str = "SELECT count(*) FROM cash_sessions WHERE tenant_id = $1";
const CAISSIERS: &str = "SELECT count(*) FROM cash_register_cashiers WHERE tenant_id = $1";

fn ids(comptes: &[&Compte]) -> Value {
    comptes.iter().map(|compte| json!(compte.user_id)).collect()
}

/// La caisse en dollars, telle que ce compte la voit.
async fn caisse_vue(scene: &Scene, compte: &Compte) -> Value {
    let (statut, liste) = scene.lire(CAISSES, compte).await;
    assert_eq!(statut, StatusCode::OK, "{liste}");
    let caisses = liste["items"].as_array().expect("caisses");
    let caisse = caisses.iter().find(|c| id(c) == scene.caisse_usd);
    caisse.expect("caisse en dollars").clone()
}

/// Enregistre la caisse en dollars ; `None` : la saisie ne dit rien des caissiers.
async fn enregistrer(
    scene: &Scene,
    auteur: &Compte,
    caissiers: Option<Value>,
) -> (StatusCode, Value) {
    let version = caisse_vue(scene, &scene.comptable).await["version"].clone();
    let mut corps = json!({ "name": "Guichet USD", "currency": "USD", "version": version });
    if let Some(caissiers) = caissiers {
        corps["cashier_ids"] = caissiers;
    }
    let chemin = format!("{CAISSES}/{}", scene.caisse_usd);
    scene
        .banc
        .appeler("PUT", &chemin, auteur, Some(corps))
        .await
}

async fn reserver(scene: &Scene, caissiers: &[&Compte]) -> Value {
    let (statut, caisse) = enregistrer(scene, &scene.comptable, Some(ids(caissiers))).await;
    assert_eq!(statut, StatusCode::OK, "{caisse}");
    caisse
}

async fn ouvrir(scene: &Scene, compte: &Compte) -> (StatusCode, Value) {
    let corps = json!({ "cash_register_id": scene.caisse_usd, "opening_balance_minor": 0 });
    scene
        .poster(&format!("{SESSIONS}/open"), compte, corps)
        .await
}

async fn cloturer(scene: &Scene, compte: &Compte, session: Uuid, compte_: i64) -> Value {
    let (statut, fermee) = scene
        .poster(
            &format!("{SESSIONS}/{session}/close"),
            compte,
            json!({ "closing_balance_minor": compte_ }),
        )
        .await;
    assert_eq!(statut, StatusCode::OK, "{fermee}");
    fermee
}

async fn suspendre(scene: &Scene, compte: &Compte) {
    sqlx::query("UPDATE tenant_memberships SET status = 'suspended' WHERE id = $1")
        .bind(compte.membership_id)
        .execute(&scene.banc.admin)
        .await
        .expect("suspension");
}

/// Compte dont le seul rôle, créé par l'école, permet d'encaisser.
async fn role_de_l_ecole(scene: &Scene, code: &str, actif: bool) -> Compte {
    let compte = scene.banc.compte_sans_role().await;
    sqlx::query(
        "WITH r AS (
             INSERT INTO custom_roles
                 (id, tenant_id, code, name, description, active, created_by, updated_by)
             VALUES (gen_random_uuid(), $1, $2, $2, 'Rôle de test', $3, $4, $4)
             RETURNING id, tenant_id),
         p AS (
             INSERT INTO custom_role_permissions (id, tenant_id, role_id, permission_code)
             SELECT gen_random_uuid(), tenant_id, id, 'payment.create' FROM r)
         INSERT INTO membership_role_assignments
             (id, tenant_id, membership_id, role_kind, custom_role_id, assigned_by)
         SELECT gen_random_uuid(), tenant_id, $5, 'custom', id, $4 FROM r",
    )
    .bind(scene.banc.tenant)
    .bind(code)
    .bind(actif)
    .bind(scene.banc.directeur.user_id)
    .bind(compte.membership_id)
    .execute(&scene.banc.admin)
    .await
    .expect("rôle de l'école");
    compte
}

#[tokio::test]
#[ignore = "PostgreSQL requis"]
async fn sans_caissier_choisi_toute_personne_qui_encaisse_ouvre_la_caisse() {
    let scene = Scene::nouvelle().await;
    let limite = scene.comptable_limite().await;
    let proprietaire = &scene.banc.directeur;
    for compte in [&scene.comptable, &scene.collegue, &limite, proprietaire] {
        let caisse = caisse_vue(&scene, compte).await;
        assert_eq!(
            (&caisse["cashiers"], &caisse["can_open"]),
            (&json!([]), &json!(true))
        );
        let (statut, session) = ouvrir(&scene, compte).await;
        assert_eq!(statut, StatusCode::CREATED, "{session}");
        cloturer(&scene, compte, id(&session), 0).await;
    }
    // La direction voit la caisse, mais n'encaisse pas.
    let direction = scene.banc.compte("DIRECTEUR").await;
    assert_eq!(caisse_vue(&scene, &direction).await["can_open"], false);
}

#[tokio::test]
#[ignore = "PostgreSQL requis"]
async fn une_caisse_reservee_ne_s_ouvre_que_par_ses_caissiers() {
    let scene = Scene::nouvelle().await;
    scene
        .banc
        .personne("Kalala", "Rachel", Some(scene.collegue.user_id))
        .await;
    let caisse = reserver(&scene, &[&scene.collegue]).await;
    assert_eq!(
        caisse["cashiers"],
        json!([{ "user_id": scene.collegue.user_id, "label": "Rachel Kalala" }])
    );
    // Ni l'autre comptable, ni même le propriétaire de l'école.
    for exclu in [&scene.comptable, &scene.banc.directeur] {
        assert_eq!(caisse_vue(&scene, exclu).await["can_open"], false);
        let refus = refuse(
            ouvrir(&scene, exclu).await,
            StatusCode::FORBIDDEN,
            "CASHIER_NOT_ALLOWED",
        );
        assert_eq!(
            refus["message"],
            "La caisse « Guichet USD » est réservée à d'autres caissiers. Pour l'ouvrir, \
             adressez-vous à la personne qui configure les caisses."
        );
    }
    assert_eq!(scene.compter(SESSIONS_OUVERTES).await, 0);
    assert_eq!(scene.banc.audits("cash_session.opened").await, 0);

    assert_eq!(caisse_vue(&scene, &scene.collegue).await["can_open"], true);
    let (statut, session) = ouvrir(&scene, &scene.collegue).await;
    assert_eq!(statut, StatusCode::CREATED, "{session}");
    // L'autre caisse n'a pas changé : le comptable l'ouvre toujours.
    scene.ouvrir(scene.caisse_cdf, 0).await;

    // Suspendu, son seul caissier reste inscrit : la caisse ne revient pas à tous.
    cloturer(&scene, &scene.collegue, id(&session), 0).await;
    suspendre(&scene, &scene.collegue).await;
    let vue = caisse_vue(&scene, &scene.comptable).await;
    assert_eq!(vue["cashiers"], caisse["cashiers"]);
    refuse(
        ouvrir(&scene, &scene.comptable).await,
        StatusCode::FORBIDDEN,
        "CASHIER_NOT_ALLOWED",
    );
    // La caisse se modifie encore, tant que la saisie ne dit rien de sa liste.
    let (statut, modifiee) = enregistrer(&scene, &scene.comptable, None).await;
    assert_eq!(statut, StatusCode::OK, "{modifiee}");
    assert_eq!(modifiee["cashiers"], caisse["cashiers"]);
}

#[tokio::test]
#[ignore = "PostgreSQL requis"]
async fn un_caissier_retire_termine_sa_session_puis_n_en_ouvre_plus() {
    let scene = Scene::nouvelle().await;
    reserver(&scene, &[&scene.comptable, &scene.collegue]).await;
    let session = scene.ouvrir(scene.caisse_usd, 0).await;
    let caisse = reserver(&scene, &[&scene.collegue]).await;
    assert_eq!(id(&caisse["open_session"]), session, "la session continue");
    assert_eq!(caisse["can_open"], false);

    // Il encaisse encore, puis clôture.
    scene.encaisser(scene.especes(1_000, "USD", &[])).await;
    let fermee = cloturer(&scene, &scene.comptable, session, 1_000).await;
    assert_eq!(fermee["cash_payments_minor"], 1_000);

    refuse(
        ouvrir(&scene, &scene.comptable).await,
        StatusCode::FORBIDDEN,
        "CASHIER_NOT_ALLOWED",
    );
    assert_eq!(scene.compter(SESSIONS_OUVERTES).await, 1);
    let (statut, session) = ouvrir(&scene, &scene.collegue).await;
    assert_eq!(statut, StatusCode::CREATED, "{session}");
}

#[tokio::test]
#[ignore = "PostgreSQL requis"]
async fn seule_une_personne_qui_encaisse_dans_l_ecole_devient_caissier() {
    let scene = Scene::nouvelle().await;
    let (_, etranger) = scene.banc.autre_etablissement().await;
    let suspendu = scene.banc.compte("COMPTABLE").await;
    suspendre(&scene, &suspendu).await;
    let enseignant = &scene.ecole.enseignant;
    let traces = scene.banc.audits("cash_register.saved").await;

    let refuser = async |compte: Value| -> String {
        let caissiers = json!([scene.comptable.user_id, compte]);
        let creation = json!({ "name": "Annexe", "currency": "USD", "cashier_ids": caissiers });
        let mut details = BTreeSet::new();
        for reponse in [
            scene.poster(CAISSES, &scene.comptable, creation).await,
            enregistrer(&scene, &scene.comptable, Some(caissiers)).await,
        ] {
            let refus = refuse(
                reponse,
                StatusCode::UNPROCESSABLE_ENTITY,
                "VALIDATION_ERROR",
            );
            details.insert(refus["details"].to_string());
        }
        assert_eq!(details.len(), 1, "création et modification refusent pareil");
        details.pop_first().expect("détail")
    };
    // Une personne de l'école est nommée : on sait qui retirer.
    assert_eq!(
        refuser(json!(enseignant.user_id)).await,
        json!([
            "cashier_ids : retirez Grâce Kalala : seule une personne qui encaisse peut être caissier."
        ])
        .to_string()
    );
    assert!(
        refuser(json!(suspendu.user_id))
            .await
            .contains("cashier_ids : retirez ")
    );
    // Un compte d'une autre école se refuse comme un compte qui n'existe pas.
    let inconnu = refuser(json!(Uuid::now_v7())).await;
    assert_eq!(refuser(json!(etranger.user_id)).await, inconnu);
    assert_eq!(
        inconnu,
        json!(["cashier_ids : choisissez des personnes qui encaissent dans cette école."])
            .to_string()
    );

    assert_eq!(scene.compter(CAISSIERS).await, 0);
    assert_eq!(
        scene
            .compter("SELECT count(*) FROM cash_registers WHERE tenant_id = $1 AND version = 1")
            .await,
        2,
        "aucune caisse créée ni modifiée"
    );
    assert_eq!(scene.banc.audits("cash_register.saved").await, traces);
}

#[tokio::test]
#[ignore = "PostgreSQL requis"]
async fn les_personnes_proposees_sont_celles_qui_encaissent() {
    let scene = Scene::nouvelle().await;
    let chemin = format!("{CAISSES}/cashiers");
    let limite = scene.comptable_limite().await;
    let caissier = role_de_l_ecole(&scene, "CAISSIER", true).await;
    role_de_l_ecole(&scene, "ANCIEN_CAISSIER", false).await;
    let suspendu = scene.banc.compte("COMPTABLE").await;
    suspendre(&scene, &suspendu).await;
    let direction = scene.banc.compte("DIRECTEUR").await;
    scene.banc.autre_etablissement().await;

    let (statut, liste) = scene.lire(&chemin, &scene.comptable).await;
    assert_eq!(statut, StatusCode::OK, "{liste}");
    let proposees = liste["items"].as_array().expect("personnes");
    let lus: BTreeSet<Uuid> = proposees
        .iter()
        .filter_map(|personne| personne["user_id"].as_str()?.parse().ok())
        .collect();
    let attendus: BTreeSet<Uuid> = [
        &scene.comptable,
        &scene.collegue,
        &scene.banc.directeur,
        &limite,
        &caissier,
    ]
    .iter()
    .map(|compte| compte.user_id)
    .collect();
    assert_eq!(lus, attendus);
    assert_eq!(proposees.len(), attendus.len(), "personne en double");

    // Chacune peut être choisie, puis ouvrir la caisse.
    reserver(&scene, &[&limite, &caissier]).await;
    for compte in [&limite, &caissier] {
        let (statut, session) = ouvrir(&scene, compte).await;
        assert_eq!(statut, StatusCode::CREATED, "{session}");
        cloturer(&scene, compte, id(&session), 0).await;
    }
    // Configurer les caisses est réservé à un rôle qui vaut pour toute l'école.
    for compte in [&limite, &caissier, &direction, &scene.ecole.enseignant] {
        refuse(
            scene.lire(&chemin, compte).await,
            StatusCode::FORBIDDEN,
            "FORBIDDEN",
        );
    }
}

#[tokio::test]
#[ignore = "PostgreSQL requis"]
async fn l_audit_garde_les_caissiers_avant_et_apres() {
    let scene = Scene::nouvelle().await;
    reserver(&scene, &[&scene.comptable]).await;
    reserver(&scene, &[&scene.collegue]).await;
    // Une saisie qui n'en dit rien ne change pas la liste.
    let (statut, caisse) = enregistrer(&scene, &scene.comptable, None).await;
    assert_eq!(statut, StatusCode::OK, "{caisse}");
    reserver(&scene, &[]).await;
    let (_, creee) = scene
        .poster(
            CAISSES,
            &scene.comptable,
            json!({
                "name": "Annexe", "currency": "USD",
                "cashier_ids": [scene.collegue.user_id, scene.collegue.user_id],
            }),
        )
        .await;

    let traces: Vec<(Option<Value>, Value, Uuid)> = sqlx::query_as(
        "SELECT before_data -> 'cashiers', after_data -> 'cashiers', resource_id FROM audit_events
          WHERE tenant_id = $1 AND action = 'cash_register.saved' ORDER BY created_at, id",
    )
    .bind(scene.banc.tenant)
    .fetch_all(&scene.banc.admin)
    .await
    .expect("audit");
    let (vide, lui, elle) = (json!([]), ids(&[&scene.comptable]), ids(&[&scene.collegue]));
    let de = |caisse: Uuid| -> Vec<(Option<Value>, Value)> {
        traces
            .iter()
            .filter(|(_, _, ressource)| *ressource == caisse)
            .map(|(avant, apres, _)| (avant.clone(), apres.clone()))
            .collect()
    };
    assert_eq!(
        de(scene.caisse_usd),
        [
            (None, vide.clone()),
            (Some(vide.clone()), lui.clone()),
            (Some(lui), elle.clone()),
            (Some(elle.clone()), elle.clone()),
            (Some(elle.clone()), vide),
        ]
    );
    assert_eq!(de(id(&creee)), [(None, elle)], "un caissier cité deux fois");
}

#[tokio::test]
#[ignore = "PostgreSQL requis"]
async fn une_autre_ecole_ne_voit_ni_ne_change_les_caissiers() {
    let scene = Scene::nouvelle().await;
    reserver(&scene, &[&scene.comptable]).await;
    let (autre, intrus) = scene.banc.autre_etablissement().await;
    refuse(
        scene
            .banc
            .appeler(
                "PUT",
                &format!("{CAISSES}/{}", scene.caisse_usd),
                &intrus,
                Some(json!({
                    "name": "Prise", "currency": "USD", "version": 2, "cashier_ids": [],
                })),
            )
            .await,
        StatusCode::NOT_FOUND,
        "NOT_FOUND",
    );
    let (statut, proposees) = scene.lire(&format!("{CAISSES}/cashiers"), &intrus).await;
    assert_eq!(statut, StatusCode::OK, "{proposees}");
    assert_eq!(
        proposees["items"],
        json!([{ "user_id": intrus.user_id, "label": intrus.email }])
    );

    // Sous le rôle de l'API, ces lignes n'existent pas pour elle.
    let mut tx = scene
        .banc
        .etat
        .tenant_db
        .begin(TenantId::from_uuid(autre), None)
        .await
        .expect("transaction");
    let visibles: i64 = sqlx::query_scalar("SELECT count(*) FROM cash_register_cashiers")
        .fetch_one(&mut *tx)
        .await
        .expect("lecture");
    let effacees = sqlx::query("DELETE FROM cash_register_cashiers")
        .execute(&mut *tx)
        .await
        .expect("suppression")
        .rows_affected();
    assert_eq!((visibles, effacees), (0, 0));
    tx.commit().await.expect("fin");
    assert_eq!(scene.compter(CAISSIERS).await, 1);

    // La base elle-même refuse le membre d'une autre école.
    let erreur = sqlx::query(
        "INSERT INTO cash_register_cashiers (id, tenant_id, cash_register_id, membership_id)
         VALUES (gen_random_uuid(), $1, $2, $3)",
    )
    .bind(scene.banc.tenant)
    .bind(scene.caisse_usd)
    .bind(intrus.membership_id)
    .execute(&scene.banc.admin)
    .await
    .expect_err("membre d'une autre école");
    assert!(
        erreur
            .as_database_error()
            .is_some_and(|bd| bd.is_foreign_key_violation())
    );
}

#[tokio::test]
#[ignore = "PostgreSQL requis"]
async fn une_ouverture_attend_le_changement_de_caissiers_en_cours() {
    let scene = Scene::nouvelle().await;
    let mut changement = scene.banc.admin.begin().await.expect("transaction");
    for sql in [
        "SELECT 1 FROM cash_registers WHERE tenant_id = $1 AND id = $2 AND $3::uuid IS NOT NULL
         FOR UPDATE",
        "INSERT INTO cash_register_cashiers (id, tenant_id, cash_register_id, membership_id)
         VALUES (gen_random_uuid(), $1, $2, $3)",
    ] {
        sqlx::query(sql)
            .bind(scene.banc.tenant)
            .bind(scene.caisse_usd)
            .bind(scene.collegue.membership_id)
            .execute(&mut *changement)
            .await
            .expect("changement");
    }
    let valider = async {
        for _ in 0..100 {
            let en_attente: bool = sqlx::query_scalar(
                "SELECT EXISTS (SELECT 1 FROM pg_stat_activity
                   WHERE datname = current_database() AND wait_event_type = 'Lock'
                     AND query LIKE '%FROM cash_registers%FOR SHARE%')",
            )
            .fetch_one(&scene.banc.admin)
            .await
            .expect("attente");
            if en_attente {
                break;
            }
            tokio::time::sleep(Duration::from_millis(20)).await;
        }
        changement.commit().await.expect("validation");
    };
    let (reponse, ()) = tokio::join!(ouvrir(&scene, &scene.comptable), valider);
    refuse(reponse, StatusCode::FORBIDDEN, "CASHIER_NOT_ALLOWED");
    assert_eq!(scene.compter(SESSIONS_OUVERTES).await, 0);
}
