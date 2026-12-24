-- Migration 0026 (E-13) : finances scolaires. Montants en unité mineure
-- (`bigint`), jamais de flottant ; aucune écriture validée n'est supprimée
-- (DM-INV-023) ; chaque écriture fige son taux et son équivalent (§ 9 du modèle).

CREATE TABLE exchange_rates (
    id            uuid          NOT NULL,
    tenant_id     uuid          NOT NULL REFERENCES tenants (id),
    from_currency text          NOT NULL,
    to_currency   text          NOT NULL,
    rate          numeric(18,8) NOT NULL,
    effective_at  timestamptz   NOT NULL,
    source        text          NOT NULL,
    status        text          NOT NULL DEFAULT 'draft',
    entered_by    uuid          NOT NULL REFERENCES users (id),
    validated_by  uuid          REFERENCES users (id),
    validated_at  timestamptz,
    used_at       timestamptz,
    created_at    timestamptz   NOT NULL DEFAULT now(),
    PRIMARY KEY (tenant_id, id),
    CONSTRAINT exchange_rates_pair_check CHECK (
        from_currency IN ('USD', 'CDF') AND to_currency IN ('USD', 'CDF')
        AND from_currency <> to_currency),
    CONSTRAINT exchange_rates_rate_check CHECK (rate > 0),
    CONSTRAINT exchange_rates_status_check CHECK (status IN ('draft', 'validated', 'locked')),
    CONSTRAINT exchange_rates_validation_check
        CHECK (status = 'draft' OR (validated_by IS NOT NULL AND validated_at IS NOT NULL)),
    CONSTRAINT exchange_rates_effective_unique
        UNIQUE (tenant_id, from_currency, to_currency, effective_at)
);
SELECT isoler_table('exchange_rates');

-- DM-INV-016 : un taux validé ne change plus ; utilisé, il est verrouillé.
CREATE FUNCTION exchange_rates_refuser_alteration()
RETURNS trigger LANGUAGE plpgsql SET search_path = public, pg_temp AS $$
BEGIN
    IF OLD.status <> 'draft' AND (TG_OP = 'DELETE'
        OR to_jsonb(NEW) - ARRAY['status', 'used_at'] <> to_jsonb(OLD) - ARRAY['status', 'used_at']
        OR (OLD.status = 'locked' AND NEW.status <> 'locked')
        OR NEW.status = 'draft') THEN
        RAISE EXCEPTION 'un taux validé est immuable'
            USING ERRCODE = 'check_violation', CONSTRAINT = 'exchange_rates_immuable';
    END IF;
    RETURN CASE WHEN TG_OP = 'DELETE' THEN OLD ELSE NEW END;
END;
$$;
CREATE TRIGGER exchange_rates_immuables BEFORE UPDATE OR DELETE ON exchange_rates
    FOR EACH ROW EXECUTE FUNCTION exchange_rates_refuser_alteration();

CREATE TABLE fees (
    id               uuid        NOT NULL,
    tenant_id        uuid        NOT NULL REFERENCES tenants (id),
    academic_year_id uuid        NOT NULL,
    code             text        NOT NULL,
    name             text        NOT NULL,
    fee_type         text        NOT NULL,
    amount_minor     bigint      NOT NULL,
    currency         text        NOT NULL,
    mandatory        boolean     NOT NULL DEFAULT true,
    active           boolean     NOT NULL DEFAULT true,
    created_at       timestamptz NOT NULL DEFAULT now(),
    updated_at       timestamptz NOT NULL DEFAULT now(),
    version          bigint      NOT NULL DEFAULT 1,
    PRIMARY KEY (tenant_id, id),
    CONSTRAINT fees_year_fk FOREIGN KEY (tenant_id, academic_year_id)
        REFERENCES academic_years (tenant_id, id),
    CONSTRAINT fees_code_unique UNIQUE (tenant_id, academic_year_id, code),
    CONSTRAINT fees_amount_check CHECK (amount_minor >= 0),
    CONSTRAINT fees_currency_check CHECK (currency IN ('USD', 'CDF')),
    CONSTRAINT fees_type_check CHECK (fee_type IN
        ('tuition', 'registration', 'exam', 'transport', 'uniform', 'canteen', 'activity', 'other'))
);
SELECT isoler_table('fees');

-- Aucune ligne = frais applicable à tout l'établissement ; sinon un élève est
-- concerné dès qu'une ligne correspond à tous ses critères renseignés.
CREATE TABLE fee_applicabilities (
    id                  uuid        NOT NULL,
    tenant_id           uuid        NOT NULL REFERENCES tenants (id),
    fee_id              uuid        NOT NULL,
    grade_id            uuid,
    section_id          uuid,
    student_category_id uuid,
    campus_id           uuid,
    created_at          timestamptz NOT NULL DEFAULT now(),
    PRIMARY KEY (tenant_id, id),
    CONSTRAINT fee_applicabilities_fee_fk FOREIGN KEY (tenant_id, fee_id)
        REFERENCES fees (tenant_id, id) ON DELETE CASCADE,
    CONSTRAINT fee_applicabilities_grade_fk FOREIGN KEY (tenant_id, grade_id)
        REFERENCES grades (tenant_id, id),
    CONSTRAINT fee_applicabilities_section_fk FOREIGN KEY (tenant_id, section_id)
        REFERENCES sections (tenant_id, id),
    CONSTRAINT fee_applicabilities_category_fk FOREIGN KEY (tenant_id, student_category_id)
        REFERENCES student_categories (tenant_id, id),
    CONSTRAINT fee_applicabilities_campus_fk FOREIGN KEY (tenant_id, campus_id)
        REFERENCES campuses (tenant_id, id),
    CONSTRAINT fee_applicabilities_unique UNIQUE NULLS NOT DISTINCT
        (tenant_id, fee_id, grade_id, section_id, student_category_id, campus_id),
    CONSTRAINT fee_applicabilities_criteria_check CHECK (
        num_nonnulls(grade_id, section_id, student_category_id, campus_id) >= 1)
);
SELECT isoler_table('fee_applicabilities');

CREATE TABLE fee_installments (
    id           uuid        NOT NULL,
    tenant_id    uuid        NOT NULL REFERENCES tenants (id),
    fee_id       uuid        NOT NULL,
    sequence     integer     NOT NULL,
    label        text        NOT NULL,
    due_date     date        NOT NULL,
    amount_minor bigint      NOT NULL,
    created_at   timestamptz NOT NULL DEFAULT now(),
    PRIMARY KEY (tenant_id, id),
    CONSTRAINT fee_installments_fee_fk FOREIGN KEY (tenant_id, fee_id)
        REFERENCES fees (tenant_id, id) ON DELETE CASCADE,
    CONSTRAINT fee_installments_unique UNIQUE (tenant_id, fee_id, sequence),
    CONSTRAINT fee_installments_amount_check CHECK (amount_minor > 0)
);
SELECT isoler_table('fee_installments');

CREATE TABLE payment_methods (
    id                 uuid        NOT NULL,
    tenant_id          uuid        NOT NULL REFERENCES tenants (id),
    code               text        NOT NULL,
    name               text        NOT NULL,
    kind               text        NOT NULL,
    requires_reference boolean     NOT NULL DEFAULT false,
    active             boolean     NOT NULL DEFAULT true,
    created_at         timestamptz NOT NULL DEFAULT now(),
    updated_at         timestamptz NOT NULL DEFAULT now(),
    version            bigint      NOT NULL DEFAULT 1,
    PRIMARY KEY (tenant_id, id),
    CONSTRAINT payment_methods_code_unique UNIQUE (tenant_id, code),
    CONSTRAINT payment_methods_kind_check
        CHECK (kind IN ('cash', 'transfer', 'mobile_money', 'card', 'other'))
);
SELECT isoler_table('payment_methods');

CREATE TABLE cash_registers (
    id         uuid        NOT NULL,
    tenant_id  uuid        NOT NULL REFERENCES tenants (id),
    campus_id  uuid,
    code       text        NOT NULL,
    name       text        NOT NULL,
    currency   text        NOT NULL,
    active     boolean     NOT NULL DEFAULT true,
    created_at timestamptz NOT NULL DEFAULT now(),
    updated_at timestamptz NOT NULL DEFAULT now(),
    version    bigint      NOT NULL DEFAULT 1,
    PRIMARY KEY (tenant_id, id),
    CONSTRAINT cash_registers_campus_fk FOREIGN KEY (tenant_id, campus_id)
        REFERENCES campuses (tenant_id, id),
    CONSTRAINT cash_registers_code_unique UNIQUE (tenant_id, code),
    CONSTRAINT cash_registers_currency_check CHECK (currency IN ('USD', 'CDF'))
);
SELECT isoler_table('cash_registers');

CREATE TABLE cash_sessions (
    id                     uuid        NOT NULL,
    tenant_id              uuid        NOT NULL REFERENCES tenants (id),
    cash_register_id       uuid        NOT NULL,
    cashier_user_id        uuid        NOT NULL REFERENCES users (id),
    opened_at              timestamptz NOT NULL DEFAULT now(),
    closed_at              timestamptz,
    closed_by              uuid        REFERENCES users (id),
    opening_balance_minor  bigint      NOT NULL,
    expected_balance_minor bigint,
    closing_balance_minor  bigint,
    difference_minor       bigint,
    status                 text        NOT NULL DEFAULT 'open',
    notes                  text,
    PRIMARY KEY (tenant_id, id),
    CONSTRAINT cash_sessions_register_fk FOREIGN KEY (tenant_id, cash_register_id)
        REFERENCES cash_registers (tenant_id, id),
    CONSTRAINT cash_sessions_opening_check CHECK (opening_balance_minor >= 0),
    CONSTRAINT cash_sessions_status_check CHECK (status IN ('open', 'closed')),
    CONSTRAINT cash_sessions_closing_check CHECK (status = 'open' OR (
        closed_at IS NOT NULL AND closed_by IS NOT NULL AND closing_balance_minor IS NOT NULL
        AND expected_balance_minor IS NOT NULL
        AND difference_minor = closing_balance_minor - expected_balance_minor)),
    -- Un écart de caisse est toujours expliqué.
    CONSTRAINT cash_sessions_difference_check
        CHECK (coalesce(difference_minor, 0) = 0 OR char_length(btrim(coalesce(notes, ''))) >= 5)
);
CREATE UNIQUE INDEX cash_sessions_ouverte_unique
    ON cash_sessions (tenant_id, cash_register_id) WHERE status = 'open';
SELECT isoler_table('cash_sessions');

CREATE TABLE discounts (
    id               uuid         NOT NULL,
    tenant_id        uuid         NOT NULL REFERENCES tenants (id),
    student_id       uuid         NOT NULL,
    academic_year_id uuid         NOT NULL,
    fee_id           uuid,
    discount_type    text         NOT NULL,
    percentage       numeric(5,2),
    amount_minor     bigint,
    currency         text,
    reason           text         NOT NULL,
    status           text         NOT NULL DEFAULT 'pending',
    requested_by     uuid         NOT NULL REFERENCES users (id),
    decided_by       uuid         REFERENCES users (id),
    decided_at       timestamptz,
    created_at       timestamptz  NOT NULL DEFAULT now(),
    updated_at       timestamptz  NOT NULL DEFAULT now(),
    PRIMARY KEY (tenant_id, id),
    CONSTRAINT discounts_student_fk FOREIGN KEY (tenant_id, student_id)
        REFERENCES students (tenant_id, id),
    CONSTRAINT discounts_year_fk FOREIGN KEY (tenant_id, academic_year_id)
        REFERENCES academic_years (tenant_id, id),
    CONSTRAINT discounts_fee_fk FOREIGN KEY (tenant_id, fee_id) REFERENCES fees (tenant_id, id),
    CONSTRAINT discounts_value_check CHECK (
        (discount_type = 'percentage' AND percentage > 0 AND percentage <= 100
            AND amount_minor IS NULL AND currency IS NULL)
        OR (discount_type = 'fixed' AND amount_minor > 0 AND currency IN ('USD', 'CDF')
            AND percentage IS NULL)),
    CONSTRAINT discounts_status_check CHECK (status IN ('pending', 'approved', 'rejected'))
);
SELECT isoler_table('discounts');

CREATE TABLE invoices (
    id               uuid        NOT NULL,
    tenant_id        uuid        NOT NULL REFERENCES tenants (id),
    academic_year_id uuid        NOT NULL,
    student_id       uuid        NOT NULL,
    enrollment_id    uuid        NOT NULL,
    number           text,
    issue_date       date,
    due_date         date,
    currency         text        NOT NULL,
    subtotal_minor   bigint      NOT NULL DEFAULT 0,
    discount_minor   bigint      NOT NULL DEFAULT 0,
    total_minor      bigint      NOT NULL DEFAULT 0,
    paid_minor       bigint      NOT NULL DEFAULT 0,
    balance_minor    bigint      GENERATED ALWAYS AS (total_minor - paid_minor) STORED,
    status           text        NOT NULL DEFAULT 'draft',
    issued_by        uuid        REFERENCES users (id),
    void_reason      text,
    voided_by        uuid        REFERENCES users (id),
    voided_at        timestamptz,
    created_by       uuid        NOT NULL REFERENCES users (id),
    created_at       timestamptz NOT NULL DEFAULT now(),
    updated_at       timestamptz NOT NULL DEFAULT now(),
    version          bigint      NOT NULL DEFAULT 1,
    PRIMARY KEY (tenant_id, id),
    CONSTRAINT invoices_year_fk FOREIGN KEY (tenant_id, academic_year_id)
        REFERENCES academic_years (tenant_id, id),
    CONSTRAINT invoices_student_fk FOREIGN KEY (tenant_id, student_id)
        REFERENCES students (tenant_id, id),
    CONSTRAINT invoices_enrollment_fk FOREIGN KEY (tenant_id, enrollment_id)
        REFERENCES enrollments (tenant_id, id),
    CONSTRAINT invoices_number_unique UNIQUE (tenant_id, number),
    CONSTRAINT invoices_currency_check CHECK (currency IN ('USD', 'CDF')),
    CONSTRAINT invoices_amounts_check CHECK (
        subtotal_minor >= 0 AND discount_minor >= 0 AND discount_minor <= subtotal_minor
        AND total_minor = subtotal_minor - discount_minor
        AND paid_minor >= 0 AND paid_minor <= total_minor),
    CONSTRAINT invoices_status_check
        CHECK (status IN ('draft', 'issued', 'partially_paid', 'paid', 'void')),
    CONSTRAINT invoices_issue_check CHECK (status IN ('draft', 'void')
        OR (number IS NOT NULL AND issue_date IS NOT NULL AND due_date IS NOT NULL)),
    CONSTRAINT invoices_void_check
        CHECK (status <> 'void' OR (void_reason IS NOT NULL AND voided_by IS NOT NULL AND paid_minor = 0))
);
COMMENT ON COLUMN invoices.status IS
    'Le retard n''est pas un statut stocké : il se lit (due_date < aujourd''hui et solde > 0).';
CREATE INDEX invoices_eleve_idx ON invoices (tenant_id, student_id, academic_year_id);
CREATE INDEX invoices_impayes_idx ON invoices (tenant_id, due_date)
    WHERE status IN ('issued', 'partially_paid');
SELECT isoler_table('invoices');

CREATE TABLE invoice_lines (
    id                uuid        NOT NULL,
    tenant_id         uuid        NOT NULL REFERENCES tenants (id),
    invoice_id        uuid        NOT NULL,
    fee_id            uuid,
    description       text        NOT NULL,
    quantity          integer     NOT NULL DEFAULT 1,
    unit_amount_minor bigint      NOT NULL,
    discount_minor    bigint      NOT NULL DEFAULT 0,
    total_minor       bigint      NOT NULL,
    created_at        timestamptz NOT NULL DEFAULT now(),
    PRIMARY KEY (tenant_id, id),
    CONSTRAINT invoice_lines_invoice_fk FOREIGN KEY (tenant_id, invoice_id)
        REFERENCES invoices (tenant_id, id) ON DELETE CASCADE,
    CONSTRAINT invoice_lines_fee_fk FOREIGN KEY (tenant_id, fee_id) REFERENCES fees (tenant_id, id),
    CONSTRAINT invoice_lines_amounts_check CHECK (
        quantity > 0 AND unit_amount_minor >= 0 AND discount_minor >= 0
        AND total_minor = quantity * unit_amount_minor - discount_minor AND total_minor >= 0)
);
CREATE INDEX invoice_lines_facture_idx ON invoice_lines (tenant_id, invoice_id);
SELECT isoler_table('invoice_lines');

CREATE TABLE invoice_installments (
    id           uuid        NOT NULL,
    tenant_id    uuid        NOT NULL REFERENCES tenants (id),
    invoice_id   uuid        NOT NULL,
    sequence     integer     NOT NULL,
    label        text        NOT NULL,
    due_date     date        NOT NULL,
    amount_minor bigint      NOT NULL,
    paid_minor   bigint      NOT NULL DEFAULT 0,
    created_at   timestamptz NOT NULL DEFAULT now(),
    PRIMARY KEY (tenant_id, id),
    CONSTRAINT invoice_installments_invoice_fk FOREIGN KEY (tenant_id, invoice_id)
        REFERENCES invoices (tenant_id, id) ON DELETE CASCADE,
    CONSTRAINT invoice_installments_unique UNIQUE (tenant_id, invoice_id, sequence),
    CONSTRAINT invoice_installments_amounts_check
        CHECK (amount_minor > 0 AND paid_minor BETWEEN 0 AND amount_minor)
);
SELECT isoler_table('invoice_installments');

-- Facture émise immuable : seuls l'encaissement et l'annulation la modifient.
CREATE FUNCTION invoices_refuser_alteration()
RETURNS trigger LANGUAGE plpgsql SET search_path = public, pg_temp AS $$
DECLARE
    libres text[] := ARRAY['status', 'paid_minor', 'balance_minor', 'void_reason', 'voided_by',
                           'voided_at', 'updated_at', 'version'];
BEGIN
    IF OLD.status <> 'draft' AND (TG_OP = 'DELETE' OR NEW.status = 'draft' OR OLD.status = 'void'
        OR to_jsonb(NEW) - libres <> to_jsonb(OLD) - libres) THEN
        RAISE EXCEPTION 'une facture émise est immuable'
            USING ERRCODE = 'check_violation', CONSTRAINT = 'invoices_immuable';
    END IF;
    RETURN CASE WHEN TG_OP = 'DELETE' THEN OLD ELSE NEW END;
END;
$$;
CREATE TRIGGER invoices_immuables BEFORE UPDATE OR DELETE ON invoices
    FOR EACH ROW EXECUTE FUNCTION invoices_refuser_alteration();

CREATE FUNCTION invoice_details_refuser_alteration()
RETURNS trigger LANGUAGE plpgsql SET search_path = public, pg_temp AS $$
DECLARE
    v_ligne  jsonb := to_jsonb(CASE WHEN TG_OP = 'DELETE' THEN OLD ELSE NEW END);
    v_statut text;
BEGIN
    SELECT status INTO v_statut FROM invoices
     WHERE tenant_id = (v_ligne ->> 'tenant_id')::uuid AND id = (v_ligne ->> 'invoice_id')::uuid;
    IF v_statut IS NOT NULL AND v_statut <> 'draft' AND NOT (
        TG_OP = 'UPDATE' AND to_jsonb(NEW) - 'paid_minor' = to_jsonb(OLD) - 'paid_minor') THEN
        RAISE EXCEPTION 'une facture émise est immuable'
            USING ERRCODE = 'check_violation', CONSTRAINT = 'invoices_immuable';
    END IF;
    RETURN CASE WHEN TG_OP = 'DELETE' THEN OLD ELSE NEW END;
END;
$$;
CREATE TRIGGER invoice_lines_immuables BEFORE INSERT OR UPDATE OR DELETE ON invoice_lines
    FOR EACH ROW EXECUTE FUNCTION invoice_details_refuser_alteration();
CREATE TRIGGER invoice_installments_immuables BEFORE INSERT OR UPDATE OR DELETE ON invoice_installments
    FOR EACH ROW EXECUTE FUNCTION invoice_details_refuser_alteration();

CREATE TABLE payments (
    id                uuid        NOT NULL,
    tenant_id         uuid        NOT NULL REFERENCES tenants (id),
    academic_year_id  uuid        NOT NULL,
    number            text        NOT NULL,
    student_id        uuid        NOT NULL,
    payer_name        text        NOT NULL,
    amount_minor      bigint      NOT NULL,
    currency          text        NOT NULL,
    payment_method_id uuid        NOT NULL,
    cash_register_id  uuid,
    cash_session_id   uuid,
    reference         text,
    paid_at           timestamptz NOT NULL DEFAULT now(),
    exchange_rate_id  uuid,
    base_currency     text        NOT NULL,
    base_amount_minor bigint      NOT NULL,
    status            text        NOT NULL DEFAULT 'validated',
    reversed_at       timestamptz,
    reversed_by       uuid        REFERENCES users (id),
    reversal_reason   text,
    cashier_user_id   uuid        NOT NULL REFERENCES users (id),
    created_at        timestamptz NOT NULL DEFAULT now(),
    PRIMARY KEY (tenant_id, id),
    CONSTRAINT payments_year_fk FOREIGN KEY (tenant_id, academic_year_id)
        REFERENCES academic_years (tenant_id, id),
    CONSTRAINT payments_student_fk FOREIGN KEY (tenant_id, student_id)
        REFERENCES students (tenant_id, id),
    CONSTRAINT payments_method_fk FOREIGN KEY (tenant_id, payment_method_id)
        REFERENCES payment_methods (tenant_id, id),
    CONSTRAINT payments_register_fk FOREIGN KEY (tenant_id, cash_register_id)
        REFERENCES cash_registers (tenant_id, id),
    CONSTRAINT payments_session_fk FOREIGN KEY (tenant_id, cash_session_id)
        REFERENCES cash_sessions (tenant_id, id),
    CONSTRAINT payments_rate_fk FOREIGN KEY (tenant_id, exchange_rate_id)
        REFERENCES exchange_rates (tenant_id, id),
    CONSTRAINT payments_number_unique UNIQUE (tenant_id, number),
    CONSTRAINT payments_amount_check CHECK (amount_minor > 0 AND base_amount_minor >= 0),
    CONSTRAINT payments_currency_check
        CHECK (currency IN ('USD', 'CDF') AND base_currency IN ('USD', 'CDF')),
    CONSTRAINT payments_rate_check CHECK (currency = base_currency OR exchange_rate_id IS NOT NULL),
    CONSTRAINT payments_status_check CHECK (status IN ('validated', 'reversed')),
    CONSTRAINT payments_reversal_check CHECK (status <> 'reversed' OR (
        reversed_at IS NOT NULL AND reversed_by IS NOT NULL AND reversal_reason IS NOT NULL))
);
CREATE INDEX payments_eleve_idx ON payments (tenant_id, student_id, paid_at DESC);
CREATE INDEX payments_date_idx ON payments (tenant_id, paid_at DESC);
CREATE INDEX payments_session_idx ON payments (tenant_id, cash_session_id);
SELECT isoler_table('payments');

CREATE FUNCTION payments_refuser_alteration()
RETURNS trigger LANGUAGE plpgsql SET search_path = public, pg_temp AS $$
DECLARE
    libres text[] := ARRAY['status', 'reversed_at', 'reversed_by', 'reversal_reason'];
BEGIN
    IF TG_OP = 'DELETE' OR OLD.status = 'reversed'
       OR to_jsonb(NEW) - libres <> to_jsonb(OLD) - libres THEN
        RAISE EXCEPTION 'un paiement validé est immuable'
            USING ERRCODE = 'check_violation', CONSTRAINT = 'payments_immuable';
    END IF;
    RETURN NEW;
END;
$$;
CREATE TRIGGER payments_immuables BEFORE UPDATE OR DELETE ON payments
    FOR EACH ROW EXECUTE FUNCTION payments_refuser_alteration();

-- Affectation d'un paiement ou d'un crédit à une facture. Une annulation pose
-- `reversed_at` ; la ligne reste.
CREATE TABLE payment_allocations (
    id                   uuid        NOT NULL,
    tenant_id            uuid        NOT NULL REFERENCES tenants (id),
    payment_id           uuid        NOT NULL,
    invoice_id           uuid        NOT NULL,
    amount_payment_minor bigint      NOT NULL,
    amount_invoice_minor bigint      NOT NULL,
    amount_base_minor    bigint      NOT NULL,
    exchange_rate_id     uuid,
    reversed_at          timestamptz,
    created_at           timestamptz NOT NULL DEFAULT now(),
    PRIMARY KEY (tenant_id, id),
    CONSTRAINT payment_allocations_payment_fk FOREIGN KEY (tenant_id, payment_id)
        REFERENCES payments (tenant_id, id),
    CONSTRAINT payment_allocations_invoice_fk FOREIGN KEY (tenant_id, invoice_id)
        REFERENCES invoices (tenant_id, id),
    CONSTRAINT payment_allocations_rate_fk FOREIGN KEY (tenant_id, exchange_rate_id)
        REFERENCES exchange_rates (tenant_id, id),
    CONSTRAINT payment_allocations_amounts_check CHECK (
        amount_payment_minor > 0 AND amount_invoice_minor > 0 AND amount_base_minor >= 0)
);
CREATE INDEX payment_allocations_paiement_idx ON payment_allocations (tenant_id, payment_id);
CREATE INDEX payment_allocations_facture_idx ON payment_allocations (tenant_id, invoice_id);
SELECT isoler_table('payment_allocations');

CREATE TABLE student_credits (
    id                uuid        NOT NULL,
    tenant_id         uuid        NOT NULL REFERENCES tenants (id),
    student_id        uuid        NOT NULL,
    source_payment_id uuid        NOT NULL,
    currency          text        NOT NULL,
    amount_minor      bigint      NOT NULL,
    remaining_minor   bigint      NOT NULL,
    status            text        NOT NULL DEFAULT 'available',
    created_at        timestamptz NOT NULL DEFAULT now(),
    updated_at        timestamptz NOT NULL DEFAULT now(),
    PRIMARY KEY (tenant_id, id),
    CONSTRAINT student_credits_student_fk FOREIGN KEY (tenant_id, student_id)
        REFERENCES students (tenant_id, id),
    CONSTRAINT student_credits_payment_fk FOREIGN KEY (tenant_id, source_payment_id)
        REFERENCES payments (tenant_id, id),
    CONSTRAINT student_credits_currency_check CHECK (currency IN ('USD', 'CDF')),
    CONSTRAINT student_credits_amounts_check
        CHECK (amount_minor > 0 AND remaining_minor BETWEEN 0 AND amount_minor),
    CONSTRAINT student_credits_status_check
        CHECK (status IN ('available', 'used', 'refunded', 'cancelled'))
);
SELECT isoler_table('student_credits');

CREATE TABLE receipts (
    id         uuid        NOT NULL,
    tenant_id  uuid        NOT NULL REFERENCES tenants (id),
    payment_id uuid        NOT NULL,
    number     text        NOT NULL,
    snapshot   jsonb       NOT NULL,
    checksum   text        NOT NULL,
    issued_by  uuid        NOT NULL REFERENCES users (id),
    issued_at  timestamptz NOT NULL DEFAULT now(),
    PRIMARY KEY (tenant_id, id),
    CONSTRAINT receipts_payment_fk FOREIGN KEY (tenant_id, payment_id)
        REFERENCES payments (tenant_id, id),
    CONSTRAINT receipts_payment_unique UNIQUE (tenant_id, payment_id),
    CONSTRAINT receipts_number_unique UNIQUE (tenant_id, number)
);
SELECT isoler_table('receipts', true);

CREATE TABLE refunds (
    id                uuid        NOT NULL,
    tenant_id         uuid        NOT NULL REFERENCES tenants (id),
    payment_id        uuid        NOT NULL,
    number            text        NOT NULL,
    amount_minor      bigint      NOT NULL,
    currency          text        NOT NULL,
    exchange_rate_id  uuid,
    base_amount_minor bigint      NOT NULL,
    reason            text        NOT NULL,
    status            text        NOT NULL DEFAULT 'requested',
    requested_by      uuid        NOT NULL REFERENCES users (id),
    decided_by        uuid        REFERENCES users (id),
    decided_at        timestamptz,
    paid_by           uuid        REFERENCES users (id),
    paid_at           timestamptz,
    cash_session_id   uuid,
    created_at        timestamptz NOT NULL DEFAULT now(),
    updated_at        timestamptz NOT NULL DEFAULT now(),
    PRIMARY KEY (tenant_id, id),
    CONSTRAINT refunds_payment_fk FOREIGN KEY (tenant_id, payment_id)
        REFERENCES payments (tenant_id, id),
    CONSTRAINT refunds_rate_fk FOREIGN KEY (tenant_id, exchange_rate_id)
        REFERENCES exchange_rates (tenant_id, id),
    CONSTRAINT refunds_session_fk FOREIGN KEY (tenant_id, cash_session_id)
        REFERENCES cash_sessions (tenant_id, id),
    CONSTRAINT refunds_number_unique UNIQUE (tenant_id, number),
    CONSTRAINT refunds_amount_check CHECK (amount_minor > 0),
    CONSTRAINT refunds_status_check CHECK (status IN ('requested', 'approved', 'paid', 'rejected')),
    -- Séparation des tâches : le demandeur ne décide pas.
    CONSTRAINT refunds_separation_check CHECK (decided_by IS NULL OR decided_by <> requested_by)
);
SELECT isoler_table('refunds');

CREATE TABLE expense_categories (
    id         uuid        NOT NULL,
    tenant_id  uuid        NOT NULL REFERENCES tenants (id),
    code       text        NOT NULL,
    name       text        NOT NULL,
    active     boolean     NOT NULL DEFAULT true,
    created_at timestamptz NOT NULL DEFAULT now(),
    PRIMARY KEY (tenant_id, id),
    CONSTRAINT expense_categories_code_unique UNIQUE (tenant_id, code)
);
SELECT isoler_table('expense_categories');

CREATE TABLE expenses (
    id                uuid        NOT NULL,
    tenant_id         uuid        NOT NULL REFERENCES tenants (id),
    academic_year_id  uuid        NOT NULL,
    number            text        NOT NULL,
    category_id       uuid        NOT NULL,
    vendor            text,
    description       text        NOT NULL,
    amount_minor      bigint      NOT NULL,
    currency          text        NOT NULL,
    exchange_rate_id  uuid,
    base_amount_minor bigint      NOT NULL,
    expense_date      date        NOT NULL,
    status            text        NOT NULL DEFAULT 'draft',
    created_by        uuid        NOT NULL REFERENCES users (id),
    decided_by        uuid        REFERENCES users (id),
    decided_at        timestamptz,
    decision_note     text,
    paid_by           uuid        REFERENCES users (id),
    paid_at           timestamptz,
    cash_session_id   uuid,
    document_id       uuid,
    created_at        timestamptz NOT NULL DEFAULT now(),
    updated_at        timestamptz NOT NULL DEFAULT now(),
    version           bigint      NOT NULL DEFAULT 1,
    PRIMARY KEY (tenant_id, id),
    CONSTRAINT expenses_year_fk FOREIGN KEY (tenant_id, academic_year_id)
        REFERENCES academic_years (tenant_id, id),
    CONSTRAINT expenses_category_fk FOREIGN KEY (tenant_id, category_id)
        REFERENCES expense_categories (tenant_id, id),
    CONSTRAINT expenses_rate_fk FOREIGN KEY (tenant_id, exchange_rate_id)
        REFERENCES exchange_rates (tenant_id, id),
    CONSTRAINT expenses_session_fk FOREIGN KEY (tenant_id, cash_session_id)
        REFERENCES cash_sessions (tenant_id, id),
    CONSTRAINT expenses_number_unique UNIQUE (tenant_id, number),
    CONSTRAINT expenses_amount_check CHECK (amount_minor > 0),
    CONSTRAINT expenses_currency_check CHECK (currency IN ('USD', 'CDF')),
    CONSTRAINT expenses_status_check
        CHECK (status IN ('draft', 'submitted', 'approved', 'paid', 'rejected')),
    CONSTRAINT expenses_separation_check CHECK (decided_by IS NULL OR decided_by <> created_by)
);
CREATE INDEX expenses_date_idx ON expenses (tenant_id, expense_date DESC);
SELECT isoler_table('expenses');

-- Verrouille un taux au premier usage (DM-INV-016).
CREATE FUNCTION finance_utiliser_taux(p_tenant uuid, p_taux uuid)
RETURNS numeric
LANGUAGE plpgsql SET search_path = public, pg_temp AS $$
DECLARE v_taux numeric(18,8);
BEGIN
    UPDATE exchange_rates SET status = 'locked', used_at = coalesce(used_at, now())
     WHERE tenant_id = p_tenant AND id = p_taux AND status IN ('validated', 'locked')
    RETURNING rate INTO v_taux;
    IF v_taux IS NULL THEN
        RAISE EXCEPTION 'taux de change absent ou non validé'
            USING ERRCODE = 'check_violation', CONSTRAINT = 'exchange_rates_non_valide';
    END IF;
    RETURN v_taux;
END;
$$;

-- Recalcule le payé, le statut et les échéances d'une facture depuis ses
-- affectations actives. Seul point d'écriture de `paid_minor`, à appeler dans
-- la transaction qui crée ou annule des affectations (DM-INV-014).
CREATE FUNCTION finance_recalculer_facture(p_tenant uuid, p_facture uuid)
RETURNS void
LANGUAGE plpgsql SET search_path = public, pg_temp AS $$
DECLARE v_paye bigint; v_total bigint;
BEGIN
    SELECT total_minor INTO STRICT v_total FROM invoices
     WHERE tenant_id = p_tenant AND id = p_facture FOR UPDATE;
    SELECT coalesce(sum(amount_invoice_minor), 0) INTO v_paye FROM payment_allocations
     WHERE tenant_id = p_tenant AND invoice_id = p_facture AND reversed_at IS NULL;
    IF v_paye > v_total THEN
        RAISE EXCEPTION 'l''affectation dépasse le solde de la facture'
            USING ERRCODE = 'check_violation', CONSTRAINT = 'payment_allocations_solde_check';
    END IF;
    UPDATE invoices
       SET paid_minor = v_paye,
           status = CASE WHEN v_paye = v_total THEN 'paid'
                         WHEN v_paye > 0 THEN 'partially_paid' ELSE 'issued' END,
           updated_at = now(), version = version + 1
     WHERE tenant_id = p_tenant AND id = p_facture;
    UPDATE invoice_installments i
       SET paid_minor = greatest(0, least(i.amount_minor, v_paye - c.avant))
      FROM (SELECT id, coalesce(sum(amount_minor) OVER (ORDER BY sequence
                       ROWS BETWEEN UNBOUNDED PRECEDING AND 1 PRECEDING), 0) AS avant
              FROM invoice_installments WHERE tenant_id = p_tenant AND invoice_id = p_facture) c
     WHERE i.tenant_id = p_tenant AND i.id = c.id;
END;
$$;
REVOKE ALL ON FUNCTION finance_utiliser_taux(uuid, uuid) FROM PUBLIC;
REVOKE ALL ON FUNCTION finance_recalculer_facture(uuid, uuid) FROM PUBLIC;
GRANT EXECUTE ON FUNCTION finance_utiliser_taux(uuid, uuid) TO app_rw;
GRANT EXECUTE ON FUNCTION finance_recalculer_facture(uuid, uuid) TO app_rw;
