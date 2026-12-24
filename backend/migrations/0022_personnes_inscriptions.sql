-- Migration 0022 (E-07, US-18-04) : personnes, élèves, tuteurs, inscriptions.
-- Une `person` par individu et par établissement, profils multiples (DM-Q05) :
-- le même individu peut être enseignant et parent. `user_id` relie la personne à
-- son compte de connexion ; il fonde le périmètre d'accès des parents, élèves
-- et enseignants (DM-INV-022).

CREATE TABLE persons (
    id          uuid        NOT NULL,
    tenant_id   uuid        NOT NULL REFERENCES tenants (id),
    user_id     uuid        REFERENCES users (id),
    last_name   text        NOT NULL,
    middle_name text,
    first_name  text        NOT NULL,
    gender      text,
    birth_date  date,
    birth_place text,
    nationality text,
    phone       text,
    email       text,
    address     text,
    -- « nom post-nom prénom » sans accents ni casse, calculé par l'application
    -- (socle::personnes::cle_recherche) : recherche et tri alphabétique.
    search_name text        NOT NULL,
    created_at  timestamptz NOT NULL DEFAULT now(),
    updated_at  timestamptz NOT NULL DEFAULT now(),
    version     bigint      NOT NULL DEFAULT 1,
    PRIMARY KEY (tenant_id, id),
    CONSTRAINT persons_user_unique UNIQUE (tenant_id, user_id),
    CONSTRAINT persons_names_check CHECK (
        char_length(btrim(last_name)) BETWEEN 1 AND 100
        AND char_length(btrim(first_name)) BETWEEN 1 AND 100),
    CONSTRAINT persons_gender_check CHECK (gender IS NULL OR gender IN ('M', 'F'))
);
CREATE INDEX persons_recherche_idx ON persons (tenant_id, search_name text_pattern_ops);
SELECT isoler_table('persons');

-- Libellé d'un compte (nom de la personne, à défaut e-mail) pour afficher
-- l'auteur d'une écriture, limité aux membres de l'établissement courant.
CREATE FUNCTION libelles_comptes(p_comptes uuid[])
RETURNS TABLE (user_id uuid, label text)
LANGUAGE sql STABLE SECURITY DEFINER SET search_path = public, pg_temp AS $$
    SELECT m.user_id, coalesce(nullif(concat_ws(' ', p.first_name, p.last_name), ''), u.email)
      FROM tenant_memberships m
      JOIN users u ON u.id = m.user_id
      LEFT JOIN persons p ON p.tenant_id = m.tenant_id AND p.user_id = m.user_id
     WHERE m.tenant_id = current_setting('app.tenant_id')::uuid AND m.user_id = ANY(p_comptes);
$$;
REVOKE ALL ON FUNCTION libelles_comptes(uuid[]) FROM PUBLIC;
GRANT EXECUTE ON FUNCTION libelles_comptes(uuid[]) TO app_rw;

CREATE TABLE student_categories (
    id         uuid        NOT NULL,
    tenant_id  uuid        NOT NULL REFERENCES tenants (id),
    code       text        NOT NULL,
    name       text        NOT NULL,
    active     boolean     NOT NULL DEFAULT true,
    created_at timestamptz NOT NULL DEFAULT now(),
    PRIMARY KEY (tenant_id, id),
    CONSTRAINT student_categories_code_unique UNIQUE (tenant_id, code)
);
SELECT isoler_table('student_categories');

CREATE TABLE students (
    id             uuid        NOT NULL,
    tenant_id      uuid        NOT NULL REFERENCES tenants (id),
    person_id      uuid        NOT NULL,
    matricule      text        NOT NULL,
    permit_number  text,
    category_id    uuid,
    status         text        NOT NULL DEFAULT 'active',
    admission_date date        NOT NULL DEFAULT current_date,
    notes          text,
    archived_at    timestamptz,
    archive_reason text,
    created_at     timestamptz NOT NULL DEFAULT now(),
    updated_at     timestamptz NOT NULL DEFAULT now(),
    version        bigint      NOT NULL DEFAULT 1,
    PRIMARY KEY (tenant_id, id),
    CONSTRAINT students_person_fk FOREIGN KEY (tenant_id, person_id)
        REFERENCES persons (tenant_id, id),
    CONSTRAINT students_category_fk FOREIGN KEY (tenant_id, category_id)
        REFERENCES student_categories (tenant_id, id),
    CONSTRAINT students_person_unique UNIQUE (tenant_id, person_id),
    CONSTRAINT students_matricule_unique UNIQUE (tenant_id, matricule),
    CONSTRAINT students_status_check CHECK (status IN ('active', 'inactive', 'archived'))
);
SELECT isoler_table('students');

-- Données de santé : lecture réservée à `student.medical.read` et auditée.
CREATE TABLE student_medical_info (
    id                      uuid        NOT NULL,
    tenant_id               uuid        NOT NULL REFERENCES tenants (id),
    student_id              uuid        NOT NULL,
    blood_type              text,
    allergies               text,
    conditions              text,
    emergency_contact_name  text,
    emergency_contact_phone text,
    consent_at              timestamptz,
    updated_by              uuid        NOT NULL REFERENCES users (id),
    created_at              timestamptz NOT NULL DEFAULT now(),
    updated_at              timestamptz NOT NULL DEFAULT now(),
    version                 bigint      NOT NULL DEFAULT 1,
    PRIMARY KEY (tenant_id, id),
    CONSTRAINT student_medical_info_student_fk FOREIGN KEY (tenant_id, student_id)
        REFERENCES students (tenant_id, id),
    CONSTRAINT student_medical_info_unique UNIQUE (tenant_id, student_id),
    CONSTRAINT student_medical_info_blood_check CHECK (blood_type IS NULL OR blood_type IN
        ('A+', 'A-', 'B+', 'B-', 'AB+', 'AB-', 'O+', 'O-'))
);
SELECT isoler_table('student_medical_info');

CREATE TABLE guardians (
    id         uuid        NOT NULL,
    tenant_id  uuid        NOT NULL REFERENCES tenants (id),
    person_id  uuid        NOT NULL,
    occupation text,
    status     text        NOT NULL DEFAULT 'active',
    created_at timestamptz NOT NULL DEFAULT now(),
    updated_at timestamptz NOT NULL DEFAULT now(),
    version    bigint      NOT NULL DEFAULT 1,
    PRIMARY KEY (tenant_id, id),
    CONSTRAINT guardians_person_fk FOREIGN KEY (tenant_id, person_id)
        REFERENCES persons (tenant_id, id),
    CONSTRAINT guardians_person_unique UNIQUE (tenant_id, person_id),
    CONSTRAINT guardians_status_check CHECK (status IN ('active', 'inactive', 'archived'))
);
SELECT isoler_table('guardians');

-- Un parent n'accède à un enfant que si le lien est actif ET vérifié.
CREATE TABLE guardian_students (
    id                uuid        NOT NULL,
    tenant_id         uuid        NOT NULL REFERENCES tenants (id),
    guardian_id       uuid        NOT NULL,
    student_id        uuid        NOT NULL,
    relationship_type text        NOT NULL,
    is_primary        boolean     NOT NULL DEFAULT false,
    is_legal          boolean     NOT NULL DEFAULT false,
    verified_at       timestamptz,
    verified_by       uuid        REFERENCES users (id),
    status            text        NOT NULL DEFAULT 'active',
    created_at        timestamptz NOT NULL DEFAULT now(),
    updated_at        timestamptz NOT NULL DEFAULT now(),
    PRIMARY KEY (tenant_id, id),
    CONSTRAINT guardian_students_guardian_fk FOREIGN KEY (tenant_id, guardian_id)
        REFERENCES guardians (tenant_id, id),
    CONSTRAINT guardian_students_student_fk FOREIGN KEY (tenant_id, student_id)
        REFERENCES students (tenant_id, id),
    CONSTRAINT guardian_students_unique UNIQUE (tenant_id, guardian_id, student_id),
    CONSTRAINT guardian_students_relation_check CHECK (relationship_type IN
        ('father', 'mother', 'guardian', 'grandparent', 'sibling', 'uncle_aunt', 'other')),
    CONSTRAINT guardian_students_status_check CHECK (status IN ('active', 'ended'))
);
CREATE INDEX guardian_students_eleve_idx ON guardian_students (tenant_id, student_id);
CREATE UNIQUE INDEX guardian_students_principal_unique
    ON guardian_students (tenant_id, student_id) WHERE is_primary AND status = 'active';
SELECT isoler_table('guardian_students');

CREATE TABLE enrollments (
    id               uuid        NOT NULL,
    tenant_id        uuid        NOT NULL REFERENCES tenants (id),
    academic_year_id uuid        NOT NULL,
    student_id       uuid        NOT NULL,
    class_id         uuid        NOT NULL,
    number           text        NOT NULL,
    enrollment_date  date        NOT NULL DEFAULT current_date,
    status           text        NOT NULL DEFAULT 'active',
    exit_date        date,
    exit_reason      text,
    created_by       uuid        NOT NULL REFERENCES users (id),
    created_at       timestamptz NOT NULL DEFAULT now(),
    updated_at       timestamptz NOT NULL DEFAULT now(),
    version          bigint      NOT NULL DEFAULT 1,
    PRIMARY KEY (tenant_id, id),
    CONSTRAINT enrollments_year_fk FOREIGN KEY (tenant_id, academic_year_id)
        REFERENCES academic_years (tenant_id, id),
    CONSTRAINT enrollments_student_fk FOREIGN KEY (tenant_id, student_id)
        REFERENCES students (tenant_id, id),
    CONSTRAINT enrollments_class_fk FOREIGN KEY (tenant_id, class_id)
        REFERENCES classes (tenant_id, id),
    CONSTRAINT enrollments_number_unique UNIQUE (tenant_id, number),
    CONSTRAINT enrollments_status_check CHECK (status IN
        ('draft', 'active', 'transferred', 'withdrawn', 'completed', 'archived')),
    CONSTRAINT enrollments_exit_check CHECK (
        status NOT IN ('transferred', 'withdrawn') OR (exit_date IS NOT NULL AND exit_reason IS NOT NULL))
);
-- DM-INV-006 : au plus une inscription active par élève et par année.
CREATE UNIQUE INDEX enrollments_active_unique
    ON enrollments (tenant_id, student_id, academic_year_id) WHERE status = 'active';
CREATE INDEX enrollments_classe_idx ON enrollments (tenant_id, class_id, status);
SELECT isoler_table('enrollments');

-- DM-INV-007 : la classe d'une inscription appartient à la même année.
CREATE FUNCTION enrollments_verifier_annee()
RETURNS trigger LANGUAGE plpgsql SET search_path = public, pg_temp AS $$
BEGIN
    IF NOT EXISTS (SELECT 1 FROM classes c
                    WHERE c.tenant_id = NEW.tenant_id AND c.id = NEW.class_id
                      AND c.academic_year_id = NEW.academic_year_id) THEN
        RAISE EXCEPTION 'la classe n''appartient pas à l''année de l''inscription'
            USING ERRCODE = 'check_violation', CONSTRAINT = 'enrollments_class_year_check';
    END IF;
    RETURN NEW;
END;
$$;
CREATE TRIGGER enrollments_annee_coherente
    BEFORE INSERT OR UPDATE OF class_id, academic_year_id ON enrollments
    FOR EACH ROW EXECUTE FUNCTION enrollments_verifier_annee();

CREATE TABLE enrollment_class_history (
    id            uuid        NOT NULL,
    tenant_id     uuid        NOT NULL REFERENCES tenants (id),
    enrollment_id uuid        NOT NULL,
    class_id      uuid        NOT NULL,
    start_date    date        NOT NULL,
    end_date      date,
    reason        text,
    changed_by    uuid        NOT NULL REFERENCES users (id),
    created_at    timestamptz NOT NULL DEFAULT now(),
    PRIMARY KEY (tenant_id, id),
    CONSTRAINT enrollment_class_history_enrollment_fk FOREIGN KEY (tenant_id, enrollment_id)
        REFERENCES enrollments (tenant_id, id),
    CONSTRAINT enrollment_class_history_class_fk FOREIGN KEY (tenant_id, class_id)
        REFERENCES classes (tenant_id, id),
    CONSTRAINT enrollment_class_history_dates_check CHECK (end_date IS NULL OR start_date <= end_date)
);
CREATE INDEX enrollment_class_history_idx ON enrollment_class_history (tenant_id, enrollment_id);
SELECT isoler_table('enrollment_class_history');
