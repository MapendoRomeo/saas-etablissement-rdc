//! Remboursements (US-13-08) et confirmation renforcée.

use axum::http::StatusCode;
use serde_json::{Value, json};
use socle::banc::{Compte, textes_du_pdf};
use uuid::Uuid;

use crate::commun::{PAIEMENTS, REMBOURSEMENTS, SESSIONS, Scene, id, refuse};

/// Demande par le comptable, approuve par le collègue.
async fn approuve(scene: &Scene, paiement: &Value, montant: i64) -> String {
    let (statut, demande) = scene
        .poster_cle(
            REMBOURSEMENTS,
            &scene.comptable,
            json!({ "payment_id": id(paiement), "amount_minor": montant, "reason": "Départ de l'élève" }),
        )
        .await;
    assert_eq!(statut, StatusCode::CREATED, "{demande}");
    let chemin = format!("{REMBOURSEMENTS}/{}", id(&demande));
    let (statut, corps) = scene
        .poster(&format!("{chemin}/approve"), &scene.collegue, json!({}))
        .await;
    assert_eq!(statut, StatusCode::OK, "{corps}");
    chemin
}

#[tokio::test]
#[ignore = "PostgreSQL requis"]
async fn un_remboursement_se_demande_s_approuve_par_un_autre_puis_se_verse() {
    let scene = Scene::ouverte().await;
    let facture = scene.facture(0, "USD", 8_000).await;
    let paiement = scene
        .encaisser(scene.especes(10_000, "USD", &[(facture, 8_000)]))
        .await;
    let demande = |montant: i64| json!({ "payment_id": id(&paiement), "amount_minor": montant, "reason": "Départ de l'élève" });
    let refus = refuse(
        scene
            .poster_cle(REMBOURSEMENTS, &scene.comptable, demande(10_001))
            .await,
        StatusCode::UNPROCESSABLE_ENTITY,
        "REFUND_EXCEEDS_PAYMENT",
    );
    assert_eq!(refus["data"]["refundable_minor"], 10_000);
    let (_, remboursement) = scene
        .poster_cle(REMBOURSEMENTS, &scene.comptable, demande(5_000))
        .await;
    assert!(
        remboursement["number"]
            .as_str()
            .expect("numéro")
            .starts_with("RMB-")
    );
    let chemin = format!("{REMBOURSEMENTS}/{}", id(&remboursement));
    let versement =
        json!({ "payment_method_id": scene.especes, "cash_register_id": scene.caisse_usd });
    let (statut, fiche) = scene.lire(&chemin, &scene.collegue).await;
    assert_eq!(statut, StatusCode::OK, "{fiche}");
    assert_eq!(
        (&fiche["number"], &fiche["amount_minor"]),
        (&remboursement["number"], &json!(5_000))
    );
    refuse(
        scene
            .poster_cle(
                &format!("{chemin}/pay"),
                &scene.comptable,
                versement.clone(),
            )
            .await,
        StatusCode::CONFLICT,
        "REFUND_NOT_APPROVED",
    );
    refuse(
        scene
            .poster(&format!("{chemin}/approve"), &scene.comptable, json!({}))
            .await,
        StatusCode::CONFLICT,
        "SEPARATION_OF_DUTIES",
    );
    // Le collègue est prévenu, le demandeur non.
    let prevenus: Vec<Uuid> = sqlx::query_scalar(
        "SELECT recipient_user_id FROM notifications
         WHERE tenant_id = $1 AND notification_type = 'refund.requested'",
    )
    .bind(scene.banc.tenant)
    .fetch_all(&scene.banc.admin)
    .await
    .expect("notifications");
    assert!(
        prevenus.contains(&scene.collegue.user_id) && !prevenus.contains(&scene.comptable.user_id)
    );
    // Tant qu'il est demandé, le paiement ne s'annule plus.
    refuse(
        scene
            .poster(
                &format!("{PAIEMENTS}/{}/reverse", id(&paiement)),
                &scene.comptable,
                json!({ "reason": "Erreur de saisie" }),
            )
            .await,
        StatusCode::CONFLICT,
        "PAYMENT_HAS_REFUNDS",
    );
    let (statut, _) = scene
        .poster(&format!("{chemin}/approve"), &scene.collegue, json!({}))
        .await;
    assert_eq!(statut, StatusCode::OK);
    let (statut, verse) = scene
        .poster_avec(
            &format!("{chemin}/pay"),
            &scene.comptable,
            versement.clone(),
            "versement-0001",
        )
        .await;
    assert_eq!(statut, StatusCode::OK, "{verse}");
    assert_eq!(
        (&verse["status"], &verse["cash_register"]["name"]),
        (&json!("paid"), &json!("Guichet USD"))
    );
    // 2 000 repris sur le crédit, 3 000 rendus à la dette de la facture.
    assert_eq!(
        scene.etat_facture(facture).await,
        (5_000, 3_000, "partially_paid".into())
    );
    let (_, relu) = scene
        .lire(&format!("{PAIEMENTS}/{}", id(&paiement)), &scene.comptable)
        .await;
    assert_eq!(relu["credit"]["status"], "refunded");
    assert_eq!(
        (&relu["refunded_minor"], &relu["refundable_minor"]),
        (&json!(5_000), &json!(5_000))
    );
    let (_, courantes) = scene
        .lire(
            &format!("{SESSIONS}/current?cash_register_id={}", scene.caisse_usd),
            &scene.comptable,
        )
        .await;
    assert_eq!(courantes["items"][0]["cash_refunds_minor"], 5_000);
    assert_eq!(courantes["items"][0]["expected_balance_minor"], 5_000);

    let (statut, rejoue) = scene
        .poster_avec(
            &format!("{chemin}/pay"),
            &scene.comptable,
            versement,
            "versement-0001",
        )
        .await;
    assert_eq!((statut, &rejoue["id"]), (StatusCode::OK, &verse["id"]));
    scene.verifier_equilibre().await;
    for action in ["refund.requested", "refund.approved", "refund.paid"] {
        assert_eq!(scene.banc.audits(action).await, 1, "{action}");
    }
}

#[tokio::test]
#[ignore = "PostgreSQL requis"]
async fn les_remboursements_gardent_le_taux_d_origine_et_se_totalisent_exactement() {
    let scene = Scene::ouverte().await;
    let taux = scene.taux("2847.55").await;
    let facture = scene.facture(0, "USD", 10_000).await;
    let mut corps = scene.especes(100_000, "CDF", &[(facture, 3_512)]);
    corps["exchange_rate_id"] = json!(taux);
    let paiement = scene.encaisser(corps).await;
    // Le taux du jour change : il n'intervient pas.
    scene.taux("3100").await;
    for montant in [33_333, 33_333, 33_334] {
        let chemin = approuve(&scene, &paiement, montant).await;
        let (statut, corps) = scene
            .poster_cle(
                &format!("{chemin}/pay"),
                &scene.comptable,
                json!({ "payment_method_id": scene.especes, "cash_register_id": scene.caisse_cdf }),
            )
            .await;
        assert_eq!(statut, StatusCode::OK, "{corps}");
        scene.verifier_equilibre().await;
    }
    assert_eq!(
        scene.etat_facture(facture).await,
        (0, 10_000, "issued".into())
    );
    let (total, equivalent, taux_distincts): (i64, i64, i64) = sqlx::query_as(
        "SELECT sum(amount_minor)::bigint, sum(base_amount_minor)::bigint,
                count(DISTINCT exchange_rate_id)
         FROM refunds WHERE tenant_id = $1 AND status = 'paid'",
    )
    .bind(scene.banc.tenant)
    .fetch_one(&scene.banc.admin)
    .await
    .expect("totaux");
    assert_eq!((total, equivalent, taux_distincts), (100_000, 3_512, 1));
    let origine: Uuid =
        sqlx::query_scalar("SELECT DISTINCT exchange_rate_id FROM refunds WHERE tenant_id = $1")
            .bind(scene.banc.tenant)
            .fetch_one(&scene.banc.admin)
            .await
            .expect("taux");
    assert_eq!(origine, taux);
    refuse(
        scene
            .poster_cle(
                REMBOURSEMENTS,
                &scene.comptable,
                json!({ "payment_id": id(&paiement), "amount_minor": 1, "reason": "Un franc de plus" }),
            )
            .await,
        StatusCode::UNPROCESSABLE_ENTITY,
        "REFUND_EXCEEDS_PAYMENT",
    );
}

#[tokio::test]
#[ignore = "PostgreSQL requis"]
async fn un_refus_motive_rend_le_montant_a_nouveau_remboursable() {
    let scene = Scene::ouverte().await;
    let facture = scene.facture(0, "USD", 5_000).await;
    let paiement = scene
        .encaisser(scene.especes(5_000, "USD", &[(facture, 5_000)]))
        .await;
    let chemin = approuve(&scene, &paiement, 5_000).await;
    refuse(
        scene
            .poster(
                &format!("{chemin}/reject"),
                &scene.collegue,
                json!({ "note": "" }),
            )
            .await,
        StatusCode::UNPROCESSABLE_ENTITY,
        "VALIDATION_ERROR",
    );
    let (statut, refusee) = scene
        .poster(
            &format!("{chemin}/reject"),
            &scene.collegue,
            json!({ "note": "La famille a finalement renoncé" }),
        )
        .await;
    assert_eq!(
        (statut, &refusee["status"]),
        (StatusCode::OK, &json!("rejected"))
    );
    refuse(
        scene
            .poster_cle(
                &format!("{chemin}/pay"),
                &scene.comptable,
                json!({ "payment_method_id": scene.especes, "cash_register_id": scene.caisse_usd }),
            )
            .await,
        StatusCode::CONFLICT,
        "REFUND_NOT_APPROVED",
    );
    let (_, relu) = scene
        .lire(&format!("{PAIEMENTS}/{}", id(&paiement)), &scene.comptable)
        .await;
    assert_eq!(relu["refundable_minor"], 5_000);
    let (_, liste) = scene
        .lire(
            &format!("{REMBOURSEMENTS}?status=rejected"),
            &scene.comptable,
        )
        .await;
    assert_eq!(liste["total"], 1);
    assert_eq!(scene.banc.audits("refund.rejected").await, 1);
}

#[tokio::test]
#[ignore = "PostgreSQL requis"]
async fn une_caisse_vide_ne_rembourse_pas() {
    let scene = Scene::ouverte().await;
    let facture = scene.facture(0, "USD", 5_000).await;
    let mut corps = scene.especes(5_000, "USD", &[(facture, 5_000)]);
    corps["payment_method_id"] = json!(scene.mobile);
    corps["cash_register_id"] = json!(null);
    corps["reference"] = json!("MP-778899");
    let paiement = scene.encaisser(corps).await;
    let chemin = approuve(&scene, &paiement, 5_000).await;
    let refus = refuse(
        scene
            .poster_cle(
                &format!("{chemin}/pay"),
                &scene.comptable,
                json!({ "payment_method_id": scene.especes, "cash_register_id": scene.caisse_usd }),
            )
            .await,
        StatusCode::UNPROCESSABLE_ENTITY,
        "CASH_BALANCE_INSUFFICIENT",
    );
    assert_eq!(refus["data"]["available_minor"], 0);
    // Le même remboursement passe par mobile money, avec sa référence.
    let (statut, verse) = scene
        .poster_cle(
            &format!("{chemin}/pay"),
            &scene.comptable,
            json!({ "payment_method_id": scene.mobile, "reference": "MP-RET-01" }),
        )
        .await;
    assert_eq!(
        (statut, &verse["reference"]),
        (StatusCode::OK, &json!("MP-RET-01"))
    );
}

async fn choisir_mot_de_passe(scene: &Scene, compte: &Compte, mot_de_passe: &str) {
    let hachage = iam::hash_password(mot_de_passe).expect("hachage");
    sqlx::query("UPDATE users SET password_hash = $2 WHERE id = $1")
        .bind(compte.user_id)
        .bind(hachage)
        .execute(&scene.banc.admin)
        .await
        .expect("mot de passe");
}

#[tokio::test]
#[ignore = "PostgreSQL requis"]
async fn annuler_et_rembourser_demandent_a_chacun_de_confirmer_son_identite() {
    let scene = Scene::ouverte().await;
    let mot_de_passe = format!("Banc-{}", Uuid::now_v7().simple());
    let facture = scene.facture(0, "USD", 9_000).await;
    let a_annuler = scene
        .encaisser(scene.especes(3_000, "USD", &[(facture, 3_000)]))
        .await;
    let a_rembourser = scene
        .encaisser(scene.especes(6_000, "USD", &[(facture, 6_000)]))
        .await;
    let (_, demande) = scene
        .poster_cle(
            REMBOURSEMENTS,
            &scene.comptable,
            json!({ "payment_id": id(&a_rembourser), "amount_minor": 6_000, "reason": "Départ de l'élève" }),
        )
        .await;
    choisir_mot_de_passe(&scene, &scene.collegue, &mot_de_passe).await;

    let annuler = format!("{PAIEMENTS}/{}/reverse", id(&a_annuler));
    let approuver = format!("{REMBOURSEMENTS}/{}/approve", id(&demande));
    let motif = json!({ "reason": "Erreur de saisie" });
    for (chemin, corps) in [(&annuler, &motif), (&approuver, &json!({}))] {
        refuse(
            scene
                .banc
                .appeler("POST", chemin, &scene.collegue, Some(corps.clone()))
                .await,
            StatusCode::UNAUTHORIZED,
            "STEP_UP_REQUIRED",
        );
    }
    assert_eq!(scene.etat_facture(facture).await.0, 9_000, "rien n'a bougé");

    let (statut, confirmation) = scene
        .poster(
            "/api/v1/auth/step-up",
            &scene.collegue,
            json!({ "password": mot_de_passe, "action": "payment.reverse" }),
        )
        .await;
    assert_eq!(statut, StatusCode::OK, "{confirmation}");
    let jeton = confirmation["step_up_token"].as_str().expect("jeton");
    for (chemin, corps) in [(&annuler, &motif), (&approuver, &json!({}))] {
        let (statut, reponse) = scene
            .banc
            .appeler_avec(
                "POST",
                chemin,
                &scene.collegue,
                Some(corps.clone()),
                &[("X-Step-Up-Token", jeton)],
            )
            .await;
        assert_eq!(statut, StatusCode::OK, "{reponse}");
    }
    // Le jeton d'un autre compte ne sert à rien.
    let payer = format!("{REMBOURSEMENTS}/{}/pay", id(&demande));
    let (statut, corps) = scene
        .banc
        .appeler_avec(
            "POST",
            &payer,
            &scene.comptable,
            Some(
                json!({ "payment_method_id": scene.especes, "cash_register_id": scene.caisse_usd }),
            ),
            &[
                ("X-Step-Up-Token", jeton),
                ("Idempotency-Key", "jeton-etranger"),
            ],
        )
        .await;
    assert_eq!(
        (statut, &corps["code"]),
        (StatusCode::UNAUTHORIZED, &json!("STEP_UP_REQUIRED"))
    );
}

/// PDF du reçu de ce remboursement, tel que `compte` l'ouvre.
async fn recu(scene: &Scene, chemin: &str, compte: &Compte) -> (StatusCode, Vec<u8>) {
    let (statut, _, octets) = scene
        .banc
        .appeler_brut("GET", &format!("{chemin}/pdf"), Some(compte), None, &[])
        .await;
    (statut, octets)
}

#[tokio::test]
#[ignore = "PostgreSQL requis"]
async fn un_remboursement_verse_a_son_recu_numerote_et_reimprimable() {
    let scene = Scene::ouverte().await;
    let facture = scene.facture(0, "USD", 8_000).await;
    let paiement = scene
        .encaisser(scene.especes(10_000, "USD", &[(facture, 8_000)]))
        .await;
    let chemin = approuve(&scene, &paiement, 5_000).await;
    let (statut, refus) = recu(&scene, &chemin, &scene.comptable).await;
    assert_eq!(statut, StatusCode::CONFLICT);
    assert!(String::from_utf8_lossy(&refus).contains("REFUND_NOT_PAID"));

    let (statut, verse) = scene
        .poster_cle(
            &format!("{chemin}/pay"),
            &scene.comptable,
            json!({
                "payment_method_id": scene.especes, "cash_register_id": scene.caisse_usd,
                "beneficiary_name": "Joseph Mwamba",
            }),
        )
        .await;
    assert_eq!(statut, StatusCode::OK, "{verse}");
    assert_eq!(verse["beneficiary_name"], "Joseph Mwamba");

    let (statut, premier) = recu(&scene, &chemin, &scene.comptable).await;
    assert_eq!(statut, StatusCode::OK);
    if let Ok(dossier) = std::env::var("DOSSIER_RECUS") {
        std::fs::write(format!("{dossier}/recu-remboursement.pdf"), &premier).expect("écriture");
    }
    let textes = textes_du_pdf(&premier).join(" ");
    for attendu in [
        verse["number"].as_str().expect("numéro"),
        paiement["number"].as_str().expect("paiement"),
        paiement["receipt"]["number"].as_str().expect("reçu"),
        "Joseph Mwamba",
        "Espèces",
        "cinquante",
    ] {
        assert!(textes.contains(attendu), "« {attendu} » absent : {textes}");
    }
    let empreinte: String =
        sqlx::query_scalar("SELECT left(checksum, 12) FROM refund_receipts WHERE tenant_id = $1")
            .bind(scene.banc.tenant)
            .fetch_one(&scene.banc.admin)
            .await
            .expect("empreinte");
    assert!(
        textes.contains(&format!("Empreinte {empreinte}")),
        "empreinte coupée : {textes}"
    );
    // Un parent ouvre celui de son enfant, les mêmes octets ; un autre compte non.
    let (statut, second) = recu(&scene, &chemin, &scene.ecole.parent).await;
    assert_eq!((statut, second == premier), (StatusCode::OK, true));
    let (statut, _) = recu(&scene, &chemin, &scene.ecole.enseignant).await;
    assert_eq!(statut, StatusCode::FORBIDDEN);
    let (_, etranger) = scene.banc.autre_etablissement().await;
    assert_eq!(
        recu(&scene, &chemin, &etranger).await.0,
        StatusCode::NOT_FOUND
    );

    // Un instantané retouché en base ne s'imprime plus.
    sqlx::query(
        "UPDATE refund_receipts SET snapshot = jsonb_set(snapshot, '{amount_minor}', '1')
         WHERE tenant_id = $1",
    )
    .bind(scene.banc.tenant)
    .execute(&scene.banc.admin)
    .await
    .expect("altération");
    assert_eq!(
        recu(&scene, &chemin, &scene.comptable).await.0,
        StatusCode::INTERNAL_SERVER_ERROR
    );
}

#[tokio::test]
#[ignore = "PostgreSQL requis"]
async fn un_remboursement_verse_avant_les_recus_recoit_le_sien_a_la_premiere_ouverture() {
    let scene = Scene::ouverte().await;
    let paiement = scene.encaisser(scene.especes(5_000, "USD", &[])).await;
    let chemin = approuve(&scene, &paiement, 5_000).await;
    let versement =
        json!({ "payment_method_id": scene.especes, "cash_register_id": scene.caisse_usd });
    let (statut, verse) = scene
        .poster_cle(&format!("{chemin}/pay"), &scene.comptable, versement)
        .await;
    assert_eq!(statut, StatusCode::OK, "{verse}");
    assert_eq!(
        verse["beneficiary_name"], "Irène Kabila",
        "à défaut, le payeur"
    );
    sqlx::query("DELETE FROM refund_receipts WHERE tenant_id = $1")
        .bind(scene.banc.tenant)
        .execute(&scene.banc.admin)
        .await
        .expect("comme avant la migration");
    let (statut, premier) = recu(&scene, &chemin, &scene.comptable).await;
    assert_eq!(statut, StatusCode::OK);
    let (_, second) = recu(&scene, &chemin, &scene.comptable).await;
    assert_eq!(premier, second);
    assert_eq!(
        scene
            .compter("SELECT count(*) FROM refund_receipts WHERE tenant_id = $1")
            .await,
        1
    );
}
