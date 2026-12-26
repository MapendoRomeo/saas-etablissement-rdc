-- Migration 0067 (FR-TCH-003, FR-TCH-005, FR-TTB-006, BR-TCH-04) : affectations datées
-- et remplacements pour une période.
--
--   * Une affectation peut porter une date de fin à venir, ou commencer plus tard
--     (`planned`). L'accès de l'enseignant suit ces dates.
--   * `assignment_replacements` : pendant quelques jours ou quelques semaines, une autre
--     personne tient un cours ou une classe. L'affectation d'origine n'est pas touchée ;
--     elle reprend seule le lendemain du dernier jour.
--
-- Les affectations déjà enregistrées n'ont pas de date de fin : elles restent en vigueur
-- comme avant.

ALTER TABLE homeroom_assignments
    -- Deux personnes qui corrigent la même affectation ne s'écrasent plus en silence.
    ADD COLUMN version bigint NOT NULL DEFAULT 1,
    DROP CONSTRAINT homeroom_assignments_status_check,
    ADD CONSTRAINT homeroom_assignments_status_check
        CHECK (status IN ('planned', 'active', 'replaced', 'ended', 'cancelled'));

ALTER TABLE teaching_assignments
    ADD COLUMN version bigint NOT NULL DEFAULT 1,
    DROP CONSTRAINT teaching_assignments_status_check,
    ADD CONSTRAINT teaching_assignments_status_check
        CHECK (status IN ('planned', 'active', 'suspended', 'ended', 'cancelled'));

-- Un seul changement prévu à la fois. `active` garde son propre index : tout ce qui lit
-- « l'affectation active » d'un cours en trouve toujours une au plus.
CREATE UNIQUE INDEX homeroom_assignments_prevu_unique
    ON homeroom_assignments (tenant_id, class_id) WHERE status = 'planned';
CREATE UNIQUE INDEX teaching_assignments_prevu_unique
    ON teaching_assignments (tenant_id, class_subject_id) WHERE status = 'planned';

-- Le remplacement porte sur le cours ou la classe, pas sur l'affectation : si la personne
-- remplacée quitte l'école entre-temps, les élèves gardent leur remplaçant jusqu'au bout.
CREATE TABLE assignment_replacements (
    id               uuid        NOT NULL,
    tenant_id        uuid        NOT NULL REFERENCES tenants (id),
    academic_year_id uuid        NOT NULL,
    class_id         uuid        NOT NULL,
    -- Nul : c'est le titulaire de la classe qui est remplacé.
    class_subject_id uuid,
    replaced_id      uuid        NOT NULL,
    substitute_id    uuid        NOT NULL,
    start_date       date        NOT NULL,
    -- Dernier jour, compris. Arrêté en cours de route, il recule à la veille de l'arrêt.
    end_date         date        NOT NULL,
    reason           text        NOT NULL,
    -- `cancelled` : annulé avant la fin de son premier jour.
    status           text        NOT NULL DEFAULT 'active',
    stopped_by       uuid        REFERENCES users (id),
    stopped_at       timestamptz,
    created_by       uuid        NOT NULL REFERENCES users (id),
    created_at       timestamptz NOT NULL DEFAULT now(),
    updated_at       timestamptz NOT NULL DEFAULT now(),
    PRIMARY KEY (tenant_id, id),
    CONSTRAINT assignment_replacements_year_fk FOREIGN KEY (tenant_id, academic_year_id)
        REFERENCES academic_years (tenant_id, id),
    CONSTRAINT assignment_replacements_class_fk FOREIGN KEY (tenant_id, class_id)
        REFERENCES classes (tenant_id, id),
    CONSTRAINT assignment_replacements_course_fk FOREIGN KEY (tenant_id, class_subject_id)
        REFERENCES class_subjects (tenant_id, id),
    CONSTRAINT assignment_replacements_replaced_fk FOREIGN KEY (tenant_id, replaced_id)
        REFERENCES teachers (tenant_id, id),
    CONSTRAINT assignment_replacements_substitute_fk FOREIGN KEY (tenant_id, substitute_id)
        REFERENCES teachers (tenant_id, id),
    CONSTRAINT assignment_replacements_dates_check CHECK (start_date <= end_date),
    CONSTRAINT assignment_replacements_persons_check CHECK (replaced_id <> substitute_id),
    CONSTRAINT assignment_replacements_reason_check
        CHECK (char_length(btrim(reason)) BETWEEN 1 AND 300),
    CONSTRAINT assignment_replacements_status_check CHECK (status IN ('active', 'cancelled')),
    -- Un seul remplaçant à la fois pour un cours, ou pour une classe.
    CONSTRAINT assignment_replacements_sans_chevauchement EXCLUDE USING gist (
        tenant_id WITH =, (coalesce(class_subject_id, class_id)) WITH =,
        daterange(start_date, end_date, '[]') WITH &&) WHERE (status = 'active')
);
CREATE INDEX assignment_replacements_remplacant_idx
    ON assignment_replacements (tenant_id, substitute_id, end_date);
CREATE INDEX assignment_replacements_remplace_idx
    ON assignment_replacements (tenant_id, replaced_id, end_date);
SELECT isoler_table('assignment_replacements');

-- Les trois fonctions qui suivent sont le seul endroit où la règle des dates s'écrit :
-- qui tient chaque cours et chaque classe un jour donné. Comme `emplois_en_vigueur`, ni
-- SECURITY DEFINER, qui échapperait à l'isolation, ni SET, qui empêcherait PostgreSQL de
-- les fondre dans la requête appelante.
--
-- Affectation de chaque cours, une au plus. Un changement prévu prend la place de
-- l'affectation active dès son premier jour, sans attendre que quelqu'un la close. Avant
-- la rentrée et après la fin de l'année, le jour retenu est le premier ou le dernier de
-- l'année : un enseignant prépare sa rentrée dès l'été.
CREATE FUNCTION cours_affectes(p_tenant uuid, p_jour date)
RETURNS SETOF teaching_assignments
LANGUAGE sql STABLE AS $$
    SELECT a.*
    FROM public.teaching_assignments a
    JOIN public.academic_years y ON y.tenant_id = a.tenant_id AND y.id = a.academic_year_id
    WHERE a.tenant_id = p_tenant AND a.status IN ('active', 'planned')
      AND (a.status = 'active' OR a.start_date <= least(greatest(p_jour, y.start_date), y.end_date))
      AND (a.end_date IS NULL OR a.end_date >= least(greatest(p_jour, y.start_date), y.end_date))
      AND NOT EXISTS (
          SELECT 1 FROM public.teaching_assignments s
          WHERE s.tenant_id = a.tenant_id AND s.class_subject_id = a.class_subject_id
            AND s.status = 'planned' AND a.status = 'active'
            AND s.start_date <= least(greatest(p_jour, y.start_date), y.end_date))
$$;

-- Titulaire de chaque classe, selon la même règle.
CREATE FUNCTION classes_affectees(p_tenant uuid, p_jour date)
RETURNS SETOF homeroom_assignments
LANGUAGE sql STABLE AS $$
    SELECT a.*
    FROM public.homeroom_assignments a
    JOIN public.academic_years y ON y.tenant_id = a.tenant_id AND y.id = a.academic_year_id
    WHERE a.tenant_id = p_tenant AND a.status IN ('active', 'planned')
      AND (a.status = 'active' OR a.start_date <= least(greatest(p_jour, y.start_date), y.end_date))
      AND (a.end_date IS NULL OR a.end_date >= least(greatest(p_jour, y.start_date), y.end_date))
      AND NOT EXISTS (
          SELECT 1 FROM public.homeroom_assignments s
          WHERE s.tenant_id = a.tenant_id AND s.class_id = a.class_id
            AND s.status = 'planned' AND a.status = 'active'
            AND s.start_date <= least(greatest(p_jour, y.start_date), y.end_date))
$$;

-- Remplacements qui valent ce jour-là : le remplaçant passe avant la personne affectée.
CREATE FUNCTION remplacements_en_vigueur(p_tenant uuid, p_jour date)
RETURNS SETOF assignment_replacements
LANGUAGE sql STABLE AS $$
    SELECT r.*
    FROM public.assignment_replacements r
    WHERE r.tenant_id = p_tenant AND r.status = 'active'
      AND p_jour BETWEEN r.start_date AND r.end_date
$$;

-- Met les statuts d'accord avec les dates : l'affectation remplacée par un changement
-- prévu s'arrête la veille, une affectation arrivée à sa fin est close, celle dont le jour
-- est venu devient active. Les droits n'en dépendent pas, ils lisent les dates ; les
-- listes et l'historique, si. Appelée chaque heure par le worker et avant d'écrire sur un
-- cours ou une classe (`p_objet`).
CREATE FUNCTION accorder_affectations(p_tenant uuid, p_jour date, p_objet uuid DEFAULT NULL)
RETURNS void
LANGUAGE plpgsql AS $$
BEGIN
    UPDATE public.teaching_assignments a
       SET status = 'ended', updated_at = now(), version = a.version + 1,
           end_date = greatest(a.start_date, least(a.end_date, suite.start_date - 1))
      FROM public.teaching_assignments b
      JOIN public.academic_years y ON y.tenant_id = b.tenant_id AND y.id = b.academic_year_id
      LEFT JOIN public.teaching_assignments suite
        ON suite.tenant_id = b.tenant_id AND suite.class_subject_id = b.class_subject_id
       AND suite.status = 'planned'
       AND suite.start_date <= least(greatest(p_jour, y.start_date), y.end_date)
     WHERE a.tenant_id = p_tenant AND a.status = 'active'
       AND b.tenant_id = a.tenant_id AND b.id = a.id
       AND (p_objet IS NULL OR a.class_subject_id = p_objet)
       AND (suite.id IS NOT NULL
            OR a.end_date < least(greatest(p_jour, y.start_date), y.end_date));
    UPDATE public.teaching_assignments a
       SET status = CASE WHEN a.end_date < least(greatest(p_jour, y.start_date), y.end_date)
                         THEN 'ended' ELSE 'active' END,
           updated_at = now(), version = a.version + 1
      FROM public.academic_years y
     WHERE a.tenant_id = p_tenant AND a.status = 'planned'
       AND y.tenant_id = a.tenant_id AND y.id = a.academic_year_id
       AND (p_objet IS NULL OR a.class_subject_id = p_objet)
       AND a.start_date <= least(greatest(p_jour, y.start_date), y.end_date);

    UPDATE public.homeroom_assignments a
       SET status = CASE WHEN suite.id IS NULL THEN 'ended' ELSE 'replaced' END,
           updated_at = now(), version = a.version + 1,
           end_date = greatest(a.start_date, least(a.end_date, suite.start_date - 1))
      FROM public.homeroom_assignments b
      JOIN public.academic_years y ON y.tenant_id = b.tenant_id AND y.id = b.academic_year_id
      LEFT JOIN public.homeroom_assignments suite
        ON suite.tenant_id = b.tenant_id AND suite.class_id = b.class_id
       AND suite.status = 'planned'
       AND suite.start_date <= least(greatest(p_jour, y.start_date), y.end_date)
     WHERE a.tenant_id = p_tenant AND a.status = 'active'
       AND b.tenant_id = a.tenant_id AND b.id = a.id
       AND (p_objet IS NULL OR a.class_id = p_objet)
       AND (suite.id IS NOT NULL
            OR a.end_date < least(greatest(p_jour, y.start_date), y.end_date));
    UPDATE public.homeroom_assignments a
       SET status = CASE WHEN a.end_date < least(greatest(p_jour, y.start_date), y.end_date)
                         THEN 'ended' ELSE 'active' END,
           updated_at = now(), version = a.version + 1
      FROM public.academic_years y
     WHERE a.tenant_id = p_tenant AND a.status = 'planned'
       AND y.tenant_id = a.tenant_id AND y.id = a.academic_year_id
       AND (p_objet IS NULL OR a.class_id = p_objet)
       AND a.start_date <= least(greatest(p_jour, y.start_date), y.end_date);
END;
$$;

REVOKE ALL ON FUNCTION cours_affectes(uuid, date) FROM PUBLIC;
REVOKE ALL ON FUNCTION classes_affectees(uuid, date) FROM PUBLIC;
REVOKE ALL ON FUNCTION remplacements_en_vigueur(uuid, date) FROM PUBLIC;
REVOKE ALL ON FUNCTION accorder_affectations(uuid, date, uuid) FROM PUBLIC;
GRANT EXECUTE ON FUNCTION cours_affectes(uuid, date) TO app_rw;
GRANT EXECUTE ON FUNCTION classes_affectees(uuid, date) TO app_rw;
GRANT EXECUTE ON FUNCTION remplacements_en_vigueur(uuid, date) TO app_rw;
GRANT EXECUTE ON FUNCTION accorder_affectations(uuid, date, uuid) TO app_rw;
