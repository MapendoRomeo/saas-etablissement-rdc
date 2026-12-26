#!/usr/bin/env bash
# Essai de charge complet : base jetable, écoles remplies, API, une passe de
# charge.mjs, puis tout est arrêté et supprimé.
#
#   (cd backend && cargo build --release -p api -p worker)
#   bash scripts/charge/pile.sh [--duree 40] [--debit 9]
#
# Variables, toutes facultatives :
#   CHARGE_ADMIN_URL   connexion sans nom de base, rôle qui crée des bases et passe
#                      outre la RLS (défaut : PostgreSQL de docker-compose.yml)
#   CHARGE_BASE        base jetable, « charge… » ou « r_… » (défaut : charge)
#   CHARGE_ECOLES      écoles remplies et chargées ensemble (défaut : 4)
#   CHARGE_BIN         dossier de api, migrate et seed-demo (défaut : target/release
#                      s'il est construit, sinon target/debug ; le résultat le dit)
#   CHARGE_PORT        port de l'API (défaut : 8083)
#   CHARGE_SORTIE      dossier de charge.json et charge.md (défaut : target/charge)
#   PSQL               client psql (défaut : celui du PATH)
set -euo pipefail

racine="$(cd "$(dirname "${BASH_SOURCE[0]}")/../.." && pwd)"
admin="${CHARGE_ADMIN_URL:-postgres://saas:saas_dev_password@localhost:5433}"
base="${CHARGE_BASE:-charge}"
ecoles="${CHARGE_ECOLES:-4}"
port="${CHARGE_PORT:-8083}"
sortie="${CHARGE_SORTIE:-$racine/backend/target/charge}"
psql="${PSQL:-psql}"

present() { [ -f "$1/$2" ] || [ -f "$1/$2.exe" ]; }
bin="${CHARGE_BIN:-}"
if [ -z "$bin" ]; then
  bin="$racine/backend/target/release"
  { present "$bin" api && present "$bin" migrate && present "$bin" seed-demo; } || bin="$racine/backend/target/debug"
fi
present "$bin" api || { echo "Exécutable absent : $bin/api (cargo build --release -p api -p worker)." >&2; exit 2; }
exe=""; [ -f "$bin/api.exe" ] && exe=".exe"
executable="développement"; [ "$(basename "$bin")" = release ] && executable="production"

travail="$(mktemp -d)"
api_pid=""
arreter() {
  local code=$?
  [ -z "$api_pid" ] || kill "$api_pid" 2>/dev/null || true
  wait 2>/dev/null || true
  if [ "$code" -ne 0 ]; then echo "--- fin du journal de l'API"; tail -n 20 "$travail/api.log" 2>/dev/null || true; fi
  "$psql" -X -q "$admin/postgres" -c "DROP DATABASE IF EXISTS $base WITH (FORCE)" || true
  rm -rf "$travail"
  exit "$code"
}
trap arreter EXIT

echo "Base $base, $ecoles écoles…"
bash "$racine/scripts/db/base-demo.sh" "$admin" "$base" "$ecoles" "$bin" "$travail/mot-de-passe"

# Chaque identifiant de la base avec son école : c'est ce que l'outil cherche dans
# les réponses des autres.
"$psql" -X -q -At -v ON_ERROR_STOP=1 "$admin/$base" > "$travail/identifiants.txt" <<'SQL'
SELECT format('SELECT tenant_id || '' '' || id || '' %1$s'' FROM public.%1$I', c.relname)
  FROM pg_class c
 WHERE c.relnamespace = 'public'::regnamespace AND c.relkind = 'r'
   AND 2 = (SELECT count(*) FROM pg_attribute a
             WHERE a.attrelid = c.oid AND a.attname IN ('tenant_id', 'id') AND a.atttypid = 'uuid'::regtype)
\gexec
SELECT tenant_id || ' ' || user_id || ' users' FROM tenant_memberships;
SELECT id || ' ' || id || ' tenants' FROM tenants;
SQL

# Lancée hors du dépôt pour ne lire aucun .env, sans réglage de débit : les limites
# sont celles de la production.
(
  cd "$travail"
  unset REDIS_URL API_TRUSTED_PROXY_HOPS API_RATE_LIMIT_AUTH_PER_MINUTE API_RATE_LIMIT_AUTH_IP_PER_MINUTE API_RATE_LIMIT_API_PER_MINUTE API_RATE_LIMIT_EXPORT_PER_MINUTE
  APP_DATABASE_URL="postgres://app_rw:app_rw_dev_password@${admin##*@}/$base" \
  API_BIND_ADDR="127.0.0.1:$port" \
  AUTH_JWT_SECRET="$(openssl rand -hex 32)" \
  AUTH_MFA_ENCRYPTION_KEY="$(openssl rand -hex 32)" \
  WEB_PUBLIC_URL="http://localhost:3000" \
  MAIL_OUTBOX_DIR="$travail/courriels" \
  RUST_LOG="${RUST_LOG:-error}" exec "$bin/api$exe" > "$travail/api.log" 2>&1
) &
api_pid=$!
for _ in $(seq 1 120); do
  kill -0 "$api_pid" 2>/dev/null || { echo "L'API s'est arrêtée." >&2; exit 1; }
  curl -fsS -o /dev/null -m 3 "http://127.0.0.1:$port/health/ready" 2>/dev/null && break
  sleep 0.5
done

CHARGE_MOT_DE_PASSE="$(tr -d '\r\n' < "$travail/mot-de-passe")" \
  node "$racine/scripts/charge/charge.mjs" --api "http://127.0.0.1:$port" --ecoles "$ecoles" \
  --executable "$executable" --identifiants "$travail/identifiants.txt" --sortie "$sortie" "$@"
echo "Résultat : $sortie/charge.md et charge.json"
