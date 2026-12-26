-- Migration 0039 (US-13-03, US-13-08, US-13-09) : remboursements, dépenses et
-- caisse.
--   * mode et référence du versement d'un remboursement ou d'une dépense ;
--   * contre-écriture d'une dépense payée (statut `reversed`, jamais supprimée) ;
--   * immuabilité en base des affectations, crédits, remboursements, dépenses et
--     sessions clôturées, comme 0026 le fait pour les paiements et les factures.

ALTER TABLE refunds
    ADD COLUMN decision_note     text,
    ADD COLUMN payment_method_id uuid,
    ADD COLUMN payment_reference text,
    ADD CONSTRAINT refunds_method_fk FOREIGN KEY (tenant_id, payment_method_id)
        REFERENCES payment_methods (tenant_id, id);
CREATE INDEX refunds_paiement_idx ON refunds (tenant_id, payment_id);
CREATE INDEX refunds_session_idx ON refunds (tenant_id, cash_session_id);

ALTER TABLE expenses
    ADD COLUMN payment_method_id   uuid,
    ADD COLUMN payment_reference   text,
    ADD COLUMN reversed_at         timestamptz,
    ADD COLUMN reversed_by         uuid REFERENCES users (id),
    ADD COLUMN reversal_reason     text,
    ADD COLUMN reversal_session_id uuid,
    ADD CONSTRAINT expenses_method_fk FOREIGN KEY (tenant_id, payment_method_id)
        REFERENCES payment_methods (tenant_id, id),
    ADD CONSTRAINT expenses_reversal_session_fk FOREIGN KEY (tenant_id, reversal_session_id)
        REFERENCES cash_sessions (tenant_id, id),
    ADD CONSTRAINT expenses_reversal_check CHECK (status <> 'reversed' OR (
        reversed_at IS NOT NULL AND reversed_by IS NOT NULL AND reversal_reason IS NOT NULL)),
    DROP CONSTRAINT expenses_status_check,
    ADD CONSTRAINT expenses_status_check
        CHECK (status IN ('draft', 'submitted', 'approved', 'paid', 'rejected', 'reversed'));
COMMENT ON COLUMN expenses.reversal_session_id IS
    'Session de caisse qui a reçu les espèces rendues, si la dépense avait été payée en espèces.';
CREATE INDEX expenses_session_idx ON expenses (tenant_id, cash_session_id);
CREATE INDEX expenses_session_retour_idx ON expenses (tenant_id, reversal_session_id);

-- Un encaissement laisse au plus un crédit.
CREATE UNIQUE INDEX student_credits_paiement_unique
    ON student_credits (tenant_id, source_payment_id);

-- Arguments : colonnes encore modifiables, puis statuts admis après la
-- modification (vide = sans objet). Toute suppression est refusée.
CREATE FUNCTION finance_refuser_alteration()
RETURNS trigger LANGUAGE plpgsql SET search_path = public, pg_temp AS $$
DECLARE
    v_libres  text[] := string_to_array(TG_ARGV[0], ',');
    v_statuts text[] := string_to_array(TG_ARGV[1], ',');
BEGIN
    IF TG_OP = 'DELETE'
       OR to_jsonb(NEW) - v_libres <> to_jsonb(OLD) - v_libres
       OR (cardinality(v_statuts) > 0 AND to_jsonb(NEW) ->> 'status' <> ALL (v_statuts)) THEN
        RAISE EXCEPTION 'une écriture financière validée est immuable'
            USING ERRCODE = 'check_violation', CONSTRAINT = 'finance_immuable';
    END IF;
    RETURN NEW;
END;
$$;

CREATE TRIGGER payment_allocations_immuables BEFORE UPDATE OR DELETE ON payment_allocations
    FOR EACH ROW EXECUTE FUNCTION finance_refuser_alteration('reversed_at', '');
CREATE TRIGGER payment_allocations_annulees BEFORE UPDATE ON payment_allocations
    FOR EACH ROW WHEN (OLD.reversed_at IS NOT NULL)
    EXECUTE FUNCTION finance_refuser_alteration('', '');

CREATE TRIGGER student_credits_immuables BEFORE UPDATE OR DELETE ON student_credits
    FOR EACH ROW EXECUTE FUNCTION finance_refuser_alteration(
        'remaining_minor,status,updated_at', '');

CREATE TRIGGER cash_sessions_immuables BEFORE UPDATE OR DELETE ON cash_sessions
    FOR EACH ROW EXECUTE FUNCTION finance_refuser_alteration(
        'closed_at,closed_by,expected_balance_minor,closing_balance_minor,difference_minor,status,notes',
        '');
CREATE TRIGGER cash_sessions_cloturees BEFORE UPDATE ON cash_sessions
    FOR EACH ROW WHEN (OLD.status = 'closed') EXECUTE FUNCTION finance_refuser_alteration('', '');

CREATE TRIGGER refunds_sans_suppression BEFORE DELETE ON refunds
    FOR EACH ROW EXECUTE FUNCTION finance_refuser_alteration('', '');
CREATE TRIGGER refunds_demandes BEFORE UPDATE ON refunds
    FOR EACH ROW WHEN (OLD.status = 'requested') EXECUTE FUNCTION finance_refuser_alteration(
        'status,decided_by,decided_at,decision_note,updated_at', 'requested,approved,rejected');
CREATE TRIGGER refunds_approuves BEFORE UPDATE ON refunds
    FOR EACH ROW WHEN (OLD.status = 'approved') EXECUTE FUNCTION finance_refuser_alteration(
        'status,decided_by,decided_at,decision_note,paid_by,paid_at,payment_method_id,payment_reference,cash_session_id,updated_at',
        'approved,paid,rejected');
CREATE TRIGGER refunds_clos BEFORE UPDATE ON refunds
    FOR EACH ROW WHEN (OLD.status IN ('paid', 'rejected'))
    EXECUTE FUNCTION finance_refuser_alteration('', '');

CREATE TRIGGER expenses_sans_suppression BEFORE DELETE ON expenses
    FOR EACH ROW EXECUTE FUNCTION finance_refuser_alteration('', '');
CREATE TRIGGER expenses_soumises BEFORE UPDATE ON expenses
    FOR EACH ROW WHEN (OLD.status = 'submitted') EXECUTE FUNCTION finance_refuser_alteration(
        'status,decided_by,decided_at,decision_note,updated_at,version',
        'submitted,approved,rejected');
CREATE TRIGGER expenses_approuvees BEFORE UPDATE ON expenses
    FOR EACH ROW WHEN (OLD.status = 'approved') EXECUTE FUNCTION finance_refuser_alteration(
        'status,decided_by,decided_at,decision_note,paid_by,paid_at,payment_method_id,payment_reference,cash_session_id,updated_at,version',
        'approved,paid,rejected');
CREATE TRIGGER expenses_payees BEFORE UPDATE ON expenses
    FOR EACH ROW WHEN (OLD.status = 'paid') EXECUTE FUNCTION finance_refuser_alteration(
        'status,reversed_at,reversed_by,reversal_reason,reversal_session_id,updated_at,version',
        'paid,reversed');
CREATE TRIGGER expenses_contre_passees BEFORE UPDATE ON expenses
    FOR EACH ROW WHEN (OLD.status = 'reversed') EXECUTE FUNCTION finance_refuser_alteration('', '');
