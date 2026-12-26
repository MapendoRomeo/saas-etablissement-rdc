terraform {
  required_version = ">= 1.11"

  # Versions exactes ; leurs empreintes sont dans .terraform.lock.hcl.
  required_providers {
    aws = {
      source  = "hashicorp/aws"
      version = "6.75.0"
    }
    random = {
      source  = "hashicorp/random"
      version = "3.9.1"
    }
  }
}

provider "aws" {
  region = "af-south-1"

  # Refuse de travailler dans un autre compte que celui prévu.
  allowed_account_ids = [var.compte_aws]

  default_tags {
    tags = {
      Projet = "saas-etablissement"
      Gere   = "terraform"
    }
  }
}
