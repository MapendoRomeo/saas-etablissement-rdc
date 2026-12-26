//! Isolation inter-tenant de TOUTES les tables métier, vérifiée depuis le
//! catalogue PostgreSQL (US-04-03) : une table ajoutée par une migration est
//! couverte sans modifier ce test.

use axum::Router;
use sqlx::AssertSqlSafe;

use crate::banc::Banc;

async fn tables_metier(banc: &Banc) -> Vec<String> {
    sqlx::query_scalar(
        "SELECT c.relname::text
         FROM pg_class c JOIN pg_namespace n ON n.oid = c.relnamespace
         WHERE n.nspname = 'public' AND c.relkind IN ('r', 'p') AND c.relrowsecurity
         ORDER BY 1",
    )
    .fetch_all(&banc.admin)
    .await
    .expect("catalogue")
}

#[tokio::test]
#[ignore = "PostgreSQL requis"]
async fn aucune_table_metier_ne_fuit_vers_un_autre_etablissement() {
    let banc = Banc::nouveau(Router::new()).await;
    banc.ecole().await;
    let (autre, _) = banc.autre_etablissement().await;
    let app = banc.etat.pool();
    let mut remplies = 0;
    for table in tables_metier(&banc).await {
        let lignes: i64 = sqlx::query_scalar(AssertSqlSafe(format!(
            "SELECT count(*) FROM {table} WHERE tenant_id = $1"
        )))
        .bind(banc.tenant)
        .fetch_one(&banc.admin)
        .await
        .expect("comptage propriétaire");
        remplies += usize::from(lignes > 0);

        let mut tx = app.begin().await.expect("transaction");
        sqlx::query("SELECT set_config('app.tenant_id', $1, true)")
            .bind(autre.to_string())
            .execute(&mut *tx)
            .await
            .expect("contexte");
        let visibles: i64 = sqlx::query_scalar(AssertSqlSafe(format!(
            "SELECT count(*) FROM {table} WHERE tenant_id = $1"
        )))
        .bind(banc.tenant)
        .fetch_one(&mut *tx)
        .await
        .unwrap_or_else(|err| panic!("lecture de {table} : {err}"));
        assert_eq!(visibles, 0, "{table} fuit vers un autre établissement");

        // Une écriture visant l'autre établissement ne touche aucune ligne,
        // ou est refusée faute de privilège (tables en ajout seul).
        for verbe in [
            format!("DELETE FROM {table} WHERE tenant_id = $1"),
            format!("UPDATE {table} SET tenant_id = tenant_id WHERE tenant_id = $1"),
        ] {
            let mut essai = sqlx::Acquire::begin(&mut *tx)
                .await
                .expect("point de reprise");
            if let Ok(resultat) = sqlx::query(AssertSqlSafe(verbe))
                .bind(banc.tenant)
                .execute(&mut *essai)
                .await
            {
                assert_eq!(
                    resultat.rows_affected(),
                    0,
                    "{table} modifiable hors tenant"
                );
            }
            essai.rollback().await.expect("retour au point de reprise");
        }
        tx.rollback().await.expect("annulation");

        assert!(
            sqlx::query(AssertSqlSafe(format!("SELECT 1 FROM {table} LIMIT 1")))
                .fetch_optional(app)
                .await
                .is_err(),
            "{table} lisible sans contexte d'établissement"
        );
    }
    assert!(
        remplies >= 20,
        "jeu d'essai trop pauvre : {remplies} tables remplies"
    );
}

#[tokio::test]
#[ignore = "PostgreSQL requis"]
async fn une_reference_vers_un_autre_etablissement_est_structurellement_refusee() {
    let banc = Banc::nouveau(Router::new()).await;
    let ecole = banc.ecole().await;
    let (autre, _) = banc.autre_etablissement().await;
    // Même le propriétaire de la base, hors RLS, ne peut pas créer ce lien.
    let erreur = sqlx::query(
        "INSERT INTO classes (id, tenant_id, academic_year_id, grade_id, parallel_code, display_name)
         VALUES (gen_random_uuid(), $1, $2, $3, 'X', 'Classe forgée')",
    )
    .bind(autre)
    .bind(ecole.annee)
    .bind(ecole.grade)
    .execute(&banc.admin)
    .await
    .expect_err("la clé composite doit refuser");
    assert!(
        erreur
            .as_database_error()
            .is_some_and(|bd| bd.is_foreign_key_violation())
    );
}
