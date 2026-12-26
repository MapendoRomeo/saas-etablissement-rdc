# Deux compartiments privés : les fichiers des écoles et leur copie de sauvegarde.
# Le nom est complété par AWS : les noms simples sont déjà pris dans le monde.

locals {
  compartiments = { documents = "fichiers des écoles", copies = "copies de sauvegarde" }
  compartiment  = { for nom, b in aws_s3_bucket.tous : nom => b }

  # Copies de production : ni effacées ni remplacées avant l'échéance, même par erreur.
  # Fixé à la création : indépendant de `protection`, qui peut changer.
  verrou = var.environnement == "production"
}

resource "aws_s3_bucket" "tous" {
  for_each = local.compartiments

  bucket_prefix = "${local.nom}-${each.key}-"
  force_destroy = !var.protection

  object_lock_enabled = each.key == "copies" && local.verrou
}

resource "aws_s3_bucket_public_access_block" "tous" {
  for_each = local.compartiment

  bucket                  = each.value.id
  block_public_acls       = true
  block_public_policy     = true
  ignore_public_acls      = true
  restrict_public_buckets = true
}

resource "aws_s3_bucket_ownership_controls" "tous" {
  for_each = local.compartiment

  bucket = each.value.id
  rule {
    object_ownership = "BucketOwnerEnforced"
  }
}

resource "aws_s3_bucket_versioning" "tous" {
  for_each = local.compartiment

  bucket = each.value.id
  versioning_configuration {
    status = "Enabled"
  }
}

resource "aws_s3_bucket_server_side_encryption_configuration" "tous" {
  for_each = local.compartiment

  bucket = each.value.id
  rule {
    bucket_key_enabled = true
    apply_server_side_encryption_by_default {
      sse_algorithm     = "aws:kms"
      kms_master_key_id = local.cle
    }
  }
}

data "aws_iam_policy_document" "compartiment" {
  for_each = local.compartiment

  statement {
    sid       = "HttpsSeulement"
    effect    = "Deny"
    actions   = ["s3:*"]
    resources = [each.value.arn, "${each.value.arn}/*"]

    principals {
      type        = "*"
      identifiers = ["*"]
    }
    condition {
      test     = "Bool"
      variable = "aws:SecureTransport"
      values   = ["false"]
    }
  }

  # Une version effacée ne se récupère pas. Les règles de durée d'AWS restent permises.
  dynamic "statement" {
    for_each = var.protection ? [1] : []
    content {
      sid       = "RienNeSEfface"
      effect    = "Deny"
      actions   = ["s3:DeleteBucket", "s3:DeleteObjectVersion"]
      resources = [each.value.arn, "${each.value.arn}/*"]

      principals {
        type        = "*"
        identifiers = ["*"]
      }
    }
  }
}

resource "aws_s3_bucket_policy" "tous" {
  for_each = local.compartiment

  bucket     = each.value.id
  policy     = data.aws_iam_policy_document.compartiment[each.key].json
  depends_on = [aws_s3_bucket_public_access_block.tous]
}

resource "aws_s3_bucket_object_lock_configuration" "copies" {
  count  = local.verrou ? 1 : 0
  bucket = aws_s3_bucket.tous["copies"].id

  rule {
    default_retention {
      mode = "GOVERNANCE"
      days = var.fichiers.copies
    }
  }

  depends_on = [aws_s3_bucket_versioning.tous]
}

resource "aws_s3_bucket_lifecycle_configuration" "documents" {
  bucket     = aws_s3_bucket.tous["documents"].id
  depends_on = [aws_s3_bucket_versioning.tous]

  # L'application ne signe pas DELETE : elle efface un document supprimé, un export échu
  # ou un dépôt analysé en l'écrasant par un objet vide. S3 n'accepte pas de joker dans un
  # préfixe : viser les objets de zéro octet les couvre tous, exports compris.
  rule {
    id     = "objets-vides"
    status = "Enabled"

    filter {
      and {
        prefix                = "tenants/"
        object_size_less_than = 1
      }
    }
    expiration {
      days = 1
    }
  }

  # Le contenu écrasé quitte le compartiment après ce nombre de jours. Les sauvegardes,
  # qui emportent toutes les versions, le gardent encore (infrastructure.md § 4.1).
  rule {
    id     = "anciennes-versions"
    status = "Enabled"

    filter {}
    noncurrent_version_expiration {
      noncurrent_days = var.fichiers.versions
    }
    expiration {
      expired_object_delete_marker = true
    }
    abort_incomplete_multipart_upload {
      days_after_initiation = 7
    }
  }
}

resource "aws_s3_bucket_lifecycle_configuration" "copies" {
  bucket     = aws_s3_bucket.tous["copies"].id
  depends_on = [aws_s3_bucket_versioning.tous]

  rule {
    id     = "echeance"
    status = "Enabled"

    filter {}
    expiration {
      days = var.fichiers.copies
    }
    noncurrent_version_expiration {
      noncurrent_days = 1
    }
    abort_incomplete_multipart_upload {
      days_after_initiation = 7
    }
  }
}

# Le navigateur échange directement avec S3, par une adresse signée : il y dépose un
# fichier (PUT), et la visionneuse du site l'y relit (GET). Elle n'en lit que le statut et
# le contenu : aucun en-tête à exposer.
resource "aws_s3_bucket_cors_configuration" "documents" {
  bucket = aws_s3_bucket.tous["documents"].id

  cors_rule {
    allowed_origins = ["https://${var.domaine_site}"]
    allowed_methods = ["GET", "PUT"]
    allowed_headers = ["content-type"]
    max_age_seconds = 3600
  }
}

# --- Compte qui signe les adresses de dépôt et de lecture ---
#
# L'application signe elle-même (backend/crates/tenant-db/src/storage.rs) avec une clé
# durable : elle ne sait pas joindre le jeton de session d'un rôle ECS. D'où un compte
# IAM, limité à ce compartiment. Sa clé se crée à la main : ici, elle finirait dans l'état.

resource "aws_iam_user" "stockage" {
  name          = "${local.nom}-stockage"
  force_destroy = true
}

data "aws_iam_policy_document" "stockage" {
  # Effacer, c'est écraser : PutObject suffit. Sans droit Delete ni accès aux anciennes
  # versions, une clé volée ne peut ni les détruire ni les relire.
  statement {
    sid       = "Fichiers"
    actions   = ["s3:GetObject", "s3:PutObject"]
    resources = ["${aws_s3_bucket.tous["documents"].arn}/tenants/*"]
  }

  # Sans ce droit, S3 répond 403 au lieu de 404 pour un fichier absent, et l'API
  # annonce une panne du stockage au lieu d'un dépôt manquant.
  statement {
    sid       = "FichierAbsent"
    actions   = ["s3:ListBucket"]
    resources = [aws_s3_bucket.tous["documents"].arn]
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

resource "aws_iam_user_policy" "stockage" {
  name   = "fichiers"
  user   = aws_iam_user.stockage.name
  policy = data.aws_iam_policy_document.stockage.json
}
