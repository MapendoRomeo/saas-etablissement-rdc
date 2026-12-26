terraform {
  # 1.11 : premiers arguments en écriture seule, qui gardent les mots de passe hors de l'état.
  required_version = ">= 1.11"

  required_providers {
    aws = {
      source  = "hashicorp/aws"
      version = ">= 6.0"
    }
    random = {
      source  = "hashicorp/random"
      version = ">= 3.7"
    }
  }
}
