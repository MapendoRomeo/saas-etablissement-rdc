variable "environnement" {
  description = "Nom de l'environnement. Il préfixe toutes les ressources : saas-staging, saas-production."
  type        = string

  validation {
    condition     = contains(["staging", "production"], var.environnement)
    error_message = "L'environnement est « staging » ou « production »."
  }
}

variable "protection" {
  description = "Vrai : la base, le répartiteur et les fichiers ne peuvent pas être détruits sans changer d'abord ce réglage."
  type        = bool
}

# --- Adresses publiques ---

variable "domaine_site" {
  description = "Nom du site, par exemple staging.exemple.cd."
  type        = string
}

variable "domaine_api" {
  description = "Nom de l'API pour les téléphones, par exemple api.staging.exemple.cd."
  type        = string
}

variable "zone_dns_id" {
  description = "Zone Route 53 du domaine, dans le même compte. Null : les enregistrements DNS se créent à la main chez l'hébergeur du domaine."
  type        = string
  default     = null
}

# --- Réseau ---

variable "cidr" {
  description = "Plage privée du réseau, en /16. Deux environnements ne partagent pas la même."
  type        = string
}

variable "passerelles_nat" {
  description = "Sorties vers Internet : 1, ou 2 pour survivre à la panne d'une zone."
  type        = number
  default     = 1

  validation {
    condition     = contains([1, 2], var.passerelles_nat)
    error_message = "Une ou deux passerelles."
  }
}

# --- Conteneurs ---

variable "services" {
  description = "Taille des trois services : cpu en millièmes de vCPU (1024 = 1), mémoire en Mio, nombre d'instances."
  type = object({
    api    = object({ cpu = number, memoire = number, instances = number })
    web    = object({ cpu = number, memoire = number, instances = number })
    worker = object({ cpu = number, memoire = number, instances = number })
  })
}

variable "api_connexions_base" {
  description = "Connexions PostgreSQL au plus par instance de l'API (API_DB_MAX_CONNECTIONS)."
  type        = number
  default     = 20
}

variable "antivirus" {
  description = "Ajoute ClamAV à côté du worker. Sans lui, un document déposé reste « en attente d'analyse »."
  type        = bool
  default     = false
}

variable "image_en_service" {
  description = "Étiquette d'image des définitions de tâche écrites par Terraform. Après un premier déploiement, y mettre la version en service (sha-<commit>)."
  type        = string
  default     = "a-deployer"
}

# --- Données ---

variable "base" {
  description = "Base PostgreSQL : classe, disque en Gio, seconde zone, jours de retour dans le temps, connexions qui déclenchent l'alarme."
  type = object({
    classe            = string
    disque            = number
    disque_max        = number
    multi_zone        = bool
    retention         = number
    connexions_alerte = number
  })
}

variable "redis" {
  description = "Redis : type de nœud et nombre de nœuds (2 : bascule automatique dans une autre zone)."
  type        = object({ type = string, noeuds = number })
}

variable "fichiers" {
  description = "En jours : attente avant d'effacer le fichier d'un document supprimé, durée de son ancienne version dans S3, durée des copies de sauvegarde."
  type        = object({ suppression = number, versions = number, copies = number })

  # Le worker refuse de démarrer avec une autre valeur : autant le savoir avant.
  validation {
    condition     = var.fichiers.suppression >= 30 && var.fichiers.suppression <= 3650 && floor(var.fichiers.suppression) == var.fichiers.suppression
    error_message = "fichiers.suppression : un nombre entier de jours, de 30 à 3650."
  }
}

variable "sauvegarde" {
  description = "Jours de conservation AWS Backup : quotidienne et mensuelle."
  type        = object({ quotidienne = number, mensuelle = number })
}

variable "version_mots_de_passe" {
  description = "Augmenter ce nombre change les mots de passe de la base (voir docs/runbooks/infrastructure.md)."
  type        = number
  default     = 1
}

variable "version_cle_sessions" {
  description = "Augmenter ce nombre change la clé des sessions : tout le monde se reconnecte."
  type        = number
  default     = 1
}

# --- E-mails, alertes, coût ---

variable "smtp" {
  description = "Serveur d'envoi des e-mails. Null : aucun e-mail ne part. Compte et mot de passe vont dans Secrets Manager."
  type        = object({ hote = string, port = number, expediteur = string })
  default     = null
}

variable "firebase_projet" {
  description = "Projet Firebase qui prévient les téléphones Android (FCM_PROJECT_ID). Null : rien ne part. Son compte de service va dans Secrets Manager."
  type        = string
  default     = null
}

variable "apple" {
  description = "Application, équipe et clé d'Apple qui préviennent les iPhone (APNS_TOPIC, APNS_TEAM_ID, APNS_KEY_ID). Null : rien ne part. Le fichier .p8 va dans Secrets Manager."
  type        = object({ application = string, equipe = string, cle_id = string })
  default     = null

  # Le worker refuse de démarrer avec d'autres valeurs : autant le savoir avant.
  validation {
    condition     = var.apple == null ? true : can(regex("^[0-9A-Za-z]{10}$", var.apple.equipe)) && can(regex("^[0-9A-Za-z]{10}$", var.apple.cle_id))
    error_message = "L'équipe et la clé d'Apple comptent dix lettres ou chiffres."
  }
}

variable "emails_alerte" {
  description = "Adresses qui reçoivent les alertes ; chacune confirme son abonnement par le message d'AWS."
  type        = list(string)

  validation {
    condition     = length(var.emails_alerte) > 0
    error_message = "Au moins une adresse : une alarme que personne ne reçoit ne sert à rien."
  }
}

variable "budget_mensuel" {
  description = "Dépense mensuelle du compte, en dollars, au-delà de laquelle un e-mail part."
  type        = number
}

variable "journaux_jours" {
  description = "Conservation des journaux applicatifs, en jours."
  type        = number
}

# --- GitHub ---

variable "github_sujet" {
  description = "Préfixe du jeton OIDC du dépôt : gh api repos/{owner}/{repo}/actions/oidc/customization/sub --jq .sub_claim_prefix"
  type        = string

  validation {
    condition     = can(regex("^repo:[^*?:/]+/[^*?:/]+$", var.github_sujet))
    error_message = "Attendu : repo:<propriétaire>/<dépôt>, avec les numéros si GitHub les donne, sans joker."
  }
}

variable "github_sauvegarde" {
  description = "Vrai si un workflow GitHub copie les fichiers et lance la sauvegarde (backup.yml, staging seulement)."
  type        = bool
  default     = false
}

variable "creer_fournisseur_github" {
  description = "Un compte AWS n'a qu'un fournisseur OIDC GitHub. Faux si l'autre environnement, dans le même compte, l'a déjà créé."
  type        = bool
  default     = true
}
