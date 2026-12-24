-- Migration 0030 (E-06, FR-TNT-006) : choix de la devise de référence par
-- l'établissement. `tenants` reste une table de plateforme sans privilège pour
-- `app_rw` : ces fonctions ne portent que sur l'établissement du contexte.

-- La devise est figée dès qu'une facture, un paiement, une dépense ou une paie
-- existe : leurs montants de référence ne seraient plus comparables.
CREATE FUNCTION tenant_devise_modifiable()
RETURNS boolean
LANGUAGE sql STABLE SET search_path = public, pg_temp AS $$
    SELECT NOT EXISTS (SELECT 1 FROM invoices i WHERE i.tenant_id = c.id)
       AND NOT EXISTS (SELECT 1 FROM payments p WHERE p.tenant_id = c.id)
       AND NOT EXISTS (SELECT 1 FROM expenses e WHERE e.tenant_id = c.id)
       AND NOT EXISTS (SELECT 1 FROM payroll_runs r WHERE r.tenant_id = c.id)
      FROM (SELECT current_setting('app.tenant_id')::uuid AS id) c;
$$;

CREATE FUNCTION tenant_definir_devise(p_devise text)
RETURNS void
LANGUAGE plpgsql SECURITY DEFINER SET search_path = public, pg_temp AS $$
BEGIN
    IF NOT tenant_devise_modifiable() THEN
        RAISE EXCEPTION 'la devise de référence est figée par des opérations financières'
            USING ERRCODE = 'check_violation', CONSTRAINT = 'tenants_devise_figee';
    END IF;
    UPDATE tenants
       SET base_currency = p_devise, updated_at = now(), version = version + 1
     WHERE id = current_setting('app.tenant_id')::uuid AND base_currency <> p_devise;
END;
$$;
REVOKE ALL ON FUNCTION tenant_devise_modifiable() FROM PUBLIC;
REVOKE ALL ON FUNCTION tenant_definir_devise(text) FROM PUBLIC;
GRANT EXECUTE ON FUNCTION tenant_devise_modifiable() TO app_rw;
GRANT EXECUTE ON FUNCTION tenant_definir_devise(text) TO app_rw;
