-- Migration 0007 (US-02-04) : sessions scopées tenant, jetons d'accès et de
-- rafraîchissement, sélection et bascule d'établissement.
--
--   * sessions : sessions serveur liées à un compte global (`users`), un
--     établissement (`tenants`) et une appartenance active
--     (`tenant_memberships`). Seul le hachage SHA-256 du jeton de
--     rafraîchissement est stocké (`refresh_token_hash`) ; le jeton brut
--     n'est remis qu'au client. `version` permet de refuser immédiatement un
--     jeton d'accès dont la session a changé d'état. Table de plateforme
--     (comme `users`, `tenants`, `login_throttles`, `email_verifications`) :
--     aucune donnée métier de tenant hors identifiants, aucun accès direct
--     pour `app_rw`, uniquement les fonctions `iam_*` explicites ci-dessous.
--   * iam_autoriser_acces_tenant : vérifie qu'un utilisateur actif possède
--     une appartenance active dans un établissement actif et retourne
--     l'appartenance, le nom du tenant et l'e-mail normalisé (re-vérification
--     serveur à chaque sélection/bascule, UX-AUTH-02).
--   * iam_creer_session : crée une session uniquement si l'appartenance est
--     active et le tenant actif (double contrôle avec l'API).
--   * iam_session_valide : valide un jeton d'accès côté serveur (session
--     active, non expirée, version inchangée, compte actif, tenant actif et
--     appartenance toujours active). Toute révocation d'appartenance ou
--     suspension de tenant refuse donc le jeton immédiatement, sans attendre
--     son expiration (US-02-04, FR-AUTH-008).
--   * iam_revoquer_session : révoque une session active (déconnexion, bascule
--     d'établissement) et incrémente sa version.
--
-- Le jeton d'accès JWT est signé côté application (HS256) et ne porte aucune
-- permission détaillée (architecture § 7.2) : seuls `sub`, `sid`, `tenant_id`,
-- `ver`, `jti`, `iat` et `exp` sont vérifiés, puis confrontés à l'état serveur
-- via `iam_session_valide`. La rotation des jetons de rafraîchissement, la
-- détection de réutilisation et la révocation de masse sont livrées par
-- US-02-05.

CREATE TABLE sessions (
    id                  uuid        PRIMARY KEY,
    user_id             uuid        NOT NULL REFERENCES users (id) ON DELETE CASCADE,
    tenant_id           uuid        NOT NULL REFERENCES tenants (id),
    membership_id       uuid        NOT NULL,
    refresh_token_hash  text        NOT NULL,
    refresh_expires_at  timestamptz NOT NULL,
    expires_at          timestamptz NOT NULL,
    status              text        NOT NULL DEFAULT 'active',
    revoked_at          timestamptz,
    revoked_reason      text,
    created_at          timestamptz NOT NULL DEFAULT now(),
    last_activity_at    timestamptz NOT NULL DEFAULT now(),
    version             bigint      NOT NULL DEFAULT 1,
    CONSTRAINT sessions_refresh_token_hash_unique UNIQUE (refresh_token_hash),
    CONSTRAINT sessions_refresh_token_hash_check CHECK (refresh_token_hash ~ '^[0-9a-f]{64}$'),
    CONSTRAINT sessions_status_check CHECK (status IN ('active', 'revoked')),
    CONSTRAINT sessions_revoked_coherence_check
        CHECK ((status = 'revoked') = (revoked_at IS NOT NULL)),
    CONSTRAINT sessions_revoked_reason_check
        CHECK (revoked_reason IS NULL OR revoked_reason ~ '^[a-z][a-z0-9_]{1,63}$'),
    CONSTRAINT sessions_expiration_check
        CHECK (refresh_expires_at > created_at AND expires_at >= refresh_expires_at)
);

CREATE INDEX sessions_user_idx ON sessions (user_id, created_at DESC);
CREATE INDEX sessions_tenant_idx ON sessions (tenant_id);
CREATE INDEX sessions_membership_idx ON sessions (membership_id);

-- Aucun privilège direct pour le rôle applicatif : la table n'est atteinte que
-- par les fonctions SECURITY DEFINER ci-dessous.
REVOKE ALL ON TABLE sessions FROM PUBLIC;
REVOKE ALL ON TABLE sessions FROM app_rw;

CREATE OR REPLACE FUNCTION iam_autoriser_acces_tenant(
    p_user_id uuid,
    p_tenant_id uuid
)
RETURNS TABLE (membership_id uuid, tenant_nom text, email text)
LANGUAGE sql
STABLE
SECURITY DEFINER
SET search_path = public, pg_temp
AS $$
    SELECT tm.id, t.name, lower(u.email)
    FROM public.tenant_memberships tm
    JOIN public.tenants t ON t.id = tm.tenant_id
    JOIN public.users u ON u.id = tm.user_id
    WHERE tm.user_id = p_user_id
      AND tm.tenant_id = p_tenant_id
      AND tm.status = 'active'
      AND t.status = 'active'
      AND u.status = 'active';
$$;

CREATE OR REPLACE FUNCTION iam_creer_session(
    p_session_id uuid,
    p_user_id uuid,
    p_tenant_id uuid,
    p_membership_id uuid,
    p_refresh_token_hash text,
    p_duree_secondes integer
)
RETURNS boolean
LANGUAGE plpgsql
VOLATILE
SECURITY DEFINER
SET search_path = public, pg_temp
AS $$
DECLARE
    v_autorise boolean;
BEGIN
    IF p_duree_secondes IS NULL OR p_duree_secondes < 1 THEN
        RETURN false;
    END IF;

    SELECT EXISTS (
        SELECT 1
        FROM public.tenant_memberships tm
        JOIN public.tenants t ON t.id = tm.tenant_id
        JOIN public.users u ON u.id = tm.user_id
        WHERE tm.id = p_membership_id
          AND tm.user_id = p_user_id
          AND tm.tenant_id = p_tenant_id
          AND tm.status = 'active'
          AND t.status = 'active'
          AND u.status = 'active'
    ) INTO v_autorise;

    IF NOT v_autorise THEN
        RETURN false;
    END IF;

    INSERT INTO public.sessions (
        id,
        user_id,
        tenant_id,
        membership_id,
        refresh_token_hash,
        refresh_expires_at,
        expires_at
    )
    VALUES (
        p_session_id,
        p_user_id,
        p_tenant_id,
        p_membership_id,
        p_refresh_token_hash,
        now() + make_interval(secs => p_duree_secondes),
        now() + make_interval(secs => p_duree_secondes)
    );

    RETURN true;
END;
$$;

CREATE OR REPLACE FUNCTION iam_session_valide(
    p_session_id uuid,
    p_user_id uuid,
    p_tenant_id uuid,
    p_version bigint
)
RETURNS TABLE (membership_id uuid, tenant_nom text, email text)
LANGUAGE sql
STABLE
SECURITY DEFINER
SET search_path = public, pg_temp
AS $$
    SELECT tm.id, t.name, lower(u.email)
    FROM public.sessions s
    JOIN public.users u ON u.id = s.user_id
    JOIN public.tenants t ON t.id = s.tenant_id
    JOIN public.tenant_memberships tm
      ON tm.id = s.membership_id
     AND tm.tenant_id = s.tenant_id
     AND tm.user_id = s.user_id
    WHERE s.id = p_session_id
      AND s.user_id = p_user_id
      AND s.tenant_id = p_tenant_id
      AND s.status = 'active'
      AND s.version = p_version
      AND s.expires_at > now()
      AND u.status = 'active'
      AND t.status = 'active'
      AND tm.status = 'active';
$$;

CREATE OR REPLACE FUNCTION iam_revoquer_session(
    p_session_id uuid,
    p_user_id uuid,
    p_raison text
)
RETURNS TABLE (tenant_id uuid, membership_id uuid)
LANGUAGE sql
VOLATILE
SECURITY DEFINER
SET search_path = public, pg_temp
AS $$
    UPDATE public.sessions s
    SET status = 'revoked',
        revoked_at = now(),
        revoked_reason = p_raison,
        version = s.version + 1
    WHERE s.id = p_session_id
      AND s.user_id = p_user_id
      AND s.status = 'active'
    RETURNING s.tenant_id, s.membership_id;
$$;

REVOKE ALL ON FUNCTION iam_autoriser_acces_tenant(uuid, uuid) FROM PUBLIC;
REVOKE ALL ON FUNCTION iam_creer_session(uuid, uuid, uuid, uuid, text, integer) FROM PUBLIC;
REVOKE ALL ON FUNCTION iam_session_valide(uuid, uuid, uuid, bigint) FROM PUBLIC;
REVOKE ALL ON FUNCTION iam_revoquer_session(uuid, uuid, text) FROM PUBLIC;

GRANT EXECUTE ON FUNCTION iam_autoriser_acces_tenant(uuid, uuid) TO app_rw;
GRANT EXECUTE ON FUNCTION iam_creer_session(uuid, uuid, uuid, uuid, text, integer) TO app_rw;
GRANT EXECUTE ON FUNCTION iam_session_valide(uuid, uuid, uuid, bigint) TO app_rw;
GRANT EXECUTE ON FUNCTION iam_revoquer_session(uuid, uuid, text) TO app_rw;
