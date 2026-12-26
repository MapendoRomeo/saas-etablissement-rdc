-- Migration 0021 (E-06, US-09-01) : école, calendrier et structure pédagogique.
-- Les niveaux d'enseignement restent portés par `tenant_education_levels`
-- (0016) : cycles et sections s'y rattachent, il n'y a pas de seconde liste.

CREATE TABLE schools (
    id                 uuid        NOT NULL,
    tenant_id          uuid        NOT NULL REFERENCES tenants (id),
    name               text        NOT NULL,
    legal_name         text,
    school_code        text,
    approval_number    text,
    education_province text,
    district           text,
    commune            text,
    address            text,
    phone              text,
    email              text,
    motto              text,
    logo_document_id   uuid,
    created_at         timestamptz NOT NULL DEFAULT now(),
    updated_at         timestamptz NOT NULL DEFAULT now(),
    version            bigint      NOT NULL DEFAULT 1,
    PRIMARY KEY (tenant_id, id),
    CONSTRAINT schools_tenant_unique UNIQUE (tenant_id),
    CONSTRAINT schools_name_check CHECK (char_length(btrim(name)) BETWEEN 1 AND 200)
);
SELECT isoler_table('schools');

CREATE TABLE campuses (
    id         uuid        NOT NULL,
    tenant_id  uuid        NOT NULL REFERENCES tenants (id),
    code       text        NOT NULL,
    name       text        NOT NULL,
    address    text,
    phone      text,
    is_main    boolean     NOT NULL DEFAULT false,
    active     boolean     NOT NULL DEFAULT true,
    created_at timestamptz NOT NULL DEFAULT now(),
    updated_at timestamptz NOT NULL DEFAULT now(),
    version    bigint      NOT NULL DEFAULT 1,
    PRIMARY KEY (tenant_id, id),
    CONSTRAINT campuses_code_unique UNIQUE (tenant_id, code)
);
CREATE UNIQUE INDEX campuses_principal_unique ON campuses (tenant_id) WHERE is_main;
SELECT isoler_table('campuses');

CREATE TABLE academic_years (
    id         uuid        NOT NULL,
    tenant_id  uuid        NOT NULL REFERENCES tenants (id),
    name       text        NOT NULL,
    start_date date        NOT NULL,
    end_date   date        NOT NULL,
    status     text        NOT NULL DEFAULT 'planned',
    closed_at  timestamptz,
    closed_by  uuid        REFERENCES users (id),
    created_at timestamptz NOT NULL DEFAULT now(),
    updated_at timestamptz NOT NULL DEFAULT now(),
    version    bigint      NOT NULL DEFAULT 1,
    PRIMARY KEY (tenant_id, id),
    CONSTRAINT academic_years_name_unique UNIQUE (tenant_id, name),
    CONSTRAINT academic_years_dates_check CHECK (start_date < end_date),
    CONSTRAINT academic_years_status_check
        CHECK (status IN ('planned', 'active', 'closed', 'archived'))
);
CREATE UNIQUE INDEX academic_years_active_unique ON academic_years (tenant_id)
    WHERE status = 'active';
SELECT isoler_table('academic_years');

CREATE TABLE academic_periods (
    id               uuid        NOT NULL,
    tenant_id        uuid        NOT NULL REFERENCES tenants (id),
    academic_year_id uuid        NOT NULL,
    parent_period_id uuid,
    name             text        NOT NULL,
    sequence         integer     NOT NULL,
    period_type      text        NOT NULL,
    start_date       date        NOT NULL,
    end_date         date        NOT NULL,
    status           text        NOT NULL DEFAULT 'planned',
    grading_open_at  timestamptz,
    grading_close_at timestamptz,
    created_at       timestamptz NOT NULL DEFAULT now(),
    updated_at       timestamptz NOT NULL DEFAULT now(),
    version          bigint      NOT NULL DEFAULT 1,
    PRIMARY KEY (tenant_id, id),
    CONSTRAINT academic_periods_year_fk FOREIGN KEY (tenant_id, academic_year_id)
        REFERENCES academic_years (tenant_id, id),
    CONSTRAINT academic_periods_parent_fk FOREIGN KEY (tenant_id, parent_period_id)
        REFERENCES academic_periods (tenant_id, id),
    CONSTRAINT academic_periods_sequence_unique
        UNIQUE NULLS NOT DISTINCT (tenant_id, academic_year_id, parent_period_id, sequence),
    CONSTRAINT academic_periods_type_check
        CHECK (period_type IN ('semester', 'trimester', 'term', 'custom')),
    CONSTRAINT academic_periods_status_check
        CHECK (status IN ('planned', 'open', 'closed', 'locked')),
    CONSTRAINT academic_periods_dates_check CHECK (start_date <= end_date),
    CONSTRAINT academic_periods_grading_check CHECK (
        grading_open_at IS NULL OR grading_close_at IS NULL OR grading_open_at < grading_close_at),
    -- DM-INV-005 : deux périodes sœurs ne se chevauchent pas.
    CONSTRAINT academic_periods_sans_chevauchement EXCLUDE USING gist (
        tenant_id WITH =, academic_year_id WITH =,
        (coalesce(parent_period_id, '00000000-0000-0000-0000-000000000000'::uuid)) WITH =,
        daterange(start_date, end_date, '[]') WITH &&) DEFERRABLE INITIALLY IMMEDIATE
);
SELECT isoler_table('academic_periods');

CREATE TABLE cycles (
    id                 uuid        NOT NULL,
    tenant_id          uuid        NOT NULL REFERENCES tenants (id),
    education_level_id uuid        NOT NULL,
    code               text        NOT NULL,
    name               text        NOT NULL,
    sequence           integer     NOT NULL DEFAULT 1,
    active             boolean     NOT NULL DEFAULT true,
    created_at         timestamptz NOT NULL DEFAULT now(),
    updated_at         timestamptz NOT NULL DEFAULT now(),
    version            bigint      NOT NULL DEFAULT 1,
    PRIMARY KEY (tenant_id, id),
    CONSTRAINT cycles_level_fk FOREIGN KEY (tenant_id, education_level_id)
        REFERENCES tenant_education_levels (tenant_id, id),
    CONSTRAINT cycles_code_unique UNIQUE (tenant_id, education_level_id, code)
);
SELECT isoler_table('cycles');

CREATE TABLE grades (
    id               uuid        NOT NULL,
    tenant_id        uuid        NOT NULL REFERENCES tenants (id),
    cycle_id         uuid        NOT NULL,
    code             text        NOT NULL,
    name             text        NOT NULL,
    sequence         integer     NOT NULL DEFAULT 1,
    requires_section boolean     NOT NULL DEFAULT false,
    active           boolean     NOT NULL DEFAULT true,
    created_at       timestamptz NOT NULL DEFAULT now(),
    updated_at       timestamptz NOT NULL DEFAULT now(),
    version          bigint      NOT NULL DEFAULT 1,
    PRIMARY KEY (tenant_id, id),
    CONSTRAINT grades_cycle_fk FOREIGN KEY (tenant_id, cycle_id) REFERENCES cycles (tenant_id, id),
    CONSTRAINT grades_code_unique UNIQUE (tenant_id, cycle_id, code)
);
SELECT isoler_table('grades');

CREATE TABLE sections (
    id                 uuid        NOT NULL,
    tenant_id          uuid        NOT NULL REFERENCES tenants (id),
    education_level_id uuid        NOT NULL,
    code               text        NOT NULL,
    name               text        NOT NULL,
    sequence           integer     NOT NULL DEFAULT 1,
    active             boolean     NOT NULL DEFAULT true,
    created_at         timestamptz NOT NULL DEFAULT now(),
    updated_at         timestamptz NOT NULL DEFAULT now(),
    version            bigint      NOT NULL DEFAULT 1,
    PRIMARY KEY (tenant_id, id),
    CONSTRAINT sections_level_fk FOREIGN KEY (tenant_id, education_level_id)
        REFERENCES tenant_education_levels (tenant_id, id),
    CONSTRAINT sections_code_unique UNIQUE (tenant_id, code)
);
SELECT isoler_table('sections');

CREATE TABLE grade_sections (
    id         uuid        NOT NULL,
    tenant_id  uuid        NOT NULL REFERENCES tenants (id),
    grade_id   uuid        NOT NULL,
    section_id uuid        NOT NULL,
    created_at timestamptz NOT NULL DEFAULT now(),
    PRIMARY KEY (tenant_id, id),
    CONSTRAINT grade_sections_grade_fk FOREIGN KEY (tenant_id, grade_id)
        REFERENCES grades (tenant_id, id) ON DELETE CASCADE,
    CONSTRAINT grade_sections_section_fk FOREIGN KEY (tenant_id, section_id)
        REFERENCES sections (tenant_id, id) ON DELETE CASCADE,
    CONSTRAINT grade_sections_unique UNIQUE (tenant_id, grade_id, section_id)
);
SELECT isoler_table('grade_sections');

CREATE TABLE classes (
    id               uuid        NOT NULL,
    tenant_id        uuid        NOT NULL REFERENCES tenants (id),
    academic_year_id uuid        NOT NULL,
    grade_id         uuid        NOT NULL,
    section_id       uuid,
    campus_id        uuid,
    parallel_code    text        NOT NULL,
    display_name     text        NOT NULL,
    capacity         integer,
    status           text        NOT NULL DEFAULT 'active',
    created_at       timestamptz NOT NULL DEFAULT now(),
    updated_at       timestamptz NOT NULL DEFAULT now(),
    version          bigint      NOT NULL DEFAULT 1,
    PRIMARY KEY (tenant_id, id),
    CONSTRAINT classes_year_fk FOREIGN KEY (tenant_id, academic_year_id)
        REFERENCES academic_years (tenant_id, id),
    CONSTRAINT classes_grade_fk FOREIGN KEY (tenant_id, grade_id) REFERENCES grades (tenant_id, id),
    CONSTRAINT classes_section_fk FOREIGN KEY (tenant_id, section_id)
        REFERENCES sections (tenant_id, id),
    CONSTRAINT classes_campus_fk FOREIGN KEY (tenant_id, campus_id)
        REFERENCES campuses (tenant_id, id),
    CONSTRAINT classes_unique
        UNIQUE NULLS NOT DISTINCT (tenant_id, academic_year_id, grade_id, section_id, parallel_code),
    CONSTRAINT classes_parallel_check CHECK (char_length(btrim(parallel_code)) BETWEEN 1 AND 20),
    CONSTRAINT classes_capacity_check CHECK (capacity IS NULL OR capacity BETWEEN 1 AND 500),
    CONSTRAINT classes_status_check CHECK (status IN ('planned', 'active', 'locked', 'archived'))
);
CREATE INDEX classes_annee_idx ON classes (tenant_id, academic_year_id, status);
SELECT isoler_table('classes');

CREATE TABLE subjects (
    id                  uuid         NOT NULL,
    tenant_id           uuid         NOT NULL REFERENCES tenants (id),
    code                text         NOT NULL,
    name                text         NOT NULL,
    default_coefficient numeric(6,2) NOT NULL DEFAULT 1,
    weekly_hours        numeric(4,1),
    active              boolean      NOT NULL DEFAULT true,
    created_at          timestamptz  NOT NULL DEFAULT now(),
    updated_at          timestamptz  NOT NULL DEFAULT now(),
    version             bigint       NOT NULL DEFAULT 1,
    PRIMARY KEY (tenant_id, id),
    CONSTRAINT subjects_code_unique UNIQUE (tenant_id, code),
    CONSTRAINT subjects_coefficient_check CHECK (default_coefficient > 0)
);
SELECT isoler_table('subjects');

CREATE TABLE subject_offerings (
    id               uuid         NOT NULL,
    tenant_id        uuid         NOT NULL REFERENCES tenants (id),
    academic_year_id uuid         NOT NULL,
    grade_id         uuid         NOT NULL,
    section_id       uuid,
    subject_id       uuid         NOT NULL,
    coefficient      numeric(6,2) NOT NULL,
    weekly_hours     numeric(4,1),
    active           boolean      NOT NULL DEFAULT true,
    created_at       timestamptz  NOT NULL DEFAULT now(),
    updated_at       timestamptz  NOT NULL DEFAULT now(),
    version          bigint       NOT NULL DEFAULT 1,
    PRIMARY KEY (tenant_id, id),
    CONSTRAINT subject_offerings_year_fk FOREIGN KEY (tenant_id, academic_year_id)
        REFERENCES academic_years (tenant_id, id),
    CONSTRAINT subject_offerings_grade_fk FOREIGN KEY (tenant_id, grade_id)
        REFERENCES grades (tenant_id, id),
    CONSTRAINT subject_offerings_section_fk FOREIGN KEY (tenant_id, section_id)
        REFERENCES sections (tenant_id, id),
    CONSTRAINT subject_offerings_subject_fk FOREIGN KEY (tenant_id, subject_id)
        REFERENCES subjects (tenant_id, id),
    CONSTRAINT subject_offerings_unique
        UNIQUE NULLS NOT DISTINCT (tenant_id, academic_year_id, grade_id, section_id, subject_id),
    CONSTRAINT subject_offerings_coefficient_check CHECK (coefficient > 0)
);
SELECT isoler_table('subject_offerings');

-- Cours réellement suivi par une classe : source des lignes d'emploi du temps,
-- d'évaluation et de bulletin (architecture § 11.1).
CREATE TABLE class_subjects (
    id                    uuid         NOT NULL,
    tenant_id             uuid         NOT NULL REFERENCES tenants (id),
    class_id              uuid         NOT NULL,
    subject_offering_id   uuid         NOT NULL,
    is_optional           boolean      NOT NULL DEFAULT false,
    coefficient_override  numeric(6,2),
    weekly_hours_override numeric(4,1),
    active                boolean      NOT NULL DEFAULT true,
    created_by            uuid         REFERENCES users (id),
    created_at            timestamptz  NOT NULL DEFAULT now(),
    updated_at            timestamptz  NOT NULL DEFAULT now(),
    version               bigint       NOT NULL DEFAULT 1,
    PRIMARY KEY (tenant_id, id),
    CONSTRAINT class_subjects_class_fk FOREIGN KEY (tenant_id, class_id)
        REFERENCES classes (tenant_id, id),
    CONSTRAINT class_subjects_offering_fk FOREIGN KEY (tenant_id, subject_offering_id)
        REFERENCES subject_offerings (tenant_id, id),
    CONSTRAINT class_subjects_unique UNIQUE (tenant_id, class_id, subject_offering_id),
    CONSTRAINT class_subjects_coefficient_check
        CHECK (coefficient_override IS NULL OR coefficient_override > 0)
);
SELECT isoler_table('class_subjects');

CREATE TABLE rooms (
    id         uuid        NOT NULL,
    tenant_id  uuid        NOT NULL REFERENCES tenants (id),
    campus_id  uuid,
    code       text        NOT NULL,
    name       text        NOT NULL,
    capacity   integer,
    room_type  text        NOT NULL DEFAULT 'classroom',
    active     boolean     NOT NULL DEFAULT true,
    created_at timestamptz NOT NULL DEFAULT now(),
    updated_at timestamptz NOT NULL DEFAULT now(),
    version    bigint      NOT NULL DEFAULT 1,
    PRIMARY KEY (tenant_id, id),
    CONSTRAINT rooms_campus_fk FOREIGN KEY (tenant_id, campus_id)
        REFERENCES campuses (tenant_id, id),
    CONSTRAINT rooms_code_unique UNIQUE NULLS NOT DISTINCT (tenant_id, campus_id, code),
    CONSTRAINT rooms_capacity_check CHECK (capacity IS NULL OR capacity BETWEEN 1 AND 2000),
    CONSTRAINT rooms_type_check CHECK (room_type IN
        ('classroom', 'laboratory', 'computer', 'workshop', 'sports', 'library', 'other'))
);
SELECT isoler_table('rooms');

CREATE TABLE time_slots (
    id                 uuid        NOT NULL,
    tenant_id          uuid        NOT NULL REFERENCES tenants (id),
    education_level_id uuid,
    day_of_week        smallint    NOT NULL,
    start_time         time        NOT NULL,
    end_time           time        NOT NULL,
    label              text        NOT NULL,
    sequence           integer     NOT NULL DEFAULT 1,
    active             boolean     NOT NULL DEFAULT true,
    created_at         timestamptz NOT NULL DEFAULT now(),
    updated_at         timestamptz NOT NULL DEFAULT now(),
    version            bigint      NOT NULL DEFAULT 1,
    PRIMARY KEY (tenant_id, id),
    CONSTRAINT time_slots_level_fk FOREIGN KEY (tenant_id, education_level_id)
        REFERENCES tenant_education_levels (tenant_id, id),
    CONSTRAINT time_slots_day_check CHECK (day_of_week BETWEEN 1 AND 7),
    CONSTRAINT time_slots_times_check CHECK (start_time < end_time),
    CONSTRAINT time_slots_sans_chevauchement EXCLUDE USING gist (
        tenant_id WITH =, day_of_week WITH =,
        (coalesce(education_level_id, '00000000-0000-0000-0000-000000000000'::uuid)) WITH =,
        int4range(extract(epoch FROM start_time)::integer,
                  extract(epoch FROM end_time)::integer) WITH &&) WHERE (active)
);
COMMENT ON COLUMN time_slots.day_of_week IS 'Jour ISO : 1 = lundi … 7 = dimanche';
SELECT isoler_table('time_slots');
