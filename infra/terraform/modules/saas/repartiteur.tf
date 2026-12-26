# Un seul répartiteur pour le site et l'API, distingués par le nom demandé. Le
# téléphone et le navigateur traversent ainsi exactement un mandataire, ce que dit
# API_TRUSTED_PROXY_HOPS (docs/runbooks/garde-fous-reseau.md § 2.5).

resource "aws_lb" "public" {
  name               = local.nom
  load_balancer_type = "application"
  internal           = false
  subnets            = local.publics
  security_groups    = [local.groupe["repartiteur"]]

  enable_deletion_protection = var.protection
  drop_invalid_header_fields = true

  # L'API lit l'adresse du visiteur dans la dernière valeur de X-Forwarded-For :
  # le répartiteur doit l'y ajouter, sans le port.
  xff_header_processing_mode = "append"
  enable_xff_client_port     = false
}

resource "aws_lb_target_group" "tous" {
  for_each = {
    # /health/live, et non /health/ready : une panne de Redis ne doit pas faire
    # retirer des instances qui savent s'en passer.
    api = { port = 8080, chemin = "/health/live" }
    web = { port = 3000, chemin = "/connexion" }
  }

  name                 = "${local.nom}-${each.key}"
  port                 = each.value.port
  protocol             = "HTTP"
  target_type          = "ip"
  vpc_id               = aws_vpc.principal.id
  deregistration_delay = 30

  health_check {
    path                = each.value.chemin
    matcher             = "200"
    interval            = 15
    timeout             = 5
    healthy_threshold   = 2
    unhealthy_threshold = 3
  }
}

resource "aws_lb_listener" "http" {
  load_balancer_arn = aws_lb.public.arn
  port              = 80
  protocol          = "HTTP"

  default_action {
    type = "redirect"
    redirect {
      port        = "443"
      protocol    = "HTTPS"
      status_code = "HTTP_301"
    }
  }
}

resource "aws_lb_listener" "https" {
  load_balancer_arn = aws_lb.public.arn
  port              = 443
  protocol          = "HTTPS"
  ssl_policy        = "ELBSecurityPolicy-TLS13-1-2-2021-06"
  certificate_arn   = aws_acm_certificate_validation.public.certificate_arn

  # Nom inconnu : rien n'est servi.
  default_action {
    type = "fixed-response"
    fixed_response {
      content_type = "text/plain"
      status_code  = "404"
    }
  }
}

# /metrics n'est pas authentifiée : jamais publiée.
resource "aws_lb_listener_rule" "metriques" {
  listener_arn = aws_lb_listener.https.arn
  priority     = 10

  condition {
    path_pattern {
      values = ["/metrics", "/metrics/*"]
    }
  }

  action {
    type = "fixed-response"
    fixed_response {
      content_type = "text/plain"
      status_code  = "404"
    }
  }
}

resource "aws_lb_listener_rule" "service" {
  for_each = {
    api = { priorite = 20, domaine = var.domaine_api }
    web = { priorite = 30, domaine = var.domaine_site }
  }

  listener_arn = aws_lb_listener.https.arn
  priority     = each.value.priorite

  condition {
    host_header {
      values = [each.value.domaine]
    }
  }

  action {
    type             = "forward"
    target_group_arn = aws_lb_target_group.tous[each.key].arn
  }
}

# --- Certificat et noms ---

resource "aws_acm_certificate" "public" {
  domain_name               = var.domaine_site
  subject_alternative_names = [var.domaine_api]
  validation_method         = "DNS"

  lifecycle {
    create_before_destroy = true
  }
}

locals {
  dns_gere = var.zone_dns_id != null

  # Un enregistrement par nom, à créer pour prouver qu'on possède le domaine.
  preuves = {
    for o in aws_acm_certificate.public.domain_validation_options : o.domain_name => {
      nom    = o.resource_record_name
      type   = o.resource_record_type
      valeur = o.resource_record_value
    }
  }
}

resource "aws_route53_record" "preuve" {
  for_each = local.dns_gere ? local.preuves : {}

  zone_id         = var.zone_dns_id
  name            = each.value.nom
  type            = each.value.type
  records         = [each.value.valeur]
  ttl             = 300
  allow_overwrite = true
}

# Attend que le certificat soit délivré. Sans zone Route 53, les enregistrements de
# la sortie `dns_a_creer` doivent exister avant.
resource "aws_acm_certificate_validation" "public" {
  certificate_arn         = aws_acm_certificate.public.arn
  validation_record_fqdns = local.dns_gere ? [for r in aws_route53_record.preuve : r.fqdn] : null
}

resource "aws_route53_record" "public" {
  for_each = local.dns_gere ? { site = var.domaine_site, api = var.domaine_api } : {}

  zone_id = var.zone_dns_id
  name    = each.value
  type    = "A"

  alias {
    name                   = aws_lb.public.dns_name
    zone_id                = aws_lb.public.zone_id
    evaluate_target_health = false
  }
}
