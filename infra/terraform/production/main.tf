# Production : deux zones pour la base et Redis, deux instances par service, et rien
# qui se détruise par erreur. staging/main.tf a les mêmes réglages, avec d'autres valeurs.

module "saas" {
  source = "../modules/saas"

  environnement = "production"
  protection    = true

  cidr            = "10.30.0.0/16"
  passerelles_nat = 1

  services = {
    api    = { cpu = 512, memoire = 1024, instances = 2 }
    web    = { cpu = 512, memoire = 1024, instances = 2 }
    worker = { cpu = 1024, memoire = 4096, instances = 1 }
  }
  api_connexions_base = 30

  # Compris dans la mémoire du worker : ClamAV en demande 3 Gio.
  antivirus = true

  # db.t4g.medium accepte environ 450 connexions.
  base = {
    classe            = "db.t4g.medium"
    disque            = 50
    disque_max        = 200
    multi_zone        = true
    retention         = 14
    connexions_alerte = 300
  }
  redis = { type = "cache.t4g.small", noeuds = 2 }

  fichiers   = { suppression = 30, versions = 30, copies = 35 }
  sauvegarde = { quotidienne = 35, mensuelle = 365 }

  journaux_jours = 90
  budget_mensuel = 600

  # Aucun workflow GitHub ne sauvegarde la production : AWS Backup s'en charge.
  github_sauvegarde = false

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
