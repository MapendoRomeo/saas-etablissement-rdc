resource "aws_db_subnet_group" "base" {
  name       = local.nom
  subnet_ids = local.donnees
}

resource "aws_db_parameter_group" "base" {
  name   = "${local.nom}-pg17"
  family = "postgres17"

  # Refuse toute connexion en clair.
  parameter {
    name  = "rds.force_ssl"
    value = "1"
  }

  lifecycle {
    create_before_destroy = true
  }
}

resource "aws_db_instance" "base" {
  identifier     = "${local.nom}-db"
  engine         = "postgres"
  engine_version = "17"
  instance_class = var.base.classe
  db_name        = "saas_etablissement"

  # Compte des migrations (DATABASE_URL). L'API et le worker utilisent app_rw.
  username            = local.proprietaire
  password_wo         = local.mot_de_passe["proprietaire"]
  password_wo_version = var.version_mots_de_passe

  allocated_storage     = var.base.disque
  max_allocated_storage = var.base.disque_max
  storage_type          = "gp3"
  storage_encrypted     = true
  kms_key_id            = local.cle

  multi_az               = var.base.multi_zone
  publicly_accessible    = false
  db_subnet_group_name   = aws_db_subnet_group.base.name
  vpc_security_group_ids = [local.groupe["base"]]
  parameter_group_name   = aws_db_parameter_group.base.name

  # Retour dans le temps à la seconde près (RPO de 15 min au plus). Les fenêtres
  # évitent 00:00 et 01:17 UTC : AWS Backup ne démarre pas dans l'heure qui les précède.
  backup_retention_period    = var.base.retention
  backup_window              = "21:30-22:00"
  maintenance_window         = "sun:04:00-sun:05:00"
  auto_minor_version_upgrade = true
  copy_tags_to_snapshot      = true

  deletion_protection       = var.protection
  delete_automated_backups  = !var.protection
  skip_final_snapshot       = !var.protection
  final_snapshot_identifier = "${local.nom}-db-final"
  apply_immediately         = !var.protection

  # Pas d'export du journal PostgreSQL vers CloudWatch : ses messages d'erreur
  # citent des valeurs (« Key (email)=(…) already exists »).

  lifecycle {
    # RDS avance seul de version mineure.
    ignore_changes = [engine_version]
  }
}
