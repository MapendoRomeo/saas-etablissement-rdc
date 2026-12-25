#!/usr/bin/env bash
# Rétablit les droits d'une base restaurée depuis une sauvegarde d'avant le
# 25 décembre 2026. Ces sauvegardes étaient faites sans droits : après
# restauration, l'API ne lit plus rien (app_rw a tout perdu) et les fonctions
# réservées sont ouvertes à tous. Les droits ne dépendent pas des données : ils se
# reprennent d'une base vide, migrée à la même version. Les sauvegardes suivantes
# les emportent et n'ont pas besoin de cette étape.
#
#   psql "$ADMIN/postgres" -c 'CREATE DATABASE reference'
#   DATABASE_URL="$ADMIN/reference" migrate
#   DATABASE_URL=<base restaurée> REFERENCE_URL="$ADMIN/reference" \
#     bash scripts/db/retablir-droits.sh
#
# Rejouable. Le rôle app_rw doit exister ; la base de référence se supprime ensuite.
set -euo pipefail

: "${DATABASE_URL:?DATABASE_URL requis (base restaurée)}"
: "${REFERENCE_URL:?REFERENCE_URL requis (base vide, migrée à la même version)}"

version() { psql -X -At -v ON_ERROR_STOP=1 "$1" -c 'SELECT max(version) FROM _sqlx_migrations'; }
[ "$(version "$DATABASE_URL")" = "$(version "$REFERENCE_URL")" ] \
  || { echo "Les deux bases ne sont pas à la même version : droits inchangés." >&2; exit 1; }

pg_dump --schema-only --no-owner --dbname="$REFERENCE_URL" \
  | grep -E '^(GRANT|REVOKE|ALTER DEFAULT PRIVILEGES) ' \
  | psql -X -q -v ON_ERROR_STOP=1 --single-transaction --dbname="$DATABASE_URL" -f -
