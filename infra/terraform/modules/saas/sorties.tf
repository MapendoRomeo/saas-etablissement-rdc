locals {
  prefixe = upper(var.environnement)

  # Mêmes noms que dans deploy-staging.yml et backup.yml.
  github_variables = merge(
    {
      AWS_REGION          = local.region
      ECR_REGISTRY        = split("/", aws_ecr_repository.tous["api"].repository_url)[0]
      ECS_CLUSTER         = aws_ecs_cluster.principal.name
      PRIVATE_SUBNETS     = join(",", local.prives)
      ECS_SECURITY_GROUPS = local.groupe["worker"]
      API_URL             = "https://${var.domaine_api}"
      # /connexion : la racine du site redirige, et le contrôle du pipeline exige un 200.
      WEB_URL                = "https://${var.domaine_site}/connexion"
      RDS_INSTANCE_ARN       = aws_db_instance.base.arn
      BACKUP_VAULT           = aws_backup_vault.principal.name
      BACKUP_ROLE_ARN        = aws_iam_role.sauvegarde.arn
      BACKUP_ALERT_TOPIC_ARN = aws_sns_topic.alertes.arn
      S3_BUCKET              = aws_s3_bucket.tous["documents"].id
      BACKUP_BUCKET          = aws_s3_bucket.tous["copies"].id
    },
    { for s in keys(var.services) : "${upper(s)}_SERVICE" => aws_ecs_service.tous[s].name },
    { for s in keys(var.services) : "${upper(s)}_TASK_DEFINITION" => aws_ecs_task_definition.tous[s].family },
    { for s in keys(var.services) : "${upper(s)}_CONTAINER_NAME" => s },
  )
}

output "github_variables" {
  description = "Variables de l'environnement GitHub (Settings, Environments)."
  value       = { for nom, valeur in local.github_variables : "${local.prefixe}_${nom}" => valeur }
}

output "github_secrets" {
  description = "Secret de l'environnement GitHub."
  value       = { "${local.prefixe}_AWS_ROLE_ARN" = aws_iam_role.github.arn }
}

output "dns_a_creer" {
  description = "Enregistrements à créer chez l'hébergeur du domaine, si aucune zone Route 53 n'est donnée."
  value = local.dns_gere ? null : {
    preuves = local.preuves
    adresses = {
      (var.domaine_site) = "CNAME ${aws_lb.public.dns_name}"
      (var.domaine_api)  = "CNAME ${aws_lb.public.dns_name}"
    }
  }
}

output "compte_stockage" {
  description = "Compte IAM dont la clé se crée à la main (docs/runbooks/infrastructure.md § 3)."
  value       = aws_iam_user.stockage.name
}

# Tâches ponctuelles, dans le réseau du worker : lui et l'API sont seuls à joindre la base.
locals {
  lancer = join(" ", [
    "aws ecs run-task --region ${local.region} --cluster ${aws_ecs_cluster.principal.name} --launch-type FARGATE",
    "--network-configuration 'awsvpcConfiguration={subnets=[${join(",", local.prives)}],securityGroups=[${local.groupe["worker"]}],assignPublicIp=DISABLED}'",
  ])
}

output "tache_role_app" {
  description = "Commande qui crée app_rw ou change son mot de passe."
  value       = "${local.lancer} --task-definition ${aws_ecs_task_definition.role_app.family}"
}

# Image et secrets du worker, avec une autre commande, comme pour `migrate`. Demande un
# premier déploiement : avant lui, cette image n'existe pas.
output "tache_compte_plateforme" {
  description = "Commande qui donne un accès à la plateforme : y remplacer ADRESSE."
  value = join(" ", [
    "${local.lancer} --task-definition ${aws_ecs_task_definition.tous["worker"].family}",
    "--overrides '${jsonencode({
      containerOverrides = [{
        name    = "worker"
        command = ["/usr/local/bin/compte-plateforme", "ADRESSE", "SUPER_ADMIN"]
      }]
    })}'",
  ])
}
