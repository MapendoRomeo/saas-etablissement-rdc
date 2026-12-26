//! Pièces d'identité, santé et contrats (FR-DOC-004, FR-HR-004) : réservés sans que
//! personne ait à le demander, signalés, et inscrits au journal à chaque ouverture.

use axum::http::StatusCode;
use serde_json::{Value, json};
use socle::banc::{Banc, Compte, Ecole};
use sqlx::PgConnection;
use uuid::Uuid;

use crate::acces::visibles;
use crate::faux_services::Clamd;
use crate::{Atelier, CHEMIN, avec, saisie};

/// L'enseignant de la classe A, comme employé, et son contrat en vigueur.
async fn employe_et_contrat(banc: &Banc, ecole: &Ecole) -> (Uuid, Uuid) {
    let (type_contrat, contrat) = (Uuid::now_v7(), Uuid::now_v7());
    sqlx::query(
        "INSERT INTO contract_types (id, tenant_id, code, name) VALUES ($1, $2, 'CDI', 'CDI')",
    )
    .bind(type_contrat)
    .bind(banc.tenant)
    .execute(&banc.admin)
    .await
    .expect("type de contrat");
    let employe = sqlx::query_scalar(
        "INSERT INTO contracts (id, tenant_id, employee_id, contract_type_id, start_date,
                                base_salary_minor, currency, status, created_by)
         SELECT $1, $2, t.employee_id, $3, DATE '2026-09-01', 40000, 'USD', 'active', $5
         FROM teachers t WHERE t.tenant_id = $2 AND t.id = $4
         RETURNING employee_id",
    )
    .bind(contrat)
    .bind(banc.tenant)
    .bind(type_contrat)
    .bind(ecole.enseignant_id)
    .bind(banc.directeur.user_id)
    .fetch_one(&banc.admin)
    .await
    .expect("contrat");
    (employe, contrat)
}

/// Une paie versée dont `piece` est la preuve, écrite comme par le module de paie.
async fn verser(connexion: &mut PgConnection, banc: &Banc, piece: Uuid) {
    sqlx::query(
        "WITH mode AS (
             INSERT INTO payment_methods (id, tenant_id, code, name, kind)
             VALUES (gen_random_uuid(), $1, 'VIR', 'Virement', 'transfer') RETURNING id
         ), cycle AS (
             INSERT INTO payroll_runs (id, tenant_id, period_label, period_start, period_end,
                                       base_currency, created_by)
             VALUES (gen_random_uuid(), $1, 'Octobre 2026', DATE '2026-10-01',
                     DATE '2026-10-31', 'USD', $2) RETURNING id
         )
         INSERT INTO payroll_payments (id, tenant_id, payroll_run_id, payment_method_id,
                                       reference, base_amount_minor, paid_by, document_id)
         SELECT gen_random_uuid(), $1, cycle.id, mode.id, 'VIR-1', 27000, $2, $3
           FROM mode, cycle",
    )
    .bind(banc.tenant)
    .bind(banc.directeur.user_id)
    .bind(piece)
    .execute(connexion)
    .await
    .expect("versement");
}

async fn categories(atelier: &Atelier, compte: &Compte) -> Value {
    let (statut, corps) = atelier
        .banc
        .appeler("GET", &format!("{CHEMIN}/settings"), compte, None)
        .await;
    assert_eq!(statut, StatusCode::OK, "{corps}");
    corps["categories"].clone()
}

/// Entités pour lesquelles la catégorie est proposée ; `None` : pas proposée.
fn entites(categories: &Value, code: &str) -> Option<Value> {
    categories
        .as_array()
        .expect("catégories")
        .iter()
        .find(|c| c["code"] == code)
        .map(|c| c["owner_types"].clone())
}

#[tokio::test]
#[ignore = "PostgreSQL requis"]
async fn un_contrat_signe_ne_se_lit_qu_avec_les_salaires_ou_qu_il_soit_range() {
    let atelier = Atelier::nouveau(Some(Clamd::Normal)).await;
    let banc = &atelier.banc;
    let ecole = banc.ecole().await;
    let (employe, contrat) = employe_et_contrat(banc, &ecole).await;
    // Le comptable voit les salaires ; le directeur lit les contrats, sans eux.
    let comptable = banc.compte("COMPTABLE").await;
    let direction = banc.compte("DIRECTEUR").await;
    for (entite, id) in [("contract", contrat), ("employee", employe)] {
        let piece = saisie(entite, Some(id), "contract");
        let signe = atelier.deposer_et_analyser(&comptable, piece.clone()).await;
        let (_, document) = atelier.lire(&comptable, signe).await;
        assert_eq!(
            (&document["access_level"], &document["sensitive"]),
            (&json!("restricted"), &json!(true)),
            "réservé sans que personne l'ait demandé"
        );
        assert_eq!(document["category_label"], "Contrat signé");
        assert_eq!(document["owner"]["type"], entite);
        assert_eq!(document["owner"]["label"], "Kalala Grâce");
        assert_eq!(
            atelier.telecharger(&comptable, signe).await.0,
            StatusCode::OK
        );
        for lecture in [
            atelier.lire(&direction, signe).await.0,
            atelier.telecharger(&direction, signe).await.0,
        ] {
            assert_eq!(lecture, StatusCode::NOT_FOUND, "{entite}");
        }
        let de_l_entite = format!("&owner_type={entite}&owner_id={id}");
        assert_eq!(visibles(&atelier, &comptable, &de_l_entite).await, [signe]);
        assert!(
            visibles(&atelier, &direction, &de_l_entite)
                .await
                .is_empty()
        );
        // Qui ne pourrait pas le relire ne le dépose pas, et personne ne l'ouvre
        // à toute l'équipe.
        let (statut, corps) = atelier.demander(&direction, piece.clone()).await;
        assert_eq!(statut, StatusCode::FORBIDDEN, "{corps}");
        let ouvert = avec(piece, json!({ "access_level": "staff" }));
        let (statut, corps) = atelier.demander(&comptable, ouvert).await;
        assert_eq!(statut, StatusCode::UNPROCESSABLE_ENTITY, "{corps}");
    }
    // Le diplôme du même employé reste ouvert à la direction.
    let diplome = atelier
        .deposer_et_analyser(&direction, saisie("employee", Some(employe), "diploma"))
        .await;
    let (_, document) = atelier.lire(&direction, diplome).await;
    assert_eq!(
        (&document["access_level"], &document["sensitive"]),
        (&json!("staff"), &json!(false))
    );

    assert_eq!(
        entites(&categories(&atelier, &comptable).await, "contract"),
        Some(json!(["contract", "employee"]))
    );
    assert_eq!(
        entites(&categories(&atelier, &direction).await, "contract"),
        None
    );
}

#[tokio::test]
#[ignore = "PostgreSQL requis"]
async fn la_preuve_du_paiement_des_salaires_ne_s_ouvre_pas_a_l_equipe() {
    let atelier = Atelier::nouveau(Some(Clamd::Normal)).await;
    let banc = &atelier.banc;
    let ecole = banc.ecole().await;
    let comptable = banc.compte("COMPTABLE").await;
    let direction = banc.compte("DIRECTEUR").await;
    // La comptable la dépose sans régler les paramètres de l'école, et la relit.
    let bordereau = saisie("school", None, "payroll_proof");
    let depot = atelier
        .deposer_et_analyser(&comptable, bordereau.clone())
        .await;
    let (_, document) = atelier.lire(&comptable, depot).await;
    assert_eq!(
        (&document["access_level"], &document["sensitive"]),
        (&json!("restricted"), &json!(true))
    );
    for lecteur in [&direction, &ecole.enseignant, &ecole.parent] {
        assert_eq!(
            atelier.telecharger(lecteur, depot).await.0,
            StatusCode::NOT_FOUND
        );
        assert!(visibles(&atelier, lecteur, "").await.is_empty());
        assert_eq!(
            entites(&categories(&atelier, lecteur).await, "payroll_proof"),
            None
        );
    }
    let ouvert = avec(bordereau, json!({ "access_level": "staff" }));
    let (statut, corps) = atelier.demander(&comptable, ouvert).await;
    assert_eq!(statut, StatusCode::UNPROCESSABLE_ENTITY, "{corps}");
    assert_eq!(
        entites(&categories(&atelier, &comptable).await, "payroll_proof"),
        Some(json!(["school"]))
    );
}

#[tokio::test]
#[ignore = "PostgreSQL requis"]
async fn citee_par_un_versement_une_piece_mal_rangee_se_ferme_a_l_equipe() {
    let atelier = Atelier::nouveau(Some(Clamd::Normal)).await;
    let banc = &atelier.banc;
    let ecole = banc.ecole().await;
    let comptable = banc.compte("COMPTABLE").await;
    let depot = atelier
        .deposer_et_analyser(&comptable, saisie("school", None, "other"))
        .await;
    let autre = atelier
        .deposer_et_analyser(&comptable, saisie("school", None, "other"))
        .await;
    assert_eq!(
        atelier.telecharger(&ecole.enseignant, depot).await.0,
        StatusCode::OK,
        "« Autre document » s'ouvre à toute l'équipe"
    );
    let mut connexion = banc.admin.acquire().await.expect("connexion");
    verser(&mut connexion, banc, depot).await;
    drop(connexion);

    assert_eq!(
        atelier.telecharger(&ecole.enseignant, depot).await.0,
        StatusCode::NOT_FOUND
    );
    assert_eq!(visibles(&atelier, &ecole.enseignant, "").await, [autre]);
    let (_, document) = atelier.lire(&comptable, depot).await;
    assert_eq!(
        (&document["category_label"], &document["access_level"]),
        (
            &json!("Preuve de paiement des salaires"),
            &json!("restricted")
        )
    );
    assert_eq!(
        atelier.telecharger(&comptable, depot).await.0,
        StatusCode::OK
    );
}

/// Avant d'être réservée d'office, une pièce d'identité pouvait se partager avec la
/// famille : elle la garde, sans que chaque enseignant de la classe la lise.
#[tokio::test]
#[ignore = "PostgreSQL requis"]
async fn une_identite_deja_partagee_reste_a_la_famille_et_se_ferme_aux_enseignants() {
    let atelier = Atelier::nouveau(Some(Clamd::Normal)).await;
    let banc = &atelier.banc;
    let ecole = banc.ecole().await;
    let direction = banc.compte("DIRECTEUR").await;
    let partage = avec(
        saisie("student", Some(ecole.eleves_a[0].id), "certificate"),
        json!({ "access_level": "family" }),
    );
    let acte = atelier.deposer_et_analyser(&direction, partage).await;
    assert_eq!(
        atelier.telecharger(&ecole.enseignant, acte).await.0,
        StatusCode::OK
    );
    sqlx::query("UPDATE documents SET category = 'identity' WHERE id = $1")
        .bind(acte)
        .execute(&banc.admin)
        .await
        .expect("pièce d'identité d'avant la règle");
    for lecteur in [&direction, &ecole.parent, &ecole.eleve] {
        assert_eq!(atelier.telecharger(lecteur, acte).await.0, StatusCode::OK);
    }
    assert_eq!(
        atelier.telecharger(&ecole.enseignant, acte).await.0,
        StatusCode::NOT_FOUND
    );
    assert!(visibles(&atelier, &ecole.enseignant, "").await.is_empty());
}

#[tokio::test]
#[ignore = "PostgreSQL requis"]
async fn une_piece_d_identite_est_reservee_a_qui_tient_les_dossiers() {
    let atelier = Atelier::nouveau(Some(Clamd::Normal)).await;
    let banc = &atelier.banc;
    let ecole = banc.ecole().await;
    let direction = banc.compte("DIRECTEUR").await;
    let eleve = ecole.eleves_a[0].id;
    let piece = saisie("student", Some(eleve), "identity");
    let identite = atelier.deposer_et_analyser(&direction, piece.clone()).await;
    let (_, document) = atelier.lire(&direction, identite).await;
    assert_eq!(
        (&document["access_level"], &document["sensitive"]),
        (&json!("restricted"), &json!(true))
    );
    // Ni l'enseignante de l'élève, ni sa famille.
    for lecteur in [&ecole.enseignant, &ecole.parent, &ecole.eleve] {
        assert_eq!(
            atelier.telecharger(lecteur, identite).await.0,
            StatusCode::NOT_FOUND
        );
    }
    let (statut, corps) = atelier.demander(&ecole.enseignant, piece).await;
    assert_eq!(statut, StatusCode::FORBIDDEN, "{corps}");

    let direction = categories(&atelier, &direction).await;
    assert_eq!(
        entites(&direction, "identity"),
        Some(json!(["student", "employee"]))
    );
    assert_eq!(
        entites(&direction, "medical"),
        Some(json!(["student", "justification"]))
    );
    let enseignante = categories(&atelier, &ecole.enseignant).await;
    for fermee in ["identity", "medical", "contract"] {
        assert_eq!(entites(&enseignante, fermee), None, "{fermee}");
    }
    assert!(entites(&enseignante, "course_material").is_some());
    // Vide : toutes les entités.
    assert_eq!(entites(&enseignante, "other"), Some(json!([])));
}

#[tokio::test]
#[ignore = "PostgreSQL requis"]
async fn chaque_ouverture_d_un_document_sensible_est_au_journal() {
    let atelier = Atelier::nouveau(Some(Clamd::Normal)).await;
    let banc = &atelier.banc;
    let ecole = banc.ecole().await;
    let id = atelier
        .deposer_et_analyser(
            &banc.directeur,
            saisie("student", Some(ecole.eleves_a[0].id), "identity"),
        )
        .await;
    for _ in 0..2 {
        assert_eq!(
            atelier.telecharger(&banc.directeur, id).await.0,
            StatusCode::OK
        );
    }
    // Un refus n'est pas une ouverture.
    atelier.telecharger(&ecole.enseignant, id).await;
    let ouvertures: Vec<(Option<Uuid>, Value)> = sqlx::query_as(
        "SELECT actor_user_id, after_data FROM audit_events
          WHERE tenant_id = $1 AND action = 'document.downloaded' AND resource_id = $2",
    )
    .bind(banc.tenant)
    .bind(id)
    .fetch_all(&banc.admin)
    .await
    .expect("journal");
    assert_eq!(ouvertures.len(), 2);
    for (acteur, detail) in ouvertures {
        assert_eq!(acteur, Some(banc.directeur.user_id));
        assert_eq!(
            (&detail["category"], &detail["sensitive"]),
            (&json!("identity"), &json!(true))
        );
    }
}

/// Rejoue la migration sur des documents déposés avant elle, dans une transaction
/// annulée à la fin.
#[tokio::test]
#[ignore = "PostgreSQL requis"]
async fn la_migration_reserve_ce_qui_etait_deja_depose() {
    let atelier = Atelier::nouveau(None).await;
    let banc = &atelier.banc;
    let mut tx = banc.admin.begin().await.expect("transaction");
    sqlx::raw_sql(
        "ALTER TABLE documents DROP CONSTRAINT documents_contrat_check,
             DROP CONSTRAINT documents_identite_check, DROP COLUMN purged_at CASCADE;
         DROP FUNCTION documents_reserver_preuve_de_paie CASCADE;
         DROP TABLE student_photos",
    )
    .execute(&mut *tx)
    .await
    .expect("schéma d'avant");
    let mut attendus = Vec::new();
    for (entite, categorie, avant, apres) in [
        ("employee", "contract", "staff", "restricted"),
        ("student", "identity", "staff", "restricted"),
        ("student", "identity", "family", "family"),
        ("employee", "diploma", "staff", "staff"),
        ("student", "certificate", "family", "family"),
        ("school", "regulation", "staff", "staff"),
        // Le bordereau qu'un versement cite, rangé faute de mieux.
        ("school", "other", "staff", "restricted"),
    ] {
        let id = Uuid::now_v7();
        sqlx::query(
            "INSERT INTO documents
                 (id, tenant_id, owner_type, owner_id, category, title, original_filename,
                  mime_type, size_bytes, storage_path, access_level, uploaded_by)
             VALUES ($1, $2, $3, CASE WHEN $3 <> 'school' THEN $1 END, $4, 'Pièce',
                     'piece.pdf', 'application/pdf', 10, 'depot/' || $1::text, $5, $6)",
        )
        .bind(id)
        .bind(banc.tenant)
        .bind(entite)
        .bind(categorie)
        .bind(avant)
        .bind(banc.directeur.user_id)
        .execute(&mut *tx)
        .await
        .expect("document d'avant");
        let apres_categorie = if categorie == "other" {
            verser(&mut tx, banc, id).await;
            "payroll_proof"
        } else {
            categorie
        };
        attendus.push((id, apres.to_string(), apres_categorie.to_string()));
    }
    sqlx::raw_sql(include_str!(
        "../../../../migrations/0070_documents_reserves_conservation.sql"
    ))
    .execute(&mut *tx)
    .await
    .expect("migration 0070 sur une base remplie");
    let lus: Vec<(Uuid, String, String)> = sqlx::query_as(
        "SELECT id, access_level, category FROM documents WHERE tenant_id = $1 ORDER BY id",
    )
    .bind(banc.tenant)
    .fetch_all(&mut *tx)
    .await
    .expect("niveaux");
    attendus.sort();
    assert_eq!(lus, attendus);
    tx.rollback().await.expect("annulation");
}
