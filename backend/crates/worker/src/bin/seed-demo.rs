//! Crée (de façon idempotente) le tenant de démonstration et son compte
//! administrateur : `cargo run -p worker --bin seed-demo`.
//!
//! Le mot de passe généré n'est jamais affiché dans les journaux : il est écrit
//! une seule fois dans un fichier local ignoré par Git (`.demo-admin-password`
//! par défaut, ou `DEMO_ADMIN_PASSWORD_FILE`).

use std::io::Write as _;
use std::path::{Path, PathBuf};

use anyhow::Context;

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
        let path = password_file_path();
        write_password_file(&path, &password)?;
        println!(
            "Mot de passe écrit une seule fois dans {} (fichier local ignoré par Git, jamais journalisé).",
            path.display()
        );
    } else {
        println!("Le compte existait déjà : son mot de passe n'a pas été modifié.");
    }

    Ok(())
}

fn password_file_path() -> PathBuf {
    std::env::var("DEMO_ADMIN_PASSWORD_FILE")
        .ok()
        .map(|path| path.trim().to_string())
        .filter(|path| !path.is_empty())
        .map(PathBuf::from)
        .unwrap_or_else(|| PathBuf::from(".demo-admin-password"))
}

fn write_password_file(path: &Path, password: &str) -> anyhow::Result<()> {
    let mut options = std::fs::OpenOptions::new();
    options.write(true).create(true).truncate(true);
    #[cfg(unix)]
    {
        use std::os::unix::fs::OpenOptionsExt;
        options.mode(0o600);
    }
    let mut file = options.open(path).with_context(|| {
        format!(
            "écriture du fichier de mot de passe impossible : {}",
            path.display()
        )
    })?;
    writeln!(file, "{password}")
        .with_context(|| format!("écriture du mot de passe impossible : {}", path.display()))?;
    file.sync_all()
        .with_context(|| format!("synchronisation du fichier impossible : {}", path.display()))?;
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn le_mot_de_passe_est_ecrit_dans_un_fichier_local() {
        let path = std::env::temp_dir().join(format!(
            "saas-etablissement-demo-{}.txt",
            uuid::Uuid::new_v4()
        ));
        write_password_file(&path, "secret_de_test").expect("écriture");
        let content = std::fs::read_to_string(&path).expect("lecture");
        let _ = std::fs::remove_file(&path);
        assert_eq!(content, "secret_de_test\n");
    }
}
