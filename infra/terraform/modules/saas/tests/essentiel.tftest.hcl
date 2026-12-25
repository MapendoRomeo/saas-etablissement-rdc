# Contrôles sans compte AWS : le fournisseur est simulé, aucune ressource n'est créée.
#   terraform -chdir=infra/terraform/modules/saas init -backend=false && terraform -chdir=infra/terraform/modules/saas test

mock_provider "aws" {
  mock_data "aws_availability_zones" {
    defaults = { names = ["af-south-1a", "af-south-1b", "af-south-1c"] }
  }
  mock_data "aws_caller_identity" {
    defaults = { account_id = "000000000000" }
  }
  mock_data "aws_region" {
    defaults = { region = "af-south-1" }
  }
  mock_data "aws_partition" {
    defaults = { partition = "aws" }
  }
  mock_data "aws_iam_policy_document" {
    defaults = { json = "{}" }
  }
  mock_resource "aws_sns_topic" {
    defaults = { arn = "arn:aws:sns:af-south-1:000000000000:essai" }
  }
  mock_resource "aws_kms_key" {
    defaults = { arn = "arn:aws:kms:af-south-1:000000000000:key/00000000-0000-0000-0000-000000000000" }
  }
  mock_resource "aws_secretsmanager_secret" {
    defaults = { arn = "arn:aws:secretsmanager:af-south-1:000000000000:secret:essai-AbCdEf" }
  }
  mock_resource "aws_iam_role" {
    defaults = { arn = "arn:aws:iam::000000000000:role/essai" }
  }
  mock_resource "aws_lb" {
    defaults = { arn = "arn:aws:elasticloadbalancing:af-south-1:000000000000:loadbalancer/app/essai/0000000000000000" }
  }
  mock_resource "aws_lb_listener" {
    defaults = { arn = "arn:aws:elasticloadbalancing:af-south-1:000000000000:listener/app/essai/0000000000000000/0000000000000000" }
  }
  mock_resource "aws_lb_target_group" {
    defaults = { arn = "arn:aws:elasticloadbalancing:af-south-1:000000000000:targetgroup/essai/0000000000000000" }
  }
  mock_resource "aws_db_instance" {
    defaults = { arn = "arn:aws:rds:af-south-1:000000000000:db:essai" }
  }
  mock_resource "aws_backup_vault" {
    defaults = { arn = "arn:aws:backup:af-south-1:000000000000:backup-vault:essai" }
  }
  mock_resource "aws_ecs_cluster" {
    defaults = { arn = "arn:aws:ecs:af-south-1:000000000000:cluster/essai" }
  }
  mock_resource "aws_ecs_task_definition" {
    defaults = { arn = "arn:aws:ecs:af-south-1:000000000000:task-definition/essai:1" }
  }
  mock_resource "aws_service_discovery_service" {
    defaults = { arn = "arn:aws:servicediscovery:af-south-1:000000000000:service/srv-essai" }
  }
  mock_resource "aws_iam_openid_connect_provider" {
    defaults = { arn = "arn:aws:iam::000000000000:oidc-provider/token.actions.githubusercontent.com" }
  }
  mock_resource "aws_cloudwatch_log_group" {
    defaults = { arn = "arn:aws:logs:af-south-1:000000000000:log-group:essai" }
  }
  mock_resource "aws_ecr_repository" {
    defaults = { repository_url = "000000000000.dkr.ecr.af-south-1.amazonaws.com/essai" }
  }
}

mock_provider "random" {}

override_resource {
  target = aws_acm_certificate.public
  values = {
    arn = "arn:aws:acm:af-south-1:000000000000:certificate/essai"
    domain_validation_options = [
      { domain_name = "staging.exemple.invalid", resource_record_name = "_a", resource_record_type = "CNAME", resource_record_value = "_b" },
      { domain_name = "api.staging.exemple.invalid", resource_record_name = "_c", resource_record_type = "CNAME", resource_record_value = "_d" },
    ]
  }
}

variables {
  environnement     = "staging"
  protection        = false
  domaine_site      = "staging.exemple.invalid"
  domaine_api       = "api.staging.exemple.invalid"
  cidr              = "10.20.0.0/16"
  github_sujet      = "repo:exemple@1/essai@2"
  github_sauvegarde = true
  emails_alerte     = ["astreinte@exemple.invalid"]
  budget_mensuel    = 100
  journaux_jours    = 30
  redis             = { type = "cache.t4g.micro", noeuds = 1 }
  fichiers          = { versions = 7, copies = 35 }
  sauvegarde        = { quotidienne = 7, mensuelle = 35 }
  services = {
    api    = { cpu = 256, memoire = 512, instances = 1 }
    web    = { cpu = 256, memoire = 512, instances = 1 }
    worker = { cpu = 256, memoire = 512, instances = 1 }
  }
  base = { classe = "db.t4g.micro", disque = 20, disque_max = 50, multi_zone = false, retention = 7, connexions_alerte = 80 }
}

run "staging" {
  assert {
    condition = toset(keys(output.github_variables)) == toset([
      "STAGING_API_CONTAINER_NAME", "STAGING_API_SERVICE", "STAGING_API_TASK_DEFINITION", "STAGING_API_URL",
      "STAGING_AWS_REGION", "STAGING_BACKUP_ALERT_TOPIC_ARN", "STAGING_BACKUP_BUCKET", "STAGING_BACKUP_ROLE_ARN",
      "STAGING_BACKUP_VAULT", "STAGING_ECR_REGISTRY", "STAGING_ECS_CLUSTER", "STAGING_ECS_SECURITY_GROUPS",
      "STAGING_PRIVATE_SUBNETS", "STAGING_RDS_INSTANCE_ARN", "STAGING_S3_BUCKET", "STAGING_WEB_CONTAINER_NAME",
      "STAGING_WEB_SERVICE", "STAGING_WEB_TASK_DEFINITION", "STAGING_WEB_URL", "STAGING_WORKER_CONTAINER_NAME",
      "STAGING_WORKER_SERVICE", "STAGING_WORKER_TASK_DEFINITION",
    ])
    error_message = "Les sorties doivent porter exactement les noms lus par deploy-staging.yml et backup.yml."
  }

  assert {
    condition     = keys(output.github_secrets) == ["STAGING_AWS_ROLE_ARN"]
    error_message = "Un seul secret GitHub : le rôle."
  }

  assert {
    condition     = !aws_db_instance.base.publicly_accessible && aws_db_instance.base.storage_encrypted && aws_db_instance.base.backup_retention_period >= 7
    error_message = "La base est privée, chiffrée, avec retour dans le temps."
  }

  assert {
    condition     = alltrue([for r in aws_vpc_security_group_ingress_rule.public : r.security_group_id == aws_security_group.tous["repartiteur"].id])
    error_message = "Seul le répartiteur reçoit des connexions d'Internet."
  }

  assert {
    condition     = alltrue([for r in aws_vpc_security_group_ingress_rule.interne : r.cidr_ipv4 == null && r.from_port == r.to_port])
    error_message = "À l'intérieur, chaque ouverture vise un groupe et un seul port."
  }

  assert {
    condition     = alltrue([for b in aws_s3_bucket_public_access_block.tous : b.block_public_acls && b.block_public_policy && b.ignore_public_acls && b.restrict_public_buckets])
    error_message = "Aucun compartiment public."
  }

  # Même contrôle que le travail validate-secrets du pipeline.
  assert {
    condition = alltrue(flatten([
      for t in aws_ecs_task_definition.tous : [
        for c in jsondecode(t.container_definitions) : [
          for v in try(c.environment, []) : !can(regex("(?i)(secret|password|token|database_url|api[_-]?key|private[_-]?key|credential)", v.name))
        ]
      ]
    ]))
    error_message = "Aucun secret en clair dans une définition de tâche."
  }

  assert {
    condition = (
      contains(jsondecode(aws_ecs_task_definition.tous["worker"].container_definitions)[0].secrets[*].name, "DATABASE_URL")
      && !contains(jsondecode(aws_ecs_task_definition.tous["api"].container_definitions)[0].secrets[*].name, "DATABASE_URL")
      && contains(jsondecode(aws_ecs_task_definition.tous["api"].container_definitions)[0].secrets[*].name, "APP_DATABASE_URL")
      && length(jsondecode(aws_ecs_task_definition.tous["web"].container_definitions)[0].secrets) == 0
    )
    error_message = "Le compte propriétaire ne va qu'au worker (migrations), app_rw à l'API et au worker, rien au site."
  }

  # Les deux moitiés de la règle de garde-fous-reseau.md § 2.5.
  assert {
    condition = (
      { for v in jsondecode(aws_ecs_task_definition.tous["api"].container_definitions)[0].environment : v.name => v.value }["API_TRUSTED_PROXY_HOPS"] == "1"
      && { for v in jsondecode(aws_ecs_task_definition.tous["web"].container_definitions)[0].environment : v.name => v.value }["API_URL"] == "http://api.saas-staging.internal:8080"
    )
    error_message = "Un mandataire de confiance, et le site joint l'API par son adresse interne."
  }

  # Sans fournisseur choisi, aucun réglage des téléphones : le worker refuserait de
  # démarrer sur un groupe incomplet.
  assert {
    condition = alltrue(flatten([
      for t in aws_ecs_task_definition.tous : [
        for c in jsondecode(t.container_definitions) : [
          for v in concat(c.environment, c.secrets) : !startswith(v.name, "FCM_") && !startswith(v.name, "APNS_")
        ]
      ]
    ]))
    error_message = "Les réglages des téléphones sont absents par défaut."
  }

  # Commande à recopier dans un terminal : ce qui suit --overrides est du JSON.
  assert {
    condition = jsondecode(split("'", split("--overrides ", output.tache_compte_plateforme)[1])[1]) == {
      containerOverrides = [{ name = "worker", command = ["/usr/local/bin/compte-plateforme", "ADRESSE", "SUPER_ADMIN"] }]
    }
    error_message = "La commande du premier accès vise le conteneur du worker."
  }

  assert {
    condition = [
      for c in data.aws_iam_policy_document.github_confiance.statement[0].condition : one(c.values) if endswith(c.variable, ":sub")
    ] == ["repo:exemple@1/essai@2:environment:staging"]
    error_message = "Le rôle n'est ouvert qu'à ce dépôt et à cet environnement."
  }
}

run "production" {
  variables {
    environnement     = "production"
    protection        = true
    antivirus         = true
    github_sauvegarde = false
    passerelles_nat   = 2
    smtp              = { hote = "smtp.exemple.invalid", port = 587, expediteur = "École <ecole@exemple.invalid>" }
    firebase_projet   = "essai"
    apple             = { application = "essai.invalid", equipe = "EQUIPE0000", cle_id = "CLE0000000" }
    redis             = { type = "cache.t4g.small", noeuds = 2 }
  }

  assert {
    condition     = aws_db_instance.base.deletion_protection && !aws_db_instance.base.skip_final_snapshot && aws_lb.public.enable_deletion_protection
    error_message = "En production, rien ne se détruit par erreur."
  }

  assert {
    condition     = length(aws_iam_role_policy.github_sauvegarde) == 0
    error_message = "En production, GitHub ne lit pas les fichiers des écoles."
  }

  # docs/runbooks/notifications-push.md § 1 : les deux clés vont au worker seul, l'API
  # n'a que de quoi annoncer le canal.
  assert {
    condition = (
      toset([for v in jsondecode(aws_ecs_task_definition.tous["api"].container_definitions)[0].environment : v.name if can(regex("^(FCM|APNS)_", v.name))]) == toset(["FCM_PROJECT_ID", "APNS_TOPIC"])
      && length([for v in jsondecode(aws_ecs_task_definition.tous["api"].container_definitions)[0].secrets : v if can(regex("^(FCM|APNS)_", v.name))]) == 0
      && toset([for v in jsondecode(aws_ecs_task_definition.tous["worker"].container_definitions)[0].environment : v.name if can(regex("^(FCM|APNS)_", v.name))]) == toset(["FCM_PROJECT_ID", "APNS_TOPIC", "APNS_TEAM_ID", "APNS_KEY_ID"])
      && toset([for v in jsondecode(aws_ecs_task_definition.tous["worker"].container_definitions)[0].secrets : v.name if can(regex("^(FCM|APNS)_", v.name))]) == toset(["FCM_CREDENTIALS", "APNS_PRIVATE_KEY"])
    )
    error_message = "Chaque réglage des téléphones va au bon service, les clés en secrets."
  }

  # Google et Apple répondent en 443, sans autre ouverture.
  assert {
    condition     = aws_vpc_security_group_egress_rule.internet["worker-https"].to_port == 443 && aws_vpc_security_group_egress_rule.internet["worker-https"].cidr_ipv4 == "0.0.0.0/0"
    error_message = "Le worker joint Google et Apple."
  }

  assert {
    condition     = jsondecode(aws_ecs_task_definition.tous["worker"].container_definitions)[*].name == ["worker", "clamav"]
    error_message = "L'antivirus accompagne le worker."
  }
}

run "sujet_github_avec_joker" {
  command = plan

  variables {
    github_sujet = "repo:exemple/*"
  }

  expect_failures = [var.github_sujet]
}

run "cle_apple_mal_recopiee" {
  command = plan

  variables {
    apple = { application = "essai.invalid", equipe = "EQUIPE", cle_id = "CLE0000000" }
  }

  expect_failures = [var.apple]
}
