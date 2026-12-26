# Compteurs de limites de débit et file technique : rien qui ne puisse être perdu.
#
# Chiffré au repos, mais pas en transit : le client Redis de l'API
# (backend/crates/tenant-db/src/redis.rs) n'accepte que redis://, sans TLS, et
# ElastiCache n'offre pas de mot de passe sans TLS. La protection est le réseau :
# sous-réseaux sans Internet, port ouvert à l'API et au worker seulement. Quand le
# client saura parler TLS, passer transit_encryption_enabled à true et REDIS_URL à rediss://.

resource "aws_elasticache_subnet_group" "redis" {
  name       = local.nom
  subnet_ids = local.donnees
}

resource "aws_elasticache_replication_group" "redis" {
  replication_group_id = local.nom
  description          = "Limites de debit de ${local.nom}"

  engine               = "redis"
  engine_version       = "7.1"
  node_type            = var.redis.type
  num_cache_clusters   = var.redis.noeuds
  parameter_group_name = "default.redis7"
  port                 = 6379

  automatic_failover_enabled = var.redis.noeuds > 1
  multi_az_enabled           = var.redis.noeuds > 1

  subnet_group_name          = aws_elasticache_subnet_group.redis.name
  security_group_ids         = [local.groupe["redis"]]
  at_rest_encryption_enabled = true
  kms_key_id                 = local.cle
  transit_encryption_enabled = false

  snapshot_retention_limit = 0
  apply_immediately        = true
}
