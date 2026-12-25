#!/usr/bin/env bash
# Essai de restauration (US-25-03) : toutes les migrations, plusieurs écoles
# remplies, sauvegarde chiffrée, restauration dans une base neuve, puis preuve que
# rien ne manque et qu'une école ne voit toujours pas l'autre.
#
# Tout se fait avec des comptes de mêmes droits que le compte maître d'Amazon RDS,
# ni superutilisateur ni BYPASSRLS, et un autre compte restaure que celui qui a
# sauvegardé : c'est ce qui arrive quand on repart d'un serveur neuf.
#
#   cargo build -p worker && bash scripts/db/essai-restauration.sh
#
# psql, pg_dump, pg_restore et openssl dans le PATH, à la version du serveur.
# Variables, toutes facultatives :
#   RESTAURATION_ADMIN_URL   connexion sans nom de base d'un superutilisateur, qui
#                            crée les deux comptes (défaut : docker-compose.yml)
#   RESTAURATION_BASE        préfixe « r_… » des deux bases jetables (défaut : r_essai)
#   RESTAURATION_ECOLES      écoles remplies, deux au moins (défaut : 2)
#   RESTAURATION_BIN         dossier de migrate et seed-demo (défaut : target/debug)
#   RESTAURATION_RESULTAT    fichier où ajouter le résultat en Markdown
set -euo pipefail

racine="$(cd "$(dirname "${BASH_SOURCE[0]}")/../.." && pwd)"
admin="${RESTAURATION_ADMIN_URL:-postgres://saas:saas_dev_password@localhost:5433}"
prefixe="${RESTAURATION_BASE:-r_essai}"
ecoles="${RESTAURATION_ECOLES:-2}"
bin="${RESTAURATION_BIN:-$racine/backend/target/debug}"

case "$prefixe" in r_*) ;; *) echo "RESTAURATION_BASE doit commencer par « r_ »." >&2; exit 2 ;; esac
[ "$ecoles" -ge 2 ] || { echo "Deux écoles au moins : l'essai compare ce que chacune voit." >&2; exit 2; }

serveur="${admin##*@}"
secret="$(openssl rand -hex 16)"
maitre="postgres://${prefixe}_maitre:$secret@$serveur"
origine="$maitre/${prefixe}_origine"
cible="postgres://${prefixe}_repreneur:$secret@$serveur/${prefixe}_cible"
app="postgres://app_rw:app_rw_dev_password@$serveur/${prefixe}_cible"
migrate="$bin/migrate"; [ -f "$migrate.exe" ] && migrate="$migrate.exe"

travail="$(mktemp -d)"
sql() { psql -X -q -v ON_ERROR_STOP=1 "$@"; }
echouer() { echo "ÉCHEC : $*" >&2; exit 1; }
nettoyer() {
  local code=$?
  effacer 2>/dev/null || true
  rm -rf "$travail"
  exit "$code"
}
effacer() {
  sql "$admin/postgres" -c "DROP DATABASE IF EXISTS ${prefixe}_origine WITH (FORCE)" \
    -c "DROP DATABASE IF EXISTS ${prefixe}_cible WITH (FORCE)" \
    -c "DROP ROLE IF EXISTS ${prefixe}_maitre, ${prefixe}_repreneur"
}
trap nettoyer EXIT
export PGOPTIONS='-c client_min_messages=warning'

# Durée d'une commande, en millisecondes, dans `duree`.
mesurer() {
  local debut="${EPOCHREALTIME/[.,]/}"
  "$@" || return
  duree=$(( (${EPOCHREALTIME/[.,]/} - debut) / 1000 ))
}
secondes() { printf '%d,%01d s' $(($1 / 1000)) $(($1 % 1000 / 100)); }
inventorier() { sql "$1" -f "$racine/scripts/db/inventaire-base.sql" | tr -d '\r' | LC_ALL=C sort > "$2"; }
compter() { grep -c "^$1|" "$travail/origine.txt"; }

effacer
sql "$admin/postgres" -f "$racine/scripts/db/init-app-role.sql"
# Comme sur RDS, qui a créé app_rw peut en changer le mot de passe.
for compte in maitre repreneur; do
  sql "$admin/postgres" \
    -c "CREATE ROLE ${prefixe}_$compte LOGIN PASSWORD '$secret' CREATEDB CREATEROLE" \
    -c "GRANT app_rw TO ${prefixe}_$compte WITH ADMIN OPTION, INHERIT FALSE, SET FALSE"
done

echo "Base d'origine : toutes les migrations et $ecoles écoles…"
bash "$racine/scripts/db/base-demo.sh" "$maitre" "${prefixe}_origine" "$ecoles" "$bin" "$travail/mot-de-passe"
inventorier "$admin/${prefixe}_origine" "$travail/origine.txt"

echo "Sauvegarde chiffrée…"
export BACKUP_ENCRYPTION_KEY="${BACKUP_ENCRYPTION_KEY:-$(openssl rand -hex 32)}"
sauvegarder() {
  DATABASE_URL="$origine" BACKUP_DIR="$travail" BACKUP_TIMESTAMP=essai \
    bash "$racine/scripts/backup/backup-postgres.sh" > /dev/null
}
mesurer sauvegarder; duree_sauvegarde=$duree
archive="$travail/postgres-essai.dump.enc"
if pg_restore --list "$archive" > /dev/null 2>&1; then echouer "la sauvegarde se lit sans la clé."; fi

sql "${cible%/*}/postgres" -c "CREATE DATABASE ${prefixe}_cible"
restaurer() { DATABASE_URL="$cible" bash "$racine/scripts/backup/restore-postgres.sh" "$1" > "$travail/restauration.log" 2>&1; }

cp "$archive" "$travail/alteree.dump.enc"
cp "$travail/postgres-essai.manifest.json" "$travail/alteree.manifest.json"
printf 'x' >> "$travail/alteree.dump.enc"
if restaurer "$travail/alteree.dump.enc"; then echouer "une sauvegarde altérée a été restaurée."; fi

echo "Restauration dans une base neuve…"
mesurer restaurer "$archive" || { cat "$travail/restauration.log" >&2; echouer "restauration impossible."; }
duree_restauration=$duree
# Un déploiement commence par les migrations : sur la base restaurée, il n'en reste aucune.
DATABASE_URL="$cible" "$migrate" > /dev/null || echouer "les migrations ne reconnaissent pas la base restaurée."
inventorier "$admin/${prefixe}_cible" "$travail/cible.txt"
diff "$travail/origine.txt" "$travail/cible.txt" > "$travail/ecart.txt" \
  || { head -n 20 "$travail/ecart.txt" >&2; echouer "la base restaurée diffère de l'origine."; }

echo "Cloisonnement, avec le rôle de l'API…"
# Lignes de chaque table cloisonnée : celles de l'école dans la base d'origine, et
# tout ce que la RLS laisse voir à app_rw dans la base restaurée. Une ligne d'une
# autre école, ou une ligne manquante, fait un écart.
tables="FROM pg_class c WHERE c.relnamespace = 'public'::regnamespace AND c.relkind IN ('r', 'p')
        AND c.relforcerowsecurity AND has_table_privilege('app_rw', c.oid, 'SELECT')"
propres() {
  sql -At -v ecole="$1" "$origine" <<SQL | tr -d '\r' | LC_ALL=C sort
SELECT c.relname || '|' || (xpath('/row/n/text()', query_to_xml(format(
       'SELECT count(*) AS n FROM public.%I WHERE tenant_id = %L', c.relname, :'ecole'), false, true, '')))[1] $tables;
SQL
}
visibles() {
  sql -At -v ecole="$1" "$app" <<SQL | tr -d '\r' | LC_ALL=C sort
BEGIN READ ONLY;
SELECT set_config('app.tenant_id', :'ecole', true) AS contexte \gset
SELECT c.relname || '|' || (xpath('/row/n/text()', query_to_xml(format(
       'SELECT count(*) AS n FROM public.%I', c.relname), false, true, '')))[1] $tables;
COMMIT;
SQL
}
mapfile -t liste < <(sql -At "$origine" -c "SELECT id FROM tenants ORDER BY code" | tr -d '\r')
[ "${#liste[@]}" -eq "$ecoles" ] || echouer "${#liste[@]} écoles trouvées, $ecoles attendues."
for ecole in "${liste[@]}"; do
  visibles "$ecole" > "$travail/visibles.txt"
  propres "$ecole" > "$travail/propres.txt"
  diff "$travail/propres.txt" "$travail/visibles.txt" >&2 || echouer "l'école $ecole ne voit pas exactement ses lignes."
  grep -q '^students|[1-9]' "$travail/visibles.txt" || echouer "l'école $ecole ne voit aucun élève : l'essai ne prouve rien."
done
cloisonnees=$(wc -l < "$travail/visibles.txt")

sql -v ecole="${liste[0]}" -v autre="${liste[1]}" "$app" <<'SQL' || echouer "écriture possible chez une autre école."
BEGIN;
SELECT set_config('app.tenant_id', :'ecole', true), set_config('essai.autre', :'autre', true) \gset ignore_
-- Chez elle, l'écriture passe : le refus qui suit vient donc du cloisonnement.
INSERT INTO student_categories (id, tenant_id, code, name) VALUES (gen_random_uuid(), :'ecole', 'ESSAI', 'Essai');
DO $$
DECLARE
    autre uuid := current_setting('essai.autre')::uuid;
    touchees integer;
BEGIN
    UPDATE student_categories SET name = 'Pris' WHERE tenant_id = autre;
    GET DIAGNOSTICS touchees = ROW_COUNT;
    IF touchees > 0 THEN RAISE EXCEPTION 'modification acceptée chez une autre école'; END IF;
    BEGIN
        INSERT INTO student_categories (id, tenant_id, code, name) VALUES (gen_random_uuid(), autre, 'ESSAI', 'Essai');
    EXCEPTION WHEN insufficient_privilege THEN RETURN;
    END;
    RAISE EXCEPTION 'création acceptée chez une autre école';
END $$;
ROLLBACK;
SQL

lignes=$(awk -F'|' '/^contenu\|/ { n += $3 } END { print n }' "$travail/origine.txt")
taille=$(wc -c < "$archive")
tee -a "${RESTAURATION_RESULTAT:-/dev/null}" <<MD

### Essai de restauration du $(date -u '+%Y-%m-%d à %H:%M UTC')

| Contrôle | Résultat |
|---|---|
| Comptes | propriétaire et repreneur sans superutilisateur ni BYPASSRLS, comme sur Amazon RDS |
| Base d'origine | $ecoles écoles, $(compter table) tables, $lignes lignes, $(sql -At "$origine" -c 'SELECT count(*) FROM _sqlx_migrations' | tr -d '\r') migrations |
| Sauvegarde chiffrée | $(secondes "$duree_sauvegarde"), $((taille / 1024)) Kio ; illisible sans la clé, refusée si altérée |
| **Restauration** | **$(secondes "$duree_restauration")** |
| Contenu | même nombre de lignes et même empreinte dans chacune des $(compter contenu) tables |
| Structure | identique : $(compter contrainte) contraintes, $(compter index) index, $(compter declencheur) déclencheurs, $(compter fonction) fonctions |
| RLS | forcée sur les mêmes $(grep -c '|forcee=true|' "$travail/origine.txt") tables, $(compter politique) politiques et $(compter droit) droits identiques |
| Cloisonnement (app_rw) | chaque école voit exactement ses lignes dans $((cloisonnees)) tables, et n'écrit pas chez l'autre |
MD
