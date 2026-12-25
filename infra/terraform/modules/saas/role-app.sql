-- Crée app_rw, ou change son mot de passe. Rejouable. Exécuté par la tâche ECS
-- « role-app » avec le compte propriétaire, avant la première migration.
--
-- scripts/db/init-app-role.sql fait la même chose sur un poste, avec un mot de passe de
-- développement écrit en clair : il n'a pas sa place ici.
\set ON_ERROR_STOP on
\getenv mot_de_passe APP_RW_MOT_DE_PASSE

SELECT 'CREATE ROLE app_rw LOGIN'
 WHERE NOT EXISTS (SELECT 1 FROM pg_roles WHERE rolname = 'app_rw') \gexec

ALTER ROLE app_rw WITH LOGIN PASSWORD :'mot_de_passe';

DO $$
BEGIN
    IF EXISTS (
        SELECT 1 FROM pg_roles WHERE rolname = 'app_rw'
           AND (rolsuper OR rolcreatedb OR rolcreaterole OR rolbypassrls OR rolreplication)
    ) THEN
        RAISE EXCEPTION 'app_rw a trop de droits';
    END IF;
END
$$;

SELECT 'app_rw prêt, sans droit particulier' AS resultat;

-- Attendu sur RDS : « f » et « f » (docs/runbooks/infrastructure.md § 2).
SELECT rolname AS proprietaire, rolsuper AS superutilisateur, rolbypassrls AS bypassrls
  FROM pg_roles WHERE rolname = current_user;
