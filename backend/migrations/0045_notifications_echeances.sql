-- Migration 0045 (US-16-02) : notifications qui dépendent d'une date, et alerte
-- de connexion depuis un appareil jamais vu.

-- Échéances déjà signalées (facture en retard, contrat à terme). La ligne est
-- écrite dans la transaction qui dépose la notification : sa contrainte
-- d'unicité garantit un seul message par échéance, même si le worker redémarre
-- ou tourne en double.
CREATE TABLE deadline_notices (
    id                uuid        NOT NULL,
    tenant_id         uuid        NOT NULL REFERENCES tenants (id),
    notification_type text        NOT NULL,
    subject_id        uuid        NOT NULL,
    due_date          date        NOT NULL,
    created_at        timestamptz NOT NULL DEFAULT now(),
    PRIMARY KEY (tenant_id, id),
    CONSTRAINT deadline_notices_unique
        UNIQUE (tenant_id, notification_type, subject_id, due_date),
    CONSTRAINT deadline_notices_type_check
        CHECK (notification_type ~ '^[a-z_]+(\.[a-z_]+)+$')
);
SELECT isoler_table('deadline_notices', true);

-- Établissements actifs dont l'abonnement ouvre le module. Les tâches horaires
-- du worker les parcourent, chacun dans son propre contexte : `app_rw` ne lit
-- pas `tenants`.
CREATE FUNCTION etablissements_actifs(p_module text)
RETURNS SETOF uuid
LANGUAGE sql STABLE SECURITY DEFINER SET search_path = public, pg_temp AS $$
    SELECT t.id FROM tenants t
     WHERE t.status = 'active' AND saas_module_ouvert(t.id, p_module)
     ORDER BY t.id;
$$;
REVOKE ALL ON FUNCTION etablissements_actifs(text) FROM PUBLIC;
GRANT EXECUTE ON FUNCTION etablissements_actifs(text) TO app_rw;

-- Agents des sessions ouvertes par le même compte avant celle-ci, tous
-- établissements confondus. Une connexion depuis un appareil absent de cette
-- liste est signalée au titulaire du compte.
CREATE FUNCTION iam_appareils_precedents(p_session_id uuid)
RETURNS TABLE (agent text)
LANGUAGE sql STABLE SECURITY DEFINER SET search_path = public, pg_temp AS $$
    SELECT DISTINCT avant.user_agent
      FROM public.sessions s
      JOIN public.sessions avant
        ON avant.user_id = s.user_id AND (avant.created_at, avant.id) < (s.created_at, s.id)
     WHERE s.id = p_session_id;
$$;
REVOKE ALL ON FUNCTION iam_appareils_precedents(uuid) FROM PUBLIC;
GRANT EXECUTE ON FUNCTION iam_appareils_precedents(uuid) TO app_rw;
