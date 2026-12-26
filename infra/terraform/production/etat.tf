# État distant dans S3, verrouillé par S3 lui-même. Le nom du compartiment, propre au
# compte, se donne à l'initialisation :
#   terraform init -backend-config="bucket=<compartiment de l'état>"
terraform {
  backend "s3" {
    key          = "production/terraform.tfstate"
    region       = "af-south-1"
    encrypt      = true
    use_lockfile = true
  }
}
