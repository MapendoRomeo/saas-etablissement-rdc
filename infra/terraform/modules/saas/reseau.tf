# Trois étages, dans deux zones :
#   public  : le répartiteur et la sortie NAT ;
#   prive   : les conteneurs, qui sortent par NAT et que personne ne joint de l'extérieur ;
#   donnees : PostgreSQL et Redis, sans aucune route vers Internet.

data "aws_availability_zones" "ouvertes" {
  state = "available"
}

locals {
  zones  = slice(data.aws_availability_zones.ouvertes.names, 0, 2)
  etages = { public = 0, prive = 1, donnees = 2 }

  sous_reseaux = merge([
    for etage, rang in local.etages : {
      for i, zone in local.zones : "${etage}-${i + 1}" => {
        etage = etage
        zone  = zone
        cidr  = cidrsubnet(var.cidr, 8, rang * 10 + i)
      }
    }
  ]...)

  publics = [for i in range(2) : aws_subnet.tous["public-${i + 1}"].id]
  prives  = [for i in range(2) : aws_subnet.tous["prive-${i + 1}"].id]
  donnees = [for i in range(2) : aws_subnet.tous["donnees-${i + 1}"].id]
}

resource "aws_vpc" "principal" {
  cidr_block           = var.cidr
  enable_dns_support   = true
  enable_dns_hostnames = true
  tags                 = { Name = local.nom }
}

# Le groupe par défaut d'un réseau laisse tout passer entre ses membres : vidé.
resource "aws_default_security_group" "vide" {
  vpc_id = aws_vpc.principal.id
}

resource "aws_subnet" "tous" {
  for_each = local.sous_reseaux

  vpc_id                  = aws_vpc.principal.id
  availability_zone       = each.value.zone
  cidr_block              = each.value.cidr
  map_public_ip_on_launch = false
  tags                    = { Name = "${local.nom}-${each.key}" }
}

resource "aws_internet_gateway" "sortie" {
  vpc_id = aws_vpc.principal.id
  tags   = { Name = local.nom }
}

resource "aws_eip" "nat" {
  count  = var.passerelles_nat
  domain = "vpc"
  tags   = { Name = "${local.nom}-nat-${count.index + 1}" }
}

resource "aws_nat_gateway" "sortie" {
  count = var.passerelles_nat

  allocation_id = aws_eip.nat[count.index].id
  subnet_id     = local.publics[count.index]
  tags          = { Name = "${local.nom}-${count.index + 1}" }
  depends_on    = [aws_internet_gateway.sortie]
}

resource "aws_route_table" "public" {
  vpc_id = aws_vpc.principal.id
  tags   = { Name = "${local.nom}-public" }

  route {
    cidr_block = "0.0.0.0/0"
    gateway_id = aws_internet_gateway.sortie.id
  }
}

resource "aws_route_table" "prive" {
  count  = 2
  vpc_id = aws_vpc.principal.id
  tags   = { Name = "${local.nom}-prive-${count.index + 1}" }

  route {
    cidr_block     = "0.0.0.0/0"
    nat_gateway_id = aws_nat_gateway.sortie[min(count.index, var.passerelles_nat - 1)].id
  }
}

resource "aws_route_table" "donnees" {
  vpc_id = aws_vpc.principal.id
  tags   = { Name = "${local.nom}-donnees" }
}

resource "aws_route_table_association" "tous" {
  for_each = local.sous_reseaux

  subnet_id = aws_subnet.tous[each.key].id
  route_table_id = {
    public  = aws_route_table.public.id
    prive   = aws_route_table.prive[index(local.zones, each.value.zone)].id
    donnees = aws_route_table.donnees.id
  }[each.value.etage]
}

# Chemin direct et gratuit vers S3 : les images et les fichiers n'y passent pas par NAT.
resource "aws_vpc_endpoint" "s3" {
  vpc_id            = aws_vpc.principal.id
  service_name      = "com.amazonaws.${local.region}.s3"
  vpc_endpoint_type = "Gateway"
  route_table_ids   = aws_route_table.prive[*].id
  tags              = { Name = "${local.nom}-s3" }
}

# --- Qui parle à qui. Tout ce qui n'est pas écrit ici est refusé. ---

resource "aws_security_group" "tous" {
  for_each = {
    repartiteur = "Répartiteur public"
    web         = "Site"
    api         = "API"
    worker      = "Worker et migrations"
    base        = "PostgreSQL"
    redis       = "Redis"
  }

  name        = "${local.nom}-${each.key}"
  description = "${local.nom} ${each.key}"
  vpc_id      = aws_vpc.principal.id
  tags        = { Name = "${local.nom}-${each.key}", Role = each.value }
}

locals {
  groupe = { for nom, g in aws_security_group.tous : nom => g.id }

  # de -> vers : port. L'API n'est ouverte qu'au répartiteur et au site ; le site
  # qu'au répartiteur. API_TRUSTED_PROXY_HOPS = 1 en dépend.
  flux = {
    repartiteur-web = { de = "repartiteur", vers = "web", port = 3000 }
    repartiteur-api = { de = "repartiteur", vers = "api", port = 8080 }
    web-api         = { de = "web", vers = "api", port = 8080 }
    api-base        = { de = "api", vers = "base", port = 5432 }
    api-redis       = { de = "api", vers = "redis", port = 6379 }
    worker-base     = { de = "worker", vers = "base", port = 5432 }
    worker-redis    = { de = "worker", vers = "redis", port = 6379 }
  }

  # Les conteneurs sortent en HTTPS : images, journaux, secrets, S3 et, pour le worker,
  # Google et Apple, qui préviennent les téléphones. Un groupe de sécurité filtre des
  # adresses et non des noms : d'où 0.0.0.0/0. L'API et le worker joignent aussi le
  # serveur d'e-mail.
  sorties = merge(
    { for s in ["web", "api", "worker"] : "${s}-https" => { de = s, port = 443 } },
    var.smtp == null ? {} : { for s in ["api", "worker"] : "${s}-smtp" => { de = s, port = var.smtp.port } if var.smtp.port != 443 },
  )
}

resource "aws_vpc_security_group_ingress_rule" "public" {
  for_each = { http = 80, https = 443 }

  security_group_id = local.groupe["repartiteur"]
  description       = "Visiteurs, ${each.key}"
  cidr_ipv4         = "0.0.0.0/0"
  ip_protocol       = "tcp"
  from_port         = each.value
  to_port           = each.value
}

resource "aws_vpc_security_group_ingress_rule" "interne" {
  for_each = local.flux

  security_group_id            = local.groupe[each.value.vers]
  referenced_security_group_id = local.groupe[each.value.de]
  description                  = "Depuis ${each.value.de}"
  ip_protocol                  = "tcp"
  from_port                    = each.value.port
  to_port                      = each.value.port
}

resource "aws_vpc_security_group_egress_rule" "interne" {
  for_each = local.flux

  security_group_id            = local.groupe[each.value.de]
  referenced_security_group_id = local.groupe[each.value.vers]
  description                  = "Vers ${each.value.vers}"
  ip_protocol                  = "tcp"
  from_port                    = each.value.port
  to_port                      = each.value.port
}

resource "aws_vpc_security_group_egress_rule" "internet" {
  for_each = local.sorties

  security_group_id = local.groupe[each.value.de]
  description       = "Internet, port ${each.value.port}"
  cidr_ipv4         = "0.0.0.0/0"
  ip_protocol       = "tcp"
  from_port         = each.value.port
  to_port           = each.value.port
}
