-- Migration 0017 (US-18-01) : journal d'audit complet et append-only renforcé
-- (FR-AUD-001, FR-AUD-002, FR-AUD-007, architecture § 13.4).
--
--   * audit_events : ajout de `before_data` et `after_data` (valeurs avant et
--     après la modification, objets JSON, données sensibles masquées par
--     l'application), `ip_address` (adresse IP cliente validée, type inet) et
--     `device` (libellé d'appareil borné à 128 caractères). Colonnes
--     facultatives pour les lignes existantes (migration sans rétro-remplissage).
--   * Index complémentaires : `(tenant_id, action, created_at DESC)` pour les
--     filtres par action et `(tenant_id, request_id)` pour corréler une entrée
--     à sa requête ; les index `(tenant_id, created_at)`,
--     `(tenant_id, actor_user_id)` et
--     `(tenant_id, resource_type, resource_id)` de la migration 0004 couvrent
--     tenant, date, acteur et ressource.
--   * Append-only (FR-AUD-002, FR-AUD-007) : au retrait des privilèges
--     UPDATE/DELETE/TRUNCATE pour `app_rw` (migration 0004) s'ajoute un
--     déclencheur qui refuse toute modification, suppression ou troncature,
--     y compris avec le rôle propriétaire de la table. Le journal reste
--     physiquement distinct des logs techniques (table dédiée, jamais émise
--     par l'observabilité).

ALTER TABLE audit_events
    ADD COLUMN before_data jsonb,
    ADD COLUMN after_data jsonb,
    ADD COLUMN ip_address inet,
    ADD COLUMN device text;

ALTER TABLE audit_events
    ADD CONSTRAINT audit_events_before_data_object_check
        CHECK (before_data IS NULL OR jsonb_typeof(before_data) = 'object'),
    ADD CONSTRAINT audit_events_after_data_object_check
        CHECK (after_data IS NULL OR jsonb_typeof(after_data) = 'object'),
    ADD CONSTRAINT audit_events_device_longueur_check
        CHECK (device IS NULL OR char_length(device) BETWEEN 1 AND 128);

CREATE INDEX audit_events_tenant_action_created_idx
    ON audit_events (tenant_id, action, created_at DESC);
CREATE INDEX audit_events_tenant_request_idx
    ON audit_events (tenant_id, request_id)
    WHERE request_id IS NOT NULL;

COMMENT ON COLUMN audit_events.before_data IS
    'Valeurs avant modification (données sensibles masquées) — US-18-01';
COMMENT ON COLUMN audit_events.after_data IS
    'Valeurs après modification (données sensibles masquées) — US-18-01';
COMMENT ON COLUMN audit_events.ip_address IS
    'Adresse IP cliente validée (en-têtes de proxy de confiance) — US-18-01';
COMMENT ON COLUMN audit_events.device IS
    'Libellé d''appareil dérivé de l''agent utilisateur — US-18-01';

-- Refuse toute tentative d'altération du journal d'audit, quel que soit le
-- rôle (le rôle applicatif `app_rw` ne détient déjà ni UPDATE ni DELETE ni
-- TRUNCATE). Le code SQLSTATE 42501 est le même que le refus de privilège
-- attendu par les tests existants.
CREATE FUNCTION audit_events_refuser_alteration()
RETURNS trigger
LANGUAGE plpgsql
SET search_path = public, pg_temp
AS $$
BEGIN
    RAISE EXCEPTION 'audit_events est append-only : modification et suppression interdites'
        USING ERRCODE = 'insufficient_privilege';
END;
$$;

REVOKE ALL ON FUNCTION audit_events_refuser_alteration() FROM PUBLIC;
GRANT EXECUTE ON FUNCTION audit_events_refuser_alteration() TO app_rw;

CREATE TRIGGER audit_events_append_only_update_delete
    BEFORE UPDATE OR DELETE ON audit_events
    FOR EACH ROW EXECUTE FUNCTION audit_events_refuser_alteration();

CREATE TRIGGER audit_events_append_only_truncate
    BEFORE TRUNCATE ON audit_events
    FOR EACH STATEMENT EXECUTE FUNCTION audit_events_refuser_alteration();
