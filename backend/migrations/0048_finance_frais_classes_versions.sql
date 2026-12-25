-- Migration 0048 (US-13-01, US-13-02) : un frais peut viser une classe, garde ses
-- versions remplacées, et chaque ligne de facture porte sa propre échéance.

-- La classe se combine avec les autres critères de la ligne. Elle entre dans
-- l'unicité : sans elle, viser deux classes passerait pour un doublon.
ALTER TABLE fee_applicabilities
    ADD COLUMN class_id uuid,
    ADD CONSTRAINT fee_applicabilities_class_fk FOREIGN KEY (tenant_id, class_id)
        REFERENCES classes (tenant_id, id),
    DROP CONSTRAINT fee_applicabilities_unique,
    DROP CONSTRAINT fee_applicabilities_criteria_check;
ALTER TABLE fee_applicabilities
    ADD CONSTRAINT fee_applicabilities_unique UNIQUE NULLS NOT DISTINCT
        (tenant_id, fee_id, class_id, grade_id, section_id, student_category_id, campus_id),
    ADD CONSTRAINT fee_applicabilities_criteria_check CHECK (
        num_nonnulls(class_id, grade_id, section_id, student_category_id, campus_id) >= 1);

-- Chaque modification range ici l'état qu'elle remplace : on relit une facture
-- avec le frais tel qu'il était. En ajout seul, sinon l'histoire se réécrirait.
-- Les changements antérieurs à cette migration ne restent que dans l'audit.
CREATE TABLE fee_versions (
    id         uuid        NOT NULL,
    tenant_id  uuid        NOT NULL REFERENCES tenants (id),
    fee_id     uuid        NOT NULL,
    version    bigint      NOT NULL,
    content    jsonb       NOT NULL,
    changed_by uuid        NOT NULL REFERENCES users (id),
    changed_at timestamptz NOT NULL DEFAULT now(),
    PRIMARY KEY (tenant_id, id),
    CONSTRAINT fee_versions_fee_fk FOREIGN KEY (tenant_id, fee_id) REFERENCES fees (tenant_id, id),
    CONSTRAINT fee_versions_unique UNIQUE (tenant_id, fee_id, version)
);
SELECT isoler_table('fee_versions', true);
CREATE TRIGGER fee_versions_immuables BEFORE UPDATE OR DELETE ON fee_versions
    FOR EACH ROW EXECUTE FUNCTION finance_refuser_alteration('', '');

-- Une ligne émise est immuable : celles d'avant cette migration restent vides.
-- Leur échéance est alors celle de la facture, et leur version est inconnue.
ALTER TABLE invoice_lines
    ADD COLUMN fee_version bigint,
    ADD COLUMN due_date date;
