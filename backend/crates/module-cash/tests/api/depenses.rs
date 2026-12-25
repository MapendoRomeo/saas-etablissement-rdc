//! Dépenses (US-13-03).

use axum::http::StatusCode;
use serde_json::{Value, json};
use socle::banc::Banc;
use uuid::Uuid;

use crate::commun::{CATEGORIES, DEPENSES, SESSIONS, Scene, id, refuse};

async fn saisie(scene: &Scene, montant: i64, devise: &str) -> Value {
    let nom = format!("Entretien {}", &Uuid::new_v4().simple().to_string()[..6]);
    let categorie = scene.creer(CATEGORIES, json!({ "name": nom })).await;
    json!({
        "category_id": id(&categorie), "vendor": "Quincaillerie du Lac",
        "description": "Réparation du toit", "amount_minor": montant, "currency": devise,
        "expense_date": "2026-12-01",
    })
}

#[tokio::test]
#[ignore = "PostgreSQL requis"]
async fn une_depense_ne_s_ouvre_pas_a_un_role_limite_a_une_classe() {
    let scene = Scene::nouvelle().await;
    let corps = saisie(&scene, 4_000, "USD").await;
    let depense = scene.creer(DEPENSES, corps.clone()).await;
    let limitee = scene.comptable_limite().await;
    let fiche = format!("{DEPENSES}/{}", id(&depense));
    for chemin in [DEPENSES, CATEGORIES, &fiche] {
        refuse(
            scene.lire(chemin, &limitee).await,
            StatusCode::FORBIDDEN,
            "FORBIDDEN",
        );
    }
    refuse(
        scene.poster(DEPENSES, &limitee, corps).await,
        StatusCode::FORBIDDEN,
        "FORBIDDEN",
    );
}

#[tokio::test]
#[ignore = "PostgreSQL requis"]
async fn une_depense_suit_son_circuit_jusqu_au_paiement_en_especes() {
    let scene = Scene::nouvelle().await;
    scene.ouvrir(scene.caisse_usd, 10_000).await;
    let corps = saisie(&scene, 4_000, "USD").await;
    let depense = scene.creer(DEPENSES, corps).await;
    assert!(
        depense["number"]
            .as_str()
            .expect("numéro")
            .starts_with("DEP-")
    );
    assert_eq!(
        (&depense["status"], &depense["base_amount_minor"]),
        (&json!("draft"), &json!(4_000))
    );
    let chemin = format!("{DEPENSES}/{}", id(&depense));
    let versement =
        json!({ "payment_method_id": scene.especes, "cash_register_id": scene.caisse_usd });

    refuse(
        scene
            .poster(&format!("{chemin}/submit"), &scene.collegue, json!({}))
            .await,
        StatusCode::UNPROCESSABLE_ENTITY,
        "EXPENSE_AUTHOR_ONLY",
    );
    refuse(
        scene
            .poster(&format!("{chemin}/approve"), &scene.collegue, json!({}))
            .await,
        StatusCode::CONFLICT,
        "EXPENSE_STATUS_CONFLICT",
    );
    let (statut, _) = scene
        .poster(&format!("{chemin}/submit"), &scene.comptable, json!({}))
        .await;
    assert_eq!(statut, StatusCode::OK);
    refuse(
        scene
            .poster(&format!("{chemin}/approve"), &scene.comptable, json!({}))
            .await,
        StatusCode::CONFLICT,
        "SEPARATION_OF_DUTIES",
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
        "EXPENSE_STATUS_CONFLICT",
    );
    let (statut, _) = scene
        .poster(&format!("{chemin}/approve"), &scene.collegue, json!({}))
        .await;
    assert_eq!(statut, StatusCode::OK);
    let url = format!("{chemin}/pay");
    let (a, b) = tokio::join!(
        scene.poster_avec(&url, &scene.comptable, versement.clone(), "depense-0001"),
        scene.poster_avec(&url, &scene.comptable, versement.clone(), "depense-0001"),
    );
    assert_eq!(
        (a.0, b.0),
        (StatusCode::OK, StatusCode::OK),
        "{} {}",
        a.1,
        b.1
    );
    let (_, courantes) = scene
        .lire(&format!("{SESSIONS}/current"), &scene.comptable)
        .await;
    assert_eq!(courantes["items"][0]["expected_balance_minor"], 6_000);

    for sql in [
        "UPDATE expenses SET amount_minor = 1 WHERE tenant_id = $1",
        "UPDATE expenses SET status = 'draft' WHERE tenant_id = $1",
        "DELETE FROM expenses WHERE tenant_id = $1",
    ] {
        let erreur = sqlx::query(sql)
            .bind(scene.banc.tenant)
            .execute(&scene.banc.admin)
            .await
            .expect_err(sql);
        assert!(erreur.to_string().contains("immuable"), "{sql} : {erreur}");
    }
    for action in [
        "expense.created",
        "expense.submitted",
        "expense.approved",
        "expense.paid",
    ] {
        assert_eq!(scene.banc.audits(action).await, 1, "{action}");
    }
}

#[tokio::test]
#[ignore = "PostgreSQL requis"]
async fn une_depense_refusee_se_corrige_et_se_resoumet() {
    let scene = Scene::nouvelle().await;
    let mut corps = saisie(&scene, 4_000, "USD").await;
    corps["submit"] = json!(true);
    let depense = scene.creer(DEPENSES, corps.clone()).await;
    assert_eq!(depense["status"], "submitted");
    let chemin = format!("{DEPENSES}/{}", id(&depense));
    let modifier = |compte, corps: Value| scene.banc.appeler("PUT", &chemin, compte, Some(corps));
    corps["version"] = depense["version"].clone();
    refuse(
        modifier(&scene.comptable, corps.clone()).await,
        StatusCode::CONFLICT,
        "EXPENSE_STATUS_CONFLICT",
    );
    let (statut, refusee) = scene
        .poster(
            &format!("{chemin}/reject"),
            &scene.collegue,
            json!({ "note": "Joindre deux devis" }),
        )
        .await;
    assert_eq!(
        (statut, &refusee["decision_note"]),
        (StatusCode::OK, &json!("Joindre deux devis"))
    );
    refuse(
        modifier(&scene.comptable, corps.clone()).await,
        StatusCode::CONFLICT,
        "VERSION_CONFLICT",
    );
    corps["version"] = refusee["version"].clone();
    corps["amount_minor"] = json!(3_500);
    refuse(
        modifier(&scene.collegue, corps.clone()).await,
        StatusCode::UNPROCESSABLE_ENTITY,
        "EXPENSE_AUTHOR_ONLY",
    );
    let (statut, corrigee) = modifier(&scene.comptable, corps).await;
    assert_eq!(statut, StatusCode::OK, "{corrigee}");
    assert_eq!(
        (&corrigee["status"], &corrigee["amount_minor"]),
        (&json!("submitted"), &json!(3_500))
    );
    assert_eq!(corrigee["decision_note"], json!(null));
    assert_eq!(scene.banc.audits("expense.updated").await, 1);
    assert_eq!(scene.banc.audits("expense.rejected").await, 1);

    let mut future = saisie(&scene, 100, "USD").await;
    future["expense_date"] = json!("2999-01-01");
    future["description"] = json!("");
    let refus = refuse(
        scene.poster(DEPENSES, &scene.comptable, future).await,
        StatusCode::UNPROCESSABLE_ENTITY,
        "VALIDATION_ERROR",
    );
    let details = refus["details"].to_string();
    assert!(
        details.contains("expense_date") && details.contains("description"),
        "{details}"
    );
}

#[tokio::test]
#[ignore = "PostgreSQL requis"]
async fn une_depense_en_cdf_fige_son_taux_a_l_approbation() {
    let scene = Scene::nouvelle().await;
    let corps = saisie(&scene, 250_000, "CDF").await;
    refuse(
        scene
            .poster(DEPENSES, &scene.comptable, corps.clone())
            .await,
        StatusCode::UNPROCESSABLE_ENTITY,
        "EXCHANGE_RATE_REQUIRED",
    );
    let taux = scene.taux("2500").await;
    let mut corps = corps;
    corps["submit"] = json!(true);
    let depense = scene.creer(DEPENSES, corps).await;
    assert_eq!(
        (&depense["base_amount_minor"], &depense["base_currency"]),
        (&json!(10_000), &json!("USD"))
    );
    let statut_taux = || async {
        sqlx::query_scalar::<_, String>("SELECT status FROM exchange_rates WHERE id = $1")
            .bind(taux)
            .fetch_one(&scene.banc.admin)
            .await
            .expect("taux")
    };
    assert_eq!(statut_taux().await, "validated");
    scene.taux("3000").await;
    let (statut, approuvee) = scene
        .poster(
            &format!("{DEPENSES}/{}/approve", id(&depense)),
            &scene.collegue,
            json!({}),
        )
        .await;
    assert_eq!(statut, StatusCode::OK);
    assert_eq!(statut_taux().await, "locked");
    assert_eq!(
        approuvee["base_amount_minor"], 10_000,
        "équivalent approuvé, pas recalculé"
    );
}

#[tokio::test]
#[ignore = "PostgreSQL requis"]
async fn une_depense_payee_se_corrige_par_contre_ecriture() {
    let scene = Scene::nouvelle().await;
    let session = scene.ouvrir(scene.caisse_usd, 10_000).await;
    let mut corps = saisie(&scene, 4_000, "USD").await;
    corps["submit"] = json!(true);
    let depense = scene.creer(DEPENSES, corps).await;
    let chemin = format!("{DEPENSES}/{}", id(&depense));
    scene
        .poster(&format!("{chemin}/approve"), &scene.collegue, json!({}))
        .await;
    let versement =
        json!({ "payment_method_id": scene.especes, "cash_register_id": scene.caisse_usd });
    let (statut, _) = scene
        .poster_cle(&format!("{chemin}/pay"), &scene.comptable, versement)
        .await;
    assert_eq!(statut, StatusCode::OK);
    let (statut, fermee) = scene
        .poster(
            &format!("{SESSIONS}/{session}/close"),
            &scene.comptable,
            json!({ "closing_balance_minor": 6_000 }),
        )
        .await;
    assert_eq!(statut, StatusCode::OK);

    // Le lendemain, le fournisseur rend l'argent : la nouvelle session le reçoit,
    // la clôture d'hier ne bouge pas.
    scene.ouvrir(scene.caisse_usd, 6_000).await;
    refuse(
        scene
            .poster(
                &format!("{chemin}/reverse"),
                &scene.comptable,
                json!({ "reason": "Matériel rendu au fournisseur" }),
            )
            .await,
        StatusCode::UNPROCESSABLE_ENTITY,
        "VALIDATION_ERROR",
    );
    let (statut, contre_passee) = scene
        .poster(
            &format!("{chemin}/reverse"),
            &scene.comptable,
            json!({ "reason": "Matériel rendu au fournisseur", "cash_register_id": scene.caisse_usd }),
        )
        .await;
    assert_eq!(statut, StatusCode::OK, "{contre_passee}");
    assert_eq!(contre_passee["status"], "reversed");
    let (_, courantes) = scene
        .lire(&format!("{SESSIONS}/current"), &scene.comptable)
        .await;
    assert_eq!(courantes["items"][0]["cash_expense_returns_minor"], 4_000);
    assert_eq!(courantes["items"][0]["expected_balance_minor"], 10_000);
    let (_, hier) = scene
        .lire(&format!("{SESSIONS}/{session}"), &scene.comptable)
        .await;
    assert_eq!(
        hier["expected_balance_minor"],
        fermee["expected_balance_minor"]
    );
    assert_eq!(hier["cash_expenses_minor"], 4_000);
    let (_, liste) = scene
        .lire(
            &format!("{DEPENSES}?status=reversed&q=toit"),
            &scene.comptable,
        )
        .await;
    assert_eq!(
        (&liste["total"], &liste["totals"][0]["amount_minor"]),
        (&json!(1), &json!(4_000))
    );
    assert_eq!(scene.banc.audits("expense.reversed").await, 1);
}

/// Pièce contrôlée d'un élève, ou de l'école entière.
async fn piece(banc: &Banc, eleve: Option<Uuid>, acces: &str) -> Uuid {
    let id = Uuid::now_v7();
    sqlx::query(
        "INSERT INTO documents
             (id, tenant_id, owner_type, owner_id, category, title, original_filename, mime_type,
              size_bytes, storage_path, checksum_sha256, access_level, status, scan_result,
              scanned_at, uploaded_by)
         VALUES ($1, $2, CASE WHEN $3::uuid IS NULL THEN 'school' ELSE 'student' END, $3, 'other',
                 'Pièce', 'piece.pdf', 'application/pdf', 10, $1::text, repeat('0', 64), $4,
                 'available', 'clean', now(), $5)",
    )
    .bind(id)
    .bind(banc.tenant)
    .bind(eleve)
    .bind(acces)
    .bind(banc.directeur.user_id)
    .execute(&banc.admin)
    .await
    .expect("pièce");
    id
}

#[tokio::test]
#[ignore = "PostgreSQL requis"]
async fn une_depense_ne_cite_qu_une_piece_lisible_par_son_auteur() {
    let scene = Scene::nouvelle().await;
    let mut corps = saisie(&scene, 4_000, "USD").await;
    // Le dossier restreint d'un élève demande le droit de le modifier.
    let reservee = piece(&scene.banc, Some(scene.ecole.eleves_a[0].id), "restricted").await;
    corps["document_id"] = json!(reservee);
    refuse(
        scene
            .poster(DEPENSES, &scene.comptable, corps.clone())
            .await,
        StatusCode::NOT_FOUND,
        "NOT_FOUND",
    );
    corps["document_id"] = json!(piece(&scene.banc, None, "staff").await);
    let depense = scene.creer(DEPENSES, corps.clone()).await;
    // Même règle en modifiant la dépense.
    corps["document_id"] = json!(reservee);
    corps["version"] = depense["version"].clone();
    let (statut, refus) = scene
        .banc
        .appeler(
            "PUT",
            &format!("{DEPENSES}/{}", id(&depense)),
            &scene.comptable,
            Some(corps),
        )
        .await;
    assert_eq!(statut, StatusCode::NOT_FOUND, "{refus}");
}
