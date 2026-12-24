-- Migration 0024 (E-09, E-10) : emploi du temps et présences.

CREATE TABLE timetables (
    id               uuid        NOT NULL,
    tenant_id        uuid        NOT NULL REFERENCES tenants (id),
    academic_year_id uuid        NOT NULL,
    class_id         uuid        NOT NULL,
    revision         integer     NOT NULL DEFAULT 1,
    status           text        NOT NULL DEFAULT 'draft',
    published_at     timestamptz,
    published_by     uuid        REFERENCES users (id),
    created_by       uuid        NOT NULL REFERENCES users (id),
    created_at       timestamptz NOT NULL DEFAULT now(),
    updated_at       timestamptz NOT NULL DEFAULT now(),
    version          bigint      NOT NULL DEFAULT 1,
    PRIMARY KEY (tenant_id, id),
    CONSTRAINT timetables_year_fk FOREIGN KEY (tenant_id, academic_year_id)
        REFERENCES academic_years (tenant_id, id),
    CONSTRAINT timetables_class_fk FOREIGN KEY (tenant_id, class_id)
        REFERENCES classes (tenant_id, id),
    CONSTRAINT timetables_revision_unique UNIQUE (tenant_id, class_id, revision),
    CONSTRAINT timetables_status_check CHECK (status IN ('draft', 'published', 'archived'))
);
CREATE UNIQUE INDEX timetables_publie_unique ON timetables (tenant_id, class_id)
    WHERE status = 'published';
CREATE UNIQUE INDEX timetables_brouillon_unique ON timetables (tenant_id, class_id)
    WHERE status = 'draft';
SELECT isoler_table('timetables');

CREATE TABLE timetable_entries (
    id               uuid        NOT NULL,
    tenant_id        uuid        NOT NULL REFERENCES tenants (id),
    timetable_id     uuid        NOT NULL,
    class_subject_id uuid        NOT NULL,
    teacher_id       uuid        NOT NULL,
    room_id          uuid,
    time_slot_id     uuid        NOT NULL,
    created_at       timestamptz NOT NULL DEFAULT now(),
    updated_at       timestamptz NOT NULL DEFAULT now(),
    PRIMARY KEY (tenant_id, id),
    CONSTRAINT timetable_entries_timetable_fk FOREIGN KEY (tenant_id, timetable_id)
        REFERENCES timetables (tenant_id, id) ON DELETE CASCADE,
    CONSTRAINT timetable_entries_course_fk FOREIGN KEY (tenant_id, class_subject_id)
        REFERENCES class_subjects (tenant_id, id),
    CONSTRAINT timetable_entries_teacher_fk FOREIGN KEY (tenant_id, teacher_id)
        REFERENCES teachers (tenant_id, id),
    CONSTRAINT timetable_entries_room_fk FOREIGN KEY (tenant_id, room_id)
        REFERENCES rooms (tenant_id, id),
    CONSTRAINT timetable_entries_slot_fk FOREIGN KEY (tenant_id, time_slot_id)
        REFERENCES time_slots (tenant_id, id),
    -- Une classe n'a qu'un cours par créneau dans une version donnée.
    CONSTRAINT timetable_entries_slot_unique UNIQUE (tenant_id, timetable_id, time_slot_id)
);
CREATE INDEX timetable_entries_enseignant_idx
    ON timetable_entries (tenant_id, teacher_id, time_slot_id);
CREATE INDEX timetable_entries_salle_idx
    ON timetable_entries (tenant_id, room_id, time_slot_id) WHERE room_id IS NOT NULL;
SELECT isoler_table('timetable_entries');

CREATE TABLE attendance_sessions (
    id               uuid        NOT NULL,
    tenant_id        uuid        NOT NULL REFERENCES tenants (id),
    academic_year_id uuid        NOT NULL,
    class_id         uuid        NOT NULL,
    session_date     date        NOT NULL,
    session_type     text        NOT NULL DEFAULT 'daily',
    half_day         text,
    time_slot_id     uuid,
    class_subject_id uuid,
    status           text        NOT NULL DEFAULT 'open',
    taken_by         uuid        NOT NULL REFERENCES users (id),
    taken_at         timestamptz NOT NULL DEFAULT now(),
    submitted_at     timestamptz,
    locked_at        timestamptz,
    locked_by        uuid        REFERENCES users (id),
    created_at       timestamptz NOT NULL DEFAULT now(),
    updated_at       timestamptz NOT NULL DEFAULT now(),
    version          bigint      NOT NULL DEFAULT 1,
    PRIMARY KEY (tenant_id, id),
    CONSTRAINT attendance_sessions_year_fk FOREIGN KEY (tenant_id, academic_year_id)
        REFERENCES academic_years (tenant_id, id),
    CONSTRAINT attendance_sessions_class_fk FOREIGN KEY (tenant_id, class_id)
        REFERENCES classes (tenant_id, id),
    CONSTRAINT attendance_sessions_slot_fk FOREIGN KEY (tenant_id, time_slot_id)
        REFERENCES time_slots (tenant_id, id),
    CONSTRAINT attendance_sessions_course_fk FOREIGN KEY (tenant_id, class_subject_id)
        REFERENCES class_subjects (tenant_id, id),
    CONSTRAINT attendance_sessions_unique UNIQUE NULLS NOT DISTINCT
        (tenant_id, class_id, session_date, session_type, half_day, time_slot_id),
    CONSTRAINT attendance_sessions_type_check CHECK (
        (session_type = 'daily' AND half_day IS NULL AND time_slot_id IS NULL)
        OR (session_type = 'half_day' AND half_day IN ('morning', 'afternoon') AND time_slot_id IS NULL)
        OR (session_type = 'course' AND half_day IS NULL AND time_slot_id IS NOT NULL)),
    CONSTRAINT attendance_sessions_status_check CHECK (status IN ('open', 'submitted', 'locked'))
);
SELECT isoler_table('attendance_sessions');

CREATE TABLE attendance_records (
    id                 uuid        NOT NULL,
    tenant_id          uuid        NOT NULL REFERENCES tenants (id),
    session_id         uuid        NOT NULL,
    enrollment_id      uuid        NOT NULL,
    status             text        NOT NULL,
    minutes_late       integer,
    note               text,
    recorded_by        uuid        NOT NULL REFERENCES users (id),
    recorded_at        timestamptz NOT NULL DEFAULT now(),
    client_mutation_id uuid,
    synced_at          timestamptz,
    created_at         timestamptz NOT NULL DEFAULT now(),
    updated_at         timestamptz NOT NULL DEFAULT now(),
    version            bigint      NOT NULL DEFAULT 1,
    PRIMARY KEY (tenant_id, id),
    CONSTRAINT attendance_records_session_fk FOREIGN KEY (tenant_id, session_id)
        REFERENCES attendance_sessions (tenant_id, id),
    CONSTRAINT attendance_records_enrollment_fk FOREIGN KEY (tenant_id, enrollment_id)
        REFERENCES enrollments (tenant_id, id),
    CONSTRAINT attendance_records_unique UNIQUE (tenant_id, session_id, enrollment_id),
    CONSTRAINT attendance_records_status_check
        CHECK (status IN ('present', 'absent', 'absent_justified', 'late')),
    CONSTRAINT attendance_records_late_check
        CHECK (minutes_late IS NULL OR (status = 'late' AND minutes_late BETWEEN 1 AND 480)),
    CONSTRAINT attendance_records_note_check CHECK (note IS NULL OR char_length(note) <= 500)
);
CREATE INDEX attendance_records_inscription_idx ON attendance_records (tenant_id, enrollment_id);
SELECT isoler_table('attendance_records');

CREATE TABLE absence_justifications (
    id            uuid        NOT NULL,
    tenant_id     uuid        NOT NULL REFERENCES tenants (id),
    enrollment_id uuid        NOT NULL,
    start_date    date        NOT NULL,
    end_date      date        NOT NULL,
    reason        text        NOT NULL,
    document_id   uuid,
    status        text        NOT NULL DEFAULT 'pending',
    submitted_by  uuid        NOT NULL REFERENCES users (id),
    reviewed_by   uuid        REFERENCES users (id),
    reviewed_at   timestamptz,
    review_note   text,
    created_at    timestamptz NOT NULL DEFAULT now(),
    updated_at    timestamptz NOT NULL DEFAULT now(),
    PRIMARY KEY (tenant_id, id),
    CONSTRAINT absence_justifications_enrollment_fk FOREIGN KEY (tenant_id, enrollment_id)
        REFERENCES enrollments (tenant_id, id),
    CONSTRAINT absence_justifications_dates_check CHECK (start_date <= end_date),
    CONSTRAINT absence_justifications_status_check
        CHECK (status IN ('pending', 'accepted', 'rejected'))
);
SELECT isoler_table('absence_justifications');
