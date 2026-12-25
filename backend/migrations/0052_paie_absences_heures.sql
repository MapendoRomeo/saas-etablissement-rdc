-- Migration 0052 (US-14-02) : absences non payées et éléments à la quantité
-- repris par la paie du mois. Aucun taux ni nombre légal de jours n'est
-- introduit (Q28) : prix de l'unité et jours de travail sont saisis par l'école.

-- `per_unit` : prix d'une heure supplémentaire, d'une vacation, d'un jour de
-- prime. Prix, devise et unité sont exigés : sans eux, une quantité ne vaut rien.
ALTER TABLE salary_components
    ADD COLUMN unit_label text,
    DROP CONSTRAINT salary_components_value_check;
ALTER TABLE salary_components
    ADD CONSTRAINT salary_components_value_check CHECK (
        (calculation_type = 'percentage' AND unit_label IS NULL AND default_amount_minor IS NULL
            AND (default_percentage IS NULL OR default_percentage BETWEEN 0 AND 100))
        OR (calculation_type = 'fixed' AND unit_label IS NULL AND default_percentage IS NULL
            AND (default_amount_minor IS NULL
                 OR (default_amount_minor >= 0 AND currency IN ('USD', 'CDF'))))
        OR (calculation_type = 'per_unit' AND default_percentage IS NULL
            AND default_amount_minor IS NOT NULL AND default_amount_minor > 0
            AND currency IS NOT NULL AND currency IN ('USD', 'CDF')
            AND unit_label IS NOT NULL AND char_length(btrim(unit_label)) BETWEEN 1 AND 20));

-- Jours de travail du mois selon l'école : ils donnent la valeur d'un jour non
-- payé. Absents, aucune absence n'est retenue et le cycle reste bloqué.
ALTER TABLE payroll_runs
    ADD COLUMN working_days numeric(4,2),
    ADD CONSTRAINT payroll_runs_working_days_check
        CHECK (working_days IS NULL OR (working_days > 0 AND working_days <= 31));

-- `payroll_run_id` : cycle approuvé puis versé qui a repris la ligne ; elle ne
-- change plus. `unit_amount_minor` : prix payé par ce cycle, pour qu'un nouveau
-- prix au catalogue ne change pas un mois déjà payé quand un correctif le refait.
CREATE TABLE payroll_variables (
    id                uuid         NOT NULL,
    tenant_id         uuid         NOT NULL REFERENCES tenants (id),
    employee_id       uuid         NOT NULL,
    month             date         NOT NULL,
    kind              text         NOT NULL,
    component_id      uuid,
    quantity          numeric(7,2) NOT NULL,
    reason            text,
    payroll_run_id    uuid,
    unit_amount_minor bigint,
    created_by        uuid         NOT NULL REFERENCES users (id),
    created_at        timestamptz  NOT NULL DEFAULT now(),
    updated_at        timestamptz  NOT NULL DEFAULT now(),
    version           bigint       NOT NULL DEFAULT 1,
    PRIMARY KEY (tenant_id, id),
    CONSTRAINT payroll_variables_employee_fk FOREIGN KEY (tenant_id, employee_id)
        REFERENCES employees (tenant_id, id),
    CONSTRAINT payroll_variables_component_fk FOREIGN KEY (tenant_id, component_id)
        REFERENCES salary_components (tenant_id, id),
    CONSTRAINT payroll_variables_run_fk FOREIGN KEY (tenant_id, payroll_run_id)
        REFERENCES payroll_runs (tenant_id, id),
    CONSTRAINT payroll_variables_month_check CHECK (extract(day FROM month) = 1),
    CONSTRAINT payroll_variables_kind_check CHECK (
        (kind = 'absence' AND component_id IS NULL)
        OR (kind = 'quantity' AND component_id IS NOT NULL)),
    CONSTRAINT payroll_variables_quantity_check CHECK (quantity > 0),
    CONSTRAINT payroll_variables_price_check
        CHECK (unit_amount_minor IS NULL OR payroll_run_id IS NOT NULL),
    CONSTRAINT payroll_variables_reason_check
        CHECK (reason IS NULL OR char_length(btrim(reason)) BETWEEN 1 AND 300)
);
SELECT isoler_table('payroll_variables');
CREATE INDEX payroll_variables_mois_idx ON payroll_variables (tenant_id, month, employee_id);
CREATE INDEX payroll_variables_rubrique_idx
    ON payroll_variables (tenant_id, component_id) WHERE component_id IS NOT NULL;
-- Une rubrique à la quantité par employé et par mois. Une fois reprise, la ligne
-- est figée : des heures oubliées s'ajoutent sur une autre, que paie le correctif.
CREATE UNIQUE INDEX payroll_variables_quantite_unique
    ON payroll_variables (tenant_id, employee_id, month, component_id)
    WHERE kind = 'quantity' AND payroll_run_id IS NULL;

-- Même garantie que pour les lignes d'un cycle : ce qui a été payé ne se réécrit
-- pas, même hors de l'API. Un cycle annulé libère ses lignes.
CREATE FUNCTION payroll_variables_refuser_alteration()
RETURNS trigger LANGUAGE plpgsql SET search_path = public, pg_temp AS $$
BEGIN
    IF EXISTS (SELECT 1 FROM payroll_runs
                WHERE tenant_id = OLD.tenant_id AND id = OLD.payroll_run_id
                  AND status IN ('approved', 'paid')) THEN
        RAISE EXCEPTION 'une absence ou une quantité reprise par une paie approuvée est immuable'
            USING ERRCODE = 'check_violation', CONSTRAINT = 'payroll_variables_immuables';
    END IF;
    RETURN CASE WHEN TG_OP = 'DELETE' THEN OLD ELSE NEW END;
END;
$$;
CREATE TRIGGER payroll_variables_immuables BEFORE UPDATE OR DELETE ON payroll_variables
    FOR EACH ROW EXECUTE FUNCTION payroll_variables_refuser_alteration();

-- `absence` diminue le brut : ni gain ni retenue sur le brut, d'où sa propre
-- nature. `quantity` : jours d'absence, ou unités au prix de `base_amount_minor`.
ALTER TABLE payroll_item_details
    ADD COLUMN quantity numeric(7,2),
    DROP CONSTRAINT payroll_item_details_kind_check;
ALTER TABLE payroll_item_details
    ADD CONSTRAINT payroll_item_details_kind_check CHECK (kind IN
        ('base', 'absence', 'earning', 'deduction', 'advance', 'employer_contribution'));
