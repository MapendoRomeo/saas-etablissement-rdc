//! Double clic, rejeu réseau et opérations simultanées (contrats § 6, point 7).

use axum::http::StatusCode;
use serde_json::{Value, json};

use crate::commun::{CAISSES, PAIEMENTS, REMBOURSEMENTS, SESSIONS, Scene, id, refuse};

#[tokio::test]
#[ignore = "PostgreSQL requis"]
async fn deux_requetes_simultanees_de_meme_cle_ne_font_qu_un_paiement() {
    let scene = Scene::ouverte().await;
    let facture = scene.facture(0, "USD", 10_000).await;
    let corps = scene.especes(4_000, "USD", &[(facture, 4_000)]);
    let cle = "double-clic-0001";
    let (a, b) = tokio::join!(
        scene.poster_avec(PAIEMENTS, &scene.comptable, corps.clone(), cle),
        scene.poster_avec(PAIEMENTS, &scene.comptable, corps.clone(), cle),
    );
    assert_eq!(
        (a.0, b.0),
        (StatusCode::CREATED, StatusCode::CREATED),
        "{} {}",
        a.1,
        b.1
    );
    assert_eq!(a.1["id"], b.1["id"], "même paiement rejoué");

    // Rejeu réseau plus tard : même réponse, en-tête explicite, aucun doublon.
    let (statut, entetes, _) = scene
        .banc
        .appeler_brut(
            "POST",
            PAIEMENTS,
            Some(&scene.comptable),
            Some(corps),
            &[("Idempotency-Key", cle)],
        )
        .await;
    assert_eq!(statut, StatusCode::CREATED);
    assert_eq!(entetes["idempotency-replayed"], "true");
    assert_eq!(
        scene
            .compter("SELECT count(*) FROM payments WHERE tenant_id = $1")
            .await,
        1
    );
    assert_eq!(
        scene
            .compter("SELECT count(*) FROM receipts WHERE tenant_id = $1")
            .await,
        1
    );
    assert_eq!(scene.etat_facture(facture).await.0, 4_000);
    assert_eq!(scene.banc.audits("payment.recorded").await, 1);

    // Même clé, autre montant : refus, jamais un second paiement.
    refuse(
        scene
            .poster_avec(
                PAIEMENTS,
                &scene.comptable,
                scene.especes(5_000, "USD", &[(facture, 5_000)]),
                cle,
            )
            .await,
        StatusCode::CONFLICT,
        "IDEMPOTENCY_KEY_REUSED",
    );
}

#[tokio::test]
#[ignore = "PostgreSQL requis"]
async fn une_cle_refusee_reste_utilisable_apres_correction() {
    let scene = Scene::ouverte().await;
    let facture = scene.facture(0, "USD", 1_000).await;
    let cle = "correction-0001";
    let trop = scene.especes(2_000, "USD", &[(facture, 2_000)]);
    let (statut, _) = scene
        .poster_avec(PAIEMENTS, &scene.comptable, trop, cle)
        .await;
    assert_eq!(statut, StatusCode::CONFLICT);
    let (statut, _) = scene
        .poster_avec(
            PAIEMENTS,
            &scene.comptable,
            scene.especes(1_000, "USD", &[(facture, 1_000)]),
            cle,
        )
        .await;
    assert_eq!(statut, StatusCode::CREATED);
}

#[tokio::test]
#[ignore = "PostgreSQL requis"]
async fn deux_guichets_ne_depassent_jamais_le_solde_d_une_facture() {
    let scene = Scene::ouverte().await;
    for _ in 0..5 {
        let facture = scene.facture(0, "USD", 10_000).await;
        let payer = |montant| scene.especes(montant, "USD", &[(facture, montant)]);
        let (a, b, c) = tokio::join!(
            scene.poster_cle(PAIEMENTS, &scene.comptable, payer(10_000)),
            scene.poster_cle(PAIEMENTS, &scene.collegue, payer(10_000)),
            scene.poster_cle(PAIEMENTS, &scene.collegue, payer(6_000)),
        );
        let resultats = [a, b, c];
        let reussis = resultats
            .iter()
            .filter(|r| r.0 == StatusCode::CREATED)
            .count();
        assert_eq!(reussis, 1, "{resultats:?}");
        for (statut, corps) in &resultats {
            if *statut != StatusCode::CREATED {
                assert_eq!(corps["code"], "ALLOCATION_EXCEEDS_BALANCE", "{corps}");
            }
        }
        assert!(scene.etat_facture(facture).await.1 >= 0);
    }
    scene.verifier_equilibre().await;
}

#[tokio::test]
#[ignore = "PostgreSQL requis"]
async fn une_reference_saisie_a_deux_guichets_n_est_encaissee_qu_une_fois() {
    let scene = Scene::ouverte().await;
    for tour in 0..5 {
        // Sans facture affectée : aucune facture commune ne fait attendre l'un
        // des deux guichets.
        let mut mobile = scene.especes(1_000, "USD", &[]);
        mobile["payment_method_id"] = json!(scene.mobile);
        mobile["cash_register_id"] = json!(null);
        mobile["reference"] = json!(format!("MP261224.1830.A0{tour}"));
        let (a, b) = tokio::join!(
            scene.poster_cle(PAIEMENTS, &scene.comptable, mobile.clone()),
            scene.poster_cle(PAIEMENTS, &scene.collegue, mobile.clone()),
        );
        let (cree, refuse_) = if a.0 == StatusCode::CREATED {
            (a, b)
        } else {
            (b, a)
        };
        assert_eq!(cree.0, StatusCode::CREATED, "{}", cree.1);
        refuse(refuse_, StatusCode::CONFLICT, "REFERENCE_ALREADY_USED");
    }
}

#[tokio::test]
#[ignore = "PostgreSQL requis"]
async fn une_caisse_en_cours_d_ouverture_ne_se_desactive_pas() {
    let scene = Scene::nouvelle().await;
    // L'ouverture a réservé la caisse et créé sa session, sans avoir validé.
    let mut ouverture = scene.banc.admin.begin().await.expect("transaction");
    let processus: i32 = sqlx::query_scalar(
        "SELECT pg_backend_pid() FROM cash_registers WHERE tenant_id = $1 AND id = $2 FOR SHARE",
    )
    .bind(scene.banc.tenant)
    .bind(scene.caisse_usd)
    .fetch_one(&mut *ouverture)
    .await
    .expect("réservation");
    sqlx::query(
        "INSERT INTO cash_sessions
             (id, tenant_id, cash_register_id, cashier_user_id, opening_balance_minor)
         VALUES (gen_random_uuid(), $1, $2, $3, 0)",
    )
    .bind(scene.banc.tenant)
    .bind(scene.caisse_usd)
    .bind(scene.collegue.user_id)
    .execute(&mut *ouverture)
    .await
    .expect("session");
    let chemin = format!("{CAISSES}/{}", scene.caisse_usd);
    let desactivation = scene.banc.appeler(
        "PUT",
        &chemin,
        &scene.comptable,
        Some(json!({ "name": "Guichet USD", "currency": "USD", "active": false, "version": 1 })),
    );
    let validation = async {
        for _ in 0..200 {
            let attendue: bool = sqlx::query_scalar(
                "SELECT EXISTS (SELECT 1 FROM pg_stat_activity
                                 WHERE $1 = ANY(pg_blocking_pids(pid)))",
            )
            .bind(processus)
            .fetch_one(&scene.banc.admin)
            .await
            .expect("attente");
            if attendue {
                break;
            }
            tokio::time::sleep(std::time::Duration::from_millis(50)).await;
        }
        ouverture.commit().await.expect("ouverture");
    };
    let (reponse, ()) = tokio::join!(desactivation, validation);
    refuse(reponse, StatusCode::CONFLICT, "CASH_SESSION_OPEN");
}

#[tokio::test]
#[ignore = "PostgreSQL requis"]
async fn des_paiements_croises_ne_se_bloquent_pas() {
    let scene = Scene::ouverte().await;
    let taux = scene.taux("2500").await;
    let (a, b) = (
        scene.facture(0, "USD", 1_000_000).await,
        scene.facture(0, "USD", 1_000_000).await,
    );
    let croise = |montant: i64, parts: &[(uuid::Uuid, i64)]| -> Value {
        let mut corps = scene.especes(montant, "CDF", parts);
        corps["exchange_rate_id"] = json!(taux);
        corps
    };
    for _ in 0..6 {
        let (un, deux, trois) = tokio::join!(
            scene.poster_cle(
                PAIEMENTS,
                &scene.comptable,
                croise(50_000, &[(a, 1_000), (b, 1_000)])
            ),
            scene.poster_cle(
                PAIEMENTS,
                &scene.collegue,
                croise(50_000, &[(b, 1_000), (a, 1_000)])
            ),
            scene.poster_cle(
                PAIEMENTS,
                &scene.collegue,
                scene.especes(2_000, "USD", &[(b, 1_500), (a, 500)]),
            ),
        );
        for (statut, corps) in [un, deux, trois] {
            assert_eq!(statut, StatusCode::CREATED, "{corps}");
        }
    }
    assert_eq!(scene.etat_facture(a).await.0, 6 * (1_000 + 1_000 + 500));
    assert_eq!(scene.etat_facture(b).await.0, 6 * (1_000 + 1_000 + 1_500));
    scene.verifier_equilibre().await;
    let (numeros, distincts): (i64, i64) = sqlx::query_as(
        "SELECT max(right(number, 5)::bigint), count(DISTINCT number) FROM receipts WHERE tenant_id = $1",
    )
    .bind(scene.banc.tenant)
    .fetch_one(&scene.banc.admin)
    .await
    .expect("numéros");
    assert_eq!(
        (numeros, distincts),
        (18, 18),
        "numérotation continue et sans doublon"
    );
}

#[tokio::test]
#[ignore = "PostgreSQL requis"]
async fn une_cloture_simultanee_compte_ou_refuse_le_paiement_mais_ne_l_oublie_pas() {
    let scene = Scene::nouvelle().await;
    for _ in 0..5 {
        let session = scene.ouvrir(scene.caisse_usd, 0).await;
        let facture = scene.facture(0, "USD", 1_000).await;
        let chemin = format!("{SESSIONS}/{session}/close");
        let (paiement, cloture) = tokio::join!(
            scene.poster_cle(
                PAIEMENTS,
                &scene.comptable,
                scene.especes(1_000, "USD", &[(facture, 1_000)]),
            ),
            scene.poster(
                &chemin,
                &scene.collegue,
                json!({ "closing_balance_minor": 0, "notes": "Clôture pendant un encaissement" }),
            ),
        );
        assert_eq!(cloture.0, StatusCode::OK, "{}", cloture.1);
        let attendu = if paiement.0 == StatusCode::CREATED {
            1_000
        } else {
            0
        };
        assert_eq!(
            cloture.1["expected_balance_minor"], attendu,
            "{}",
            paiement.1
        );
    }
}

#[tokio::test]
#[ignore = "PostgreSQL requis"]
async fn des_remboursements_simultanes_restent_plafonnes_au_paiement() {
    let scene = Scene::ouverte().await;
    let facture = scene.facture(0, "USD", 10_000).await;
    let paiement = scene
        .encaisser(scene.especes(10_000, "USD", &[(facture, 10_000)]))
        .await;
    let demande = |montant: i64| json!({ "payment_id": id(&paiement), "amount_minor": montant, "reason": "Départ de l'élève" });
    let (a, b) = tokio::join!(
        scene.poster_cle(REMBOURSEMENTS, &scene.comptable, demande(7_000)),
        scene.poster_cle(REMBOURSEMENTS, &scene.comptable, demande(7_000)),
    );
    let mut statuts = [a.0, b.0];
    statuts.sort();
    assert_eq!(
        statuts,
        [StatusCode::CREATED, StatusCode::UNPROCESSABLE_ENTITY],
        "{} {}",
        a.1,
        b.1
    );

    let accorde = if a.0 == StatusCode::CREATED { a.1 } else { b.1 };
    let chemin = format!("{REMBOURSEMENTS}/{}", id(&accorde));
    let (statut, _) = scene
        .poster(&format!("{chemin}/approve"), &scene.collegue, json!({}))
        .await;
    assert_eq!(statut, StatusCode::OK);
    let versement =
        json!({ "payment_method_id": scene.especes, "cash_register_id": scene.caisse_usd });
    let payer = format!("{chemin}/pay");
    let (a, b) = tokio::join!(
        scene.poster_cle(&payer, &scene.comptable, versement.clone()),
        scene.poster_cle(&payer, &scene.collegue, versement.clone()),
    );
    let mut statuts = [a.0, b.0];
    statuts.sort();
    assert_eq!(
        statuts,
        [StatusCode::OK, StatusCode::CONFLICT],
        "{} {}",
        a.1,
        b.1
    );
    assert_eq!(scene.etat_facture(facture).await.0, 3_000);
    scene.verifier_equilibre().await;
}
