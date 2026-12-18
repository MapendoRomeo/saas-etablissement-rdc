//! Crée (de façon idempotente) le tenant de démonstration et son compte
//! administrateur : `cargo run -p worker --bin seed-demo`.

#[tokio::main]
async fn main() -> anyhow::Result<()> {
    worker::load_env();
    let pool = worker::connect().await?;

    let password = std::env::var("DEMO_ADMIN_PASSWORD")
        .ok()
        .filter(|p| !p.is_empty());

    let seed = worker::seed::seed_demo(&pool, password).await?;

    if !seed.created {
        println!(
            "Seed de démonstration déjà présent (tenant « {} », compte {}, appartenance) — aucune modification.",
            worker::seed::DEMO_TENANT_CODE,
            worker::seed::DEMO_ADMIN_EMAIL
        );
        return Ok(());
    }

    println!(
        "Tenant de démonstration : {} ({})",
        worker::seed::DEMO_TENANT_NAME,
        worker::seed::DEMO_TENANT_CODE
    );
    println!("  tenant_id = {}", seed.tenant_id);
    println!(
        "Compte administrateur   : {}",
        worker::seed::DEMO_ADMIN_EMAIL
    );
    println!("  user_id   = {}", seed.user_id);

    if let Some(password) = seed.password {
        println!("Mot de passe (affiché une seule fois) : {password}");
    } else {
        println!("Le compte existait déjà : son mot de passe n'a pas été modifié.");
    }

    Ok(())
}
