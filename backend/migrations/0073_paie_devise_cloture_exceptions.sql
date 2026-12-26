-- Migration 0073 (FR-PAY-004, FR-PAY-008, FR-HR-008, BR-PAY-02, BR-PAY-05) : devise
-- réellement versée, clôture d'une paie, versement exceptionnel à une personne sans
-- contrat, et dérogation d'une école qui n'a pas trois personnes pour la paie.

-- Un salaire en dollars se verse souvent en francs. Ces colonnes ne sont remplies que
-- si la devise remise n'est pas celle du contrat ; vides, le net est parti tel quel.
-- L'équivalent est le net de la fiche : il ne se recopie pas.
ALTER TABLE payslip_payments
    ADD COLUMN currency         text,
    ADD COLUMN amount_minor     bigint,
    ADD COLUMN exchange_rate_id uuid,
    ADD COLUMN rounding_minor   bigint,
    ADD COLUMN exception_reason text,
    ADD CONSTRAINT payslip_payments_rate_fk FOREIGN KEY (tenant_id, exchange_rate_id)
        REFERENCES exchange_rates (tenant_id, id),
    ADD CONSTRAINT payslip_payments_currency_check CHECK (
        num_nonnulls(currency, amount_minor, exchange_rate_id, rounding_minor) IN (0, 4)
        AND currency IN ('USD', 'CDF') AND amount_minor >= 0 AND rounding_minor >= 0),
    ADD CONSTRAINT payslip_payments_exception_check
        CHECK (char_length(btrim(exception_reason)) BETWEEN 10 AND 500);
COMMENT ON COLUMN payslip_payments.rounding_minor IS
    'Ajouté au montant converti pour atteindre un billet qui existe, dans la devise remise : '
    'toujours en faveur de l''employé.';

-- Une paie versée se clôture une fois. `status` reste `paid` : tout ce qui cherche une
-- paie versée (rapports, correctif, révision de salaire) la trouve toujours.
ALTER TABLE payroll_runs
    ADD COLUMN closed_by                uuid REFERENCES users (id),
    ADD COLUMN closed_at                timestamptz,
    ADD COLUMN payment_exception_reason text,
    ADD CONSTRAINT payroll_runs_closed_check CHECK (
        num_nonnulls(closed_by, closed_at) IN (0, 2)
        AND (closed_at IS NULL OR status IN ('paid', 'cancelled'))),
    ADD CONSTRAINT payroll_runs_payment_exception_check
        CHECK (char_length(btrim(payment_exception_reason)) BETWEEN 10 AND 500),
    -- L'auteur ne verse sa propre paie qu'avec un motif ; il ne l'approuve jamais
    -- (`payroll_runs_separation_check`).
    DROP CONSTRAINT payroll_runs_payeur_check,
    ADD CONSTRAINT payroll_runs_payeur_check CHECK (
        paid_by IS NULL OR paid_by <> created_by OR payment_exception_reason IS NOT NULL);

-- Somme versée à une personne sans contrat ce mois-là, toujours avec un motif.
CREATE TABLE payroll_run_inclusions (
    id             uuid        NOT NULL,
    tenant_id      uuid        NOT NULL REFERENCES tenants (id),
    payroll_run_id uuid        NOT NULL,
    employee_id    uuid        NOT NULL,
    amount_minor   bigint      NOT NULL,
    currency       text        NOT NULL,
    reason         text        NOT NULL,
    document_id    uuid,
    included_by    uuid        NOT NULL REFERENCES users (id),
    created_at     timestamptz NOT NULL DEFAULT now(),
    PRIMARY KEY (tenant_id, id),
    CONSTRAINT payroll_run_inclusions_run_fk FOREIGN KEY (tenant_id, payroll_run_id)
        REFERENCES payroll_runs (tenant_id, id) ON DELETE CASCADE,
    CONSTRAINT payroll_run_inclusions_employee_fk FOREIGN KEY (tenant_id, employee_id)
        REFERENCES employees (tenant_id, id),
    CONSTRAINT payroll_run_inclusions_document_fk FOREIGN KEY (tenant_id, document_id)
        REFERENCES documents (tenant_id, id),
    CONSTRAINT payroll_run_inclusions_unique UNIQUE (tenant_id, payroll_run_id, employee_id),
    CONSTRAINT payroll_run_inclusions_amount_check
        CHECK (amount_minor > 0 AND currency IN ('USD', 'CDF')),
    CONSTRAINT payroll_run_inclusions_reason_check
        CHECK (char_length(btrim(reason)) BETWEEN 5 AND 300)
);
SELECT isoler_table('payroll_run_inclusions');
-- Sans contrat, la ligne de paie n'en cite aucun.
ALTER TABLE payroll_items ALTER COLUMN contract_id DROP NOT NULL;

-- Reprend la version de 0060, et y ajoute la clôture, le motif du payeur et les
-- versements exceptionnels, figés comme les employés écartés.
CREATE OR REPLACE FUNCTION payroll_refuser_alteration()
RETURNS trigger LANGUAGE plpgsql SET search_path = public, pg_temp AS $$
DECLARE
    v_ligne   jsonb := to_jsonb(CASE WHEN TG_OP = 'DELETE' THEN OLD ELSE NEW END);
    v_libres  text[] := ARRAY['status', 'cancel_reason', 'cancelled_by', 'cancelled_at',
                              'updated_at', 'version'];
    v_statut  text;
    v_inverse boolean;
    v_cloture boolean := false;
BEGIN
    IF TG_TABLE_NAME = 'payroll_runs' THEN
        IF OLD.status = 'approved' AND NEW.status IN ('approved', 'paid') THEN
            v_libres := v_libres || ARRAY['paid_by', 'paid_at', 'payment_exception_reason'];
        ELSIF TG_OP = 'UPDATE' AND OLD.status = 'paid' AND NEW.status = 'paid' THEN
            -- Rien ne rouvre une paie clôturée, et un salaire resté dû empêche de clôturer.
            v_cloture := OLD.closed_at IS NULL AND NEW.closed_at IS NOT NULL
                AND NOT EXISTS (SELECT 1 FROM payslips_due p
                                 WHERE p.tenant_id = OLD.tenant_id AND p.payroll_run_id = OLD.id);
            v_libres := ARRAY['closed_by', 'closed_at', 'updated_at', 'version'];
        END IF;
        IF OLD.status IN ('cancelled', 'applied')
           OR (OLD.status IN ('approved', 'paid') AND (TG_OP = 'DELETE'
               OR NOT (NEW.status = 'cancelled' OR v_cloture
                       OR (OLD.status = 'approved' AND NEW.status IN ('approved', 'paid')))
               OR to_jsonb(NEW) - v_libres <> to_jsonb(OLD) - v_libres
               OR (NEW.status = 'cancelled' AND NOT EXISTS (
                       SELECT 1 FROM payroll_runs x
                        WHERE x.tenant_id = OLD.tenant_id AND x.reverses_run_id = OLD.id
                          AND x.status = 'applied')))) THEN
            RAISE EXCEPTION 'un cycle de paie approuvé est immuable'
                USING ERRCODE = 'check_violation', CONSTRAINT = 'payroll_immuable';
        END IF;
    ELSE
        IF TG_TABLE_NAME IN ('payroll_items', 'payroll_run_exclusions',
                             'payroll_run_inclusions') THEN
            SELECT status, reverses_run_id IS NOT NULL INTO v_statut, v_inverse FROM payroll_runs
             WHERE tenant_id = (v_ligne ->> 'tenant_id')::uuid
               AND id = (v_ligne ->> 'payroll_run_id')::uuid;
        ELSE
            SELECT r.status, r.reverses_run_id IS NOT NULL INTO v_statut, v_inverse
              FROM payroll_items i
              JOIN payroll_runs r ON r.tenant_id = i.tenant_id AND r.id = i.payroll_run_id
             WHERE i.tenant_id = (v_ligne ->> 'tenant_id')::uuid
               AND i.id = (v_ligne ->> 'payroll_item_id')::uuid;
        END IF;
        IF v_statut IN ('approved', 'paid', 'cancelled', 'applied') THEN
            RAISE EXCEPTION 'un cycle de paie approuvé est immuable'
                USING ERRCODE = 'check_violation', CONSTRAINT = 'payroll_immuable';
        END IF;
        IF NOT v_inverse AND EXISTS (SELECT 1 FROM jsonb_each_text(v_ligne) AS c(cle, valeur)
                                      WHERE c.cle LIKE '%\_minor' AND c.valeur LIKE '-%') THEN
            RAISE EXCEPTION 'seul un cycle inverse porte des montants négatifs'
                USING ERRCODE = 'check_violation', CONSTRAINT = 'payroll_montant_negatif';
        END IF;
    END IF;
    RETURN CASE WHEN TG_OP = 'DELETE' THEN OLD ELSE NEW END;
END;
$$;
CREATE TRIGGER payroll_run_inclusions_immuables
    BEFORE INSERT OR UPDATE OR DELETE ON payroll_run_inclusions
    FOR EACH ROW EXECUTE FUNCTION payroll_refuser_alteration();

-- Une fois la paie clôturée, plus aucun versement ni échec, même hors de l'API.
CREATE FUNCTION payslip_payments_refuser_cycle_clos()
RETURNS trigger LANGUAGE plpgsql SET search_path = public, pg_temp AS $$
BEGIN
    IF EXISTS (SELECT 1 FROM payslips f
                 JOIN payroll_items i ON i.tenant_id = f.tenant_id AND i.id = f.payroll_item_id
                 JOIN payroll_runs r ON r.tenant_id = i.tenant_id AND r.id = i.payroll_run_id
                WHERE f.tenant_id = NEW.tenant_id AND f.id = NEW.payslip_id
                  AND r.closed_at IS NOT NULL) THEN
        RAISE EXCEPTION 'une paie clôturée ne reçoit plus ni versement ni échec'
            USING ERRCODE = 'check_violation', CONSTRAINT = 'payroll_cloture';
    END IF;
    RETURN NEW;
END;
$$;
CREATE TRIGGER payslip_payments_cycle_clos BEFORE INSERT OR UPDATE ON payslip_payments
    FOR EACH ROW EXECUTE FUNCTION payslip_payments_refuser_cycle_clos();
