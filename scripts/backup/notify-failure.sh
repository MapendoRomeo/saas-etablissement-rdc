#!/usr/bin/env bash
# Publie une alerte d'échec de sauvegarde sur le topic SNS configuré (EN-01-06).
#
# Usage :
#   BACKUP_ALERT_TOPIC_ARN="arn:aws:sns:..." AWS_REGION="af-south-1" \
#   scripts/backup/notify-failure.sh "message d'alerte"
#
# Échoue si le topic n'est pas configuré : l'absence d'alerte est elle-même
# visible dans le workflow (job de notification en échec).

set -euo pipefail

SCRIPT_DIR="$(cd "$(dirname "${BASH_SOURCE[0]}")" && pwd)"
# shellcheck source=scripts/backup/common.sh
. "${SCRIPT_DIR}/common.sh"

message="${1:-Sauvegarde en échec}"
[ -n "${BACKUP_ALERT_TOPIC_ARN:-}" ] \
    || backup_die "BACKUP_ALERT_TOPIC_ARN requis pour publier l'alerte de sauvegarde"
require_cmd aws

region_args=()
if [ -n "${AWS_REGION:-}" ]; then
    region_args=(--region "${AWS_REGION}")
fi

backup_log "Publication de l'alerte de sauvegarde sur ${BACKUP_ALERT_TOPIC_ARN}..."
aws "${region_args[@]}" sns publish \
    --topic-arn "${BACKUP_ALERT_TOPIC_ARN}" \
    --subject "Alerte sauvegarde staging" \
    --message "${message}" \
    --query MessageId --output text
