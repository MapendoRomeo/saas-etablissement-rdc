-- Migration 0072 (FR-API-004, FR-FIN-001, FR-TNT-009) : catégories d'élèves et types de
-- contrat ont désormais leur écran. Une version empêche deux personnes qui modifient la
-- même ligne de s'écraser en silence.

ALTER TABLE student_categories
    ADD COLUMN updated_at timestamptz NOT NULL DEFAULT now(),
    ADD COLUMN version    bigint      NOT NULL DEFAULT 1;

ALTER TABLE contract_types
    ADD COLUMN version    bigint      NOT NULL DEFAULT 1;
