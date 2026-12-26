# Terraform crée les services et leurs réglages ; le pipeline y met les images.
# À chaque déploiement, deploy-staging.yml copie la dernière définition de tâche,
# change l'image et met à jour le service. Un réglage modifié ici prend donc effet au
# déploiement suivant.

resource "aws_ecr_repository" "tous" {
  for_each = var.services

  name         = "${local.nom}/${each.key}"
  force_delete = !var.protection

  # Modifiable : redéployer un même commit repousse la même étiquette sha-<commit>.
  image_tag_mutability = "MUTABLE"

  image_scanning_configuration {
    scan_on_push = true
  }
}

resource "aws_ecr_lifecycle_policy" "tous" {
  for_each = aws_ecr_repository.tous

  repository = each.value.name
  policy = jsonencode({
    rules = [
      {
        rulePriority = 1
        description  = "Restes de construction"
        selection    = { tagStatus = "untagged", countType = "sinceImagePushed", countUnit = "days", countNumber = 7 }
        action       = { type = "expire" }
      },
      {
        rulePriority = 2
        description  = "Vingt versions pour revenir en arriere"
        selection    = { tagStatus = "tagged", tagPrefixList = ["sha-"], countType = "imageCountMoreThan", countNumber = 20 }
        action       = { type = "expire" }
      },
    ]
  })
}

resource "aws_ecs_cluster" "principal" {
  name = local.nom

  # Les mesures détaillées par conteneur sont facturées ; les alarmes n'en ont pas besoin.
  setting {
    name  = "containerInsights"
    value = "disabled"
  }
}

# Les trois services, et `operations`, lancée à la demande : `migrate` par le pipeline,
# `compte-plateforme` à la main. Avec role-app, elle est seule à recevoir le compte
# propriétaire de la base, qui voit toutes les écoles ; elle n'a pas de service.
locals {
  taches = merge(var.services, { operations = { cpu = 256, memoire = 512 } })
  depot  = { for nom in keys(local.taches) : nom => nom == "operations" ? "worker" : nom }
}

resource "aws_cloudwatch_log_group" "tous" {
  for_each = toset(concat(keys(local.taches), ["role-app"]))

  name              = "/saas/${var.environnement}/${each.key}"
  retention_in_days = var.journaux_jours
}

# --- Ce que lit chaque conteneur ---

locals {
  adresse_s3 = "https://s3.${local.region}.amazonaws.com"

  communes = merge(
    {
      APP_ENVIRONMENT = var.environnement
      RUST_LOG        = "info"
      WEB_PUBLIC_URL  = "https://${var.domaine_site}"
      # Sans TLS ni mot de passe : voir redis.tf.
      REDIS_URL   = "redis://${aws_elasticache_replication_group.redis.primary_endpoint_address}:6379"
      S3_ENDPOINT = local.adresse_s3
      S3_REGION   = local.region
      S3_BUCKET   = aws_s3_bucket.tous["documents"].id
    },
    var.smtp == null ? {} : {
      SMTP_HOST = var.smtp.hote
      SMTP_PORT = tostring(var.smtp.port)
      SMTP_FROM = var.smtp.expediteur
      SMTP_TLS  = var.smtp.port == 465 ? "tls" : "starttls"
    },
    # Suffisent à l'API pour annoncer que les téléphones peuvent être prévenus.
    var.firebase_projet == null ? {} : { FCM_PROJECT_ID = var.firebase_projet },
    var.apple == null ? {} : { APNS_TOPIC = var.apple.application },
  )

  secrets_communs = merge(
    {
      APP_DATABASE_URL     = local.secret["app-database-url"]
      S3_ACCESS_KEY_ID     = "${local.secret["s3"]}:S3_ACCESS_KEY_ID::"
      S3_SECRET_ACCESS_KEY = "${local.secret["s3"]}:S3_SECRET_ACCESS_KEY::"
    },
    var.smtp == null ? {} : {
      SMTP_USERNAME = "${local.secret["smtp"]}:SMTP_USERNAME::"
      SMTP_PASSWORD = "${local.secret["smtp"]}:SMTP_PASSWORD::"
    },
  )

  reglages = {
    api = {
      port = 8080
      env = merge(local.communes, {
        API_BIND_ADDR          = "0.0.0.0:8080"
        API_DB_MAX_CONNECTIONS = tostring(var.api_connexions_base)
        # Un seul mandataire écrit l'adresse du visiteur, sur les deux chemins :
        #   téléphone  -> répartiteur -> API
        #   navigateur -> répartiteur -> site -> API (adresse interne, sans répartiteur)
        API_TRUSTED_PROXY_HOPS = "1"
      })
      secrets = merge(local.secrets_communs, {
        AUTH_JWT_SECRET         = local.secret["auth-jwt-secret"]
        AUTH_MFA_ENCRYPTION_KEY = local.secret["auth-mfa-encryption-key"]
      })
    }
    web = {
      port = 3000
      env = {
        # Jamais l'adresse publique de l'API : l'adresse du visiteur serait perdue.
        API_URL            = "http://${aws_service_discovery_service.api.name}.${aws_service_discovery_private_dns_namespace.interne.name}:8080"
        STORAGE_PUBLIC_URL = local.adresse_s3
      }
      secrets = {}
    }
    worker = {
      port = null
      env = merge(
        local.communes,
        { DOCUMENTS_CONSERVATION_JOURS = tostring(var.fichiers.suppression) },
        var.antivirus ? { CLAMAV_ADDR = "127.0.0.1:3310" } : {},
        var.apple == null ? {} : { APNS_TEAM_ID = var.apple.equipe, APNS_KEY_ID = var.apple.cle_id },
      )
      secrets = merge(
        local.secrets_communs,
        # Les clés d'envoi vers les téléphones : au worker seul.
        var.firebase_projet == null ? {} : { FCM_CREDENTIALS = local.secret["fcm-credentials"] },
        var.apple == null ? {} : { APNS_PRIVATE_KEY = local.secret["apns-private-key"] },
      )
    }
    # Rien de plus que ce que lisent `migrate` et `compte-plateforme`. Lancée sans
    # commande, l'image démarrerait le worker, qui s'arrête faute d'APP_DATABASE_URL.
    operations = {
      port    = null
      env     = {}
      secrets = { DATABASE_URL = local.secret["database-url"] }
    }
  }

  # ClamAV dans la tâche du worker : joignable de lui seul. Son arrêt n'arrête pas le worker.
  antivirus = {
    name              = "clamav"
    image             = "clamav/clamav:1.5.5"
    essential         = false
    memoryReservation = 3072
    restartPolicy     = { enabled = true }
    logConfiguration = {
      logDriver = "awslogs"
      options = {
        awslogs-group         = aws_cloudwatch_log_group.tous["worker"].name
        awslogs-region        = local.region
        awslogs-stream-prefix = "clamav"
      }
    }
  }
}

resource "aws_ecs_task_definition" "tous" {
  for_each = local.taches

  family                   = "${local.nom}-${each.key}"
  requires_compatibilities = ["FARGATE"]
  network_mode             = "awsvpc"
  cpu                      = each.value.cpu
  memory                   = each.value.memoire
  execution_role_arn       = aws_iam_role.execution[each.key].arn
  # Pas de rôle de tâche : l'application n'appelle aucun service AWS avec un rôle.

  runtime_platform {
    operating_system_family = "LINUX"
    cpu_architecture        = "X86_64" # Les images sont construites sur ubuntu-latest.
  }

  container_definitions = jsonencode(concat(
    [{
      name         = each.key
      image        = "${aws_ecr_repository.tous[local.depot[each.key]].repository_url}:${var.image_en_service}"
      essential    = true
      portMappings = [for p in [local.reglages[each.key].port] : { containerPort = p, protocol = "tcp" } if p != null]
      environment  = [for n, v in local.reglages[each.key].env : { name = n, value = v }]
      secrets      = [for n, v in local.reglages[each.key].secrets : { name = n, valueFrom = v }]
      logConfiguration = {
        logDriver = "awslogs"
        options = {
          awslogs-group         = aws_cloudwatch_log_group.tous[each.key].name
          awslogs-region        = local.region
          awslogs-stream-prefix = each.key
        }
      }
    }],
    each.key == "worker" && var.antivirus ? [local.antivirus] : [],
  ))
}

resource "aws_ecs_service" "tous" {
  for_each = var.services

  name            = each.key
  cluster         = aws_ecs_cluster.principal.id
  task_definition = aws_ecs_task_definition.tous[each.key].arn
  desired_count   = each.value.instances
  launch_type     = "FARGATE"

  network_configuration {
    subnets          = local.prives
    security_groups  = [local.groupe[each.key]]
    assign_public_ip = false
  }

  dynamic "load_balancer" {
    for_each = each.key == "worker" ? [] : [1]
    content {
      target_group_arn = aws_lb_target_group.tous[each.key].arn
      container_name   = each.key
      container_port   = local.reglages[each.key].port
    }
  }

  dynamic "service_registries" {
    for_each = each.key == "api" ? [1] : []
    content {
      registry_arn = aws_service_discovery_service.api.arn
    }
  }

  # Une version qui ne démarre pas est remplacée par la précédente.
  deployment_circuit_breaker {
    enable   = true
    rollback = true
  }
  health_check_grace_period_seconds = each.key == "worker" ? null : 60

  # La version en service appartient au pipeline.
  lifecycle {
    ignore_changes = [task_definition]
  }

  depends_on = [aws_lb_listener_rule.service]
}

# Nom interne de l'API : api.saas-<environnement>.internal, résolu dans le réseau
# seulement, directement vers les instances.
resource "aws_service_discovery_private_dns_namespace" "interne" {
  name = "${local.nom}.internal"
  vpc  = aws_vpc.principal.id
}

resource "aws_service_discovery_service" "api" {
  name = "api"

  dns_config {
    namespace_id   = aws_service_discovery_private_dns_namespace.interne.id
    routing_policy = "MULTIVALUE"
    dns_records {
      type = "A"
      ttl  = 10
    }
  }
}

# --- Tâche ponctuelle : créer app_rw ou changer son mot de passe ---

resource "aws_ecs_task_definition" "role_app" {
  family                   = "${local.nom}-role-app"
  requires_compatibilities = ["FARGATE"]
  network_mode             = "awsvpc"
  cpu                      = 256
  memory                   = 512
  execution_role_arn       = aws_iam_role.execution["role-app"].arn

  container_definitions = jsonencode([{
    name        = "psql"
    image       = "public.ecr.aws/docker/library/postgres:17-alpine"
    essential   = true
    user        = "postgres"
    command     = ["sh", "-c", "printf '%s' \"$SCRIPT\" | psql -X -q \"$DATABASE_URL\" -f -"]
    environment = [{ name = "SCRIPT", value = file("${path.module}/role-app.sql") }]
    secrets = [
      { name = "DATABASE_URL", valueFrom = local.secret["database-url"] },
      { name = "APP_RW_MOT_DE_PASSE", valueFrom = local.secret["mot-de-passe-app-rw"] },
    ]
    logConfiguration = {
      logDriver = "awslogs"
      options = {
        awslogs-group         = aws_cloudwatch_log_group.tous["role-app"].name
        awslogs-region        = local.region
        awslogs-stream-prefix = "psql"
      }
    }
  }])
}

# --- Droits d'ECS pour démarrer chaque tâche : son image, son journal, ses secrets ---

locals {
  # Secrets lus par chaque tâche, sans la clé JSON qui suit éventuellement l'ARN.
  secrets_lus = merge(
    { for nom, r in local.reglages : nom => distinct([for v in values(r.secrets) : join(":", slice(split(":", v), 0, 7))]) },
    { role-app = [local.secret["database-url"], local.secret["mot-de-passe-app-rw"]] },
  )
}

data "aws_iam_policy_document" "ecs" {
  statement {
    actions = ["sts:AssumeRole"]
    principals {
      type        = "Service"
      identifiers = ["ecs-tasks.amazonaws.com"]
    }
    condition {
      test     = "StringEquals"
      variable = "aws:SourceAccount"
      values   = [local.compte]
    }
  }
}

resource "aws_iam_role" "execution" {
  for_each = local.secrets_lus

  name               = "${local.nom}-execution-${each.key}"
  assume_role_policy = data.aws_iam_policy_document.ecs.json
}

data "aws_iam_policy_document" "execution" {
  for_each = local.secrets_lus

  dynamic "statement" {
    for_each = each.key == "role-app" ? [] : [1]
    content {
      sid       = "Image"
      actions   = ["ecr:BatchCheckLayerAvailability", "ecr:BatchGetImage", "ecr:GetDownloadUrlForLayer"]
      resources = [aws_ecr_repository.tous[local.depot[each.key]].arn]
    }
  }

  dynamic "statement" {
    for_each = each.key == "role-app" ? [] : [1]
    content {
      sid       = "JetonDuRegistre"
      actions   = ["ecr:GetAuthorizationToken"]
      resources = ["*"] # Cette action n'accepte pas de ressource.
    }
  }

  statement {
    sid       = "Journal"
    actions   = ["logs:CreateLogStream", "logs:PutLogEvents"]
    resources = ["${aws_cloudwatch_log_group.tous[each.key].arn}:*"]
  }

  dynamic "statement" {
    for_each = length(each.value) > 0 ? [1] : []
    content {
      sid       = "Secrets"
      actions   = ["secretsmanager:GetSecretValue"]
      resources = each.value
    }
  }

  dynamic "statement" {
    for_each = length(each.value) > 0 ? [1] : []
    content {
      sid       = "Dechiffrement"
      actions   = ["kms:Decrypt"]
      resources = [local.cle]
      condition {
        test     = "StringEquals"
        variable = "kms:ViaService"
        values   = ["secretsmanager.${local.region}.amazonaws.com"]
      }
    }
  }
}

resource "aws_iam_role_policy" "execution" {
  for_each = aws_iam_role.execution

  name   = "demarrer"
  role   = each.value.name
  policy = data.aws_iam_policy_document.execution[each.key].json
}
