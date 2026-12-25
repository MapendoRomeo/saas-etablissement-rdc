#!/usr/bin/env bash
# Sauvegarde logique PostgreSQL chiffrée avec manifeste d'intégrité (EN-01-06).
#
# Usage :
#   DATABASE_URL="postgres://..." \
#   BACKUP_ENCRYPTION_KEY="..." \
#   BACKUP_DIR="./backups" \
#   scripts/backup/backup-postgres.sh
#
# Produit :
#   $BACKUP_DIR/postgres-<horodatage>.dump.enc     (pg_dump format custom, chiffré)
#   $BACKUP_DIR/postgres-<horodatage>.manifest.json (SHA-256, taille, métadonnées)
#
# La sauvegarde planifiée de la base de staging/production repose sur les
# snapshots RDS/AWS Backup et le PITR (voir docs/runbooks/backup-restore.md) ;
# ce script sert aux sauvegardes logiques locales, aux exercices de restauration
# et aux exports ponctuels depuis un environnement autorisé.

set -euo pipefail

SCRIPT_DIR="$(cd "$(dirname "${BASH_SOURCE[0]}")" && pwd)"
# shellcheck source=scripts/backup/common.sh
. "${SCRIPT_DIR}/common.sh"

require_cmd pg_dump
[ -n "${DATABASE_URL:-}" ] || backup_die "DATABASE_URL requis"
require_encryption_key
require_cmd openssl

backup_dir="${BACKUP_DIR:-./backups}"
mkdir -p "${backup_dir}"
chmod 700 "${backup_dir}" 2>/dev/null || true
timestamp="$(timestamp_utc)"
base="postgres-${timestamp}"
partial="${backup_dir}/${base}.dump.partial"
artifact="${backup_dir}/${base}.dump.enc"
manifest="${backup_dir}/${base}.manifest.json"

umask 077
cleanup() {
    rm -f "${partial}"
}
trap cleanup EXIT

backup_log "Sauvegarde logique PostgreSQL (contenu chiffré AES-256-CBC/PBKDF2) vers ${artifact}..."
# Le propriétaire des tables lit toutes les écoles grâce à la politique
# « proprietaire » (migration 0031), que pg_dump n'emploie qu'avec cette option. Une
# table qui ne l'aurait pas fait échouer la sauvegarde : jamais de copie partielle.
if ! pg_dump \
    --dbname="${DATABASE_URL}" \
    --format=custom \
    --no-owner \
    --enable-row-security \
    --file="${partial}"; then
    backup_die "pg_dump a échoué"
fi

encrypt_file "${partial}" "${artifact}"
rm -f "${partial}"
chmod 600 "${artifact}" 2>/dev/null || true

sha="$(sha256_file "${artifact}")"
size="$(wc -c < "${artifact}" | tr -d ' ')"

cat > "${manifest}" <<JSON
{
  "type": "postgres-logical",
  "created_at": "$(date -u +%Y-%m-%dT%H:%M:%SZ)",
  "timestamp": "${timestamp}",
  "artifact": "${base}.dump.enc",
  "format": "pg_dump-custom",
  "encryption": "aes-256-cbc-pbkdf2-iter-200000",
  "sha256": "${sha}",
  "size_bytes": ${size}
}
JSON

backup_log "Sauvegarde PostgreSQL terminée : ${artifact}"
backup_log "Manifeste : ${manifest}"
