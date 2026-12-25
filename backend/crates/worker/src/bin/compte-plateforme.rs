//! Donne ou retire un accès à la plateforme (docs/runbooks/infrastructure.md).
//!
//! ```bash
//! compte-plateforme prenom@exemple.cd SUPER_ADMIN
//! compte-plateforme --retirer prenom@exemple.cd
//! ```
//!
//! `DATABASE_URL` : compte propriétaire de la base, comme `migrate`.

use worker::compte_plateforme::{donner, retirer};

#[tokio::main]
async fn main() -> anyhow::Result<()> {
    worker::load_env();
    let arguments: Vec<String> = std::env::args().skip(1).collect();
    let arguments: Vec<&str> = arguments.iter().map(String::as_str).collect();
    match arguments[..] {
        ["--retirer", adresse] => {
            let roles = retirer(&worker::connect().await?, adresse).await?;
            if roles.is_empty() {
                println!("Ce compte n'avait aucun rôle de plateforme.");
            } else {
                println!("Retiré : {}. Ses sessions sont fermées.", roles.join(", "));
            }
        }
        [adresse, role] => {
            let donne = donner(&worker::connect().await?, adresse, role).await?;
            println!(
                "{}\nCette personne ouvre le site, choisit « Mot de passe oublié », saisit \
                 son adresse et suit le lien reçu.",
                if donne {
                    "Accès donné."
                } else {
                    "Elle avait déjà cet accès."
                }
            );
        }
        _ => anyhow::bail!(
            "usage : compte-plateforme <adresse> <{}>, ou compte-plateforme --retirer <adresse>",
            iam::ROLES_SAAS.join("|")
        ),
    }
    Ok(())
}
