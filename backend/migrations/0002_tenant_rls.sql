-- Migration 0002 (US-04-01) : rôle applicatif sans contournement RLS et
-- isolation multi-tenant sur la table métier `tenant_memberships`.
--
-- Rôles PostgreSQL (architecture § 6.3) :
--   * rôle propriétaire / migrations : `DATABASE_URL` (migrate, seed, backups) ;
--   * rôle applicatif : `app_rw`, LOGIN sans SUPERUSER, CREATEDB, CREATEROLE,
--     REPLICATION ni BYPASSRLS, non propriétaire des tables. Son mot de passe
--     n'est jamais écrit dans une migration : il est provisionné hors migration
--     (fichier d'init Docker local, AWS Secrets Manager en staging).
--
-- Contexte tenant : `app.tenant_id` est positionné LOCALEMENT à la transaction
-- par le wrapper `TenantDb` (`set_config('app.tenant_id', ..., true)`, équivalent
-- paramétré de `SET LOCAL`). La politique RLS appelle `current_setting` sans
-- `missing_ok` : sans contexte, la requête lève une erreur au lieu de renvoyer
-- des lignes.

DO $$
BEGIN
    IF NOT EXISTS (SELECT 1 FROM pg_roles WHERE rolname = 'app_rw') THEN
        EXECUTE 'CREATE ROLE app_rw LOGIN NOSUPERUSER NOCREATEDB NOCREATEROLE NOBYPASSRLS NOREPLICATION';
    END IF;
END
$$;

-- Réaffirme les attributs minimaux si le rôle préexiste avec trop de droits.
-- Seul un superutilisateur peut toucher à NOSUPERUSER, même pour ne rien changer :
-- sans la condition, cette ligne échouait avec le compte maître d'Amazon RDS.
DO $$
BEGIN
    IF EXISTS (
        SELECT 1 FROM pg_roles
         WHERE rolname = 'app_rw'
           AND (rolsuper OR rolcreatedb OR rolcreaterole OR rolbypassrls OR rolreplication)
    ) THEN
        ALTER ROLE app_rw NOSUPERUSER NOCREATEDB NOCREATEROLE NOBYPASSRLS NOREPLICATION;
    END IF;
END
$$;

GRANT USAGE ON SCHEMA public TO app_rw;

-- Table métier (table de jointure tenant/utilisateur) : `tenant_id` non nul et
-- RLS activée + forcée (y compris pour le propriétaire de la table).
ALTER TABLE tenant_memberships
    ALTER COLUMN tenant_id SET NOT NULL;

ALTER TABLE tenant_memberships ENABLE ROW LEVEL SECURITY;
ALTER TABLE tenant_memberships FORCE ROW LEVEL SECURITY;

DROP POLICY IF EXISTS tenant_isolation ON tenant_memberships;
CREATE POLICY tenant_isolation ON tenant_memberships
    USING (tenant_id = current_setting('app.tenant_id')::uuid)
    WITH CHECK (tenant_id = current_setting('app.tenant_id')::uuid);

GRANT SELECT, INSERT, UPDATE, DELETE ON tenant_memberships TO app_rw;

-- Santé applicative : l'API connectée avec `app_rw` lit l'état des migrations.
DO $$
BEGIN
    IF to_regclass('public._sqlx_migrations') IS NOT NULL THEN
        EXECUTE 'GRANT SELECT ON _sqlx_migrations TO app_rw';
    END IF;
END
$$;
