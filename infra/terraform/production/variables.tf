# Valeurs propres au propriétaire : elles ne sont pas dans le dépôt, qui est public.
# Les écrire dans terraform.tfvars, ignoré par Git (docs/runbooks/infrastructure.md § 3).

variable "compte_aws" {
  description = "Numéro du compte AWS, 12 chiffres."
  type        = string
}

variable "domaine_site" {
  description = "Nom du site."
  type        = string
}

variable "domaine_api" {
  description = "Nom de l'API pour les téléphones."
  type        = string
}

variable "zone_dns_id" {
  description = "Zone Route 53 du domaine, ou null si le domaine est géré ailleurs."
  type        = string
  default     = null
}

variable "emails_alerte" {
  description = "Adresses qui reçoivent les alertes et le dépassement de budget."
  type        = list(string)
}

variable "github_sujet" {
  description = "Préfixe du jeton OIDC du dépôt : gh api repos/{owner}/{repo}/actions/oidc/customization/sub --jq .sub_claim_prefix"
  type        = string
}

variable "creer_fournisseur_github" {
  description = "Faux si l'autre environnement est dans le même compte et a déjà créé le fournisseur OIDC."
  type        = bool
  default     = true
}

variable "smtp" {
  description = "Serveur d'e-mail : { hote, port, expediteur }. Null : aucun e-mail ne part."
  type        = object({ hote = string, port = number, expediteur = string })
  default     = null
}

variable "firebase_projet" {
  description = "Projet Firebase, pour prévenir les téléphones Android. Null : rien ne part."
  type        = string
  default     = null
}

variable "apple" {
  description = "Notifications d'Apple : { application, equipe, cle_id }. Null : rien ne part vers les iPhone."
  type        = object({ application = string, equipe = string, cle_id = string })
  default     = null
}

variable "image_en_service" {
  description = "Étiquette en service (sha-<commit>), à donner dès qu'un déploiement a eu lieu."
  type        = string
  default     = "a-deployer"
}

variable "version_mots_de_passe" {
  description = "Augmenter ce nombre change les mots de passe de la base."
  type        = number
  default     = 1
}

variable "version_cle_sessions" {
  description = "Augmenter ce nombre change la clé des sessions."
  type        = number
  default     = 1
}
