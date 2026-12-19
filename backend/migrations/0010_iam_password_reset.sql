-- Migration 0010 (US-02-07) : réinitialisation de mot de passe oublié
-- (FR-AUTH-004, UX-AUTH-05, architecture § 7.2) — jeton à usage unique, haché
-- SHA-256 et expirant rapidement.
--
--   * password_reset_tokens : jetons de réinitialisation par compte global
--     (hachage SHA-256 du jeton — jamais le jeton en clair, aucune PII). Table
--     de plateforme (comme users/tenants/email_verifications) : aucune donnée
--     de tenant, aucun accès direct pour `app_rw`. Un seul jeton actif à la
--     fois par utilisateur (les jetons non consommés précédents sont invalidés
--     à chaque émission). Un jeton consommé n'est jamais rejouable, qu'il ait
--     abouti (`reinitialise`), expiré (`expire`) ou été invalidé par une
--     nouvelle émission.
--   * iam_preparer_reinitialisation_mot_de_passe : émet (ou non) un jeton pour
--     un compte actif ; retourne `false` sinon (compte inconnu ou désactivé —
--     aucune énumération).
--   * iam_consommer_reinitialisation_mot_de_passe : consomme un jeton de façon
--     atomique (`FOR UPDATE`), met à jour `users.password_hash` (hachage
--     Argon2id fourni par l'API), invalide les autres jetons non consommés et
--     révoque toutes les sessions actives de l'utilisateur (raison
--     « password_reset », toutes appartenances) en retournant leurs
--     identifiants pour l'audit par tenant. Retourne l'état (`reinitialise`,
--     `expire` ou `invalide`).

CREATE TABLE password_reset_tokens (
    token_hash  text        PRIMARY KEY,
    user_id     uuid        NOT NULL REFERENCES users (id) ON DELETE CASCADE,
    expires_at  timestamptz NOT NULL,
    consumed_at timestamptz,
    created_at  timestamptz NOT NULL DEFAULT now(),
    CONSTRAINT password_reset_tokens_token_hash_check CHECK (token_hash ~ '^[0-9a-f]{64}$'),
    CONSTRAINT password_reset_tokens_expiration_check CHECK (expires_at > created_at)
);

CREATE INDEX password_reset_tokens_user_idx
    ON password_reset_tokens (user_id, created_at DESC);

-- Aucun privilège direct pour le rôle applicatif : la table n'est atteinte que
-- par les fonctions SECURITY DEFINER ci-dessous.
REVOKE ALL ON TABLE password_reset_tokens FROM PUBLIC;
REVOKE ALL ON TABLE password_reset_tokens FROM app_rw;

CREATE OR REPLACE FUNCTION iam_preparer_reinitialisation_mot_de_passe(
    p_user_id uuid,
    p_token_hash text,
    p_expiration_minutes integer
)
RETURNS boolean
LANGUAGE plpgsql
VOLATILE
SECURITY DEFINER
SET search_path = public, pg_temp
AS $$
DECLARE
    v_lignes integer;
BEGIN
    SELECT count(*)
      INTO v_lignes
      FROM public.users u
     WHERE u.id = p_user_id
       AND u.status = 'active';

    IF v_lignes = 0 OR p_expiration_minutes IS NULL OR p_expiration_minutes < 1 THEN
        RETURN false;
    END IF;

    -- Un seul jeton actif par utilisateur : les jetons non consommés
    -- précédents sont invalidés définitivement.
    UPDATE public.password_reset_tokens
    SET consumed_at = now()
    WHERE user_id = p_user_id
      AND consumed_at IS NULL;

    INSERT INTO public.password_reset_tokens (token_hash, user_id, expires_at)
    VALUES (
        p_token_hash,
        p_user_id,
        now() + make_interval(mins => p_expiration_minutes)
    );

    RETURN true;
END;
$$;

CREATE OR REPLACE FUNCTION iam_consommer_reinitialisation_mot_de_passe(
    p_token_hash text,
    p_password_hash text
)
RETURNS TABLE (
    statut text,
    user_id uuid,
    email text,
    sessions_revoquees jsonb
)
LANGUAGE plpgsql
VOLATILE
SECURITY DEFINER
SET search_path = public, pg_temp
AS $$
DECLARE
    v_user_id uuid;
    v_expires timestamptz;
    v_consumed timestamptz;
    v_email text;
    v_sessions jsonb;
BEGIN
    SELECT prt.user_id, prt.expires_at, prt.consumed_at, lower(u.email)
      INTO v_user_id, v_expires, v_consumed, v_email
      FROM public.password_reset_tokens prt
      JOIN public.users u ON u.id = prt.user_id
     WHERE prt.token_hash = p_token_hash
       AND u.status = 'active'
       FOR UPDATE OF prt;

    IF NOT FOUND
       OR v_consumed IS NOT NULL
       OR p_password_hash IS NULL
       OR btrim(p_password_hash) = '' THEN
        RETURN QUERY SELECT 'invalide'::text, NULL::uuid, NULL::text, '[]'::jsonb;
        RETURN;
    END IF;

    UPDATE public.password_reset_tokens
    SET consumed_at = now()
    WHERE token_hash = p_token_hash;

    IF v_expires <= now() THEN
        RETURN QUERY SELECT 'expire'::text, v_user_id, v_email, '[]'::jsonb;
        RETURN;
    END IF;

    UPDATE public.users
    SET password_hash = p_password_hash,
        updated_at = now(),
        version = version + 1
    WHERE id = v_user_id;

    -- Tout autre jeton encore actif du compte devient définitivement invalide.
    -- (Alias et colonnes qualifiées : `user_id` est aussi une colonne de
    -- `RETURNS TABLE`, une référence non qualifiée serait ambiguë.)
    UPDATE public.password_reset_tokens AS prt
    SET consumed_at = now()
    WHERE prt.user_id = v_user_id
      AND prt.consumed_at IS NULL;

    -- Toutes les sessions actives du compte (toutes appartenances confondues)
    -- sont révoquées immédiatement : un jeton d'accès ou de rafraîchissement
    -- émis avant la réinitialisation ne peut plus servir.
    WITH revoquees AS (
        UPDATE public.sessions s
        SET status = 'revoked',
            revoked_at = now(),
            revoked_reason = 'password_reset',
            version = s.version + 1
        WHERE s.user_id = v_user_id
          AND s.status = 'active'
          AND s.expires_at > now()
        RETURNING s.id, s.tenant_id, s.membership_id
    )
    SELECT COALESCE(
               jsonb_agg(
                   jsonb_build_object(
                       'session_id', r.id,
                       'tenant_id', r.tenant_id,
                       'membership_id', r.membership_id
                   ) ORDER BY r.id
               ),
               '[]'::jsonb
           )
      INTO v_sessions
      FROM revoquees r;

    RETURN QUERY SELECT 'reinitialise'::text, v_user_id, v_email, v_sessions;
END;
$$;

REVOKE ALL ON FUNCTION iam_preparer_reinitialisation_mot_de_passe(uuid, text, integer) FROM PUBLIC;
REVOKE ALL ON FUNCTION iam_consommer_reinitialisation_mot_de_passe(text, text) FROM PUBLIC;

GRANT EXECUTE ON FUNCTION iam_preparer_reinitialisation_mot_de_passe(uuid, text, integer) TO app_rw;
GRANT EXECUTE ON FUNCTION iam_consommer_reinitialisation_mot_de_passe(text, text) TO app_rw;
