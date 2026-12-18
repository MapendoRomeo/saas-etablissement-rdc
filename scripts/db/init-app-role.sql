-- Rôle applicatif PostgreSQL local (US-04-01) — développement uniquement.
--
-- Monté dans /docker-entrypoint-initdb.d/ par docker-compose.yml : exécuté au
-- premier démarrage du volume PostgreSQL de développement. Le mot de passe
-- ci-dessous est réservé au poste local et correspond à `APP_DATABASE_URL`
-- dans `.env.example` ; en staging/production, le rôle est créé par la
-- migration 0002 et son mot de passe est géré via AWS Secrets Manager
-- (voir docs/runbooks/multi-tenant-rls.md). Jamais de secret réel ici.
--
-- Pour un volume local déjà existant (scripts d'init non rejoués) :
--   docker compose exec -T postgres psql -U saas -d saas_etablissement \
--     < scripts/db/init-app-role.sql

DO $$
BEGIN
    IF NOT EXISTS (SELECT 1 FROM pg_roles WHERE rolname = 'app_rw') THEN
        EXECUTE 'CREATE ROLE app_rw LOGIN NOSUPERUSER NOCREATEDB NOCREATEROLE NOBYPASSRLS NOREPLICATION';
    END IF;
END
$$;

ALTER ROLE app_rw WITH LOGIN PASSWORD 'app_rw_dev_password' NOSUPERUSER NOCREATEDB NOCREATEROLE NOBYPASSRLS NOREPLICATION;

GRANT USAGE ON SCHEMA public TO app_rw;
