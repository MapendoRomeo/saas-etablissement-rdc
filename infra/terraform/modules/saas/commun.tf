data "aws_caller_identity" "ici" {}
data "aws_region" "ici" {}
data "aws_partition" "ici" {}

locals {
  nom    = "saas-${var.environnement}"
  region = data.aws_region.ici.region
  compte = data.aws_caller_identity.ici.account_id
  arn    = "arn:${data.aws_partition.ici.partition}"

  # Une clé de chiffrement par environnement : base, fichiers, Redis, secrets, coffre.
  cle = aws_kms_key.donnees.arn
}

resource "aws_kms_key" "donnees" {
  description             = "Données de ${local.nom}"
  enable_key_rotation     = true
  deletion_window_in_days = 30
}

resource "aws_kms_alias" "donnees" {
  name          = "alias/${local.nom}"
  target_key_id = aws_kms_key.donnees.key_id
}
