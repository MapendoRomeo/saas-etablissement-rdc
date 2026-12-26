//! Accès à la plateforme donnés et retirés par l'exploitation (PostgreSQL requis).

use axum::Router;
use socle::banc::Banc;
use uuid::Uuid;
use worker::compte_plateforme::{donner, retirer};

async fn permissions(banc: &Banc, compte: Uuid) -> Vec<String> {
    let mut lues: Vec<String> =
        sqlx::query_scalar("SELECT permission_code FROM iam_permissions_globales_utilisateur($1)")
            .bind(compte)
            .fetch_all(banc.etat.tenant_db.pool())
            .await
            .expect("permissions globales");
    lues.sort();
    lues
}

async fn audits(banc: &Banc, compte: Uuid) -> Vec<String> {
    sqlx::query_scalar("SELECT action FROM audit_events WHERE resource_id = $1 ORDER BY created_at")
        .bind(compte)
        .fetch_all(&banc.admin)
        .await
        .expect("journal")
}

#[tokio::test(flavor = "multi_thread")]
#[ignore = "PostgreSQL requis"]
async fn le_premier_compte_de_la_plateforme_se_cree_sans_mot_de_passe() {
    let banc = Banc::nouveau(Router::new()).await;
    let adresse = format!("Fondatrice.{}@plateforme.cd", Uuid::new_v4().simple());

    assert!(
        donner(&banc.admin, &adresse, "SUPER_ADMIN")
            .await
            .expect("accès donné")
    );
    let compte: Uuid = sqlx::query_scalar("SELECT id FROM users WHERE email = lower($1)")
        .bind(&adresse)
        .fetch_one(&banc.admin)
        .await
        .expect("compte créé");

    // Elle peut demander son mot de passe et a une école où ouvrir sa session.
    let application = banc.etat.tenant_db.pool();
    let demande: bool =
        sqlx::query_scalar("SELECT iam_preparer_reinitialisation_mot_de_passe($1, $2, 60)")
            .bind(compte)
            .bind("a".repeat(64))
            .fetch_one(application)
            .await
            .expect("mot de passe oublié");
    assert!(demande);
    let espaces: i64 = sqlx::query_scalar("SELECT count(*) FROM iam_appartenances_utilisateur($1)")
        .bind(compte)
        .fetch_one(application)
        .await
        .expect("appartenances");
    assert_eq!(espaces, 1);
    assert!(
        permissions(&banc, compte)
            .await
            .contains(&"saas.tenant.approve".to_string())
    );

    // Rejouer ne change rien et n'ajoute rien au journal.
    assert!(
        !donner(&banc.admin, &adresse, "SUPER_ADMIN")
            .await
            .expect("rejeu")
    );
    assert_eq!(audits(&banc, compte).await, ["iam.platform_access_granted"]);

    let roles = retirer(&banc.admin, &adresse).await.expect("accès retiré");
    assert_eq!(roles, ["SUPER_ADMIN"]);
    assert!(permissions(&banc, compte).await.is_empty());
    assert_eq!(
        audits(&banc, compte).await,
        ["iam.platform_access_granted", "iam.platform_access_revoked"]
    );
}

#[tokio::test(flavor = "multi_thread")]
#[ignore = "PostgreSQL requis"]
async fn un_acces_refuse_ne_laisse_rien() {
    let banc = Banc::nouveau(Router::new()).await;
    let adresse = format!("a{}@plateforme.cd", Uuid::new_v4().simple());

    assert!(
        donner(&banc.admin, "sans-arobase", "SUPER_ADMIN")
            .await
            .is_err()
    );
    assert!(donner(&banc.admin, &adresse, "DIRECTEUR").await.is_err());
    assert!(retirer(&banc.admin, &adresse).await.is_err());

    let parent = banc.compte("PARENT").await;
    let (sienne,): (String,) = sqlx::query_as("SELECT email FROM users WHERE id = $1")
        .bind(parent.user_id)
        .fetch_one(&banc.admin)
        .await
        .expect("adresse");
    sqlx::query("UPDATE users SET status = 'disabled' WHERE id = $1")
        .bind(parent.user_id)
        .execute(&banc.admin)
        .await
        .expect("compte désactivé");
    assert!(donner(&banc.admin, &sienne, "SUPER_ADMIN").await.is_err());
    assert!(permissions(&banc, parent.user_id).await.is_empty());
    assert!(audits(&banc, parent.user_id).await.is_empty());
}

#[tokio::test(flavor = "multi_thread")]
#[ignore = "PostgreSQL requis"]
async fn retirer_un_acces_ferme_les_sessions_et_garde_l_ecole() {
    let banc = Banc::nouveau(Router::new()).await;
    let enseignant = banc.compte("ENSEIGNANT").await;
    let (adresse,): (String,) = sqlx::query_as("SELECT email FROM users WHERE id = $1")
        .bind(enseignant.user_id)
        .fetch_one(&banc.admin)
        .await
        .expect("adresse");
    donner(&banc.admin, &adresse, "SUPER_COMPTABLE")
        .await
        .expect("accès donné");
    retirer(&banc.admin, &adresse).await.expect("accès retiré");

    let actives: i64 = sqlx::query_scalar(
        "SELECT count(*) FROM sessions WHERE user_id = $1 AND status = 'active'",
    )
    .bind(enseignant.user_id)
    .fetch_one(&banc.admin)
    .await
    .expect("sessions");
    assert_eq!(actives, 0);
    let ecole: i64 = sqlx::query_scalar(
        "SELECT count(*) FROM tenant_memberships
          WHERE user_id = $1 AND tenant_id = $2 AND status = 'active'",
    )
    .bind(enseignant.user_id)
    .bind(banc.tenant)
    .fetch_one(&banc.admin)
    .await
    .expect("appartenance");
    assert_eq!(ecole, 1);
}
