-- Migration 0006 (US-02-03) : vérification d'adresse e-mail (FR-AUTH-005,
-- UX-AUTH-06) — jeton à usage unique, haché SHA-256 et expirant.
--
--   * email_verifications : jetons de vérification par compte global (hachage
--     SHA-256 du jeton — jamais le jeton en clair, aucune PII). Table de
--     plateforme (comme users/tenants/login_throttles) : aucune donnée de
--     tenant, aucun accès direct pour `app_rw`. Un seul jeton actif à la fois
--     par utilisateur (les jetons non consommés précédents sont invalidés à
--     chaque émission). Un jeton consommé n'est jamais rejouable, qu'il ait
--     abouti (`verifie`), expiré (`expire`) ou été invalidé par une nouvelle
--     émission.
--   * iam_preparer_verification_email : émet (ou non) un jeton pour un compte
--     actif dont l'adresse n'est pas encore vérifiée ; retourne `false` sinon
--     (compte inconnu, désactivé ou déjà vérifié — aucune énumération).
--   * iam_consommer_verification_email : consomme un jeton de façon atomique
--     (`FOR UPDATE`), marque `users.email_verified_at` et retourne l'état
--     (`verifie`, `expire` ou `invalide`).

CREATE TABLE email_verifications (
    token_hash  text        PRIMARY KEY,
    user_id     uuid        NOT NULL REFERENCES users (id) ON DELETE CASCADE,
    expires_at  timestamptz NOT NULL,
    consumed_at timestamptz,
    created_at  timestamptz NOT NULL DEFAULT now(),
    CONSTRAINT email_verifications_token_hash_check CHECK (token_hash ~ '^[0-9a-f]{64}$'),
    CONSTRAINT email_verifications_expiration_check CHECK (expires_at > created_at)
);

CREATE INDEX email_verifications_user_idx
    ON email_verifications (user_id, created_at DESC);

-- Aucun privilège direct pour le rôle applicatif : la table n'est atteinte que
-- par les fonctions SECURITY DEFINER ci-dessous.
REVOKE ALL ON TABLE email_verifications FROM PUBLIC;
REVOKE ALL ON TABLE email_verifications FROM app_rw;

CREATE OR REPLACE FUNCTION iam_preparer_verification_email(
    p_user_id uuid,
    p_token_hash text,
    p_expiration_heures integer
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
       AND u.status = 'active'
       AND u.email_verified_at IS NULL;

    IF v_lignes = 0 OR p_expiration_heures < 1 THEN
        RETURN false;
    END IF;

    -- Un seul jeton actif par utilisateur : les jetons non consommés
    -- précédents sont invalidés définitivement.
    UPDATE public.email_verifications
    SET consumed_at = now()
    WHERE user_id = p_user_id
      AND consumed_at IS NULL;

    INSERT INTO public.email_verifications (token_hash, user_id, expires_at)
    VALUES (
        p_token_hash,
        p_user_id,
        now() + make_interval(hours => p_expiration_heures)
    );

    RETURN true;
END;
$$;

CREATE OR REPLACE FUNCTION iam_consommer_verification_email(p_token_hash text)
RETURNS TABLE (statut text, user_id uuid, email text)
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
BEGIN
    SELECT ev.user_id, ev.expires_at, ev.consumed_at, lower(u.email)
      INTO v_user_id, v_expires, v_consumed, v_email
      FROM public.email_verifications ev
      JOIN public.users u ON u.id = ev.user_id
     WHERE ev.token_hash = p_token_hash
       AND u.status = 'active'
       FOR UPDATE OF ev;

    IF NOT FOUND OR v_consumed IS NOT NULL THEN
        RETURN QUERY SELECT 'invalide'::text, NULL::uuid, NULL::text;
        RETURN;
    END IF;

    UPDATE public.email_verifications
    SET consumed_at = now()
    WHERE token_hash = p_token_hash;

    IF v_expires <= now() THEN
        RETURN QUERY SELECT 'expire'::text, v_user_id, v_email;
        RETURN;
    END IF;

    UPDATE public.users
    SET email_verified_at = COALESCE(email_verified_at, now()),
        updated_at = now(),
        version = version + 1
    WHERE id = v_user_id;

    RETURN QUERY SELECT 'verifie'::text, v_user_id, v_email;
END;
$$;

REVOKE ALL ON FUNCTION iam_preparer_verification_email(uuid, text, integer) FROM PUBLIC;
REVOKE ALL ON FUNCTION iam_consommer_verification_email(text) FROM PUBLIC;

GRANT EXECUTE ON FUNCTION iam_preparer_verification_email(uuid, text, integer) TO app_rw;
GRANT EXECUTE ON FUNCTION iam_consommer_verification_email(text) TO app_rw;
