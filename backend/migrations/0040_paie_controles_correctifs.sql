-- Migration 0040 (E-14) : paie. Compléments de la migration 0027 pour le
-- contrôle du calcul, la séparation complète des tâches et les cycles
-- correctifs. Aucun taux légal n'est introduit (Q28).

-- `mandatory` : rubrique que l'établissement exige sur chaque contrat ; son
-- absence est signalée au calcul. Un gain calculé sur le brut serait circulaire.
ALTER TABLE salary_components
    ADD COLUMN mandatory boolean NOT NULL DEFAULT false,
    ADD CONSTRAINT salary_components_gain_check
        CHECK (kind <> 'earning' OR base = 'base_salary');
-- Motif d'une prime ou d'une retenue (FR-HR-007), repris sur la fiche de paie.
ALTER TABLE contract_salary_components
    ADD COLUMN reason text,
    ADD COLUMN created_by uuid REFERENCES users (id),
    ADD CONSTRAINT contract_salary_components_reason_check
        CHECK (reason IS NULL OR char_length(btrim(reason)) BETWEEN 1 AND 300);
CREATE INDEX contract_salary_components_contrat_idx
    ON contract_salary_components (tenant_id, contract_id, effective_from);

-- `installment_minor` étale la retenue ; `origin_run_id` désigne le cycle
-- correctif qui a constaté un trop-perçu.
ALTER TABLE employee_advances
    ADD COLUMN installment_minor bigint,
    ADD COLUMN cancel_reason text,
    ADD COLUMN origin_run_id uuid,
    ADD CONSTRAINT employee_advances_installment_check
        CHECK (installment_minor IS NULL OR installment_minor BETWEEN 1 AND amount_minor),
    ADD CONSTRAINT employee_advances_origin_fk FOREIGN KEY (tenant_id, origin_run_id)
        REFERENCES payroll_runs (tenant_id, id);
CREATE INDEX employee_advances_employe_idx
    ON employee_advances (tenant_id, employee_id, status);

-- `findings` : anomalies bloquantes et avertissements du dernier calcul.
-- `calculation_checksum` : comparé à l'approbation, pour refuser un calcul
-- devenu faux après un changement de contrat, de rubrique ou d'avance.
ALTER TABLE payroll_runs
    ADD COLUMN correction_reason text,
    ADD COLUMN findings jsonb NOT NULL DEFAULT '[]'::jsonb,
    ADD COLUMN calculation_checksum text,
    ADD COLUMN approval_exception_reason text,
    ADD COLUMN cancelled_by uuid REFERENCES users (id),
    ADD COLUMN cancelled_at timestamptz,
    ADD CONSTRAINT payroll_runs_correction_check
        CHECK (corrects_run_id IS NULL OR correction_reason IS NOT NULL),
    -- La contrainte 0027 laissait le créateur verser son propre cycle ;
    -- l'architecture (§ 11.4) exige trois personnes distinctes.
    ADD CONSTRAINT payroll_runs_payeur_check CHECK (paid_by IS NULL OR paid_by <> created_by);
CREATE INDEX payroll_runs_periode_idx ON payroll_runs (tenant_id, period_start DESC);
-- Un seul cycle correctif en cours par cycle d'origine.
CREATE UNIQUE INDEX payroll_runs_correctif_unique ON payroll_runs (tenant_id, corrects_run_id)
    WHERE corrects_run_id IS NOT NULL AND status IN ('draft', 'calculated', 'approved');

-- Employés écartés d'un cycle, toujours avec un motif (BR-PAY-01, BR-PAY-02).
CREATE TABLE payroll_run_exclusions (
    id             uuid        NOT NULL,
    tenant_id      uuid        NOT NULL REFERENCES tenants (id),
    payroll_run_id uuid        NOT NULL,
    employee_id    uuid        NOT NULL,
    reason         text        NOT NULL,
    excluded_by    uuid        NOT NULL REFERENCES users (id),
    created_at     timestamptz NOT NULL DEFAULT now(),
    PRIMARY KEY (tenant_id, id),
    CONSTRAINT payroll_run_exclusions_run_fk FOREIGN KEY (tenant_id, payroll_run_id)
        REFERENCES payroll_runs (tenant_id, id) ON DELETE CASCADE,
    CONSTRAINT payroll_run_exclusions_employee_fk FOREIGN KEY (tenant_id, employee_id)
        REFERENCES employees (tenant_id, id),
    CONSTRAINT payroll_run_exclusions_unique UNIQUE (tenant_id, payroll_run_id, employee_id),
    CONSTRAINT payroll_run_exclusions_reason_check
        CHECK (char_length(btrim(reason)) BETWEEN 5 AND 500)
);
SELECT isoler_table('payroll_run_exclusions');

-- Cycle correctif : `already_settled_minor` est le net avant avances déjà
-- réglé pour la même période ; `overpaid_minor`, le trop-perçu à récupérer.
ALTER TABLE payroll_items
    ADD COLUMN days_covered integer,
    ADD COLUMN days_in_period integer,
    ADD COLUMN already_settled_minor bigint NOT NULL DEFAULT 0,
    ADD COLUMN overpaid_minor bigint NOT NULL DEFAULT 0,
    DROP CONSTRAINT payroll_items_amounts_check,
    ADD CONSTRAINT payroll_items_amounts_check CHECK (
        base_salary_minor >= 0 AND gross_minor >= 0 AND deductions_minor >= 0
        AND advances_minor >= 0 AND employer_minor >= 0
        AND already_settled_minor >= 0 AND overpaid_minor >= 0
        AND net_minor = gross_minor - deductions_minor - advances_minor
                        - already_settled_minor + overpaid_minor
        AND net_minor >= 0 AND (overpaid_minor = 0 OR net_minor = 0));
CREATE INDEX payroll_items_employe_idx ON payroll_items (tenant_id, employee_id);

-- Assiette et justification de chaque ligne (US-14-06 : rubriques, bases, montants).
ALTER TABLE payroll_item_details
    ADD COLUMN base_amount_minor bigint,
    ADD COLUMN note text;
CREATE INDEX payroll_item_details_ligne_idx
    ON payroll_item_details (tenant_id, payroll_item_id, sequence);
CREATE INDEX payroll_item_details_avance_idx
    ON payroll_item_details (tenant_id, advance_id) WHERE advance_id IS NOT NULL;

-- Date réelle et pièce justificative du versement (FR-PAY-004).
ALTER TABLE payroll_payments
    ADD COLUMN payment_date date NOT NULL DEFAULT current_date,
    ADD COLUMN document_id uuid,
    ADD CONSTRAINT payroll_payments_document_fk FOREIGN KEY (tenant_id, document_id)
        REFERENCES documents (tenant_id, id);

-- Un cycle approuvé ne peut plus être que versé ou annulé ; versé ou annulé, il
-- ne change plus du tout. Ses lignes et ses exclusions suivent la même règle.
CREATE OR REPLACE FUNCTION payroll_refuser_alteration()
RETURNS trigger LANGUAGE plpgsql SET search_path = public, pg_temp AS $$
DECLARE
    v_ligne  jsonb := to_jsonb(CASE WHEN TG_OP = 'DELETE' THEN OLD ELSE NEW END);
    v_libres text[] := ARRAY['status', 'paid_by', 'paid_at', 'cancel_reason', 'cancelled_by',
                             'cancelled_at', 'updated_at', 'version'];
    v_statut text;
BEGIN
    IF TG_TABLE_NAME = 'payroll_runs' THEN
        IF OLD.status IN ('paid', 'cancelled')
           OR (OLD.status = 'approved' AND (TG_OP = 'DELETE'
               OR NEW.status NOT IN ('approved', 'paid', 'cancelled')
               OR to_jsonb(NEW) - v_libres <> to_jsonb(OLD) - v_libres)) THEN
            RAISE EXCEPTION 'un cycle de paie approuvé est immuable'
                USING ERRCODE = 'check_violation', CONSTRAINT = 'payroll_immuable';
        END IF;
    ELSE
        IF TG_TABLE_NAME IN ('payroll_items', 'payroll_run_exclusions') THEN
            SELECT status INTO v_statut FROM payroll_runs
             WHERE tenant_id = (v_ligne ->> 'tenant_id')::uuid
               AND id = (v_ligne ->> 'payroll_run_id')::uuid;
        ELSE
            SELECT r.status INTO v_statut FROM payroll_items i
              JOIN payroll_runs r ON r.tenant_id = i.tenant_id AND r.id = i.payroll_run_id
             WHERE i.tenant_id = (v_ligne ->> 'tenant_id')::uuid
               AND i.id = (v_ligne ->> 'payroll_item_id')::uuid;
        END IF;
        IF v_statut IN ('approved', 'paid', 'cancelled') THEN
            RAISE EXCEPTION 'un cycle de paie approuvé est immuable'
                USING ERRCODE = 'check_violation', CONSTRAINT = 'payroll_immuable';
        END IF;
    END IF;
    RETURN CASE WHEN TG_OP = 'DELETE' THEN OLD ELSE NEW END;
END;
$$;
CREATE TRIGGER payroll_run_exclusions_immuables
    BEFORE INSERT OR UPDATE OR DELETE ON payroll_run_exclusions
    FOR EACH ROW EXECUTE FUNCTION payroll_refuser_alteration();
