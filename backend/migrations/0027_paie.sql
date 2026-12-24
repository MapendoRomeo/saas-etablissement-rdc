-- Migration 0027 (E-14) : paie. Les taux légaux congolais (Q28) ne sont pas
-- tranchés par le Product Owner : aucune cotisation n'est codée en dur, les
-- rubriques et leurs taux sont saisis par l'établissement et figés au calcul.

CREATE TABLE salary_components (
    id                 uuid         NOT NULL,
    tenant_id          uuid         NOT NULL REFERENCES tenants (id),
    code               text         NOT NULL,
    name               text         NOT NULL,
    kind               text         NOT NULL,
    calculation_type   text         NOT NULL,
    base               text         NOT NULL DEFAULT 'base_salary',
    default_percentage numeric(7,4),
    default_amount_minor bigint,
    currency           text,
    sequence           integer      NOT NULL DEFAULT 1,
    active             boolean      NOT NULL DEFAULT true,
    created_at         timestamptz  NOT NULL DEFAULT now(),
    updated_at         timestamptz  NOT NULL DEFAULT now(),
    version            bigint       NOT NULL DEFAULT 1,
    PRIMARY KEY (tenant_id, id),
    CONSTRAINT salary_components_code_unique UNIQUE (tenant_id, code),
    CONSTRAINT salary_components_kind_check
        CHECK (kind IN ('earning', 'deduction', 'employer_contribution')),
    CONSTRAINT salary_components_base_check CHECK (base IN ('base_salary', 'gross')),
    CONSTRAINT salary_components_value_check CHECK (
        (calculation_type = 'percentage' AND (default_percentage IS NULL OR default_percentage BETWEEN 0 AND 100)
            AND default_amount_minor IS NULL)
        OR (calculation_type = 'fixed' AND default_percentage IS NULL
            AND (default_amount_minor IS NULL OR (default_amount_minor >= 0 AND currency IN ('USD', 'CDF')))))
);
SELECT isoler_table('salary_components');

CREATE TABLE contract_salary_components (
    id             uuid         NOT NULL,
    tenant_id      uuid         NOT NULL REFERENCES tenants (id),
    contract_id    uuid         NOT NULL,
    component_id   uuid         NOT NULL,
    percentage     numeric(7,4),
    amount_minor   bigint,
    effective_from date         NOT NULL,
    effective_to   date,
    created_at     timestamptz  NOT NULL DEFAULT now(),
    PRIMARY KEY (tenant_id, id),
    CONSTRAINT contract_salary_components_contract_fk FOREIGN KEY (tenant_id, contract_id)
        REFERENCES contracts (tenant_id, id),
    CONSTRAINT contract_salary_components_component_fk FOREIGN KEY (tenant_id, component_id)
        REFERENCES salary_components (tenant_id, id),
    CONSTRAINT contract_salary_components_dates_check
        CHECK (effective_to IS NULL OR effective_from <= effective_to),
    CONSTRAINT contract_salary_components_value_check CHECK (
        (percentage IS NULL OR percentage BETWEEN 0 AND 100)
        AND (amount_minor IS NULL OR amount_minor >= 0)),
    CONSTRAINT contract_salary_components_sans_chevauchement EXCLUDE USING gist (
        tenant_id WITH =, contract_id WITH =, component_id WITH =,
        daterange(effective_from, effective_to, '[]') WITH &&)
);
SELECT isoler_table('contract_salary_components');

CREATE TABLE employee_advances (
    id              uuid        NOT NULL,
    tenant_id       uuid        NOT NULL REFERENCES tenants (id),
    employee_id     uuid        NOT NULL,
    amount_minor    bigint      NOT NULL,
    currency        text        NOT NULL,
    remaining_minor bigint      NOT NULL,
    request_date    date        NOT NULL DEFAULT current_date,
    reason          text        NOT NULL,
    status          text        NOT NULL DEFAULT 'requested',
    requested_by    uuid        NOT NULL REFERENCES users (id),
    approved_by     uuid        REFERENCES users (id),
    approved_at     timestamptz,
    created_at      timestamptz NOT NULL DEFAULT now(),
    updated_at      timestamptz NOT NULL DEFAULT now(),
    PRIMARY KEY (tenant_id, id),
    CONSTRAINT employee_advances_employee_fk FOREIGN KEY (tenant_id, employee_id)
        REFERENCES employees (tenant_id, id),
    CONSTRAINT employee_advances_amounts_check
        CHECK (amount_minor > 0 AND remaining_minor BETWEEN 0 AND amount_minor),
    CONSTRAINT employee_advances_currency_check CHECK (currency IN ('USD', 'CDF')),
    CONSTRAINT employee_advances_status_check
        CHECK (status IN ('requested', 'approved', 'repaid', 'cancelled')),
    CONSTRAINT employee_advances_separation_check
        CHECK (approved_by IS NULL OR approved_by <> requested_by)
);
SELECT isoler_table('employee_advances');

CREATE TABLE payroll_runs (
    id                   uuid        NOT NULL,
    tenant_id            uuid        NOT NULL REFERENCES tenants (id),
    period_label         text        NOT NULL,
    period_start         date        NOT NULL,
    period_end           date        NOT NULL,
    payment_date         date,
    base_currency        text        NOT NULL,
    exchange_rate_id     uuid,
    status               text        NOT NULL DEFAULT 'draft',
    total_gross_base_minor bigint    NOT NULL DEFAULT 0,
    total_net_base_minor bigint      NOT NULL DEFAULT 0,
    corrects_run_id      uuid,
    cancel_reason        text,
    created_by           uuid        NOT NULL REFERENCES users (id),
    calculated_at        timestamptz,
    approved_by          uuid        REFERENCES users (id),
    approved_at          timestamptz,
    paid_by              uuid        REFERENCES users (id),
    paid_at              timestamptz,
    created_at           timestamptz NOT NULL DEFAULT now(),
    updated_at           timestamptz NOT NULL DEFAULT now(),
    version              bigint      NOT NULL DEFAULT 1,
    PRIMARY KEY (tenant_id, id),
    CONSTRAINT payroll_runs_rate_fk FOREIGN KEY (tenant_id, exchange_rate_id)
        REFERENCES exchange_rates (tenant_id, id),
    CONSTRAINT payroll_runs_corrects_fk FOREIGN KEY (tenant_id, corrects_run_id)
        REFERENCES payroll_runs (tenant_id, id),
    CONSTRAINT payroll_runs_dates_check CHECK (period_start <= period_end),
    CONSTRAINT payroll_runs_status_check CHECK (status IN
        ('draft', 'calculated', 'approved', 'paid', 'cancelled')),
    -- DM-INV-018 : créateur, approbateur et payeur distincts.
    CONSTRAINT payroll_runs_separation_check CHECK (
        (approved_by IS NULL OR approved_by <> created_by)
        AND (paid_by IS NULL OR paid_by <> approved_by)),
    CONSTRAINT payroll_runs_cancel_check CHECK (status <> 'cancelled' OR cancel_reason IS NOT NULL)
);
CREATE UNIQUE INDEX payroll_runs_periode_unique
    ON payroll_runs (tenant_id, period_start, period_end)
    WHERE status <> 'cancelled' AND corrects_run_id IS NULL;
SELECT isoler_table('payroll_runs');

CREATE TABLE payroll_items (
    id                 uuid        NOT NULL,
    tenant_id          uuid        NOT NULL REFERENCES tenants (id),
    payroll_run_id     uuid        NOT NULL,
    employee_id        uuid        NOT NULL,
    contract_id        uuid        NOT NULL,
    currency           text        NOT NULL,
    base_salary_minor  bigint      NOT NULL,
    gross_minor        bigint      NOT NULL,
    deductions_minor   bigint      NOT NULL,
    advances_minor     bigint      NOT NULL DEFAULT 0,
    employer_minor     bigint      NOT NULL DEFAULT 0,
    net_minor          bigint      NOT NULL,
    base_net_minor     bigint      NOT NULL,
    created_at         timestamptz NOT NULL DEFAULT now(),
    PRIMARY KEY (tenant_id, id),
    CONSTRAINT payroll_items_run_fk FOREIGN KEY (tenant_id, payroll_run_id)
        REFERENCES payroll_runs (tenant_id, id) ON DELETE CASCADE,
    CONSTRAINT payroll_items_employee_fk FOREIGN KEY (tenant_id, employee_id)
        REFERENCES employees (tenant_id, id),
    CONSTRAINT payroll_items_contract_fk FOREIGN KEY (tenant_id, contract_id)
        REFERENCES contracts (tenant_id, id),
    CONSTRAINT payroll_items_unique UNIQUE (tenant_id, payroll_run_id, employee_id),
    CONSTRAINT payroll_items_amounts_check CHECK (
        base_salary_minor >= 0 AND gross_minor >= 0 AND deductions_minor >= 0 AND advances_minor >= 0
        AND net_minor = gross_minor - deductions_minor - advances_minor AND net_minor >= 0)
);
SELECT isoler_table('payroll_items');

CREATE TABLE payroll_item_details (
    id              uuid        NOT NULL,
    tenant_id       uuid        NOT NULL REFERENCES tenants (id),
    payroll_item_id uuid        NOT NULL,
    component_id    uuid,
    advance_id      uuid,
    label           text        NOT NULL,
    kind            text        NOT NULL,
    percentage      numeric(7,4),
    amount_minor    bigint      NOT NULL,
    sequence        integer     NOT NULL DEFAULT 1,
    PRIMARY KEY (tenant_id, id),
    CONSTRAINT payroll_item_details_item_fk FOREIGN KEY (tenant_id, payroll_item_id)
        REFERENCES payroll_items (tenant_id, id) ON DELETE CASCADE,
    CONSTRAINT payroll_item_details_component_fk FOREIGN KEY (tenant_id, component_id)
        REFERENCES salary_components (tenant_id, id),
    CONSTRAINT payroll_item_details_advance_fk FOREIGN KEY (tenant_id, advance_id)
        REFERENCES employee_advances (tenant_id, id),
    CONSTRAINT payroll_item_details_kind_check
        CHECK (kind IN ('base', 'earning', 'deduction', 'advance', 'employer_contribution')),
    CONSTRAINT payroll_item_details_amount_check CHECK (amount_minor >= 0)
);
SELECT isoler_table('payroll_item_details');

-- DM-INV-017 : un cycle n'a qu'un versement.
CREATE TABLE payroll_payments (
    id                uuid        NOT NULL,
    tenant_id         uuid        NOT NULL REFERENCES tenants (id),
    payroll_run_id    uuid        NOT NULL,
    payment_method_id uuid        NOT NULL,
    reference         text        NOT NULL,
    base_amount_minor bigint      NOT NULL,
    paid_by           uuid        NOT NULL REFERENCES users (id),
    paid_at           timestamptz NOT NULL DEFAULT now(),
    PRIMARY KEY (tenant_id, id),
    CONSTRAINT payroll_payments_run_fk FOREIGN KEY (tenant_id, payroll_run_id)
        REFERENCES payroll_runs (tenant_id, id),
    CONSTRAINT payroll_payments_method_fk FOREIGN KEY (tenant_id, payment_method_id)
        REFERENCES payment_methods (tenant_id, id),
    CONSTRAINT payroll_payments_run_unique UNIQUE (tenant_id, payroll_run_id)
);
SELECT isoler_table('payroll_payments', true);

CREATE TABLE payslips (
    id              uuid        NOT NULL,
    tenant_id       uuid        NOT NULL REFERENCES tenants (id),
    payroll_item_id uuid        NOT NULL,
    number          text        NOT NULL,
    snapshot        jsonb       NOT NULL,
    checksum        text        NOT NULL,
    generated_at    timestamptz NOT NULL DEFAULT now(),
    PRIMARY KEY (tenant_id, id),
    CONSTRAINT payslips_item_fk FOREIGN KEY (tenant_id, payroll_item_id)
        REFERENCES payroll_items (tenant_id, id),
    CONSTRAINT payslips_item_unique UNIQUE (tenant_id, payroll_item_id),
    CONSTRAINT payslips_number_unique UNIQUE (tenant_id, number)
);
SELECT isoler_table('payslips', true);

-- Un cycle approuvé ou payé est immuable : ni ses lignes, ni ses totaux.
CREATE FUNCTION payroll_refuser_alteration()
RETURNS trigger LANGUAGE plpgsql SET search_path = public, pg_temp AS $$
DECLARE
    v_ligne  jsonb := to_jsonb(CASE WHEN TG_OP = 'DELETE' THEN OLD ELSE NEW END);
    v_statut text;
BEGIN
    IF TG_TABLE_NAME = 'payroll_runs' THEN
        IF OLD.status IN ('approved', 'paid', 'cancelled') AND (TG_OP = 'DELETE'
            OR NEW.status IN ('draft', 'calculated')
            OR to_jsonb(NEW) - ARRAY['status', 'paid_by', 'paid_at', 'cancel_reason', 'updated_at', 'version']
             <> to_jsonb(OLD) - ARRAY['status', 'paid_by', 'paid_at', 'cancel_reason', 'updated_at', 'version']) THEN
            RAISE EXCEPTION 'un cycle de paie approuvé est immuable'
                USING ERRCODE = 'check_violation', CONSTRAINT = 'payroll_immuable';
        END IF;
    ELSE
        IF TG_TABLE_NAME = 'payroll_items' THEN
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
CREATE TRIGGER payroll_runs_immuables BEFORE UPDATE OR DELETE ON payroll_runs
    FOR EACH ROW EXECUTE FUNCTION payroll_refuser_alteration();
CREATE TRIGGER payroll_items_immuables BEFORE INSERT OR UPDATE OR DELETE ON payroll_items
    FOR EACH ROW EXECUTE FUNCTION payroll_refuser_alteration();
CREATE TRIGGER payroll_item_details_immuables BEFORE INSERT OR UPDATE OR DELETE ON payroll_item_details
    FOR EACH ROW EXECUTE FUNCTION payroll_refuser_alteration();
