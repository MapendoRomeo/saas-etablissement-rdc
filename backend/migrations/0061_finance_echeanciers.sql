-- Migration 0061 (US-13-06) : échéancier accordé à une famille sur une facture
-- émise, et mot écrit à la famille avec la décision d'une remise.

-- Un refus sans explication se lit durement : la personne qui décide peut
-- ajouter une phrase, que la famille lira.
ALTER TABLE discounts
    ADD COLUMN decision_note text,
    ADD CONSTRAINT discounts_decision_note_check
        CHECK (decision_note IS NULL OR decided_at IS NOT NULL);

-- Une facture émise est immuable : ses échéances (`invoice_installments`)
-- restent celles des frais, et l'échéancier se range à côté. Le retirer suffit
-- donc à y revenir. Un échéancier remplacé ou retiré garde sa ligne.
CREATE TABLE payment_plans (
    id             uuid        NOT NULL,
    tenant_id      uuid        NOT NULL REFERENCES tenants (id),
    invoice_id     uuid        NOT NULL,
    amount_minor   bigint      NOT NULL,
    credited_minor bigint      NOT NULL,
    reason         text        NOT NULL,
    granted_by     uuid        NOT NULL REFERENCES users (id),
    granted_at     timestamptz NOT NULL DEFAULT now(),
    ended_by       uuid        REFERENCES users (id),
    ended_at       timestamptz,
    end_reason     text,
    PRIMARY KEY (tenant_id, id),
    CONSTRAINT payment_plans_invoice_fk FOREIGN KEY (tenant_id, invoice_id)
        REFERENCES invoices (tenant_id, id),
    CONSTRAINT payment_plans_amounts_check CHECK (amount_minor > 0 AND credited_minor >= 0),
    CONSTRAINT payment_plans_end_check CHECK (num_nonnulls(ended_by, ended_at, end_reason) IN (0, 3))
);
COMMENT ON COLUMN payment_plans.amount_minor IS
    'Solde de la facture le jour de l''accord : la somme exacte des échéances.';
COMMENT ON COLUMN payment_plans.credited_minor IS
    'Avoirs déjà émis le jour de l''accord : seuls les suivants baissent l''échéancier.';
CREATE UNIQUE INDEX payment_plans_en_vigueur_unique
    ON payment_plans (tenant_id, invoice_id) WHERE ended_at IS NULL;
SELECT isoler_table('payment_plans');
CREATE TRIGGER payment_plans_immuables BEFORE UPDATE OR DELETE ON payment_plans
    FOR EACH ROW EXECUTE FUNCTION finance_refuser_alteration('ended_by,ended_at,end_reason', '');
CREATE TRIGGER payment_plans_clos BEFORE UPDATE ON payment_plans
    FOR EACH ROW WHEN (OLD.ended_at IS NOT NULL) EXECUTE FUNCTION finance_refuser_alteration('', '');

-- `before_minor`, somme des échéances précédentes, évite une fonction fenêtre
-- dans la vue : PostgreSQL y lit alors les échéances d'une seule facture.
CREATE TABLE payment_plan_installments (
    id           uuid        NOT NULL,
    tenant_id    uuid        NOT NULL REFERENCES tenants (id),
    plan_id      uuid        NOT NULL,
    sequence     integer     NOT NULL,
    due_date     date        NOT NULL,
    amount_minor bigint      NOT NULL,
    before_minor bigint      NOT NULL,
    created_at   timestamptz NOT NULL DEFAULT now(),
    PRIMARY KEY (tenant_id, id),
    CONSTRAINT payment_plan_installments_plan_fk FOREIGN KEY (tenant_id, plan_id)
        REFERENCES payment_plans (tenant_id, id),
    CONSTRAINT payment_plan_installments_unique UNIQUE (tenant_id, plan_id, sequence),
    CONSTRAINT payment_plan_installments_amounts_check
        CHECK (sequence > 0 AND amount_minor > 0 AND before_minor >= 0)
);
SELECT isoler_table('payment_plan_installments', true);
CREATE TRIGGER payment_plan_installments_immuables
    BEFORE UPDATE OR DELETE ON payment_plan_installments
    FOR EACH ROW EXECUTE FUNCTION finance_refuser_alteration('', '');

-- Échéances qui comptent : celles de l'échéancier s'il y en a un, sinon celles
-- des frais. Seul calcul du retard, des rappels, du prochain paiement, des
-- soldes, du guichet et de la vue des familles.
--
-- Un échéancier n'enregistre aucun paiement : son état se déduit du solde de la
-- facture, tenu par `finance_recalculer_facture`. Payer règle les premières
-- échéances et annuler un paiement les rouvre. Un avoir émis depuis baisse les
-- dernières, et une échéance ramenée à zéro disparaît.
--
-- `security_invoker` : la vue lit avec les droits et l'isolation de l'appelant.
CREATE VIEW echeances_en_vigueur WITH (security_invoker = true) AS
    SELECT x.tenant_id, x.invoice_id, x.sequence, x.label, x.due_date, x.amount_minor, x.paid_minor
      FROM invoice_installments x
     WHERE NOT EXISTS (SELECT 1 FROM payment_plans q
                        WHERE q.tenant_id = x.tenant_id AND q.invoice_id = x.invoice_id
                          AND q.ended_at IS NULL)
    UNION ALL
    SELECT q.tenant_id, q.invoice_id, t.sequence, 'Échéance ' || t.sequence, t.due_date,
           least(t.amount_minor, r.reparti - t.before_minor),
           greatest(0, least(t.amount_minor, r.reparti - i.balance_minor - t.before_minor))
      FROM payment_plans q
      JOIN invoices i ON i.tenant_id = q.tenant_id AND i.id = q.invoice_id
      JOIN payment_plan_installments t ON t.tenant_id = q.tenant_id AND t.plan_id = q.id
     CROSS JOIN LATERAL (
           SELECT q.amount_minor - (i.credited_minor - q.credited_minor) AS reparti) r
     WHERE q.ended_at IS NULL AND r.reparti > t.before_minor
    UNION ALL
    -- Un paiement d'avant l'échéancier a été annulé ou remboursé : la somme
    -- redevient due à la première date, sans changer ce qui a été accordé.
    SELECT q.tenant_id, q.invoice_id, 0, 'À régler de nouveau',
           (SELECT min(t.due_date) FROM payment_plan_installments t
             WHERE t.tenant_id = q.tenant_id AND t.plan_id = q.id),
           i.balance_minor - r.reparti, 0::bigint
      FROM payment_plans q
      JOIN invoices i ON i.tenant_id = q.tenant_id AND i.id = q.invoice_id
     CROSS JOIN LATERAL (
           SELECT greatest(0, q.amount_minor - (i.credited_minor - q.credited_minor)) AS reparti) r
     WHERE q.ended_at IS NULL AND i.balance_minor > r.reparti;
GRANT SELECT ON echeances_en_vigueur TO app_rw;
