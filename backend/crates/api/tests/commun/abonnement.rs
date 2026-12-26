//! Une école abonnée à une offre limitée.

use socle::banc::Banc;
use sqlx::types::Uuid;

/// Abonne l'établissement à une offre limitée à `modules`.
pub async fn abonner(banc: &Banc, modules: &[&str]) {
    let (offre, abonnement) = (Uuid::now_v7(), Uuid::now_v7());
    let code = format!("T{}", &offre.simple().to_string()[20..]).to_uppercase();
    sqlx::query(
        "INSERT INTO saas_plans (id, code, name, billing_interval, price_minor, currency, trial_days,
                                 payment_terms_days, grace_days, reminder_days, created_by)
         VALUES ($1, $2, 'Offre limitée', 'yearly', 50000, 'USD', 0, 30, 15, 15, $3)",
    )
    .bind(offre)
    .bind(code)
    .bind(banc.directeur.user_id)
    .execute(&banc.admin)
    .await
    .expect("offre");
    sqlx::query(
        "INSERT INTO saas_subscriptions (id, tenant_id, plan_id, status, billing_interval, price_minor,
                                         currency, payment_terms_days, grace_days, reminder_days,
                                         start_date, anchor_date, current_period_start,
                                         current_period_end, auto_renew, created_by)
         VALUES ($1, $2, $3, 'active', 'yearly', 50000, 'USD', 30, 15, 15, current_date, current_date,
                 current_date, current_date + 364, true, $4)",
    )
    .bind(abonnement)
    .bind(banc.tenant)
    .bind(offre)
    .bind(banc.directeur.user_id)
    .execute(&banc.admin)
    .await
    .expect("abonnement");
    sqlx::query(
        "INSERT INTO saas_subscription_modules (subscription_id, module_code)
         SELECT $1, unnest($2::text[])",
    )
    .bind(abonnement)
    .bind(modules)
    .execute(&banc.admin)
    .await
    .expect("modules souscrits");
}
