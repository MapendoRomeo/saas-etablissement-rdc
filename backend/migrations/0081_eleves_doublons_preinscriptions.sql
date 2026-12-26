-- Migration 0081 (FR-STD-003, FR-STD-005, UX-STD-07) : doublons écartés et
-- préinscriptions.
--
--   * `student_duplicate_dismissals` : deux fiches qui se ressemblent et que l'école a
--     comparées, puis jugées différentes. Elles ne sont plus signalées. Aucune fiche
--     n'est fusionnée ni modifiée.
--   * une inscription en brouillon (`draft`) attend la fin du dossier : au plus une par
--     élève et par année, comme pour l'inscription en cours. Aucune ligne n'avait ce
--     statut avant cette migration.

CREATE TABLE student_duplicate_dismissals (
    id           uuid        NOT NULL,
    tenant_id    uuid        NOT NULL REFERENCES tenants (id),
    -- Toujours dans le même ordre : une paire n'a qu'une ligne.
    student_a    uuid        NOT NULL,
    student_b    uuid        NOT NULL,
    dismissed_by uuid        NOT NULL REFERENCES users (id),
    dismissed_at timestamptz NOT NULL DEFAULT now(),
    PRIMARY KEY (tenant_id, id),
    CONSTRAINT student_duplicate_dismissals_unique UNIQUE (tenant_id, student_a, student_b),
    CONSTRAINT student_duplicate_dismissals_order_check CHECK (student_a < student_b),
    -- Un import annulé retire ses fiches : la comparaison n'a plus d'objet.
    CONSTRAINT student_duplicate_dismissals_a_fk FOREIGN KEY (tenant_id, student_a)
        REFERENCES students (tenant_id, id) ON DELETE CASCADE,
    CONSTRAINT student_duplicate_dismissals_b_fk FOREIGN KEY (tenant_id, student_b)
        REFERENCES students (tenant_id, id) ON DELETE CASCADE
);
CREATE INDEX student_duplicate_dismissals_b_idx
    ON student_duplicate_dismissals (tenant_id, student_b);
SELECT isoler_table('student_duplicate_dismissals');

CREATE UNIQUE INDEX enrollments_draft_unique
    ON enrollments (tenant_id, student_id, academic_year_id) WHERE status = 'draft';
