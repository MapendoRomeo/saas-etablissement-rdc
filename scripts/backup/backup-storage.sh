#!/usr/bin/env bash
# Sauvegarde (snapshot) d'un stockage objet S3-compatible vers un compartiment
# de sauvegarde, avec manifeste (nombre d'objets) pour vérification (EN-01-06).
#
# Usage :
#   scripts/backup/backup-storage.sh \
#     s3://saas-staging/documents \
#     s3://saas-staging-backup/daily/20261218T011700Z/documents
#
# Variables d'environnement :
#   S3_ENDPOINT_URL       endpoint S3-compatible (MinIO local, test) ;
#                          omis pour AWS S3.
#   BACKUP_MANIFEST_DIR   dossier des manifestes (défaut : ./backup-manifests).
#   BACKUP_TIMESTAMP      horodatage forcé (défaut : UTC courant).
#   AWS_*                 identifiants/région AWS CLI standards.
#
# En staging/production, le snapshot principal du stockage repose sur le
# versioning S3, la suppression protégée et la copie vers le compartiment de
# sauvegarde ; ce script exécute la copie quotidienne et produit le manifeste.

set -euo pipefail

SCRIPT_DIR="$(cd "$(dirname "${BASH_SOURCE[0]}")" && pwd)"
# shellcheck source=scripts/backup/common.sh
. "${SCRIPT_DIR}/common.sh"

require_cmd aws
[ "$#" -eq 2 ] || backup_die "usage: $0 <source s3://...> <destination s3://...>"
source_url="$1"
dest_url="$2"

mapfile -d '' -t endpoint < <(endpoint_args)
timestamp="$(timestamp_utc)"
manifest_dir="${BACKUP_MANIFEST_DIR:-./backup-manifests}"
mkdir -p "${manifest_dir}"
manifest="${manifest_dir}/storage-${timestamp}.manifest.json"

dest_no_scheme="${dest_url#s3://}"
[ "${dest_no_scheme}" != "${dest_url}" ] || backup_die "destination invalide (attendu s3://...)"
bucket="${dest_no_scheme%%/*}"
prefix=""
if [ "${dest_no_scheme}" = "${bucket}" ]; then
    backup_die "destination invalide (compartiment manquant) : ${dest_url}"
fi
if [ "${dest_no_scheme#*/}" != "${dest_no_scheme}" ]; then
    prefix="${dest_no_scheme#*/}"
fi
[ -n "${prefix}" ] && [[ "${prefix}" != */ ]] && prefix="${prefix}/"

umask 077
backup_log "Synchronisation du stockage objet ${source_url} vers ${dest_url}..."
aws "${endpoint[@]}" s3 sync "${source_url}" "${dest_url}" --only-show-errors

# En texte, l'outil AWS compte page par page : un nombre par tranche de
# 1 000 objets. En JSON, il compte une fois sur la liste entière.
object_count="$(aws "${endpoint[@]}" s3api list-objects-v2 \
    --bucket "${bucket}" --prefix "${prefix}" \
    --query 'length(Contents || `[]`)' --output json)"
[[ "${object_count}" =~ ^[0-9]+$ ]] \
    || backup_die "nombre d'objets illisible, manifeste non écrit : ${object_count}"

cat > "${manifest}" <<JSON
{
  "type": "s3-sync",
  "created_at": "$(date -u +%Y-%m-%dT%H:%M:%SZ)",
  "timestamp": "${timestamp}",
  "source": "${source_url}",
  "destination": "${dest_url}",
  "object_count": ${object_count}
}
JSON

backup_log "Sauvegarde du stockage objet terminée : ${dest_url} (${object_count} objets)"
backup_log "Manifeste : ${manifest}"
