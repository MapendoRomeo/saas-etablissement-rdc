-- Migration 0011 (US-02-08) : authentification multifacteur TOTP
-- (FR-AUTH-006, UX-AUTH-03, UX-AUTH-04, UX-AUTH-09, architecture § 7.2 et 7.4).
--
--   * global_role_assignments : rôles globaux de plateforme (SUPER_ADMIN,
--     SUPER_COMPTABLE) — socle minimal des rôles « sensibles » qui imposent le
--     MFA au MVP (le catalogue complet des rôles et permissions arrive avec
--     US-03-01 / E-05). Table de plateforme, aucun accès direct pour `app_rw`.
--   * mfa_credentials : secret TOTP chiffré au repos (AES-256-GCM côté API,
--     format `v1:<nonce_hex>:<chiffré_hex>`, clé dérivée de
--     `AUTH_MFA_ENCRYPTION_KEY` hors dépôt) par compte global. `enabled_at`
--     nul tant que l'enrôlement n'est pas confirmé par un code valide ;
--     `last_used_step` empêche la réutilisation d'un code (rejeu) sur la
--     fenêtre de tolérance ±1 pas.
--   * mfa_recovery_codes : codes de secours à usage unique (10 à l'activation),
--     affichés une seule fois en clair ; seuls leurs hachages SHA-256 sont
--     stockés (`code_hash`). Consommés définitivement (`used_at`).
--   * mfa_challenges : défis de connexion MFA (hash SHA-256 du ticket émis
--     après mot de passe valide), à usage unique (`consumed_at`), expirant en
--     5 minutes par défaut. Permet de refuser le rejeu ou l'expiration d'un
--     ticket de connexion côté serveur.
--   * Fonctions SECURITY DEFINER : état MFA, préparation et confirmation de
--     l'enrôlement (génération atomique des codes de secours), chargement des
--     identifiants MFA, consommation anti-rejeu d'un pas TOTP ou d'un code de
--     secours, création/validation/consommation d'un défi de connexion.
--
-- Aucun secret TOTP, code de secours ou ticket en clair n'est jamais stocké
-- ni journalisé : seuls des hachages SHA-256 ou le chiffré authentifié le sont.

CREATE TABLE global_role_assignments (
    user_id    uuid        NOT NULL REFERENCES users (id) ON DELETE CASCADE,
    role_code  text        NOT NULL,
    granted_by uuid        REFERENCES users (id),
    granted_at timestamptz NOT NULL DEFAULT now(),
    PRIMARY KEY (user_id, role_code),
    CONSTRAINT global_role_assignments_role_check
        CHECK (role_code IN ('SUPER_ADMIN', 'SUPER_COMPTABLE'))
);

CREATE TABLE mfa_credentials (
    user_id          uuid        PRIMARY KEY REFERENCES users (id) ON DELETE CASCADE,
    secret_encrypted text        NOT NULL,
    enabled_at       timestamptz,
    last_used_step   bigint,
    created_at       timestamptz NOT NULL DEFAULT now(),
    updated_at       timestamptz NOT NULL DEFAULT now(),
    CONSTRAINT mfa_credentials_secret_check
        CHECK (char_length(secret_encrypted) BETWEEN 32 AND 1024),
    CONSTRAINT mfa_credentials_step_check
        CHECK (last_used_step IS NULL OR last_used_step >= 0)
);

CREATE TABLE mfa_recovery_codes (
    user_id    uuid        NOT NULL REFERENCES users (id) ON DELETE CASCADE,
    code_hash  text        NOT NULL,
    used_at    timestamptz,
    created_at timestamptz NOT NULL DEFAULT now(),
    PRIMARY KEY (user_id, code_hash),
    CONSTRAINT mfa_recovery_codes_hash_check CHECK (code_hash ~ '^[0-9a-f]{64}$')
);

CREATE TABLE mfa_challenges (
    ticket_hash text        PRIMARY KEY,
    user_id     uuid        NOT NULL REFERENCES users (id) ON DELETE CASCADE,
    expires_at  timestamptz NOT NULL,
    consumed_at timestamptz,
    created_at  timestamptz NOT NULL DEFAULT now(),
    CONSTRAINT mfa_challenges_hash_check CHECK (ticket_hash ~ '^[0-9a-f]{64}$'),
    CONSTRAINT mfa_challenges_expiration_check CHECK (expires_at > created_at)
);

CREATE INDEX mfa_challenges_user_idx ON mfa_challenges (user_id, created_at DESC);

-- Aucun privilège direct pour le rôle applicatif : les tables ne sont atteintes
-- que par les fonctions SECURITY DEFINER ci-dessous.
REVOKE ALL ON TABLE global_role_assignments FROM PUBLIC;
REVOKE ALL ON TABLE global_role_assignments FROM app_rw;
REVOKE ALL ON TABLE mfa_credentials FROM PUBLIC;
REVOKE ALL ON TABLE mfa_credentials FROM app_rw;
REVOKE ALL ON TABLE mfa_recovery_codes FROM PUBLIC;
REVOKE ALL ON TABLE mfa_recovery_codes FROM app_rw;
REVOKE ALL ON TABLE mfa_challenges FROM PUBLIC;
REVOKE ALL ON TABLE mfa_challenges FROM app_rw;

CREATE OR REPLACE FUNCTION iam_etat_mfa_utilisateur(p_user_id uuid)
RETURNS TABLE (
    email text,
    mfa_active boolean,
    mfa_requis boolean,
    codes_secours_restants integer
)
LANGUAGE sql
STABLE
SECURITY DEFINER
SET search_path = public, pg_temp
AS $$
    SELECT lower(u.email),
           (u.mfa_enabled AND EXISTS (
               SELECT 1
               FROM public.mfa_credentials mc
               WHERE mc.user_id = u.id
                 AND mc.enabled_at IS NOT NULL
           )),
           (EXISTS (
               SELECT 1
               FROM public.global_role_assignments g
               WHERE g.user_id = u.id
                 AND g.role_code IN ('SUPER_ADMIN', 'SUPER_COMPTABLE')
           ) OR EXISTS (
               SELECT 1
               FROM public.tenant_memberships tm
               JOIN public.tenants t ON t.id = tm.tenant_id
               WHERE tm.user_id = u.id
                 AND tm.status = 'active'
                 AND tm.is_owner = true
                 AND t.status = 'active'
           )),
           (SELECT count(*)::integer
              FROM public.mfa_recovery_codes rc
             WHERE rc.user_id = u.id
               AND rc.used_at IS NULL)
    FROM public.users u
    WHERE u.id = p_user_id
      AND u.status = 'active';
$$;

CREATE OR REPLACE FUNCTION iam_preparer_enrolement_mfa(
    p_user_id uuid,
    p_secret_chiffre text
)
RETURNS boolean
LANGUAGE plpgsql
VOLATILE
SECURITY DEFINER
SET search_path = public, pg_temp
AS $$
BEGIN
    IF p_secret_chiffre IS NULL OR char_length(btrim(p_secret_chiffre)) < 32 THEN
        RETURN false;
    END IF;

    PERFORM 1
      FROM public.users u
     WHERE u.id = p_user_id
       AND u.status = 'active'
       AND u.mfa_enabled = false
       FOR UPDATE;

    IF NOT FOUND THEN
        RETURN false;
    END IF;

    -- Un seul enrôlement en attente par compte : réécrit le secret tant que
    -- l'enrôlement n'a pas été confirmé (nouveau QR code).
    INSERT INTO public.mfa_credentials AS mc (user_id, secret_encrypted)
    VALUES (p_user_id, p_secret_chiffre)
    ON CONFLICT (user_id) DO UPDATE
        SET secret_encrypted = EXCLUDED.secret_encrypted,
            updated_at = now()
        WHERE mc.enabled_at IS NULL;

    RETURN FOUND;
END;
$$;

CREATE OR REPLACE FUNCTION iam_confirmer_enrolement_mfa(
    p_user_id uuid,
    p_step bigint,
    p_codes_secours text[]
)
RETURNS boolean
LANGUAGE plpgsql
VOLATILE
SECURITY DEFINER
SET search_path = public, pg_temp
AS $$
DECLARE
    v_code text;
    v_total integer;
BEGIN
    IF p_step IS NULL OR p_step < 0 THEN
        RETURN false;
    END IF;

    v_total := COALESCE(array_length(p_codes_secours, 1), 0);
    IF v_total < 1 OR v_total > 20 THEN
        RETURN false;
    END IF;

    FOREACH v_code IN ARRAY p_codes_secours LOOP
        IF v_code IS NULL OR v_code !~ '^[0-9a-f]{64}$' THEN
            RETURN false;
        END IF;
    END LOOP;

    IF (SELECT count(DISTINCT c) FROM unnest(p_codes_secours) AS c)
       <> v_total THEN
        RETURN false;
    END IF;

    PERFORM 1
      FROM public.users u
     WHERE u.id = p_user_id
       AND u.status = 'active'
       AND u.mfa_enabled = false
       FOR UPDATE;

    IF NOT FOUND THEN
        RETURN false;
    END IF;

    UPDATE public.mfa_credentials mc
    SET enabled_at = now(),
        last_used_step = p_step,
        updated_at = now()
    WHERE mc.user_id = p_user_id
      AND mc.enabled_at IS NULL
      AND (mc.last_used_step IS NULL OR mc.last_used_step < p_step);

    IF NOT FOUND THEN
        RETURN false;
    END IF;

    DELETE FROM public.mfa_recovery_codes rc WHERE rc.user_id = p_user_id;
    INSERT INTO public.mfa_recovery_codes (user_id, code_hash)
    SELECT p_user_id, c FROM unnest(p_codes_secours) AS c;

    UPDATE public.users u
    SET mfa_enabled = true,
        updated_at = now(),
        version = u.version + 1
    WHERE u.id = p_user_id;

    RETURN true;
END;
$$;

CREATE OR REPLACE FUNCTION iam_charger_mfa_utilisateur(p_user_id uuid)
RETURNS TABLE (
    secret_chiffre text,
    actif boolean,
    dernier_step bigint,
    codes_restants integer
)
LANGUAGE sql
STABLE
SECURITY DEFINER
SET search_path = public, pg_temp
AS $$
    SELECT mc.secret_encrypted,
           (mc.enabled_at IS NOT NULL AND u.mfa_enabled),
           mc.last_used_step,
           (SELECT count(*)::integer
              FROM public.mfa_recovery_codes rc
             WHERE rc.user_id = u.id
               AND rc.used_at IS NULL)
    FROM public.mfa_credentials mc
    JOIN public.users u ON u.id = mc.user_id
    WHERE mc.user_id = p_user_id
      AND u.status = 'active';
$$;

CREATE OR REPLACE FUNCTION iam_consommer_step_mfa(
    p_user_id uuid,
    p_step bigint
)
RETURNS boolean
LANGUAGE plpgsql
VOLATILE
SECURITY DEFINER
SET search_path = public, pg_temp
AS $$
BEGIN
    IF p_step IS NULL OR p_step < 0 THEN
        RETURN false;
    END IF;

    -- Anti-rejeu : un pas déjà consommé (ou antérieur) est refusé ; le pas
    -- courant accepté est enregistré de façon atomique.
    UPDATE public.mfa_credentials mc
    SET last_used_step = p_step,
        updated_at = now()
    WHERE mc.user_id = p_user_id
      AND mc.enabled_at IS NOT NULL
      AND (mc.last_used_step IS NULL OR mc.last_used_step < p_step);

    RETURN FOUND;
END;
$$;

CREATE OR REPLACE FUNCTION iam_consommer_code_secours(
    p_user_id uuid,
    p_code_hash text
)
RETURNS boolean
LANGUAGE plpgsql
VOLATILE
SECURITY DEFINER
SET search_path = public, pg_temp
AS $$
BEGIN
    UPDATE public.mfa_recovery_codes rc
    SET used_at = now()
    WHERE rc.user_id = p_user_id
      AND rc.code_hash = p_code_hash
      AND rc.used_at IS NULL
      AND EXISTS (
          SELECT 1
          FROM public.mfa_credentials mc
          WHERE mc.user_id = p_user_id
            AND mc.enabled_at IS NOT NULL
      );

    RETURN FOUND;
END;
$$;

CREATE OR REPLACE FUNCTION iam_creer_defi_mfa(
    p_ticket_hash text,
    p_user_id uuid,
    p_duree_secondes integer
)
RETURNS boolean
LANGUAGE plpgsql
VOLATILE
SECURITY DEFINER
SET search_path = public, pg_temp
AS $$
BEGIN
    IF p_ticket_hash IS NULL
       OR p_ticket_hash !~ '^[0-9a-f]{64}$'
       OR p_duree_secondes IS NULL
       OR p_duree_secondes < 30
       OR p_duree_secondes > 3600 THEN
        RETURN false;
    END IF;

    PERFORM 1
      FROM public.users u
     WHERE u.id = p_user_id
       AND u.status = 'active';

    IF NOT FOUND THEN
        RETURN false;
    END IF;

    -- Nettoyage des défis expirés ou déjà consommés du compte.
    DELETE FROM public.mfa_challenges mc
    WHERE mc.user_id = p_user_id
      AND (mc.expires_at <= now() OR mc.consumed_at IS NOT NULL);

    INSERT INTO public.mfa_challenges (ticket_hash, user_id, expires_at)
    VALUES (
        p_ticket_hash,
        p_user_id,
        now() + make_interval(secs => p_duree_secondes)
    );

    RETURN true;
END;
$$;

CREATE OR REPLACE FUNCTION iam_defi_mfa_valide(
    p_ticket_hash text,
    p_user_id uuid
)
RETURNS boolean
LANGUAGE sql
STABLE
SECURITY DEFINER
SET search_path = public, pg_temp
AS $$
    SELECT EXISTS (
        SELECT 1
        FROM public.mfa_challenges mc
        JOIN public.users u ON u.id = mc.user_id
        WHERE mc.ticket_hash = p_ticket_hash
          AND mc.user_id = p_user_id
          AND mc.consumed_at IS NULL
          AND mc.expires_at > now()
          AND u.status = 'active'
    );
$$;

CREATE OR REPLACE FUNCTION iam_consommer_defi_mfa(
    p_ticket_hash text,
    p_user_id uuid
)
RETURNS boolean
LANGUAGE plpgsql
VOLATILE
SECURITY DEFINER
SET search_path = public, pg_temp
AS $$
BEGIN
    UPDATE public.mfa_challenges mc
    SET consumed_at = now()
    WHERE mc.ticket_hash = p_ticket_hash
      AND mc.user_id = p_user_id
      AND mc.consumed_at IS NULL
      AND mc.expires_at > now();

    RETURN FOUND;
END;
$$;

REVOKE ALL ON FUNCTION iam_etat_mfa_utilisateur(uuid) FROM PUBLIC;
REVOKE ALL ON FUNCTION iam_preparer_enrolement_mfa(uuid, text) FROM PUBLIC;
REVOKE ALL ON FUNCTION iam_confirmer_enrolement_mfa(uuid, bigint, text[]) FROM PUBLIC;
REVOKE ALL ON FUNCTION iam_charger_mfa_utilisateur(uuid) FROM PUBLIC;
REVOKE ALL ON FUNCTION iam_consommer_step_mfa(uuid, bigint) FROM PUBLIC;
REVOKE ALL ON FUNCTION iam_consommer_code_secours(uuid, text) FROM PUBLIC;
REVOKE ALL ON FUNCTION iam_creer_defi_mfa(text, uuid, integer) FROM PUBLIC;
REVOKE ALL ON FUNCTION iam_defi_mfa_valide(text, uuid) FROM PUBLIC;
REVOKE ALL ON FUNCTION iam_consommer_defi_mfa(text, uuid) FROM PUBLIC;

GRANT EXECUTE ON FUNCTION iam_etat_mfa_utilisateur(uuid) TO app_rw;
GRANT EXECUTE ON FUNCTION iam_preparer_enrolement_mfa(uuid, text) TO app_rw;
GRANT EXECUTE ON FUNCTION iam_confirmer_enrolement_mfa(uuid, bigint, text[]) TO app_rw;
GRANT EXECUTE ON FUNCTION iam_charger_mfa_utilisateur(uuid) TO app_rw;
GRANT EXECUTE ON FUNCTION iam_consommer_step_mfa(uuid, bigint) TO app_rw;
GRANT EXECUTE ON FUNCTION iam_consommer_code_secours(uuid, text) TO app_rw;
GRANT EXECUTE ON FUNCTION iam_creer_defi_mfa(text, uuid, integer) TO app_rw;
GRANT EXECUTE ON FUNCTION iam_defi_mfa_valide(text, uuid) TO app_rw;
GRANT EXECUTE ON FUNCTION iam_consommer_defi_mfa(text, uuid) TO app_rw;
