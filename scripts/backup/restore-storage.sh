#!/usr/bin/env bash
# Restauration d'un stockage objet S3-compatible depuis une sauvegarde (EN-01-06).
#
# Usage :
#   scripts/backup/restore-storage.sh \
#     s3://saas-staging-backup/daily/20261218T011700Z/documents \
#     s3://saas-staging-restore/documents
#
# Variables d'environnement :
#   S3_ENDPOINT_URL       endpoint S3-compatible (MinIO local, test).
#   BACKUP_MANIFEST_FILE  manifeste du backup : vérifie le nombre d'objets source.
#   RESTORE_DELETE_EXTRA  si 1, supprime dans la destination les objets absents
#                         de la sauvegarde (restauration stricte).

set -euo pipefail

SCRIPT_DIR="$(cd "$(dirname "${BASH_SOURCE[0]}")" && pwd)"
# shellcheck source=scripts/backup/common.sh
. "${SCRIPT_DIR}/common.sh"

require_cmd aws
[ "$#" -eq 2 ] || backup_die "usage: $0 <source sauvegarde s3://...> <destination s3://...>"
source_url="$1"
dest_url="$2"

mapfile -d '' -t endpoint < <(endpoint_args)

source_no_scheme="${source_url#s3://}"
[ "${source_no_scheme}" != "${source_url}" ] || backup_die "source invalide (attendu s3://...)"
src_bucket="${source_no_scheme%%/*}"
src_prefix=""
if [ "${source_no_scheme}" = "${src_bucket}" ]; then
    backup_die "source invalide (compartiment manquant) : ${source_url}"
fi
src_prefix="${source_no_scheme#*/}"
[ -n "${src_prefix}" ] && [[ "${src_prefix}" != */ ]] && src_prefix="${src_prefix}/"

if [ -n "${BACKUP_MANIFEST_FILE:-}" ]; then
    [ -f "${BACKUP_MANIFEST_FILE}" ] || backup_die "manifeste introuvable : ${BACKUP_MANIFEST_FILE}"
    expected="$(sed -n 's/.*"object_count"[[:space:]]*:[[:space:]]*\([0-9][0-9]*\).*/\1/p' "${BACKUP_MANIFEST_FILE}" | head -n 1)"
    [ -n "${expected}" ] || backup_die "object_count illisible dans le manifeste : ${BACKUP_MANIFEST_FILE}"
    # `--output json` : en texte, un nombre par page de 1 000 objets, pas le total.
    actual="$(aws "${endpoint[@]}" s3api list-objects-v2 \
        --bucket "${src_bucket}" --prefix "${src_prefix}" \
        --query 'length(Contents || `[]`)' --output json)"
    [ "${expected}" = "${actual}" ] \
        || backup_die "nombre d'objets sauvegardés non concordant (manifeste=${expected}, réel=${actual})"
    backup_log "Manifeste vérifié : ${actual} objets dans la sauvegarde."
fi

sync_args=(s3 sync "${source_url}" "${dest_url}" --only-show-errors)
if [ "${RESTORE_DELETE_EXTRA:-0}" = "1" ]; then
    sync_args+=(--delete)
fi

backup_log "Restauration du stockage objet ${source_url} vers ${dest_url}..."
aws "${endpoint[@]}" "${sync_args[@]}"
backup_log "Restauration du stockage objet terminée."
