-- Migration 0023 (E-08) : personnel, contrats et affectations pédagogiques.

CREATE TABLE employees (
    id              uuid        NOT NULL,
    tenant_id       uuid        NOT NULL REFERENCES tenants (id),
    person_id       uuid        NOT NULL,
    employee_number text        NOT NULL,
    function_title  text        NOT NULL,
    hire_date       date        NOT NULL,
    end_date        date,
    status          text        NOT NULL DEFAULT 'active',
    status_reason   text,
    created_at      timestamptz NOT NULL DEFAULT now(),
    updated_at      timestamptz NOT NULL DEFAULT now(),
    version         bigint      NOT NULL DEFAULT 1,
    PRIMARY KEY (tenant_id, id),
    CONSTRAINT employees_person_fk FOREIGN KEY (tenant_id, person_id)
        REFERENCES persons (tenant_id, id),
    CONSTRAINT employees_person_unique UNIQUE (tenant_id, person_id),
    CONSTRAINT employees_number_unique UNIQUE (tenant_id, employee_number),
    CONSTRAINT employees_dates_check CHECK (end_date IS NULL OR hire_date <= end_date),
    CONSTRAINT employees_status_check CHECK (status IN
        ('active', 'on_leave', 'suspended', 'terminated', 'archived'))
);
SELECT isoler_table('employees');

CREATE TABLE teachers (
    id             uuid        NOT NULL,
    tenant_id      uuid        NOT NULL REFERENCES tenants (id),
    person_id      uuid        NOT NULL,
    employee_id    uuid,
    code           text        NOT NULL,
    teacher_type   text        NOT NULL,
    qualifications text,
    status         text        NOT NULL DEFAULT 'active',
    created_at     timestamptz NOT NULL DEFAULT now(),
    updated_at     timestamptz NOT NULL DEFAULT now(),
    version        bigint      NOT NULL DEFAULT 1,
    PRIMARY KEY (tenant_id, id),
    CONSTRAINT teachers_person_fk FOREIGN KEY (tenant_id, person_id)
        REFERENCES persons (tenant_id, id),
    CONSTRAINT teachers_employee_fk FOREIGN KEY (tenant_id, employee_id)
        REFERENCES employees (tenant_id, id),
    CONSTRAINT teachers_person_unique UNIQUE (tenant_id, person_id),
    CONSTRAINT teachers_code_unique UNIQUE (tenant_id, code),
    CONSTRAINT teachers_type_check CHECK (teacher_type IN ('fundamental', 'secondary', 'both')),
    CONSTRAINT teachers_status_check CHECK (status IN ('active', 'inactive', 'archived'))
);
SELECT isoler_table('teachers');

CREATE TABLE contract_types (
    id          uuid        NOT NULL,
    tenant_id   uuid        NOT NULL REFERENCES tenants (id),
    code        text        NOT NULL,
    name        text        NOT NULL,
    description text,
    active      boolean     NOT NULL DEFAULT true,
    created_at  timestamptz NOT NULL DEFAULT now(),
    updated_at  timestamptz NOT NULL DEFAULT now(),
    PRIMARY KEY (tenant_id, id),
    CONSTRAINT contract_types_code_unique UNIQUE (tenant_id, code)
);
SELECT isoler_table('contract_types');

CREATE TABLE contracts (
    id                 uuid         NOT NULL,
    tenant_id          uuid         NOT NULL REFERENCES tenants (id),
    employee_id        uuid         NOT NULL,
    contract_type_id   uuid         NOT NULL,
    start_date         date         NOT NULL,
    end_date           date,
    base_salary_minor  bigint       NOT NULL,
    currency           text         NOT NULL,
    weekly_hours       numeric(4,1),
    status             text         NOT NULL DEFAULT 'draft',
    end_reason         text,
    signed_document_id uuid,
    created_by         uuid         NOT NULL REFERENCES users (id),
    created_at         timestamptz  NOT NULL DEFAULT now(),
    updated_at         timestamptz  NOT NULL DEFAULT now(),
    version            bigint       NOT NULL DEFAULT 1,
    PRIMARY KEY (tenant_id, id),
    CONSTRAINT contracts_employee_fk FOREIGN KEY (tenant_id, employee_id)
        REFERENCES employees (tenant_id, id),
    CONSTRAINT contracts_type_fk FOREIGN KEY (tenant_id, contract_type_id)
        REFERENCES contract_types (tenant_id, id),
    CONSTRAINT contracts_dates_check CHECK (end_date IS NULL OR start_date <= end_date),
    CONSTRAINT contracts_salary_check CHECK (base_salary_minor >= 0),
    CONSTRAINT contracts_currency_check CHECK (currency IN ('USD', 'CDF')),
    CONSTRAINT contracts_status_check CHECK (status IN
        ('draft', 'active', 'suspended', 'ended', 'terminated')),
    -- Un seul contrat en vigueur à une date donnée par employé.
    CONSTRAINT contracts_sans_chevauchement EXCLUDE USING gist (
        tenant_id WITH =, employee_id WITH =, daterange(start_date, end_date, '[]') WITH &&)
        WHERE (status IN ('active', 'suspended'))
);
SELECT isoler_table('contracts');

CREATE TABLE salary_revisions (
    id                uuid        NOT NULL,
    tenant_id         uuid        NOT NULL REFERENCES tenants (id),
    contract_id       uuid        NOT NULL,
    effective_date    date        NOT NULL,
    base_salary_minor bigint      NOT NULL,
    currency          text        NOT NULL,
    reason            text        NOT NULL,
    approved_by       uuid        NOT NULL REFERENCES users (id),
    created_at        timestamptz NOT NULL DEFAULT now(),
    PRIMARY KEY (tenant_id, id),
    CONSTRAINT salary_revisions_contract_fk FOREIGN KEY (tenant_id, contract_id)
        REFERENCES contracts (tenant_id, id),
    CONSTRAINT salary_revisions_amount_check CHECK (base_salary_minor >= 0),
    CONSTRAINT salary_revisions_currency_check CHECK (currency IN ('USD', 'CDF'))
);
SELECT isoler_table('salary_revisions', true);

CREATE TABLE homeroom_assignments (
    id               uuid        NOT NULL,
    tenant_id        uuid        NOT NULL REFERENCES tenants (id),
    academic_year_id uuid        NOT NULL,
    class_id         uuid        NOT NULL,
    teacher_id       uuid        NOT NULL,
    start_date       date        NOT NULL,
    end_date         date,
    status           text        NOT NULL DEFAULT 'active',
    created_by       uuid        NOT NULL REFERENCES users (id),
    created_at       timestamptz NOT NULL DEFAULT now(),
    updated_at       timestamptz NOT NULL DEFAULT now(),
    PRIMARY KEY (tenant_id, id),
    CONSTRAINT homeroom_assignments_year_fk FOREIGN KEY (tenant_id, academic_year_id)
        REFERENCES academic_years (tenant_id, id),
    CONSTRAINT homeroom_assignments_class_fk FOREIGN KEY (tenant_id, class_id)
        REFERENCES classes (tenant_id, id),
    CONSTRAINT homeroom_assignments_teacher_fk FOREIGN KEY (tenant_id, teacher_id)
        REFERENCES teachers (tenant_id, id),
    CONSTRAINT homeroom_assignments_dates_check CHECK (end_date IS NULL OR start_date <= end_date),
    CONSTRAINT homeroom_assignments_status_check CHECK (status IN ('active', 'replaced', 'ended'))
);
-- DM-INV-008 : au plus un titulaire actif par classe.
CREATE UNIQUE INDEX homeroom_assignments_actif_unique
    ON homeroom_assignments (tenant_id, class_id) WHERE status = 'active';
SELECT isoler_table('homeroom_assignments');

CREATE TABLE teaching_assignments (
    id               uuid         NOT NULL,
    tenant_id        uuid         NOT NULL REFERENCES tenants (id),
    academic_year_id uuid         NOT NULL,
    class_subject_id uuid         NOT NULL,
    teacher_id       uuid         NOT NULL,
    weekly_hours     numeric(4,1),
    start_date       date         NOT NULL,
    end_date         date,
    status           text         NOT NULL DEFAULT 'active',
    created_by       uuid         NOT NULL REFERENCES users (id),
    created_at       timestamptz  NOT NULL DEFAULT now(),
    updated_at       timestamptz  NOT NULL DEFAULT now(),
    PRIMARY KEY (tenant_id, id),
    CONSTRAINT teaching_assignments_year_fk FOREIGN KEY (tenant_id, academic_year_id)
        REFERENCES academic_years (tenant_id, id),
    CONSTRAINT teaching_assignments_course_fk FOREIGN KEY (tenant_id, class_subject_id)
        REFERENCES class_subjects (tenant_id, id),
    CONSTRAINT teaching_assignments_teacher_fk FOREIGN KEY (tenant_id, teacher_id)
        REFERENCES teachers (tenant_id, id),
    CONSTRAINT teaching_assignments_dates_check CHECK (end_date IS NULL OR start_date <= end_date),
    CONSTRAINT teaching_assignments_status_check CHECK (status IN ('active', 'suspended', 'ended'))
);
-- DM-INV-009 : une seule affectation active par cours de classe.
CREATE UNIQUE INDEX teaching_assignments_actif_unique
    ON teaching_assignments (tenant_id, class_subject_id) WHERE status = 'active';
CREATE INDEX teaching_assignments_enseignant_idx
    ON teaching_assignments (tenant_id, teacher_id, status);
SELECT isoler_table('teaching_assignments');
