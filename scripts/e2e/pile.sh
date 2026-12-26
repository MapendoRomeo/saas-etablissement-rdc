#!/usr/bin/env bash
# Pile de bout en bout : base neuve, école de démonstration, API, site construit
# pour la production, puis la commande donnée. Tout est arrêté à la fin.
#
#   cd web && npm run build && bash ../scripts/e2e/pile.sh npx playwright test
#
# Variables, toutes facultatives :
#   E2E_ADMIN_URL   connexion PostgreSQL sans nom de base, avec le droit de créer
#                   une base (défaut : PostgreSQL de docker-compose.yml)
#   E2E_BASE        base jetable, recréée à chaque lancement ; son nom commence
#                   par « e2e » (défaut : e2e)
#   E2E_BIN         dossier de api, migrate et seed-demo (défaut : target/debug)
#   E2E_PORT_API, E2E_PORT_SITE   ports (défaut : 8083 et 3100)
#   E2E_PORT_TLS    le même site en HTTPS, pour Safari (défaut : 3443)
set -euo pipefail

racine="$(cd "$(dirname "${BASH_SOURCE[0]}")/../.." && pwd)"
admin="${E2E_ADMIN_URL:-postgres://saas:saas_dev_password@localhost:5433}"
base="${E2E_BASE:-e2e}"
bin="${E2E_BIN:-$racine/backend/target/debug}"
port_api="${E2E_PORT_API:-8083}"
port_site="${E2E_PORT_SITE:-3100}"
port_tls="${E2E_PORT_TLS:-3443}"
psql="${PSQL:-psql}"
exe=""; [ -f "$bin/api.exe" ] && exe=".exe"

# La base est détruite puis recréée : jamais une autre que celle des essais.
case "$base" in e2e*) ;; *) echo "E2E_BASE doit commencer par « e2e »." >&2; exit 2 ;; esac
[ $# -gt 0 ] || { echo "Usage : pile.sh <commande>" >&2; exit 2; }
for outil in api migrate seed-demo; do
  [ -f "$bin/$outil$exe" ] || { echo "Binaire absent : $bin/$outil (cargo build -p api -p worker)." >&2; exit 2; }
done
[ -f "$racine/web/.next/standalone/server.js" ] || { echo "Site non construit : npm run build dans web/." >&2; exit 2; }

# Un port déjà pris ferait répondre la pile d'un autre à la place de celle-ci.
for port in "$port_api" "$port_site" "$port_tls"; do
  ! (exec 3<> "/dev/tcp/127.0.0.1/$port") 2>/dev/null \
    || { echo "Port $port déjà pris : voir E2E_PORT_API, E2E_PORT_SITE et E2E_PORT_TLS." >&2; exit 2; }
done

travail="$(mktemp -d)"
api_pid=""; site_pid=""; tls_pid=""
arreter() {
  local code=$?
  [ -z "$tls_pid" ] || kill "$tls_pid" 2>/dev/null || true
  [ -z "$site_pid" ] || kill "$site_pid" 2>/dev/null || true
  [ -z "$api_pid" ] || kill "$api_pid" 2>/dev/null || true
  wait 2>/dev/null || true
  if [ "$code" -ne 0 ]; then
    echo "--- fin du journal de l'API"; tail -n 20 "$travail/api.log" 2>/dev/null || true
    echo "--- fin du journal du site"; tail -n 20 "$travail/site.log" 2>/dev/null || true
  fi
  rm -rf "$travail"
  exit "$code"
}
trap arreter EXIT

echo "Base $base et école de démonstration…"
export PGOPTIONS='-c client_min_messages=warning'
"$psql" -X -q -v ON_ERROR_STOP=1 "$admin/postgres" \
  -c "DROP DATABASE IF EXISTS $base WITH (FORCE)" -c "CREATE DATABASE $base"
mot_de_passe="$travail/mot-de-passe"
DATABASE_URL="$admin/$base" "$bin/migrate$exe" > "$travail/migrations.log" 2>&1 \
  || { tail -n 20 "$travail/migrations.log"; exit 1; }
"$psql" -X -q -v ON_ERROR_STOP=1 "$admin/$base" -f "$racine/scripts/db/init-app-role.sql"
DATABASE_URL="$admin/$base" DEMO_ADMIN_PASSWORD_FILE="$mot_de_passe" "$bin/seed-demo$exe" > /dev/null
"$psql" -X -q -v ON_ERROR_STOP=1 -v environnement=developpement "$admin/$base" \
  -f "$racine/scripts/db/jeu-demo.sql" > /dev/null

attendre() { # adresse, nom
  for _ in $(seq 1 120); do
    curl -fsS -o /dev/null -m 3 "$1" 2>/dev/null && return 0
    sleep 0.5
  done
  echo "$2 ne répond pas sur $1." >&2
  return 1
}

# Secrets propres à ce lancement. Toute la suite vient d'une seule adresse : les
# limites de débit, testées ailleurs, sont relevées.
hote="${admin##*@}"
mkdir -p "$travail/courriels"
APP_DATABASE_URL="postgres://app_rw:app_rw_dev_password@$hote/$base" \
API_BIND_ADDR="127.0.0.1:$port_api" \
AUTH_JWT_SECRET="$(openssl rand -hex 32)" \
AUTH_MFA_ENCRYPTION_KEY="$(openssl rand -hex 32)" \
WEB_PUBLIC_URL="http://localhost:$port_site" \
MAIL_OUTBOX_DIR="$travail/courriels" \
API_RATE_LIMIT_AUTH_PER_MINUTE=600 API_RATE_LIMIT_EXPORT_PER_MINUTE=600 API_RATE_LIMIT_API_PER_MINUTE=20000 \
RUST_LOG="${RUST_LOG:-warn}" "$bin/api$exe" > "$travail/api.log" 2>&1 &
api_pid=$!
attendre "http://127.0.0.1:$port_api/health/ready" "L'API"

# Le serveur autonome est celui de l'image de production ; il attend ses fichiers
# statiques à côté de lui, comme dans web/Dockerfile.
site="$racine/web/.next/standalone"
rm -rf "$site/.next/static" "$site/public"
cp -r "$racine/web/.next/static" "$site/.next/static"
[ ! -d "$racine/web/public" ] || cp -r "$racine/web/public" "$site/public"
API_URL="http://127.0.0.1:$port_api" PORT="$port_site" HOSTNAME=localhost NODE_ENV=production \
  node "$site/server.js" > "$travail/site.log" 2>&1 &
site_pid=$!
attendre "http://localhost:$port_site/connexion" "Le site"

# Un certificat jetable, pour localhost seulement. Son fichier de configuration évite
# celui de la machine, parfois absent.
printf '%s\n' '[req]' 'distinguished_name=sujet' 'x509_extensions=ext' 'prompt=no' \
  '[sujet]' 'CN=localhost' '[ext]' 'subjectAltName=DNS:localhost' > "$travail/certificat.cnf"
openssl req -x509 -newkey rsa:2048 -nodes -days 2 -config "$travail/certificat.cnf" \
  -keyout "$travail/cle.pem" -out "$travail/certificat.pem" 2> "$travail/certificat.log" \
  || { cat "$travail/certificat.log" >&2; exit 1; }
node "$racine/scripts/e2e/tls.mjs" "$port_tls" "$port_site" "$travail/certificat.pem" "$travail/cle.pem" &
tls_pid=$!

echo "Pile prête : site $port_site ($port_tls en HTTPS), API $port_api."
export E2E_URL="http://localhost:$port_site" E2E_API_URL="http://127.0.0.1:$port_api"
export E2E_URL_TLS="https://localhost:$port_tls"
export E2E_CLES="$travail/cles-second-facteur.json" E2E_COURRIELS="$travail/courriels"
E2E_MOT_DE_PASSE="$(tr -d '\r\n' < "$mot_de_passe")"; export E2E_MOT_DE_PASSE
"$@"
