#!/usr/bin/env bash
# Base jetable avec plusieurs écoles de démonstration remplies, pour les essais
# qui demandent plus d'un établissement (charge, restauration).
#
#   bash scripts/db/base-demo.sh <connexion> <base> <écoles> <exécutables> <mot de passe>
#
#   connexion      PostgreSQL sans nom de base, rôle qui crée des bases et peut
#                  changer le mot de passe d'app_rw (postgres://saas:…@localhost:5433)
#   base           recréée à chaque appel ; son nom commence par « charge » ou « r_ »
#   exécutables    dossier de migrate et seed-demo
#   mot de passe   fichier où l'écrire, commun à tous les comptes
#
# La première école est celle de seed-demo et de jeu-demo.sql. Les suivantes
# rejouent le même jeu sous un autre code (demo2, demo3…) et un autre domaine
# d'adresses (@demo2.rdc…) : mêmes volumes, identifiants tous différents.
set -euo pipefail

[ $# -eq 5 ] || { echo "Usage : base-demo.sh <connexion> <base> <écoles> <exécutables> <mot de passe>" >&2; exit 2; }
admin="$1"; base="$2"; ecoles="$3"; bin="$4"; mot_de_passe="$5"
ici="$(cd "$(dirname "${BASH_SOURCE[0]}")" && pwd)"
psql="${PSQL:-psql}"
exe=""; [ -f "$bin/migrate.exe" ] && exe=".exe"

case "$base" in charge*|r_*) ;; *) echo "La base « $base » n'est pas une base d'essai (charge… ou r_…)." >&2; exit 2 ;; esac
for outil in migrate seed-demo; do
  [ -f "$bin/$outil$exe" ] || { echo "Exécutable absent : $bin/$outil (cargo build -p worker)." >&2; exit 2; }
done

export PGOPTIONS='-c client_min_messages=warning'
sql() { "$psql" -X -q -v ON_ERROR_STOP=1 "$@"; }

sql "$admin/postgres" -c "DROP DATABASE IF EXISTS $base WITH (FORCE)" -c "CREATE DATABASE $base"
DATABASE_URL="$admin/$base" "$bin/migrate$exe" > /dev/null
sql "$admin/$base" -f "$ici/init-app-role.sql"
DATABASE_URL="$admin/$base" DEMO_ADMIN_PASSWORD_FILE="$mot_de_passe" "$bin/seed-demo$exe" > /dev/null
sql -v environnement=developpement "$admin/$base" -f "$ici/jeu-demo.sql" > /dev/null

for n in $(seq 2 "$ecoles"); do
  code="demo$n"
  sql "$admin/$base" <<SQL
INSERT INTO tenants (id, code, name, status, base_currency, timezone, activated_at)
SELECT gen_random_uuid(), '$code', name || ' $n', status, base_currency, timezone, now()
  FROM tenants WHERE code = 'demo';
INSERT INTO users (id, email, password_hash, email_verified_at, status)
SELECT gen_random_uuid(), 'admin@$code.rdc', password_hash, now(), 'active'
  FROM users WHERE email = 'admin@demo.rdc';
INSERT INTO tenant_memberships (id, tenant_id, user_id, status, is_owner, joined_at)
SELECT gen_random_uuid(), t.id, u.id, 'active', true, now()
  FROM tenants t, users u WHERE t.code = '$code' AND u.email = 'admin@$code.rdc';
SQL
  sed -e "s/code = 'demo'/code = '$code'/" -e "s/@demo\.rdc/@$code.rdc/g" \
      -e "s/École de démonstration/École de démonstration $n/" "$ici/jeu-demo.sql" \
    | sql -v environnement=developpement "$admin/$base" -f - > /dev/null
done
