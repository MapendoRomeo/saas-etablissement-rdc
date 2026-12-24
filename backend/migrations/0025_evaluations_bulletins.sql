-- Migration 0025 (E-11, E-12) : évaluations, notes, résultats et bulletins.
-- `grades` désigne déjà l'année d'étude : les notes d'élèves sont des `marks`.

CREATE TABLE evaluation_categories (
    id               uuid        NOT NULL,
    tenant_id        uuid        NOT NULL REFERENCES tenants (id),
    academic_year_id uuid        NOT NULL,
    code             text        NOT NULL,
    name             text        NOT NULL,
    kind             text        NOT NULL,
    sequence         integer     NOT NULL DEFAULT 1,
    active           boolean     NOT NULL DEFAULT true,
    created_at       timestamptz NOT NULL DEFAULT now(),
    updated_at       timestamptz NOT NULL DEFAULT now(),
    version          bigint      NOT NULL DEFAULT 1,
    PRIMARY KEY (tenant_id, id),
    CONSTRAINT evaluation_categories_year_fk FOREIGN KEY (tenant_id, academic_year_id)
        REFERENCES academic_years (tenant_id, id),
    CONSTRAINT evaluation_categories_code_unique UNIQUE (tenant_id, academic_year_id, code),
    CONSTRAINT evaluation_categories_kind_check CHECK (kind IN ('continuous', 'exam', 'remedial'))
);
SELECT isoler_table('evaluation_categories');

-- `subject_id` nul = règle par défaut du grade (et de la section).
CREATE TABLE assessment_schemes (
    id               uuid         NOT NULL,
    tenant_id        uuid         NOT NULL REFERENCES tenants (id),
    academic_year_id uuid         NOT NULL,
    grade_id         uuid         NOT NULL,
    section_id       uuid,
    subject_id       uuid,
    pass_threshold   numeric(5,2) NOT NULL DEFAULT 50,
    maxima_scheme    text         NOT NULL DEFAULT '10_10_20_40',
    remedial_enabled boolean      NOT NULL DEFAULT false,
    active           boolean      NOT NULL DEFAULT true,
    created_at       timestamptz  NOT NULL DEFAULT now(),
    updated_at       timestamptz  NOT NULL DEFAULT now(),
    version          bigint       NOT NULL DEFAULT 1,
    PRIMARY KEY (tenant_id, id),
    CONSTRAINT assessment_schemes_year_fk FOREIGN KEY (tenant_id, academic_year_id)
        REFERENCES academic_years (tenant_id, id),
    CONSTRAINT assessment_schemes_grade_fk FOREIGN KEY (tenant_id, grade_id)
        REFERENCES grades (tenant_id, id),
    CONSTRAINT assessment_schemes_section_fk FOREIGN KEY (tenant_id, section_id)
        REFERENCES sections (tenant_id, id),
    CONSTRAINT assessment_schemes_subject_fk FOREIGN KEY (tenant_id, subject_id)
        REFERENCES subjects (tenant_id, id),
    CONSTRAINT assessment_schemes_unique UNIQUE NULLS NOT DISTINCT
        (tenant_id, academic_year_id, grade_id, section_id, subject_id),
    CONSTRAINT assessment_schemes_threshold_check CHECK (pass_threshold BETWEEN 0 AND 100),
    CONSTRAINT assessment_schemes_maxima_check
        CHECK (maxima_scheme IN ('10_10_20_40', '20_20_40_80', 'custom'))
);
SELECT isoler_table('assessment_schemes');

-- Maximum du bulletin par catégorie : les évaluations d'une catégorie sont
-- ramenées à ce maximum au prorata de leur poids.
CREATE TABLE category_weights (
    id                   uuid         NOT NULL,
    tenant_id            uuid         NOT NULL REFERENCES tenants (id),
    assessment_scheme_id uuid         NOT NULL,
    category_id          uuid         NOT NULL,
    max_score            numeric(6,2) NOT NULL,
    weight               numeric(6,2) NOT NULL DEFAULT 1,
    sequence             integer      NOT NULL DEFAULT 1,
    created_at           timestamptz  NOT NULL DEFAULT now(),
    PRIMARY KEY (tenant_id, id),
    CONSTRAINT category_weights_scheme_fk FOREIGN KEY (tenant_id, assessment_scheme_id)
        REFERENCES assessment_schemes (tenant_id, id) ON DELETE CASCADE,
    CONSTRAINT category_weights_category_fk FOREIGN KEY (tenant_id, category_id)
        REFERENCES evaluation_categories (tenant_id, id),
    CONSTRAINT category_weights_unique UNIQUE (tenant_id, assessment_scheme_id, category_id),
    CONSTRAINT category_weights_values_check CHECK (max_score > 0 AND weight > 0)
);
SELECT isoler_table('category_weights');

CREATE TABLE appreciation_scales (
    id             uuid         NOT NULL,
    tenant_id      uuid         NOT NULL REFERENCES tenants (id),
    min_percentage numeric(5,2) NOT NULL,
    max_percentage numeric(5,2) NOT NULL,
    label          text         NOT NULL,
    created_at     timestamptz  NOT NULL DEFAULT now(),
    PRIMARY KEY (tenant_id, id),
    CONSTRAINT appreciation_scales_bounds_check
        CHECK (min_percentage >= 0 AND min_percentage < max_percentage AND max_percentage <= 100),
    -- Intervalles [min, max[ ; la borne 100 est incluse à la lecture.
    CONSTRAINT appreciation_scales_sans_chevauchement EXCLUDE USING gist (
        tenant_id WITH =, numrange(min_percentage, max_percentage, '[)') WITH &&)
);
SELECT isoler_table('appreciation_scales');

-- Seuils et libellés de décision : toujours configurés, jamais codés en dur
-- (DM-INV-045). `conditions` et `decision_labels` sont snapshotés au bulletin.
CREATE TABLE decision_rules (
    id               uuid         NOT NULL,
    tenant_id        uuid         NOT NULL REFERENCES tenants (id),
    academic_year_id uuid         NOT NULL,
    grade_id         uuid,
    section_id       uuid,
    name             text         NOT NULL,
    pass_percentage  numeric(5,2) NOT NULL,
    conditions       jsonb        NOT NULL DEFAULT '{}'::jsonb,
    decision_labels  jsonb        NOT NULL,
    active           boolean      NOT NULL DEFAULT true,
    created_at       timestamptz  NOT NULL DEFAULT now(),
    updated_at       timestamptz  NOT NULL DEFAULT now(),
    version          bigint       NOT NULL DEFAULT 1,
    PRIMARY KEY (tenant_id, id),
    CONSTRAINT decision_rules_year_fk FOREIGN KEY (tenant_id, academic_year_id)
        REFERENCES academic_years (tenant_id, id),
    CONSTRAINT decision_rules_grade_fk FOREIGN KEY (tenant_id, grade_id)
        REFERENCES grades (tenant_id, id),
    CONSTRAINT decision_rules_section_fk FOREIGN KEY (tenant_id, section_id)
        REFERENCES sections (tenant_id, id),
    CONSTRAINT decision_rules_unique
        UNIQUE NULLS NOT DISTINCT (tenant_id, academic_year_id, grade_id, section_id),
    CONSTRAINT decision_rules_percentage_check CHECK (pass_percentage BETWEEN 0 AND 100),
    CONSTRAINT decision_rules_labels_check CHECK (
        jsonb_typeof(decision_labels) = 'object'
        AND decision_labels ? 'passed' AND decision_labels ? 'failed')
);
SELECT isoler_table('decision_rules');

CREATE TABLE evaluations (
    id               uuid         NOT NULL,
    tenant_id        uuid         NOT NULL REFERENCES tenants (id),
    academic_year_id uuid         NOT NULL,
    class_subject_id uuid         NOT NULL,
    period_id        uuid         NOT NULL,
    category_id      uuid         NOT NULL,
    title            text         NOT NULL,
    evaluation_date  date         NOT NULL,
    max_score        numeric(6,2) NOT NULL,
    weight           numeric(6,2) NOT NULL DEFAULT 1,
    status           text         NOT NULL DEFAULT 'open',
    published_at     timestamptz,
    published_by     uuid         REFERENCES users (id),
    created_by       uuid         NOT NULL REFERENCES users (id),
    created_at       timestamptz  NOT NULL DEFAULT now(),
    updated_at       timestamptz  NOT NULL DEFAULT now(),
    version          bigint       NOT NULL DEFAULT 1,
    PRIMARY KEY (tenant_id, id),
    CONSTRAINT evaluations_year_fk FOREIGN KEY (tenant_id, academic_year_id)
        REFERENCES academic_years (tenant_id, id),
    CONSTRAINT evaluations_course_fk FOREIGN KEY (tenant_id, class_subject_id)
        REFERENCES class_subjects (tenant_id, id),
    CONSTRAINT evaluations_period_fk FOREIGN KEY (tenant_id, period_id)
        REFERENCES academic_periods (tenant_id, id),
    CONSTRAINT evaluations_category_fk FOREIGN KEY (tenant_id, category_id)
        REFERENCES evaluation_categories (tenant_id, id),
    CONSTRAINT evaluations_values_check CHECK (max_score > 0 AND weight > 0),
    CONSTRAINT evaluations_title_check CHECK (char_length(btrim(title)) BETWEEN 1 AND 150),
    CONSTRAINT evaluations_status_check CHECK (status IN ('draft', 'open', 'closed', 'published'))
);
CREATE INDEX evaluations_cours_idx ON evaluations (tenant_id, class_subject_id, period_id);
SELECT isoler_table('evaluations');

CREATE TABLE marks (
    id                 uuid         NOT NULL,
    tenant_id          uuid         NOT NULL REFERENCES tenants (id),
    evaluation_id      uuid         NOT NULL,
    enrollment_id      uuid         NOT NULL,
    score              numeric(6,2),
    is_absent          boolean      NOT NULL DEFAULT false,
    comment            text,
    status             text         NOT NULL DEFAULT 'draft',
    entered_by         uuid         NOT NULL REFERENCES users (id),
    entered_at         timestamptz  NOT NULL DEFAULT now(),
    published_at       timestamptz,
    client_mutation_id uuid,
    synced_at          timestamptz,
    created_at         timestamptz  NOT NULL DEFAULT now(),
    updated_at         timestamptz  NOT NULL DEFAULT now(),
    version            bigint       NOT NULL DEFAULT 1,
    PRIMARY KEY (tenant_id, id),
    CONSTRAINT marks_evaluation_fk FOREIGN KEY (tenant_id, evaluation_id)
        REFERENCES evaluations (tenant_id, id),
    CONSTRAINT marks_enrollment_fk FOREIGN KEY (tenant_id, enrollment_id)
        REFERENCES enrollments (tenant_id, id),
    CONSTRAINT marks_unique UNIQUE (tenant_id, evaluation_id, enrollment_id),
    CONSTRAINT marks_score_check CHECK (score IS NULL OR score >= 0),
    CONSTRAINT marks_absent_check CHECK (NOT is_absent OR score IS NULL),
    CONSTRAINT marks_status_check
        CHECK (status IN ('draft', 'submitted', 'validated', 'published', 'corrected'))
);
CREATE INDEX marks_inscription_idx ON marks (tenant_id, enrollment_id);
SELECT isoler_table('marks');

-- DM-INV-012 : une note ne dépasse jamais le maximum de son évaluation.
CREATE FUNCTION marks_borner_note()
RETURNS trigger LANGUAGE plpgsql SET search_path = public, pg_temp AS $$
DECLARE v_max numeric(6,2);
BEGIN
    IF NEW.score IS NOT NULL THEN
        SELECT max_score INTO v_max FROM evaluations
         WHERE tenant_id = NEW.tenant_id AND id = NEW.evaluation_id;
        IF NEW.score > v_max THEN
            RAISE EXCEPTION 'la note dépasse le maximum de l''évaluation'
                USING ERRCODE = 'check_violation', CONSTRAINT = 'marks_score_max_check';
        END IF;
    END IF;
    RETURN NEW;
END;
$$;
CREATE TRIGGER marks_note_bornee BEFORE INSERT OR UPDATE OF score, evaluation_id ON marks
    FOR EACH ROW EXECUTE FUNCTION marks_borner_note();

CREATE TABLE mark_revisions (
    id         uuid         NOT NULL,
    tenant_id  uuid         NOT NULL REFERENCES tenants (id),
    mark_id    uuid         NOT NULL,
    old_score  numeric(6,2),
    new_score  numeric(6,2),
    old_absent boolean      NOT NULL,
    new_absent boolean      NOT NULL,
    reason     text         NOT NULL,
    changed_by uuid         NOT NULL REFERENCES users (id),
    changed_at timestamptz  NOT NULL DEFAULT now(),
    PRIMARY KEY (tenant_id, id),
    CONSTRAINT mark_revisions_mark_fk FOREIGN KEY (tenant_id, mark_id)
        REFERENCES marks (tenant_id, id)
);
SELECT isoler_table('mark_revisions', true);

-- Résultat par cours et période, recalculable à partir des notes. Valeurs non
-- arrondies : l'arrondi à une décimale est un affichage (DM-INV-042).
CREATE TABLE subject_results (
    id               uuid          NOT NULL,
    tenant_id        uuid          NOT NULL REFERENCES tenants (id),
    enrollment_id    uuid          NOT NULL,
    class_subject_id uuid          NOT NULL,
    period_id        uuid          NOT NULL,
    category_totals  jsonb         NOT NULL DEFAULT '[]'::jsonb,
    total            numeric(12,6) NOT NULL,
    max_total        numeric(12,6) NOT NULL,
    percentage       numeric(12,6) NOT NULL,
    coefficient      numeric(6,2)  NOT NULL,
    weighted_points  numeric(14,6) NOT NULL,
    weighted_max     numeric(14,6) NOT NULL,
    rank             integer,
    missing_marks    integer       NOT NULL DEFAULT 0,
    computed_at      timestamptz   NOT NULL DEFAULT now(),
    PRIMARY KEY (tenant_id, id),
    CONSTRAINT subject_results_enrollment_fk FOREIGN KEY (tenant_id, enrollment_id)
        REFERENCES enrollments (tenant_id, id),
    CONSTRAINT subject_results_course_fk FOREIGN KEY (tenant_id, class_subject_id)
        REFERENCES class_subjects (tenant_id, id),
    CONSTRAINT subject_results_period_fk FOREIGN KEY (tenant_id, period_id)
        REFERENCES academic_periods (tenant_id, id),
    CONSTRAINT subject_results_unique
        UNIQUE (tenant_id, enrollment_id, class_subject_id, period_id),
    CONSTRAINT subject_results_values_check
        CHECK (total >= 0 AND max_total > 0 AND total <= max_total AND coefficient > 0)
);
SELECT isoler_table('subject_results');

CREATE TABLE report_card_templates (
    id                 uuid        NOT NULL,
    tenant_id          uuid        NOT NULL REFERENCES tenants (id),
    format_code        text        NOT NULL DEFAULT 'RDC-REF-V1',
    name               text        NOT NULL,
    template_version   integer     NOT NULL DEFAULT 1,
    conformity_status  text        NOT NULL DEFAULT 'reference',
    annual_aggregation text        NOT NULL DEFAULT 'annual_weighted_percentage',
    settings           jsonb       NOT NULL DEFAULT '{}'::jsonb,
    active             boolean     NOT NULL DEFAULT true,
    used_at            timestamptz,
    created_by         uuid        NOT NULL REFERENCES users (id),
    created_at         timestamptz NOT NULL DEFAULT now(),
    updated_at         timestamptz NOT NULL DEFAULT now(),
    version            bigint      NOT NULL DEFAULT 1,
    PRIMARY KEY (tenant_id, id),
    CONSTRAINT report_card_templates_unique UNIQUE (tenant_id, format_code, template_version),
    CONSTRAINT report_card_templates_status_check
        CHECK (conformity_status IN ('reference', 'certified')),
    CONSTRAINT report_card_templates_aggregation_check CHECK (annual_aggregation IN
        ('annual_weighted_percentage', 'average_semester_percentages'))
);
SELECT isoler_table('report_card_templates');

-- Le snapshot est la source de vérité du bulletin publié : les lignes par cours
-- y sont contenues, sans table dupliquée (DM-INV-025, DM-INV-038).
CREATE TABLE report_cards (
    id                 uuid          NOT NULL,
    tenant_id          uuid          NOT NULL REFERENCES tenants (id),
    number             text          NOT NULL,
    enrollment_id      uuid          NOT NULL,
    academic_year_id   uuid          NOT NULL,
    class_id           uuid          NOT NULL,
    period_id          uuid,
    report_card_type   text          NOT NULL,
    revision           integer       NOT NULL DEFAULT 1,
    supersedes_id      uuid,
    amendment_reason   text,
    template_id        uuid          NOT NULL,
    template_version   integer       NOT NULL,
    status             text          NOT NULL DEFAULT 'generated',
    subject_count      integer       NOT NULL,
    general_total      numeric(14,6) NOT NULL,
    general_max        numeric(14,6) NOT NULL,
    general_percentage numeric(12,6) NOT NULL,
    rank               integer,
    class_size         integer       NOT NULL,
    decision           text,
    conduct            text,
    application        text,
    snapshot           jsonb         NOT NULL,
    checksum           text          NOT NULL,
    generated_by       uuid          NOT NULL REFERENCES users (id),
    generated_at       timestamptz   NOT NULL DEFAULT now(),
    reviewed_by        uuid          REFERENCES users (id),
    reviewed_at        timestamptz,
    published_by       uuid          REFERENCES users (id),
    published_at       timestamptz,
    updated_at         timestamptz   NOT NULL DEFAULT now(),
    version            bigint        NOT NULL DEFAULT 1,
    PRIMARY KEY (tenant_id, id),
    CONSTRAINT report_cards_enrollment_fk FOREIGN KEY (tenant_id, enrollment_id)
        REFERENCES enrollments (tenant_id, id),
    CONSTRAINT report_cards_year_fk FOREIGN KEY (tenant_id, academic_year_id)
        REFERENCES academic_years (tenant_id, id),
    CONSTRAINT report_cards_class_fk FOREIGN KEY (tenant_id, class_id)
        REFERENCES classes (tenant_id, id),
    CONSTRAINT report_cards_period_fk FOREIGN KEY (tenant_id, period_id)
        REFERENCES academic_periods (tenant_id, id),
    CONSTRAINT report_cards_template_fk FOREIGN KEY (tenant_id, template_id)
        REFERENCES report_card_templates (tenant_id, id),
    CONSTRAINT report_cards_supersedes_fk FOREIGN KEY (tenant_id, supersedes_id)
        REFERENCES report_cards (tenant_id, id),
    CONSTRAINT report_cards_number_unique UNIQUE (tenant_id, number),
    CONSTRAINT report_cards_unique UNIQUE NULLS NOT DISTINCT
        (tenant_id, enrollment_id, period_id, report_card_type, revision),
    CONSTRAINT report_cards_type_check
        CHECK (report_card_type IN ('periodic', 'semester', 'annual')),
    CONSTRAINT report_cards_period_check
        CHECK ((report_card_type = 'annual') = (period_id IS NULL)),
    CONSTRAINT report_cards_status_check
        CHECK (status IN ('draft', 'generated', 'reviewed', 'published', 'amended')),
    CONSTRAINT report_cards_amendment_check
        CHECK (revision = 1 OR (supersedes_id IS NOT NULL AND amendment_reason IS NOT NULL))
);
CREATE INDEX report_cards_classe_idx ON report_cards (tenant_id, class_id, period_id, status);
SELECT isoler_table('report_cards');

-- DM-INV-013 : un bulletin publié est immuable. Seul le passage à « amended »
-- (remplacé par une nouvelle version) reste possible.
CREATE FUNCTION report_cards_refuser_alteration()
RETURNS trigger LANGUAGE plpgsql SET search_path = public, pg_temp AS $$
BEGIN
    IF OLD.status IN ('published', 'amended') THEN
        IF TG_OP = 'UPDATE' AND OLD.status = 'published' AND NEW.status = 'amended'
           AND to_jsonb(NEW) - ARRAY['status', 'updated_at', 'version']
             = to_jsonb(OLD) - ARRAY['status', 'updated_at', 'version'] THEN
            RETURN NEW;
        END IF;
        RAISE EXCEPTION 'un bulletin publié est immuable'
            USING ERRCODE = 'check_violation', CONSTRAINT = 'report_cards_immuable';
    END IF;
    RETURN CASE WHEN TG_OP = 'DELETE' THEN OLD ELSE NEW END;
END;
$$;
CREATE TRIGGER report_cards_immuables BEFORE UPDATE OR DELETE ON report_cards
    FOR EACH ROW EXECUTE FUNCTION report_cards_refuser_alteration();
