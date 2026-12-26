output "github_variables" {
  description = "Variables à reporter dans l'environnement GitHub."
  value       = module.saas.github_variables
}

output "github_secrets" {
  description = "Secret à reporter dans l'environnement GitHub."
  value       = module.saas.github_secrets
}

output "dns_a_creer" {
  description = "Enregistrements DNS à créer à la main, sans zone Route 53."
  value       = module.saas.dns_a_creer
}

output "compte_stockage" {
  description = "Compte IAM dont la clé se crée à la main."
  value       = module.saas.compte_stockage
}

output "tache_role_app" {
  description = "Commande qui crée app_rw ou change son mot de passe."
  value       = module.saas.tache_role_app
}

output "tache_compte_plateforme" {
  description = "Commande qui donne un accès à la plateforme : y remplacer ADRESSE."
  value       = module.saas.tache_compte_plateforme
}
