-- Migration 0071 (FR-ACD-007, FR-ACD-008, FR-TNT-005) : nom des classes, places, et
-- campus par défaut.
--
--   * `class_settings` : comment l'école nomme ses classes, et ce qui se passe quand
--     une classe est pleine. Une ligne au plus par école ; sans ligne, les règles
--     restent celles d'avant cette migration.
--   * `classes.custom_name` : ce nom a été choisi à la main. Un nouveau modèle ne
--     l'écrase pas sans le dire.
--   * un campus « Principal » pour chaque école qui n'en a aucun, et pour chaque école
--     à venir. Une école sur un seul site n'a rien à faire.

CREATE TABLE class_settings (
    id              uuid        NOT NULL,
    tenant_id       uuid        NOT NULL REFERENCES tenants (id),
    -- Morceaux du nom, dans l'ordre d'affichage.
    name_parts      text[]      NOT NULL,
    name_separator  text        NOT NULL,
    -- `warn` : dépasser la capacité se confirme ; `block` : c'est refusé.
    capacity_policy text        NOT NULL,
    updated_by      uuid        REFERENCES users (id),
    created_at      timestamptz NOT NULL DEFAULT now(),
    updated_at      timestamptz NOT NULL DEFAULT now(),
    version         bigint      NOT NULL DEFAULT 1,
    PRIMARY KEY (tenant_id, id),
    CONSTRAINT class_settings_tenant_unique UNIQUE (tenant_id),
    -- Sans l'année d'études ou sans le parallèle, deux classes auraient le même nom.
    CONSTRAINT class_settings_parts_check CHECK (
        cardinality(name_parts) BETWEEN 2 AND 3
        AND name_parts <@ ARRAY['grade', 'grade_full', 'grade_short', 'grade_code',
                                'section', 'section_code', 'parallel']
        AND name_parts && ARRAY['grade', 'grade_full', 'grade_short', 'grade_code']
        AND 'parallel' = ANY (name_parts)),
    CONSTRAINT class_settings_separator_check
        CHECK (name_separator IN ('space', 'dash', 'none')),
    CONSTRAINT class_settings_capacity_check CHECK (capacity_policy IN ('warn', 'block'))
);
SELECT isoler_table('class_settings');

ALTER TABLE classes ADD COLUMN custom_name boolean NOT NULL DEFAULT false;

-- Les noms déjà donnés : celui que l'application aurait composé est automatique, tout
-- autre a été choisi par quelqu'un.
UPDATE classes c
   SET custom_name = true
  FROM grades g
 WHERE g.tenant_id = c.tenant_id AND g.id = c.grade_id
   AND c.display_name <> coalesce(
       (SELECT CASE WHEN split_part(g.name, ' ', 1) ~ '^[0-9]'
                    THEN split_part(g.name, ' ', 1) ELSE g.name END
               || ' ' || s.name || ' ' || c.parallel_code
          FROM sections s WHERE s.tenant_id = c.tenant_id AND s.id = c.section_id),
       g.name || ' ' || c.parallel_code);

-- L'espace interne de la plateforme n'est pas une école. Les classes d'une école qui a
-- déjà ses campus ne bougent pas : un frais ou un rôle limité à un campus changerait de
-- portée sans que personne l'ait décidé.
WITH nouveaux AS (
    INSERT INTO campuses (id, tenant_id, code, name, is_main)
    SELECT gen_random_uuid(), t.id, 'PRINCIPAL', 'Principal', true
      FROM tenants t
     WHERE t.code <> 'plateforme'
       AND NOT EXISTS (SELECT 1 FROM campuses c WHERE c.tenant_id = t.id)
    RETURNING tenant_id, id
)
UPDATE classes c SET campus_id = n.id
  FROM nouveaux n
 WHERE c.tenant_id = n.tenant_id AND c.campus_id IS NULL;

-- Une école naît en configuration, qu'on l'ait créée à la main ou en acceptant sa
-- demande. Un déclencheur couvre les deux chemins, et ceux à venir.
CREATE FUNCTION campus_par_defaut()
RETURNS trigger
LANGUAGE plpgsql
SET search_path = public, pg_temp
AS $$
BEGIN
    INSERT INTO campuses (id, tenant_id, code, name, is_main)
    VALUES (gen_random_uuid(), NEW.id, 'PRINCIPAL', 'Principal', true);
    RETURN NULL;
END;
$$;
REVOKE ALL ON FUNCTION campus_par_defaut() FROM PUBLIC;

CREATE TRIGGER tenants_campus_par_defaut
    AFTER INSERT ON tenants
    FOR EACH ROW WHEN (NEW.status = 'configuration')
    EXECUTE FUNCTION campus_par_defaut();
