-- Migration 0056 (US-13-01) : caissiers d'une caisse.
--
-- Une caisse sans aucune ligne ici s'ouvre par toute personne qui encaisse :
-- c'est le cas de toutes les caisses existantes, pour lesquelles rien ne change.
-- Dès qu'elle en a, seules ces personnes l'ouvrent.

-- La ligne rattache l'appartenance à l'école, pas le compte : la base refuse
-- ainsi le membre d'une autre école. Rien ne s'efface en cascade : une liste
-- vidée rendrait la caisse à tout le monde, ce doit être un choix.
CREATE TABLE cash_register_cashiers (
    id               uuid        NOT NULL,
    tenant_id        uuid        NOT NULL REFERENCES tenants (id),
    cash_register_id uuid        NOT NULL,
    membership_id    uuid        NOT NULL,
    created_at       timestamptz NOT NULL DEFAULT now(),
    PRIMARY KEY (tenant_id, id),
    CONSTRAINT cash_register_cashiers_register_fk FOREIGN KEY (tenant_id, cash_register_id)
        REFERENCES cash_registers (tenant_id, id),
    CONSTRAINT cash_register_cashiers_member_fk FOREIGN KEY (tenant_id, membership_id)
        REFERENCES tenant_memberships (tenant_id, id),
    CONSTRAINT cash_register_cashiers_unique UNIQUE (tenant_id, cash_register_id, membership_id)
);
SELECT isoler_table('cash_register_cashiers');
