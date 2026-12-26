-- Migration 0060 (US-14-07) : une paie approuvée ne s'efface plus d'un geste. Un
-- cycle inverse la compense, ligne par ligne, une fois approuvé par une autre
-- personne que celle qui le demande.

-- `applied` : état final d'un cycle inverse. Ni `approved` (il n'attend aucun
-- versement) ni `paid` (personne n'a rien reçu) : tout ce qui cherche une paie
-- à verser ou versée l'ignore de lui-même.
ALTER TABLE payroll_runs
    ADD COLUMN reverses_run_id uuid,
    ADD CONSTRAINT payroll_runs_reverses_fk FOREIGN KEY (tenant_id, reverses_run_id)
        REFERENCES payroll_runs (tenant_id, id),
    DROP CONSTRAINT payroll_runs_status_check,
    ADD CONSTRAINT payroll_runs_status_check CHECK (status IN
        ('draft', 'calculated', 'approved', 'paid', 'cancelled', 'applied')),
    DROP CONSTRAINT payroll_runs_correction_check,
    ADD CONSTRAINT payroll_runs_correction_check CHECK (
        (corrects_run_id IS NULL AND reverses_run_id IS NULL) OR correction_reason IS NOT NULL),
    ADD CONSTRAINT payroll_runs_inverse_check CHECK (CASE WHEN reverses_run_id IS NULL
        THEN status <> 'applied'
        ELSE corrects_run_id IS NULL AND status IN ('calculated', 'applied', 'cancelled') END);
-- Une seule annulation en cours ou appliquée par cycle.
CREATE UNIQUE INDEX payroll_runs_inverse_unique ON payroll_runs (tenant_id, reverses_run_id)
    WHERE reverses_run_id IS NOT NULL AND status <> 'cancelled';
-- Le cycle inverse porte le mois de l'original sans l'occuper.
DROP INDEX payroll_runs_periode_unique;
CREATE UNIQUE INDEX payroll_runs_periode_unique
    ON payroll_runs (tenant_id, period_start, period_end)
    WHERE status <> 'cancelled' AND corrects_run_id IS NULL AND reverses_run_id IS NULL;

-- Montants opposés : tous positifs, ou tous négatifs. Le déclencheur ci-dessous
-- réserve les seconds aux cycles inverses.
ALTER TABLE payroll_items
    DROP CONSTRAINT payroll_items_amounts_check,
    ADD CONSTRAINT payroll_items_amounts_check CHECK (
        net_minor = gross_minor - deductions_minor - advances_minor
                    - already_settled_minor + overpaid_minor
        AND (overpaid_minor = 0 OR net_minor = 0)
        AND (least(base_salary_minor, gross_minor, deductions_minor, advances_minor,
                   employer_minor, already_settled_minor, overpaid_minor, net_minor) >= 0
             OR greatest(base_salary_minor, gross_minor, deductions_minor, advances_minor,
                         employer_minor, already_settled_minor, overpaid_minor, net_minor) <= 0));
ALTER TABLE payroll_item_details DROP CONSTRAINT payroll_item_details_amount_check;

-- Un cycle approuvé ne peut être que versé ou annulé ; versé, qu'annulé. Et il ne
-- s'annule que par un cycle inverse appliqué, même hors de l'API.
CREATE OR REPLACE FUNCTION payroll_refuser_alteration()
RETURNS trigger LANGUAGE plpgsql SET search_path = public, pg_temp AS $$
DECLARE
    v_ligne   jsonb := to_jsonb(CASE WHEN TG_OP = 'DELETE' THEN OLD ELSE NEW END);
    v_libres  text[] := ARRAY['status', 'cancel_reason', 'cancelled_by', 'cancelled_at',
                              'updated_at', 'version'];
    v_statut  text;
    v_inverse boolean;
BEGIN
    IF TG_TABLE_NAME = 'payroll_runs' THEN
        IF OLD.status = 'approved' AND NEW.status IN ('approved', 'paid') THEN
            v_libres := v_libres || ARRAY['paid_by', 'paid_at'];
        END IF;
        IF OLD.status IN ('cancelled', 'applied')
           OR (OLD.status IN ('approved', 'paid') AND (TG_OP = 'DELETE'
               OR NOT (NEW.status = 'cancelled'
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
        IF TG_TABLE_NAME IN ('payroll_items', 'payroll_run_exclusions') THEN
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

-- Somme due par un employé (avance, trop-perçu, paie annulée) rendue autrement
-- que par une retenue : en caisse, par virement. Chaque versement garde sa
-- référence ; le reste continue d'être retenu sur les paies suivantes.
CREATE TABLE employee_advance_repayments (
    id           uuid        NOT NULL,
    tenant_id    uuid        NOT NULL REFERENCES tenants (id),
    advance_id   uuid        NOT NULL,
    amount_minor bigint      NOT NULL,
    reference    text        NOT NULL,
    repaid_on    date        NOT NULL,
    recorded_by  uuid        NOT NULL REFERENCES users (id),
    recorded_at  timestamptz NOT NULL DEFAULT now(),
    PRIMARY KEY (tenant_id, id),
    CONSTRAINT employee_advance_repayments_advance_fk FOREIGN KEY (tenant_id, advance_id)
        REFERENCES employee_advances (tenant_id, id),
    CONSTRAINT employee_advance_repayments_amount_check CHECK (amount_minor > 0),
    CONSTRAINT employee_advance_repayments_reference_check
        CHECK (char_length(btrim(reference)) BETWEEN 2 AND 100)
);
CREATE INDEX employee_advance_repayments_avance_idx
    ON employee_advance_repayments (tenant_id, advance_id);
SELECT isoler_table('employee_advance_repayments', true);
CREATE INDEX employee_advances_origine_idx
    ON employee_advances (tenant_id, origin_run_id) WHERE origin_run_id IS NOT NULL;
