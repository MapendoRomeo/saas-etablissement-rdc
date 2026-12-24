-- Migration 0038 (US-13-06) : trace des remises appliquées aux factures.
-- Une remise à montant fixe vaut pour l'année entière : sans cette trace, elle
-- se déduirait en totalité de chaque nouvelle facture. Le reste disponible se
-- lit ici, factures annulées exclues.

CREATE TABLE invoice_line_discounts (
    id              uuid        NOT NULL,
    tenant_id       uuid        NOT NULL REFERENCES tenants (id),
    invoice_id      uuid        NOT NULL,
    invoice_line_id uuid        NOT NULL,
    discount_id     uuid        NOT NULL,
    amount_minor    bigint      NOT NULL,
    created_at      timestamptz NOT NULL DEFAULT now(),
    PRIMARY KEY (tenant_id, id),
    CONSTRAINT invoice_line_discounts_invoice_fk FOREIGN KEY (tenant_id, invoice_id)
        REFERENCES invoices (tenant_id, id) ON DELETE CASCADE,
    CONSTRAINT invoice_line_discounts_line_fk FOREIGN KEY (tenant_id, invoice_line_id)
        REFERENCES invoice_lines (tenant_id, id) ON DELETE CASCADE,
    CONSTRAINT invoice_line_discounts_discount_fk FOREIGN KEY (tenant_id, discount_id)
        REFERENCES discounts (tenant_id, id),
    CONSTRAINT invoice_line_discounts_unique UNIQUE (tenant_id, invoice_line_id, discount_id),
    CONSTRAINT invoice_line_discounts_amount_check CHECK (amount_minor > 0)
);
CREATE INDEX invoice_line_discounts_remise_idx ON invoice_line_discounts (tenant_id, discount_id);
SELECT isoler_table('invoice_line_discounts');
CREATE TRIGGER invoice_line_discounts_immuables
    BEFORE INSERT OR UPDATE OR DELETE ON invoice_line_discounts
    FOR EACH ROW EXECUTE FUNCTION invoice_details_refuser_alteration();

-- Séparation des tâches, comme pour les remboursements et les dépenses : le
-- demandeur d'une remise ne la décide pas.
ALTER TABLE discounts ADD CONSTRAINT discounts_separation_check
    CHECK (decided_by IS NULL OR decided_by <> requested_by);
