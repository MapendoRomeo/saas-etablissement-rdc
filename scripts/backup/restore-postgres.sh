#!/usr/bin/env bash
# Restauration d'une sauvegarde logique PostgreSQL chiffrée (EN-01-06).
#
# Usage :
#   DATABASE_URL="postgres://.../base_cible" \
#   BACKUP_ENCRYPTION_KEY="..." \
#   scripts/backup/restore-postgres.sh ./backups/postgres-<horodatage>.dump.enc
#
# Vérifie l'empreinte SHA-256 du manifeste (si présent) avant de restaurer.
# La base cible doit exister, et le rôle app_rw avec elle
# (scripts/db/init-app-role.sql) : la sauvegarde lui rend ses droits. Les objets
# existants sont remplacés (--clean --if-exists), puis la restauration s'arrête à
# la première erreur.

set -euo pipefail

SCRIPT_DIR="$(cd "$(dirname "${BASH_SOURCE[0]}")" && pwd)"
# shellcheck source=scripts/backup/common.sh
. "${SCRIPT_DIR}/common.sh"

[ "$#" -eq 1 ] || backup_die "usage: $0 <fichier .dump.enc>"
artifact="$1"
[ -f "${artifact}" ] || backup_die "fichier de sauvegarde introuvable : ${artifact}"
[ -n "${DATABASE_URL:-}" ] || backup_die "DATABASE_URL requis"
require_cmd pg_restore
require_cmd psql

tmp_dir="$(mktemp -d)"
cleanup() {
    rm -rf "${tmp_dir}"
}
trap cleanup EXIT

case "${artifact}" in
    *.dump.enc)
        require_encryption_key
        require_cmd openssl
        manifest="${artifact%.dump.enc}.manifest.json"
        plain="${tmp_dir}/restore.dump"
        decrypt_file "${artifact}" "${plain}"
        ;;
    *)
        backup_die "extension non reconnue (attendu : fichier .dump.enc)"
        ;;
esac

if [ -f "${manifest}" ]; then
    expected="$(sed -n 's/.*"sha256"[[:space:]]*:[[:space:]]*"\([0-9a-f]*\)".*/\1/p' "${manifest}" | head -n 1)"
    [ -n "${expected}" ] || backup_die "empreinte sha256 illisible dans le manifeste : ${manifest}"
    actual="$(sha256_file "${artifact}")"
    [ "${expected}" = "${actual}" ] \
        || backup_die "empreinte SHA-256 non concordante : sauvegarde altérée ou manifeste mismatch"
    backup_log "Empreinte SHA-256 du manifeste vérifiée."
else
    backup_log "Avertissement : manifeste introuvable (${manifest}) — intégrité non vérifiée."
fi

backup_log "Restauration PostgreSQL vers la base cible..."
# Les politiques « proprietaire » (migration 0031) nomment le compte d'origine, qui
# n'existe pas forcément ici : elles sont refaites pour celui qui restaure.
pg_restore --list "${plain}" | grep -v ' POLICY public [^ ]* proprietaire ' > "${tmp_dir}/contenu.txt"
if ! pg_restore \
    --dbname="${DATABASE_URL}" \
    --no-owner \
    --clean \
    --if-exists \
    --exit-on-error \
    --use-list="${tmp_dir}/contenu.txt" \
    "${plain}"; then
    backup_die "pg_restore a échoué"
fi
psql -X -q -v ON_ERROR_STOP=1 --single-transaction --dbname="${DATABASE_URL}" <<'SQL' \
    || backup_die "politiques du propriétaire non rétablies"
DO $$
BEGIN
    -- Absente d'une sauvegarde plus ancienne que la migration 0031.
    IF to_regprocedure('ouvrir_au_proprietaire(regclass)') IS NOT NULL THEN
        PERFORM ouvrir_au_proprietaire(oid) FROM pg_class
          WHERE relnamespace = 'public'::regnamespace AND relforcerowsecurity;
    END IF;
END
$$;
SQL
backup_log "Restauration PostgreSQL terminée."
