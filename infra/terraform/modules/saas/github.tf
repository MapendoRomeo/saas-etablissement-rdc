# Accès de GitHub Actions, sans clé durable : un jeton OIDC échangé contre un rôle.

locals {
  oidc             = "token.actions.githubusercontent.com"
  fournisseur_oidc = var.creer_fournisseur_github ? aws_iam_openid_connect_provider.github[0].arn : "${local.arn}:iam::${local.compte}:oidc-provider/${local.oidc}"
}

resource "aws_iam_openid_connect_provider" "github" {
  count = var.creer_fournisseur_github ? 1 : 0

  url            = "https://${local.oidc}"
  client_id_list = ["sts.amazonaws.com"]
}

# Trois conditions à la fois : ce dépôt et son environnement GitHub (le sujet), la
# branche main (ref), et un jeton émis pour AWS (aud).
data "aws_iam_policy_document" "github_confiance" {
  statement {
    actions = ["sts:AssumeRoleWithWebIdentity"]
    principals {
      type        = "Federated"
      identifiers = [local.fournisseur_oidc]
    }
    condition {
      test     = "StringEquals"
      variable = "${local.oidc}:aud"
      values   = ["sts.amazonaws.com"]
    }
    condition {
      test     = "StringEquals"
      variable = "${local.oidc}:sub"
      values   = ["${var.github_sujet}:environment:${var.environnement}"]
    }
    condition {
      test     = "StringEquals"
      variable = "${local.oidc}:ref"
      values   = ["refs/heads/main"]
    }
  }
}

resource "aws_iam_role" "github" {
  name                 = "${local.nom}-github"
  assume_role_policy   = data.aws_iam_policy_document.github_confiance.json
  max_session_duration = 3600
}

data "aws_iam_policy_document" "github" {
  statement {
    sid       = "JetonDuRegistre"
    actions   = ["ecr:GetAuthorizationToken"]
    resources = ["*"] # Cette action n'accepte pas de ressource.
  }

  statement {
    sid = "PousserLesImages"
    actions = [
      "ecr:BatchCheckLayerAvailability",
      "ecr:BatchGetImage",
      "ecr:CompleteLayerUpload",
      "ecr:GetDownloadUrlForLayer",
      "ecr:InitiateLayerUpload",
      "ecr:PutImage",
      "ecr:UploadLayerPart",
    ]
    resources = [for r in aws_ecr_repository.tous : r.arn]
  }

  statement {
    sid       = "LireLesDefinitions"
    actions   = ["ecs:DescribeTaskDefinition", "ecs:ListTaskDefinitions"]
    resources = ["*"] # Ces actions n'acceptent pas de ressource.
  }

  statement {
    sid       = "EnregistrerLesDefinitions"
    actions   = ["ecs:RegisterTaskDefinition"]
    resources = [for t in aws_ecs_task_definition.tous : "${t.arn_without_revision}:*"]
  }

  statement {
    sid       = "LancerLaMigration"
    actions   = ["ecs:RunTask"]
    resources = ["${aws_ecs_task_definition.tous["operations"].arn_without_revision}:*"]
    condition {
      test     = "ArnEquals"
      variable = "ecs:cluster"
      values   = [aws_ecs_cluster.principal.arn]
    }
  }

  statement {
    sid     = "SuivreEtMettreAJour"
    actions = ["ecs:DescribeServices", "ecs:DescribeTasks", "ecs:UpdateService"]
    resources = concat(
      [for s in keys(var.services) : "${local.arn}:ecs:${local.region}:${local.compte}:service/${local.nom}/${s}"],
      ["${local.arn}:ecs:${local.region}:${local.compte}:task/${local.nom}/*"],
    )
  }

  statement {
    sid       = "ConfierLesRolesAECS"
    actions   = ["iam:PassRole"]
    resources = [for t in keys(local.taches) : aws_iam_role.execution[t].arn]
    condition {
      test     = "StringEquals"
      variable = "iam:PassedToService"
      values   = ["ecs-tasks.amazonaws.com"]
    }
  }

  statement {
    sid       = "Alerter"
    actions   = ["sns:Publish"]
    resources = [aws_sns_topic.alertes.arn]
  }
}

resource "aws_iam_role_policy" "github" {
  name   = "deployer"
  role   = aws_iam_role.github.name
  policy = data.aws_iam_policy_document.github.json
}

# Ce que demande backup.yml, et rien d'autre : lancer la sauvegarde de la base, lire
# les fichiers et écrire leur copie. Il ne peut ni effacer ni relire les copies.
data "aws_iam_policy_document" "github_sauvegarde" {
  statement {
    sid       = "LancerLaSauvegarde"
    actions   = ["backup:StartBackupJob"]
    resources = [aws_backup_vault.principal.arn]
  }

  statement {
    sid       = "SuivreLaSauvegarde"
    actions   = ["backup:DescribeBackupJob"]
    resources = ["*"] # Cette action n'accepte pas de ressource.
  }

  statement {
    sid       = "ConfierLeRoleABackup"
    actions   = ["iam:PassRole"]
    resources = [aws_iam_role.sauvegarde.arn]
    condition {
      test     = "StringEquals"
      variable = "iam:PassedToService"
      values   = ["backup.amazonaws.com"]
    }
  }

  statement {
    sid       = "Lister"
    actions   = ["s3:ListBucket"]
    resources = [for b in aws_s3_bucket.tous : b.arn]
  }

  statement {
    sid       = "LireLesFichiers"
    actions   = ["s3:GetObject", "s3:GetObjectTagging"]
    resources = ["${aws_s3_bucket.tous["documents"].arn}/*"]
  }

  statement {
    sid       = "EcrireLesCopies"
    actions   = ["s3:PutObject", "s3:PutObjectTagging"]
    resources = ["${aws_s3_bucket.tous["copies"].arn}/daily/*"]
  }

  statement {
    sid       = "Chiffrement"
    actions   = ["kms:Decrypt", "kms:GenerateDataKey"]
    resources = [local.cle]
    condition {
      test     = "StringEquals"
      variable = "kms:ViaService"
      values   = ["s3.${local.region}.amazonaws.com"]
    }
  }
}

resource "aws_iam_role_policy" "github_sauvegarde" {
  count = var.github_sauvegarde ? 1 : 0

  name   = "sauvegarder"
  role   = aws_iam_role.github.name
  policy = data.aws_iam_policy_document.github_sauvegarde.json
}
