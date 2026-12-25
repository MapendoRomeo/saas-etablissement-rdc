-- Migration 0047 (US-13-02, US-13-07) : l'avoir, seule correction d'une facture
-- émise.
--   * `credit_notes`, en ajout seul : un avoir émis ne se reprend pas ;
--   * `invoices.credited_minor` : le solde devient total − payé − avoirs ;
--   * un avoir supérieur au solde rend de l'argent déjà encaissé. Cette part
--     devient un crédit de l'élève, relié à son avoir et à son paiement : un
--     paiement peut donc porter plusieurs crédits.

ALTER TABLE numbering_rules
    DROP CONSTRAINT numbering_rules_type_check,
    ADD CONSTRAINT numbering_rules_type_check CHECK (document_type IN
        ('student', 'employee', 'enrollment', 'invoice', 'payment', 'receipt', 'refund',
         'expense', 'report_card', 'payslip', 'credit_note'));

-- Fonction de 0020, complétée du préfixe des avoirs.
CREATE OR REPLACE FUNCTION prochain_numero(p_tenant uuid, p_type text, p_annee integer)
RETURNS text
LANGUAGE plpgsql
SET search_path = public, pg_temp
AS $$
DECLARE
    v_regle  numbering_rules%ROWTYPE;
    v_label  text;
    v_numero bigint;
BEGIN
    INSERT INTO numbering_rules (id, tenant_id, document_type, prefix, padding, per_year)
    VALUES (gen_random_uuid(), p_tenant, p_type,
            CASE p_type
                WHEN 'student' THEN 'ELV' WHEN 'employee' THEN 'EMP'
                WHEN 'enrollment' THEN 'INS' WHEN 'invoice' THEN 'FAC'
                WHEN 'payment' THEN 'PAI' WHEN 'receipt' THEN 'REC'
                WHEN 'refund' THEN 'RMB' WHEN 'expense' THEN 'DEP'
                WHEN 'report_card' THEN 'BUL' WHEN 'payslip' THEN 'FDP'
                WHEN 'credit_note' THEN 'AV' ELSE 'DOC' END,
            5, p_type <> 'employee')
    ON CONFLICT (tenant_id, document_type) DO NOTHING;
    SELECT * INTO STRICT v_regle FROM numbering_rules
     WHERE tenant_id = p_tenant AND document_type = p_type;
    v_label := CASE WHEN v_regle.per_year THEN p_annee::text ELSE '' END;
    INSERT INTO document_sequences (id, tenant_id, document_type, year_label, last_number)
    VALUES (gen_random_uuid(), p_tenant, p_type, v_label, 1)
    ON CONFLICT (tenant_id, document_type, year_label)
    DO UPDATE SET last_number = document_sequences.last_number + 1, updated_at = now()
    RETURNING last_number INTO v_numero;
    RETURN concat_ws('-', v_regle.prefix, nullif(v_label, ''),
                     lpad(v_numero::text, greatest(v_regle.padding, length(v_numero::text)), '0'));
END;
$$;

CREATE TABLE credit_notes (
    id             uuid        NOT NULL,
    tenant_id      uuid        NOT NULL REFERENCES tenants (id),
    invoice_id     uuid        NOT NULL,
    number         text        NOT NULL,
    currency       text        NOT NULL,
    amount_minor   bigint      NOT NULL,
    released_minor bigint      NOT NULL DEFAULT 0,
    reason         text        NOT NULL,
    issued_by      uuid        NOT NULL REFERENCES users (id),
    issued_at      timestamptz NOT NULL DEFAULT now(),
    created_at     timestamptz NOT NULL DEFAULT now(),
    PRIMARY KEY (tenant_id, id),
    CONSTRAINT credit_notes_invoice_fk FOREIGN KEY (tenant_id, invoice_id)
        REFERENCES invoices (tenant_id, id),
    CONSTRAINT credit_notes_number_unique UNIQUE (tenant_id, number),
    CONSTRAINT credit_notes_currency_check CHECK (currency IN ('USD', 'CDF')),
    CONSTRAINT credit_notes_amounts_check
        CHECK (amount_minor > 0 AND released_minor BETWEEN 0 AND amount_minor)
);
COMMENT ON COLUMN credit_notes.released_minor IS
    'Part de l''avoir déjà payée, rendue en crédit de l''élève ; le reste a baissé le solde.';
CREATE INDEX credit_notes_facture_idx ON credit_notes (tenant_id, invoice_id);
SELECT isoler_table('credit_notes', true);
CREATE TRIGGER credit_notes_immuables BEFORE UPDATE OR DELETE ON credit_notes
    FOR EACH ROW EXECUTE FUNCTION finance_refuser_alteration('', '');

-- Aucune facture existante n'a d'avoir : la valeur par défaut garde leur solde.
ALTER TABLE invoices
    ADD COLUMN credited_minor bigint NOT NULL DEFAULT 0,
    ADD CONSTRAINT invoices_credits_check
        CHECK (credited_minor >= 0 AND paid_minor + credited_minor <= total_minor),
    DROP CONSTRAINT invoices_void_check,
    ADD CONSTRAINT invoices_void_check CHECK (status <> 'void' OR (
        void_reason IS NOT NULL AND voided_by IS NOT NULL
        AND paid_minor = 0 AND credited_minor = 0));
ALTER TABLE invoices ALTER COLUMN balance_minor
    SET EXPRESSION AS (total_minor - paid_minor - credited_minor);

-- Fonction de 0026 : l'avoir modifie aussi une facture émise.
CREATE OR REPLACE FUNCTION invoices_refuser_alteration()
RETURNS trigger LANGUAGE plpgsql SET search_path = public, pg_temp AS $$
DECLARE
    libres text[] := ARRAY['status', 'paid_minor', 'credited_minor', 'balance_minor',
                           'void_reason', 'voided_by', 'voided_at', 'updated_at', 'version'];
BEGIN
    IF OLD.status <> 'draft' AND (TG_OP = 'DELETE' OR NEW.status = 'draft' OR OLD.status = 'void'
        OR to_jsonb(NEW) - libres <> to_jsonb(OLD) - libres) THEN
        RAISE EXCEPTION 'une facture émise est immuable'
            USING ERRCODE = 'check_violation', CONSTRAINT = 'invoices_immuable';
    END IF;
    RETURN CASE WHEN TG_OP = 'DELETE' THEN OLD ELSE NEW END;
END;
$$;

-- Fonction de 0026. Un avoir couvre la facture au même titre qu'un paiement :
-- il compte pour le statut et pour les échéances, dans leur ordre. Reste le seul
-- point d'écriture de `paid_minor` et de `credited_minor`, à appeler dans la
-- transaction qui crée un avoir ou qui crée ou annule des affectations.
CREATE OR REPLACE FUNCTION finance_recalculer_facture(p_tenant uuid, p_facture uuid)
RETURNS void
LANGUAGE plpgsql SET search_path = public, pg_temp AS $$
DECLARE v_paye bigint; v_credite bigint; v_total bigint;
BEGIN
    SELECT total_minor INTO STRICT v_total FROM invoices
     WHERE tenant_id = p_tenant AND id = p_facture FOR UPDATE;
    SELECT coalesce(sum(amount_invoice_minor), 0) INTO v_paye FROM payment_allocations
     WHERE tenant_id = p_tenant AND invoice_id = p_facture AND reversed_at IS NULL;
    SELECT coalesce(sum(amount_minor), 0) INTO v_credite FROM credit_notes
     WHERE tenant_id = p_tenant AND invoice_id = p_facture;
    IF v_paye + v_credite > v_total THEN
        RAISE EXCEPTION 'l''affectation dépasse le solde de la facture'
            USING ERRCODE = 'check_violation', CONSTRAINT = 'payment_allocations_solde_check';
    END IF;
    UPDATE invoices
       SET paid_minor = v_paye, credited_minor = v_credite,
           status = CASE WHEN v_paye + v_credite = v_total THEN 'paid'
                         WHEN v_paye > 0 THEN 'partially_paid' ELSE 'issued' END,
           updated_at = now(), version = version + 1
     WHERE tenant_id = p_tenant AND id = p_facture;
    UPDATE invoice_installments i
       SET paid_minor = greatest(0, least(i.amount_minor, v_paye + v_credite - c.avant))
      FROM (SELECT id, coalesce(sum(amount_minor) OVER (ORDER BY sequence
                       ROWS BETWEEN UNBOUNDED PRECEDING AND 1 PRECEDING), 0) AS avant
              FROM invoice_installments WHERE tenant_id = p_tenant AND invoice_id = p_facture) c
     WHERE i.tenant_id = p_tenant AND i.id = c.id;
END;
$$;

-- Un encaissement laisse au plus un trop-perçu, et chaque avoir au plus un
-- crédit par paiement libéré.
ALTER TABLE student_credits
    ADD COLUMN source_credit_note_id uuid,
    ADD CONSTRAINT student_credits_credit_note_fk FOREIGN KEY (tenant_id, source_credit_note_id)
        REFERENCES credit_notes (tenant_id, id);
DROP INDEX student_credits_paiement_unique;
CREATE UNIQUE INDEX student_credits_paiement_unique
    ON student_credits (tenant_id, source_payment_id) WHERE source_credit_note_id IS NULL;
CREATE UNIQUE INDEX student_credits_avoir_unique
    ON student_credits (tenant_id, source_credit_note_id, source_payment_id)
    WHERE source_credit_note_id IS NOT NULL;
-- Les deux index partiels ne servent plus une recherche par paiement seul.
CREATE INDEX student_credits_paiement_idx ON student_credits (tenant_id, source_payment_id);
