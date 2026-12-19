-- Migration 0009 (US-02-06) : appareils des sessions (adresse IP, agent),
-- liste des sessions de l'utilisateur connecté et révocation « toutes les
-- autres » (FR-AUTH-003, FR-IAM-013, UX-AUTH-08, architecture § 7.2).
--
--   * sessions : ajout de `ip_address` (inet, nullable) et `user_agent`
--     (texte borné à 512 caractères, nullable) capturés à la création de la
--     session à partir des en-têtes de la requête (BFF → API). Colonnes
--     facultatives pour les lignes existantes (migration sans rétro-remplissage).
--   * iam_creer_session : remplacée (signature étendue) pour enregistrer
--     l'adresse IP validée et l'agent normalisé de l'appareil.
--   * iam_lister_sessions : retourne uniquement les sessions actives et
--     utilisables de l'utilisateur demandé (compte, établissement et
--     appartenance actifs, session et rafraîchissement non expirés), avec
--     date de création, dernière activité, expiration, IP, agent et indication
--     de la session courante. Le filtrage par `p_user_id` est la seule
--     autorisation : aucune session d'un autre utilisateur n'est retournée.
--   * iam_revoquer_autres_sessions : révoque toutes les sessions actives de
--     l'utilisateur sauf la session courante (raison « user_revoked_others »),
--     en incrémentant leur version pour invalider immédiatement les jetons
--     d'accès en cours. La révocation d'une session unique réutilise
--     `iam_revoquer_session` (migration 0007, raison « user_revoked »).
--
-- Toute révocation prend effet immédiatement : `iam_session_valide` exige
-- `status = 'active'` et la version attendue, et `iam_rafraichir_session`
-- refuse toute session révoquée. Aucun privilège direct pour `app_rw` :
-- seules les fonctions `SECURITY DEFINER` ci-dessous accèdent à la table.

ALTER TABLE sessions
    ADD COLUMN ip_address inet,
    ADD COLUMN user_agent text;

ALTER TABLE sessions
    ADD CONSTRAINT sessions_user_agent_longueur_check
        CHECK (user_agent IS NULL OR char_length(user_agent) <= 512);

-- Remplace la version à six paramètres de la migration 0007.
DROP FUNCTION iam_creer_session(uuid, uuid, uuid, uuid, text, integer);

CREATE OR REPLACE FUNCTION iam_creer_session(
    p_session_id uuid,
    p_user_id uuid,
    p_tenant_id uuid,
    p_membership_id uuid,
    p_refresh_token_hash text,
    p_duree_secondes integer,
    p_adresse_ip text,
    p_agent text
)
RETURNS boolean
LANGUAGE plpgsql
VOLATILE
SECURITY DEFINER
SET search_path = public, pg_temp
AS $$
DECLARE
    v_autorise boolean;
    v_ip inet;
    v_agent text;
BEGIN
    IF p_duree_secondes IS NULL OR p_duree_secondes < 1 THEN
        RETURN false;
    END IF;

    IF p_adresse_ip IS NOT NULL AND btrim(p_adresse_ip) <> '' THEN
        BEGIN
            v_ip := btrim(p_adresse_ip)::inet;
        EXCEPTION WHEN invalid_text_representation THEN
            v_ip := NULL;
        END;
    END IF;

    v_agent := NULLIF(left(btrim(COALESCE(p_agent, '')), 512), '');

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
        expires_at,
        ip_address,
        user_agent
    )
    VALUES (
        p_session_id,
        p_user_id,
        p_tenant_id,
        p_membership_id,
        p_refresh_token_hash,
        now() + make_interval(secs => p_duree_secondes),
        now() + make_interval(secs => p_duree_secondes),
        v_ip,
        v_agent
    );

    RETURN true;
END;
$$;

CREATE OR REPLACE FUNCTION iam_lister_sessions(
    p_user_id uuid,
    p_session_courante uuid
)
RETURNS TABLE (
    session_id uuid,
    tenant_id uuid,
    tenant_nom text,
    membership_id uuid,
    creee_le text,
    derniere_activite_le text,
    expire_le text,
    adresse_ip text,
    agent text,
    est_courante boolean
)
LANGUAGE sql
STABLE
SECURITY DEFINER
SET search_path = public, pg_temp
AS $$
    SELECT s.id,
           s.tenant_id,
           t.name,
           s.membership_id,
           to_char(s.created_at AT TIME ZONE 'UTC', 'YYYY-MM-DD"T"HH24:MI:SS"Z"'),
           to_char(s.last_activity_at AT TIME ZONE 'UTC', 'YYYY-MM-DD"T"HH24:MI:SS"Z"'),
           to_char(s.expires_at AT TIME ZONE 'UTC', 'YYYY-MM-DD"T"HH24:MI:SS"Z"'),
           host(s.ip_address),
           s.user_agent,
           (s.id = p_session_courante)
    FROM public.sessions s
    JOIN public.tenants t ON t.id = s.tenant_id
    JOIN public.tenant_memberships tm
      ON tm.id = s.membership_id
     AND tm.user_id = s.user_id
     AND tm.tenant_id = s.tenant_id
    JOIN public.users u ON u.id = s.user_id
    WHERE s.user_id = p_user_id
      AND s.status = 'active'
      AND s.expires_at > now()
      AND s.refresh_expires_at > now()
      AND tm.status = 'active'
      AND t.status = 'active'
      AND u.status = 'active'
    ORDER BY s.last_activity_at DESC, s.created_at DESC, s.id;
$$;

CREATE OR REPLACE FUNCTION iam_revoquer_autres_sessions(
    p_user_id uuid,
    p_session_courante uuid,
    p_raison text
)
RETURNS TABLE (session_id uuid, tenant_id uuid, membership_id uuid)
LANGUAGE plpgsql
VOLATILE
SECURITY DEFINER
SET search_path = public, pg_temp
AS $$
BEGIN
    IF p_user_id IS NULL
       OR p_session_courante IS NULL
       OR p_raison IS NULL
       OR p_raison !~ '^[a-z][a-z0-9_]{1,63}$' THEN
        RETURN;
    END IF;

    RETURN QUERY
    UPDATE public.sessions s
    SET status = 'revoked',
        revoked_at = now(),
        revoked_reason = p_raison,
        version = s.version + 1
    WHERE s.user_id = p_user_id
      AND s.id <> p_session_courante
      AND s.status = 'active'
      AND s.expires_at > now()
    RETURNING s.id, s.tenant_id, s.membership_id;
END;
$$;

REVOKE ALL ON FUNCTION iam_creer_session(uuid, uuid, uuid, uuid, text, integer, text, text) FROM PUBLIC;
REVOKE ALL ON FUNCTION iam_lister_sessions(uuid, uuid) FROM PUBLIC;
REVOKE ALL ON FUNCTION iam_revoquer_autres_sessions(uuid, uuid, text) FROM PUBLIC;

GRANT EXECUTE ON FUNCTION iam_creer_session(uuid, uuid, uuid, uuid, text, integer, text, text) TO app_rw;
GRANT EXECUTE ON FUNCTION iam_lister_sessions(uuid, uuid) TO app_rw;
GRANT EXECUTE ON FUNCTION iam_revoquer_autres_sessions(uuid, uuid, text) TO app_rw;
