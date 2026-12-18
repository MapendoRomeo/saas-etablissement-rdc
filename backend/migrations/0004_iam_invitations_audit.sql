-- Migration 0004 (US-02-01) : invitations, journal d'audit append-only et
-- chemins applicatifs explicites vers les tables de plateforme.
--
--   * tenant_invitations : invitation à rejoindre un tenant (tenant, e-mail,
--     rôle prévu, jeton haché, expiration). Aucune invitation active en double
--     pour un e-mail/tenant (index unique partiel sur le statut `pending`).
--   * audit_events      : socle du journal d'audit (architecture § 13.4) ;
--     `app_rw` ne reçoit que SELECT et INSERT (append-only, aucun UPDATE ni
--     DELETE). Le journal complet est étendu par US-18-01.
--   * iam_trouver_utilisateur / iam_creer_utilisateur / iam_activer_utilisateur
--     / iam_etat_tenant : fonctions SECURITY DEFINER, seuls chemins explicites
--     permettant au rôle applicatif de lire/écrire `users` et de lire le statut
--     de `tenants` sans privilège direct sur ces tables de plateforme.
--
-- Les deux tables sont métier : `tenant_id NOT NULL`, clé primaire composite
-- `(tenant_id, id)` (US-04-02), RLS activée ET forcée avec politique
-- `tenant_isolation` (US-04-01).

CREATE TABLE tenant_invitations (
    id          uuid        NOT NULL,
    tenant_id   uuid        NOT NULL REFERENCES tenants (id),
    email       text        NOT NULL,
    role_code   text        NOT NULL,
    token_hash  text        NOT NULL,
    status      text        NOT NULL DEFAULT 'pending',
    invited_by  uuid        REFERENCES users (id),
    expires_at  timestamptz NOT NULL,
    accepted_at timestamptz,
    accepted_by uuid        REFERENCES users (id),
    revoked_at  timestamptz,
    created_at  timestamptz NOT NULL DEFAULT now(),
    updated_at  timestamptz NOT NULL DEFAULT now(),
    version     bigint      NOT NULL DEFAULT 1,
    PRIMARY KEY (tenant_id, id),
    CONSTRAINT tenant_invitations_status_check
        CHECK (status IN ('pending', 'accepted', 'revoked', 'expired')),
    CONSTRAINT tenant_invitations_email_check
        CHECK (
            email = lower(email)
            AND char_length(email) BETWEEN 3 AND 254
            AND email ~ '^[^@[:space:]]+@[^@[:space:]]+\.[^@[:space:]]+$'
        ),
    CONSTRAINT tenant_invitations_role_code_check
        CHECK (role_code ~ '^[A-Z][A-Z0-9_]{1,63}$'),
    CONSTRAINT tenant_invitations_token_hash_check
        CHECK (token_hash ~ '^[0-9a-f]{64}$'),
    CONSTRAINT tenant_invitations_expiration_check
        CHECK (expires_at > created_at),
    CONSTRAINT tenant_invitations_accepted_coherence_check
        CHECK ((status = 'accepted') = (accepted_at IS NOT NULL)),
    CONSTRAINT tenant_invitations_revoked_coherence_check
        CHECK ((status = 'revoked') = (revoked_at IS NOT NULL))
);

-- Unicité globale du jeton (recherche par hachage) et unicité d'une
-- invitation active par e-mail/tenant (domaine : aucune invitation active en
-- double pour un e-mail/tenant).
CREATE UNIQUE INDEX tenant_invitations_token_hash_unique
    ON tenant_invitations (token_hash);
CREATE UNIQUE INDEX tenant_invitations_pending_email_unique
    ON tenant_invitations (tenant_id, email)
    WHERE status = 'pending';
CREATE INDEX tenant_invitations_email_idx
    ON tenant_invitations (tenant_id, email);

ALTER TABLE tenant_invitations ENABLE ROW LEVEL SECURITY;
ALTER TABLE tenant_invitations FORCE ROW LEVEL SECURITY;

CREATE POLICY tenant_isolation ON tenant_invitations
    USING (tenant_id = current_setting('app.tenant_id')::uuid)
    WITH CHECK (tenant_id = current_setting('app.tenant_id')::uuid);

GRANT SELECT, INSERT, UPDATE, DELETE ON tenant_invitations TO app_rw;

CREATE TABLE audit_events (
    id            uuid        NOT NULL,
    tenant_id     uuid        NOT NULL REFERENCES tenants (id),
    actor_user_id uuid        REFERENCES users (id),
    action        text        NOT NULL,
    resource_type text        NOT NULL,
    resource_id   uuid,
    metadata      jsonb       NOT NULL DEFAULT '{}'::jsonb,
    request_id    text,
    created_at    timestamptz NOT NULL DEFAULT now(),
    PRIMARY KEY (tenant_id, id),
    CONSTRAINT audit_events_action_check
        CHECK (action ~ '^[a-z][a-z0-9_]*(\.[a-z][a-z0-9_]*)+$'),
    CONSTRAINT audit_events_resource_type_check
        CHECK (resource_type ~ '^[a-z][a-z0-9_]*$')
);

CREATE INDEX audit_events_tenant_created_idx
    ON audit_events (tenant_id, created_at);
CREATE INDEX audit_events_resource_idx
    ON audit_events (tenant_id, resource_type, resource_id);
CREATE INDEX audit_events_actor_idx
    ON audit_events (tenant_id, actor_user_id);

ALTER TABLE audit_events ENABLE ROW LEVEL SECURITY;
ALTER TABLE audit_events FORCE ROW LEVEL SECURITY;

CREATE POLICY tenant_isolation ON audit_events
    USING (tenant_id = current_setting('app.tenant_id')::uuid)
    WITH CHECK (tenant_id = current_setting('app.tenant_id')::uuid);

-- Journal append-only (FR-AUD-002) : le rôle applicatif ne peut qu'insérer et
-- lire, jamais modifier ni supprimer une entrée.
GRANT SELECT, INSERT ON audit_events TO app_rw;

-- Chemins applicatifs explicites vers les tables de plateforme (architecture
-- § 6.3) : `app_rw` conserve zéro privilège direct sur `users` et `tenants`.
CREATE OR REPLACE FUNCTION iam_trouver_utilisateur(p_email text)
RETURNS TABLE (user_id uuid, statut text)
LANGUAGE sql
STABLE
SECURITY DEFINER
SET search_path = public, pg_temp
AS $$
    SELECT u.id, u.status
    FROM public.users u
    WHERE lower(u.email) = lower(trim(p_email));
$$;

CREATE OR REPLACE FUNCTION iam_creer_utilisateur(
    p_id uuid,
    p_email text,
    p_password_hash text
)
RETURNS void
LANGUAGE sql
VOLATILE
SECURITY DEFINER
SET search_path = public, pg_temp
AS $$
    INSERT INTO public.users (id, email, password_hash, status)
    VALUES (p_id, lower(trim(p_email)), p_password_hash, 'active');
$$;

CREATE OR REPLACE FUNCTION iam_activer_utilisateur(
    p_id uuid,
    p_password_hash text
)
RETURNS boolean
LANGUAGE plpgsql
VOLATILE
SECURITY DEFINER
SET search_path = public, pg_temp
AS $$
DECLARE
    lignes integer;
BEGIN
    UPDATE public.users
    SET password_hash = p_password_hash,
        status = 'active',
        updated_at = now(),
        version = version + 1
    WHERE id = p_id AND status = 'invited';
    GET DIAGNOSTICS lignes = ROW_COUNT;
    RETURN lignes > 0;
END;
$$;

CREATE OR REPLACE FUNCTION iam_etat_tenant(p_tenant_id uuid)
RETURNS text
LANGUAGE sql
STABLE
SECURITY DEFINER
SET search_path = public, pg_temp
AS $$
    SELECT t.status
    FROM public.tenants t
    WHERE t.id = p_tenant_id;
$$;

REVOKE ALL ON FUNCTION iam_trouver_utilisateur(text) FROM PUBLIC;
REVOKE ALL ON FUNCTION iam_creer_utilisateur(uuid, text, text) FROM PUBLIC;
REVOKE ALL ON FUNCTION iam_activer_utilisateur(uuid, text) FROM PUBLIC;
REVOKE ALL ON FUNCTION iam_etat_tenant(uuid) FROM PUBLIC;

GRANT EXECUTE ON FUNCTION iam_trouver_utilisateur(text) TO app_rw;
GRANT EXECUTE ON FUNCTION iam_creer_utilisateur(uuid, text, text) TO app_rw;
GRANT EXECUTE ON FUNCTION iam_activer_utilisateur(uuid, text) TO app_rw;
GRANT EXECUTE ON FUNCTION iam_etat_tenant(uuid) TO app_rw;
