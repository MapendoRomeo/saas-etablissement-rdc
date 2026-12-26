-- Migration 0053 (US-17-04) : les gros exports se préparent en arrière-plan.
--
-- `export_jobs` ne gardait que la trace des exports remis aussitôt. Un export
-- préparé par le worker y suit maintenant sa vie : demandé, pris, rangé, effacé.
-- Les lignes déjà présentes restent ce qu'elles sont : des traces, sans fichier
-- ni échéance.

ALTER TABLE export_jobs
    -- Tableau demandé. Vide : tout le rapport en PDF, son premier tableau en CSV.
    ADD COLUMN table_code    text,
    ADD COLUMN file_name     text,
    ADD COLUMN storage_path  text,
    ADD COLUMN size_bytes    bigint,
    ADD COLUMN sha256        text,
    -- Droits et périmètre du demandeur à l'écriture du fichier. S'ils ont changé
    -- depuis, le fichier montrerait ce qu'il ne peut plus voir : il n'est plus remis.
    ADD COLUMN rights_hash   text,
    ADD COLUMN expires_at    timestamptz,
    ADD COLUMN downloaded_at timestamptz,
    -- Prise en charge : un travail en cours n'est repris que si son worker a
    -- dépassé le délai de traitement, et le numéro d'essai départage deux workers.
    ADD COLUMN started_at    timestamptz,
    ADD COLUMN attempts      integer NOT NULL DEFAULT 0;

ALTER TABLE export_jobs
    ADD CONSTRAINT export_jobs_table_check CHECK (table_code ~ '^[a-z_]{1,40}$'),
    ADD CONSTRAINT export_jobs_attempts_check CHECK (attempts BETWEEN 0 AND 3),
    -- Un fichier rangé a toujours de quoi être remis, vérifié et effacé.
    ADD CONSTRAINT export_jobs_fichier_check CHECK (
        storage_path IS NULL
        OR (status = 'completed' AND file_name IS NOT NULL AND size_bytes > 0
            AND sha256 IS NOT NULL AND rights_hash IS NOT NULL AND expires_at IS NOT NULL));

-- Fichiers à effacer, lus chaque heure par l'entretien du worker.
CREATE INDEX export_jobs_a_effacer_idx ON export_jobs (tenant_id, expires_at)
    WHERE storage_path IS NOT NULL;

-- Tous les établissements, même suspendus : la conservation d'un fichier ne
-- dépend pas de l'abonnement. `app_rw` ne lit pas `tenants`, et chaque
-- établissement est ensuite traité dans son propre contexte.
CREATE FUNCTION etablissements_tous()
RETURNS SETOF uuid
LANGUAGE sql STABLE SECURITY DEFINER SET search_path = public, pg_temp AS $$
    SELECT t.id FROM tenants t ORDER BY t.id;
$$;
REVOKE ALL ON FUNCTION etablissements_tous() FROM PUBLIC;
GRANT EXECUTE ON FUNCTION etablissements_tous() TO app_rw;
