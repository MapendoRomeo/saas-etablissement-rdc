-- Migration 0059 (US-14-05) : un versement par fiche de paie. Le versement
-- global d'un cycle (`payroll_payments`) reste l'ordre passé à la banque ; ce
-- que chaque salarié a réellement reçu se lit ici.

-- Une ligne par tentative. Un virement refusé ou revenu passe à `failed` avec
-- son motif et garde sa référence ; le suivant est une autre ligne. Rien ne
-- s'efface : on sait toujours ce qui a été tenté, par qui et avec quelle pièce.
CREATE TABLE payslip_payments (
    id                  uuid        NOT NULL,
    tenant_id           uuid        NOT NULL REFERENCES tenants (id),
    payslip_id          uuid        NOT NULL,
    status              text        NOT NULL,
    payment_method_id   uuid        NOT NULL,
    -- Nom du jour du versement : renommer le mode ne réécrit pas une fiche émise.
    payment_method_name text        NOT NULL,
    reference           text        NOT NULL,
    payment_date        date        NOT NULL,
    document_id         uuid,
    recorded_by         uuid        NOT NULL REFERENCES users (id),
    recorded_at         timestamptz NOT NULL DEFAULT now(),
    failure_reason      text,
    failed_by           uuid        REFERENCES users (id),
    failed_at           timestamptz,
    PRIMARY KEY (tenant_id, id),
    CONSTRAINT payslip_payments_payslip_fk FOREIGN KEY (tenant_id, payslip_id)
        REFERENCES payslips (tenant_id, id),
    CONSTRAINT payslip_payments_method_fk FOREIGN KEY (tenant_id, payment_method_id)
        REFERENCES payment_methods (tenant_id, id),
    CONSTRAINT payslip_payments_document_fk FOREIGN KEY (tenant_id, document_id)
        REFERENCES documents (tenant_id, id),
    CONSTRAINT payslip_payments_status_check CHECK (
        (status = 'paid' AND num_nonnulls(failure_reason, failed_by, failed_at) = 0)
        OR (status = 'failed' AND num_nonnulls(failure_reason, failed_by, failed_at) = 3))
);
-- BR-PAY-06, jusque dans la base : une fiche n'a jamais deux versements en vigueur.
CREATE UNIQUE INDEX payslip_payments_verse_unique
    ON payslip_payments (tenant_id, payslip_id) WHERE status = 'paid';
CREATE INDEX payslip_payments_fiche_idx ON payslip_payments (tenant_id, payslip_id, recorded_at);
CREATE INDEX payslip_payments_echec_idx
    ON payslip_payments (tenant_id, payslip_id) WHERE status = 'failed';
SELECT isoler_table('payslip_payments', true);
-- Seul l'échec s'écrit après coup, et seulement sur un versement en vigueur.
GRANT UPDATE (status, failure_reason, failed_by, failed_at) ON payslip_payments TO app_rw;

CREATE FUNCTION payslip_payments_refuser_alteration()
RETURNS trigger LANGUAGE plpgsql SET search_path = public, pg_temp AS $$
DECLARE
    v_echec text[] := ARRAY['status', 'failure_reason', 'failed_by', 'failed_at'];
BEGIN
    IF TG_OP = 'DELETE' OR OLD.status <> 'paid' OR NEW.status <> 'failed'
       OR to_jsonb(NEW) - v_echec <> to_jsonb(OLD) - v_echec THEN
        RAISE EXCEPTION 'un versement de salaire enregistré est immuable'
            USING ERRCODE = 'check_violation', CONSTRAINT = 'payslip_payments_immuables';
    END IF;
    RETURN NEW;
END;
$$;
CREATE TRIGGER payslip_payments_immuables BEFORE UPDATE OR DELETE ON payslip_payments
    FOR EACH ROW EXECUTE FUNCTION payslip_payments_refuser_alteration();

-- Les cycles déjà versés l'ont été en entier : chaque fiche reprend le mode, la
-- référence, la date, la pièce et l'auteur du versement global, qui reste en place.
INSERT INTO payslip_payments
    (id, tenant_id, payslip_id, status, payment_method_id, payment_method_name, reference,
     payment_date, document_id, recorded_by, recorded_at)
SELECT gen_random_uuid(), f.tenant_id, f.id, 'paid', v.payment_method_id,
       coalesce(f.snapshot #>> '{payment,method}', m.name), v.reference, v.payment_date,
       v.document_id, v.paid_by, v.paid_at
  FROM payroll_payments v
  JOIN payment_methods m ON m.tenant_id = v.tenant_id AND m.id = v.payment_method_id
  JOIN payroll_items i ON i.tenant_id = v.tenant_id AND i.payroll_run_id = v.payroll_run_id
  JOIN payslips f ON f.tenant_id = i.tenant_id AND f.payroll_item_id = i.id;

-- Fiches restées dues : un versement a échoué et aucun ne l'a remplacé. Seule
-- définition de l'état « Versement incomplet », des alertes et des rapports.
-- `security_invoker` : la vue lit avec les droits et l'isolation de l'appelant.
CREATE VIEW payslips_due WITH (security_invoker = true) AS
    SELECT i.tenant_id, i.payroll_run_id, i.id AS payroll_item_id, f.id AS payslip_id,
           i.employee_id, i.currency, i.net_minor, i.base_net_minor
      FROM payroll_runs r
      JOIN payroll_items i ON i.tenant_id = r.tenant_id AND i.payroll_run_id = r.id
      JOIN payslips f ON f.tenant_id = i.tenant_id AND f.payroll_item_id = i.id
     WHERE r.status = 'paid'
       AND EXISTS (SELECT 1 FROM payslip_payments e
                    WHERE e.tenant_id = f.tenant_id AND e.payslip_id = f.id
                      AND e.status = 'failed')
       AND NOT EXISTS (SELECT 1 FROM payslip_payments v
                        WHERE v.tenant_id = f.tenant_id AND v.payslip_id = f.id
                          AND v.status = 'paid');
GRANT SELECT ON payslips_due TO app_rw;

-- Retenues promises, par avance : par une paie approuvée qui n'est pas encore
-- versée, ou par une fiche restée due. L'avance ne diminue qu'au versement réel ;
-- d'ici là, aucune autre paie ne peut retenir la même somme.
CREATE VIEW employee_advance_reservations WITH (security_invoker = true) AS
    SELECT d.tenant_id, d.advance_id, i.payroll_run_id, d.amount_minor
      FROM payroll_item_details d
      JOIN payroll_items i ON i.tenant_id = d.tenant_id AND i.id = d.payroll_item_id
      JOIN payroll_runs r ON r.tenant_id = i.tenant_id AND r.id = i.payroll_run_id
     WHERE d.advance_id IS NOT NULL
       AND (r.status = 'approved'
            OR EXISTS (SELECT 1 FROM payslips_due p
                        WHERE p.tenant_id = i.tenant_id AND p.payroll_item_id = i.id));
GRANT SELECT ON employee_advance_reservations TO app_rw;
