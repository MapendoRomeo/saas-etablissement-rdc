# Copies quotidiennes et mensuelles de la base et des fichiers, indépendantes de
# GitHub. Elles s'ajoutent au retour dans le temps de RDS (base.tf) et aux versions
# de S3 (stockage.tf).

resource "aws_backup_vault" "principal" {
  name          = "${local.nom}-backup"
  kms_key_arn   = local.cle
  force_destroy = !var.protection
}

resource "aws_backup_plan" "principal" {
  name = local.nom

  rule {
    rule_name         = "quotidienne"
    target_vault_name = aws_backup_vault.principal.name
    schedule          = "cron(0 0 * * ? *)"
    start_window      = 60
    completion_window = 180
    lifecycle {
      delete_after = var.sauvegarde.quotidienne
    }
  }

  rule {
    rule_name         = "mensuelle"
    target_vault_name = aws_backup_vault.principal.name
    schedule          = "cron(0 0 1 * ? *)"
    start_window      = 60
    completion_window = 180
    lifecycle {
      delete_after = var.sauvegarde.mensuelle
    }
  }
}

resource "aws_backup_selection" "principal" {
  name         = local.nom
  plan_id      = aws_backup_plan.principal.id
  iam_role_arn = aws_iam_role.sauvegarde.arn
  resources    = [aws_db_instance.base.arn, aws_s3_bucket.tous["documents"].arn]
}

data "aws_iam_policy_document" "sauvegarde" {
  statement {
    actions = ["sts:AssumeRole"]
    principals {
      type        = "Service"
      identifiers = ["backup.amazonaws.com"]
    }
    condition {
      test     = "StringEquals"
      variable = "aws:SourceAccount"
      values   = [local.compte]
    }
  }
}

resource "aws_iam_role" "sauvegarde" {
  name               = "${local.nom}-backup-role"
  assume_role_policy = data.aws_iam_policy_document.sauvegarde.json
}

# Politiques d'AWS pour sauvegarder. Celles qui permettent de restaurer ne sont pas
# données : une restauration est un geste humain, avec un compte d'administration.
resource "aws_iam_role_policy_attachment" "sauvegarde" {
  for_each = toset([
    "service-role/AWSBackupServiceRolePolicyForBackup",
    "AWSBackupServiceRolePolicyForS3Backup",
  ])

  role       = aws_iam_role.sauvegarde.name
  policy_arn = "${local.arn}:iam::aws:policy/${each.key}"
}
