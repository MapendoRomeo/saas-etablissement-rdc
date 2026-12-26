-- Migration 0075 (FR-FIN-006, FR-FIN-009, BR-FIN-08, DRC-006) : chèque, payeur
-- identifié, bénéficiaire et reçu d'un remboursement.

-- Un chèque n'est ni un virement ni des espèces : il se compte à part et porte
-- son numéro. La liste ne fait que s'étendre, aucun mode existant n'est refusé.
ALTER TABLE payment_methods
    DROP CONSTRAINT payment_methods_kind_check,
    ADD CONSTRAINT payment_methods_kind_check
        CHECK (kind IN ('cash', 'transfer', 'cheque', 'mobile_money', 'card', 'other'));

-- `payer_name` reste le nom imprimé : il ne change plus, même si la personne
-- change de nom. Les paiements d'avant cette migration n'ont pas de type ; ils
-- sont immuables, et en inventer un serait faux.
ALTER TABLE payments
    ADD COLUMN payer_type      text,
    ADD COLUMN payer_person_id uuid,
    ADD CONSTRAINT payments_payer_fk FOREIGN KEY (tenant_id, payer_person_id)
        REFERENCES persons (tenant_id, id),
    ADD CONSTRAINT payments_payer_check CHECK (
        payer_type IN ('guardian', 'student', 'employee', 'other')
        AND (payer_person_id IS NULL OR payer_type <> 'other')),
    ADD CONSTRAINT payments_payer_person_check
        CHECK (payer_person_id IS NULL OR payer_type IS NOT NULL);
COMMENT ON COLUMN payments.paid_at IS
    'Jour où l''argent a été reçu ; `created_at` est le moment de la saisie. Les deux ne '
    'diffèrent jamais pour des espèces.';

-- Personne qui a reçu l'argent rendu, connue au versement seulement.
ALTER TABLE refunds ADD COLUMN beneficiary_name text;
DROP TRIGGER refunds_approuves ON refunds;
CREATE TRIGGER refunds_approuves BEFORE UPDATE ON refunds
    FOR EACH ROW WHEN (OLD.status = 'approved') EXECUTE FUNCTION finance_refuser_alteration(
        'status,decided_by,decided_at,decision_note,paid_by,paid_at,payment_method_id,payment_reference,cash_session_id,beneficiary_name,updated_at',
        'approved,paid,rejected');

-- Reçu d'un remboursement : un instantané immuable, comme celui d'un paiement.
-- Son numéro est celui du remboursement, déjà unique et sans trou. Un
-- remboursement versé avant cette migration reçoit le sien à sa première
-- ouverture.
CREATE TABLE refund_receipts (
    id        uuid        NOT NULL,
    tenant_id uuid        NOT NULL REFERENCES tenants (id),
    refund_id uuid        NOT NULL,
    number    text        NOT NULL,
    snapshot  jsonb       NOT NULL,
    checksum  text        NOT NULL,
    issued_by uuid        NOT NULL REFERENCES users (id),
    issued_at timestamptz NOT NULL DEFAULT now(),
    PRIMARY KEY (tenant_id, id),
    CONSTRAINT refund_receipts_refund_fk FOREIGN KEY (tenant_id, refund_id)
        REFERENCES refunds (tenant_id, id),
    CONSTRAINT refund_receipts_refund_unique UNIQUE (tenant_id, refund_id),
    CONSTRAINT refund_receipts_number_unique UNIQUE (tenant_id, number)
);
SELECT isoler_table('refund_receipts', true);

-- FR-API-004 : deux personnes qui corrigent la même catégorie ou le même taux
-- encore en brouillon ne s'écrasent plus en silence.
ALTER TABLE expense_categories ADD COLUMN version bigint NOT NULL DEFAULT 1;
ALTER TABLE exchange_rates ADD COLUMN version bigint NOT NULL DEFAULT 1;
