-- Migration 0076 (FR-FIN-001, 004, 015, 016, 021 ; US-13-11) : mentions des
-- factures et des reçus, circuit des dépenses, relances, niveau d'un frais et
-- nature d'une remise.

-- Une ligne par école, créée à la première saisie. Sans elle : aucune mention,
-- et une seule approbation par dépense, comme avant cette migration.
CREATE TABLE finance_settings (
    id                      uuid        NOT NULL,
    tenant_id               uuid        NOT NULL REFERENCES tenants (id),
    payment_terms           text,
    bank_details            text,
    footer                  text,
    expense_threshold_minor bigint,
    updated_by              uuid        NOT NULL REFERENCES users (id),
    created_at              timestamptz NOT NULL DEFAULT now(),
    updated_at              timestamptz NOT NULL DEFAULT now(),
    version                 bigint      NOT NULL DEFAULT 1,
    PRIMARY KEY (tenant_id, id),
    CONSTRAINT finance_settings_tenant_unique UNIQUE (tenant_id),
    CONSTRAINT finance_settings_texts_check CHECK (
        char_length(payment_terms) <= 500 AND char_length(bank_details) <= 500
        AND char_length(footer) <= 200),
    CONSTRAINT finance_settings_threshold_check CHECK (expense_threshold_minor > 0)
);
COMMENT ON COLUMN finance_settings.expense_threshold_minor IS
    'En unité mineure de la devise de référence : au-delà, une dépense demande deux '
    'approbations. NULL : une seule suffit toujours.';
SELECT isoler_table('finance_settings');

-- Textes de l'école le jour de l'émission : une facture remise à une famille
-- dit toujours la même chose. NULL pour celles d'avant cette migration.
ALTER TABLE invoices ADD COLUMN mentions jsonb;

-- Le nombre d'approbations se décide à la soumission : changer la règle ensuite
-- ne touche pas une dépense déjà en route.
ALTER TABLE expenses
    ADD COLUMN approvals_required smallint NOT NULL DEFAULT 1,
    ADD COLUMN first_approved_by  uuid REFERENCES users (id),
    ADD COLUMN first_approved_at  timestamptz,
    ADD CONSTRAINT expenses_approvals_check CHECK (
        approvals_required IN (1, 2)
        AND num_nonnulls(first_approved_by, first_approved_at) IN (0, 2)
        AND (first_approved_by IS NULL
             OR (approvals_required = 2 AND first_approved_by <> created_by))
        AND (approvals_required = 1 OR status NOT IN ('approved', 'paid', 'reversed')
             OR (first_approved_by IS NOT NULL AND first_approved_by <> decided_by)));
DROP TRIGGER expenses_soumises ON expenses;
CREATE TRIGGER expenses_soumises BEFORE UPDATE ON expenses
    FOR EACH ROW WHEN (OLD.status = 'submitted') EXECUTE FUNCTION finance_refuser_alteration(
        'status,decided_by,decided_at,decision_note,first_approved_by,first_approved_at,updated_at,version',
        'submitted,approved,rejected');

-- Relances, en ajout seul : l'école sait qui a écrit à la famille, et quand.
CREATE TABLE invoice_reminders (
    id            uuid        NOT NULL,
    tenant_id     uuid        NOT NULL REFERENCES tenants (id),
    invoice_id    uuid        NOT NULL,
    overdue_minor bigint      NOT NULL,
    recipients    integer     NOT NULL,
    sent_by       uuid        NOT NULL REFERENCES users (id),
    sent_at       timestamptz NOT NULL DEFAULT now(),
    PRIMARY KEY (tenant_id, id),
    CONSTRAINT invoice_reminders_invoice_fk FOREIGN KEY (tenant_id, invoice_id)
        REFERENCES invoices (tenant_id, id),
    CONSTRAINT invoice_reminders_amounts_check CHECK (overdue_minor > 0 AND recipients > 0)
);
COMMENT ON COLUMN invoice_reminders.overdue_minor IS 'Somme en retard le jour de la relance.';
CREATE INDEX invoice_reminders_facture_idx
    ON invoice_reminders (tenant_id, invoice_id, sent_at DESC);
SELECT isoler_table('invoice_reminders', true);

-- Un frais vise aussi tout un niveau, sans une ligne par grade. Le code suffit :
-- les niveaux sont une liste fermée, et retirer un niveau de l'école ne doit pas
-- être bloqué par un ancien frais.
ALTER TABLE fee_applicabilities
    ADD COLUMN level_code text,
    ADD CONSTRAINT fee_applicabilities_level_check
        CHECK (level_code IN ('maternelle', 'primaire', 'secondaire')),
    DROP CONSTRAINT fee_applicabilities_unique,
    DROP CONSTRAINT fee_applicabilities_criteria_check;
ALTER TABLE fee_applicabilities
    ADD CONSTRAINT fee_applicabilities_unique UNIQUE NULLS NOT DISTINCT
        (tenant_id, fee_id, class_id, level_code, grade_id, section_id, student_category_id,
         campus_id),
    ADD CONSTRAINT fee_applicabilities_criteria_check CHECK (num_nonnulls(
        class_id, level_code, grade_id, section_id, student_category_id, campus_id) >= 1);

-- Une remise de 100 % était déjà appelée exonération à l'écran.
ALTER TABLE discounts
    ADD COLUMN nature text NOT NULL DEFAULT 'reduction',
    ADD CONSTRAINT discounts_nature_check
        CHECK (nature IN ('reduction', 'exemption', 'scholarship'));
UPDATE discounts SET nature = 'exemption' WHERE percentage = 100;
