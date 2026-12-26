# Staging : données inventées, une seule zone pour la base, tout au plus petit.
# production/main.tf a les mêmes réglages, avec d'autres valeurs.

module "saas" {
  source = "../modules/saas"

  environnement = "staging"
  protection    = false

  cidr            = "10.20.0.0/16"
  passerelles_nat = 1

  services = {
    api    = { cpu = 256, memoire = 512, instances = 1 }
    web    = { cpu = 256, memoire = 512, instances = 1 }
    worker = { cpu = 256, memoire = 512, instances = 1 }
  }
  api_connexions_base = 20

  # Sans antivirus, les documents déposés restent « en attente d'analyse ». Pour
  # l'essayer : true, et worker = { cpu = 512, memoire = 4096, instances = 1 }.
  antivirus = false

  # db.t4g.micro accepte environ 110 connexions.
  base = {
    classe            = "db.t4g.micro"
    disque            = 20
    disque_max        = 50
    multi_zone        = false
    retention         = 7
    connexions_alerte = 80
  }
  redis = { type = "cache.t4g.micro", noeuds = 1 }

  fichiers   = { suppression = 30, versions = 7, copies = 35 }
  sauvegarde = { quotidienne = 7, mensuelle = 35 }

  journaux_jours = 30
  budget_mensuel = 200

  # backup.yml sauvegarde staging depuis GitHub.
  github_sauvegarde = true

  # Propres au propriétaire : voir variables.tf.
  domaine_site             = var.domaine_site
  domaine_api              = var.domaine_api
  zone_dns_id              = var.zone_dns_id
  emails_alerte            = var.emails_alerte
  github_sujet             = var.github_sujet
  creer_fournisseur_github = var.creer_fournisseur_github
  smtp                     = var.smtp
  firebase_projet          = var.firebase_projet
  apple                    = var.apple
  image_en_service         = var.image_en_service
  version_mots_de_passe    = var.version_mots_de_passe
  version_cle_sessions     = var.version_cle_sessions
}
