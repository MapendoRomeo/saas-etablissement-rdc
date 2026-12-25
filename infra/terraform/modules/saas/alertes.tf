# Un seul sujet pour toutes les alertes. Chaque adresse confirme son abonnement par le
# lien qu'AWS lui envoie : sans cela, elle ne reçoit rien.

resource "aws_sns_topic" "alertes" {
  name = "${local.nom}-alertes"
}

resource "aws_sns_topic_subscription" "emails" {
  for_each = toset(var.emails_alerte)

  topic_arn = aws_sns_topic.alertes.arn
  protocol  = "email"
  endpoint  = each.value
}

locals {
  mesures_lb = { LoadBalancer = aws_lb.public.arn_suffix }
  mesures_db = { DBInstanceIdentifier = aws_db_instance.base.identifier }

  # Seuils des budgets de performance : architecture § 14.3 et § 15.1.
  alarmes = {
    api-absente = {
      description = "Aucune instance de l'API ne répond depuis 5 minutes."
      espace      = "AWS/ApplicationELB", mesure = "HealthyHostCount", calcul = "Minimum"
      dimensions  = merge(local.mesures_lb, { TargetGroup = aws_lb_target_group.tous["api"].arn_suffix })
      sens        = "LessThanThreshold", seuil = 1, periode = 60, fois = 5, sans_mesure = "breaching"
    }
    site-absent = {
      description = "Aucune instance du site ne répond depuis 5 minutes."
      espace      = "AWS/ApplicationELB", mesure = "HealthyHostCount", calcul = "Minimum"
      dimensions  = merge(local.mesures_lb, { TargetGroup = aws_lb_target_group.tous["web"].arn_suffix })
      sens        = "LessThanThreshold", seuil = 1, periode = 60, fois = 5, sans_mesure = "breaching"
    }
    worker-absent = {
      description = "Le worker ne tourne plus depuis 15 minutes : e-mails, analyses et exports sont arrêtés."
      espace      = "AWS/ECS", mesure = "CPUUtilization", calcul = "SampleCount"
      dimensions  = { ClusterName = aws_ecs_cluster.principal.name, ServiceName = aws_ecs_service.tous["worker"].name }
      sens        = "LessThanThreshold", seuil = 1, periode = 300, fois = 3, sans_mesure = "breaching"
    }
    erreurs-5xx = {
      description = "Au moins 10 réponses 5xx de l'API ou du site en 5 minutes."
      espace      = "AWS/ApplicationELB", mesure = "HTTPCode_Target_5XX_Count", calcul = "Sum"
      dimensions  = local.mesures_lb
      sens        = "GreaterThanOrEqualToThreshold", seuil = 10, periode = 300, fois = 1, sans_mesure = "notBreaching"
    }
    erreurs-repartiteur = {
      description = "Au moins 10 réponses 5xx du répartiteur lui-même en 5 minutes : aucun service pour répondre."
      espace      = "AWS/ApplicationELB", mesure = "HTTPCode_ELB_5XX_Count", calcul = "Sum"
      dimensions  = local.mesures_lb
      sens        = "GreaterThanOrEqualToThreshold", seuil = 10, periode = 300, fois = 1, sans_mesure = "notBreaching"
    }
    latence-api = {
      description = "Une réponse de l'API sur vingt dépasse 800 ms depuis 5 minutes."
      espace      = "AWS/ApplicationELB", mesure = "TargetResponseTime", calcul = "p95"
      dimensions  = merge(local.mesures_lb, { TargetGroup = aws_lb_target_group.tous["api"].arn_suffix })
      sens        = "GreaterThanThreshold", seuil = 0.8, periode = 60, fois = 5, sans_mesure = "notBreaching"
    }
    base-processeur = {
      description = "PostgreSQL au-dessus de 80 % de processeur depuis 15 minutes."
      espace      = "AWS/RDS", mesure = "CPUUtilization", calcul = "Average"
      dimensions  = local.mesures_db
      sens        = "GreaterThanThreshold", seuil = 80, periode = 300, fois = 3, sans_mesure = "missing"
    }
    base-disque = {
      description = "Moins de 20 % du disque de PostgreSQL est libre (EspaceBase, docs/runbooks/alertes.md)."
      espace      = "AWS/RDS", mesure = "FreeStorageSpace", calcul = "Minimum"
      dimensions  = local.mesures_db
      sens        = "LessThanThreshold", seuil = 0.2 * var.base.disque * 1024 * 1024 * 1024, periode = 300, fois = 1, sans_mesure = "missing"
    }
    base-connexions = {
      description = "Trop de connexions ouvertes sur PostgreSQL : les suivantes seront refusées."
      espace      = "AWS/RDS", mesure = "DatabaseConnections", calcul = "Maximum"
      dimensions  = local.mesures_db
      sens        = "GreaterThanThreshold", seuil = var.base.connexions_alerte, periode = 300, fois = 2, sans_mesure = "missing"
    }
    limites-de-debit = {
      description = "L'API ne joint plus Redis : les limites de débit ne s'appliquent plus."
      espace      = local.nom, mesure = aws_cloudwatch_log_metric_filter.redis_injoignable.metric_transformation[0].name, calcul = "Sum"
      dimensions  = {}
      sens        = "GreaterThanOrEqualToThreshold", seuil = 5, periode = 300, fois = 1, sans_mesure = "notBreaching"
    }
  }
}

resource "aws_cloudwatch_metric_alarm" "tous" {
  for_each = local.alarmes

  alarm_name          = "${local.nom}-${each.key}"
  alarm_description   = each.value.description
  namespace           = each.value.espace
  metric_name         = each.value.mesure
  dimensions          = each.value.dimensions
  statistic           = startswith(each.value.calcul, "p") ? null : each.value.calcul
  extended_statistic  = startswith(each.value.calcul, "p") ? each.value.calcul : null
  comparison_operator = each.value.sens
  threshold           = each.value.seuil
  period              = each.value.periode
  evaluation_periods  = each.value.fois
  treat_missing_data  = each.value.sans_mesure
  alarm_actions       = [aws_sns_topic.alertes.arn]
  ok_actions          = [aws_sns_topic.alertes.arn]
}

# L'API continue sans Redis et l'écrit dans son journal (observability.md § 3).
resource "aws_cloudwatch_log_metric_filter" "redis_injoignable" {
  name           = "${local.nom}-redis-injoignable"
  log_group_name = aws_cloudwatch_log_group.tous["api"].name
  pattern        = "{ $.message = \"rate_limit_unavailable\" }"

  metric_transformation {
    namespace = local.nom
    name      = "LimitesDeDebitIndisponibles"
    value     = "1"
  }
}

# Sauvegarde AWS en échec, même si GitHub est en panne.
resource "aws_cloudwatch_event_rule" "sauvegarde_en_echec" {
  name        = "${local.nom}-backup-job-failed"
  description = "Sauvegarde AWS Backup en echec"
  event_pattern = jsonencode({
    source      = ["aws.backup"]
    detail-type = ["Backup Job State Change"]
    detail      = { state = ["FAILED", "ABORTED", "EXPIRED"] }
  })
}

resource "aws_cloudwatch_event_target" "sauvegarde_en_echec" {
  rule     = aws_cloudwatch_event_rule.sauvegarde_en_echec.name
  arn      = aws_sns_topic.alertes.arn
  role_arn = aws_iam_role.evenements.arn
}

# EventBridge publie avec un rôle : ouvrir le sujet au service l'ouvrirait aussi aux
# règles des autres comptes. Les alarmes, elles, passent par la politique d'origine du
# sujet, réservée à ce compte.
data "aws_iam_policy_document" "evenements" {
  statement {
    actions = ["sts:AssumeRole"]
    principals {
      type        = "Service"
      identifiers = ["events.amazonaws.com"]
    }
  }
}

data "aws_iam_policy_document" "evenements_publier" {
  statement {
    actions   = ["sns:Publish"]
    resources = [aws_sns_topic.alertes.arn]
  }
}

resource "aws_iam_role" "evenements" {
  name               = "${local.nom}-evenements"
  assume_role_policy = data.aws_iam_policy_document.evenements.json
}

resource "aws_iam_role_policy" "evenements" {
  name   = "alerter"
  role   = aws_iam_role.evenements.name
  policy = data.aws_iam_policy_document.evenements_publier.json
}

# Dépense de tout le compte AWS, et non de cet environnement seul.
resource "aws_budgets_budget" "mensuel" {
  name         = local.nom
  budget_type  = "COST"
  time_unit    = "MONTHLY"
  limit_amount = tostring(var.budget_mensuel)
  limit_unit   = "USD"

  dynamic "notification" {
    for_each = { ACTUAL = 80, FORECASTED = 100 }
    content {
      notification_type          = notification.key
      comparison_operator        = "GREATER_THAN"
      threshold                  = notification.value
      threshold_type             = "PERCENTAGE"
      subscriber_email_addresses = var.emails_alerte
    }
  }
}
