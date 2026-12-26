# Aucune valeur dans le code ni dans l'état Terraform : les mots de passe sont tirés
# au hasard pendant l'application (ressources éphémères) et écrits directement dans
# Secrets Manager (arguments en écriture seule).

locals {
  secrets = {
    mot-de-passe-proprietaire = "Compte PostgreSQL des migrations"
    mot-de-passe-app-rw       = "Compte PostgreSQL de l'API et du worker"
    database-url              = "DATABASE_URL : propriétaire, tâches operations et role-app seulement"
    app-database-url          = "APP_DATABASE_URL : app_rw, API et worker"
    auth-jwt-secret           = "AUTH_JWT_SECRET : signature des sessions"
    auth-mfa-encryption-key   = "AUTH_MFA_ENCRYPTION_KEY : à ne jamais changer, sinon les seconds facteurs sont perdus"
    # Coquilles vides, à remplir à la main (docs/runbooks/infrastructure.md § 3.4). Seule
    # celle de S3 est obligatoire : les autres attendent le réglage qui les fait lire.
    s3               = "Clé d'accès au stockage : S3_ACCESS_KEY_ID, S3_SECRET_ACCESS_KEY"
    smtp             = "Compte d'envoi : SMTP_USERNAME, SMTP_PASSWORD"
    fcm-credentials  = "FCM_CREDENTIALS : fichier JSON du compte de service Firebase"
    apns-private-key = "APNS_PRIVATE_KEY : contenu du fichier .p8 d'Apple"
  }
  secret = { for nom, s in aws_secretsmanager_secret.tous : nom => s.arn }

  proprietaire = "saas_proprietaire"
  mot_de_passe = { for nom, v in ephemeral.aws_secretsmanager_secret_version.mots_de_passe : nom => v.secret_string }
  serveur_base = "${aws_db_instance.base.address}:5432/${aws_db_instance.base.db_name}?sslmode=require"
}

resource "aws_secretsmanager_secret" "tous" {
  for_each = local.secrets

  name        = "saas/${var.environnement}/${each.key}"
  description = each.value
  kms_key_id  = local.cle

  # En production, un secret effacé par erreur se récupère pendant 30 jours.
  recovery_window_in_days = var.protection ? 30 : 0
}

ephemeral "random_password" "tous" {
  for_each = toset(["proprietaire", "app-rw", "sessions", "mfa"])

  length  = 48
  special = false # Lettres et chiffres : la valeur entre telle quelle dans une URL.
}

# Écrits d'abord, puis relus : si une application s'arrête au milieu, la suivante
# reprend les mêmes mots de passe au lieu d'en tirer d'autres.
resource "aws_secretsmanager_secret_version" "mots_de_passe" {
  for_each = toset(["proprietaire", "app-rw"])

  secret_id                = local.secret["mot-de-passe-${each.key}"]
  secret_string_wo         = ephemeral.random_password.tous[each.key].result
  secret_string_wo_version = var.version_mots_de_passe
}

ephemeral "aws_secretsmanager_secret_version" "mots_de_passe" {
  for_each = aws_secretsmanager_secret_version.mots_de_passe

  secret_id  = each.value.secret_id
  version_id = each.value.version_id
}

resource "aws_secretsmanager_secret_version" "database_url" {
  secret_id                = local.secret["database-url"]
  secret_string_wo         = "postgres://${local.proprietaire}:${local.mot_de_passe["proprietaire"]}@${local.serveur_base}"
  secret_string_wo_version = var.version_mots_de_passe
}

resource "aws_secretsmanager_secret_version" "app_database_url" {
  secret_id                = local.secret["app-database-url"]
  secret_string_wo         = "postgres://app_rw:${local.mot_de_passe["app-rw"]}@${local.serveur_base}"
  secret_string_wo_version = var.version_mots_de_passe
}

resource "aws_secretsmanager_secret_version" "sessions" {
  secret_id                = local.secret["auth-jwt-secret"]
  secret_string_wo         = ephemeral.random_password.tous["sessions"].result
  secret_string_wo_version = var.version_cle_sessions
}

resource "aws_secretsmanager_secret_version" "mfa" {
  secret_id                = local.secret["auth-mfa-encryption-key"]
  secret_string_wo         = ephemeral.random_password.tous["mfa"].result
  secret_string_wo_version = 1
}
