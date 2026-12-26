-- Migration 0063 (US-02-08, US-02-01, US-05-01, US-03-05) : second facteur perdu,
-- première invitation d'une école, rôles qui touchent à l'argent, verrous du compte,
-- mot de passe changé depuis une session.
--
--   * `mfa_replacements` : remplacement d'un second facteur, ouvert depuis une
--     session dont l'identité vient d'être confirmée par un code, ou par un lien que
--     la plateforme autorise et que seule l'adresse du compte reçoit. Rien n'est
--     retiré d'avance : l'ancien second facteur sert jusqu'à ce que le nouveau soit
--     confirmé. Un seul remplacement ouvert par compte ; un changement de mot de
--     passe ou une désactivation l'annule.
--   * `iam_permission_d_argent` : la seule définition d'un droit qui agit sur
--     l'argent. Tout rôle qui en porte un impose le second facteur, comme
--     `COMPTABLE` : un rôle personnalisé n'est plus un moyen de s'en passer.
--   * Verrous : toute fonction qui touche au compte le verrouille d'abord, puis ses
--     liens, puis ses sessions. Deux gestes au même instant se suivent au lieu de se
--     bloquer l'un l'autre, et aucune session ne naît d'un mot de passe déjà changé.
--   * `iam_changer_mot_de_passe` : la personne connaît son mot de passe actuel et le
--     remplace sans passer par un lien. Même effet qu'une réinitialisation, sauf que
--     la session où elle le fait reste ouverte.
--
-- Aucune donnée existante n'est modifiée. Les personnes qui portent un rôle
-- personnalisé d'argent activent leur second facteur à leur prochaine connexion ;
-- les sessions déjà ouvertes ne sont pas coupées.

-- ---------------------------------------------------------------------------
-- 1. Remplacement d'un second facteur
-- ---------------------------------------------------------------------------

CREATE TABLE mfa_replacements (
    id                 uuid        PRIMARY KEY DEFAULT gen_random_uuid(),
    user_id            uuid        NOT NULL REFERENCES users (id) ON DELETE CASCADE,
    -- Ce qui l'autorise : la session qui a donné un code, ou un lien envoyé.
    session_id         uuid        REFERENCES sessions (id) ON DELETE CASCADE,
    link_hash          text        UNIQUE,
    link_expires_at    timestamptz,
    authorized_by      uuid        REFERENCES users (id),
    -- Nouveau secret, chiffré comme celui de `mfa_credentials`, en attente d'un code.
    secret_encrypted   text,
    secret_prepared_at timestamptz,
    closed_at          timestamptz,
    created_at         timestamptz NOT NULL DEFAULT now(),
    CONSTRAINT mfa_replacements_link_check CHECK (link_hash ~ '^[0-9a-f]{64}$'),
    CONSTRAINT mfa_replacements_origin_check CHECK (
        (session_id IS NULL) = (link_hash IS NOT NULL)
        AND (link_hash IS NULL) = (link_expires_at IS NULL)
        AND (link_hash IS NULL) = (authorized_by IS NULL)
    ),
    CONSTRAINT mfa_replacements_secret_check CHECK (
        (secret_encrypted IS NULL) = (secret_prepared_at IS NULL)
        AND (secret_encrypted IS NULL OR char_length(secret_encrypted) BETWEEN 32 AND 1024)
    ),
    -- Un remplacement clos ne garde aucun secret.
    CONSTRAINT mfa_replacements_closed_check CHECK (closed_at IS NULL OR secret_encrypted IS NULL)
);

CREATE UNIQUE INDEX mfa_replacements_open_unique
    ON mfa_replacements (user_id) WHERE closed_at IS NULL;
CREATE INDEX mfa_replacements_session_idx ON mfa_replacements (session_id);

-- Aucun privilège direct pour le rôle applicatif : seulement les fonctions ci-dessous.
REVOKE ALL ON TABLE mfa_replacements FROM PUBLIC, app_rw;

-- L'autorisation donnée à un compte ne survit ni à un nouveau mot de passe ni à une
-- désactivation, quel que soit le chemin qui les écrit.
CREATE FUNCTION mfa_replacements_annuler()
RETURNS trigger
LANGUAGE plpgsql
SECURITY DEFINER
SET search_path = public, pg_temp
AS $$
BEGIN
    UPDATE public.mfa_replacements
       SET closed_at = now(), secret_encrypted = NULL, secret_prepared_at = NULL
     WHERE user_id = (to_jsonb(NEW) ->> TG_ARGV[0])::uuid
       AND closed_at IS NULL;
    RETURN NULL;
END;
$$;

CREATE TRIGGER users_annuler_remplacement_mfa
    AFTER UPDATE OF password_hash, status ON users
    FOR EACH ROW
    WHEN (NEW.password_hash IS DISTINCT FROM OLD.password_hash OR NEW.status <> 'active')
    EXECUTE FUNCTION mfa_replacements_annuler('id');

CREATE TRIGGER tenant_memberships_annuler_remplacement_mfa
    AFTER UPDATE OF status ON tenant_memberships
    FOR EACH ROW
    WHEN (OLD.status = 'active' AND NEW.status <> 'active')
    EXECUTE FUNCTION mfa_replacements_annuler('user_id');

-- Remplace les codes de secours du compte par ceux-ci. Interne : l'appelant tient
-- déjà le verrou du compte.
CREATE FUNCTION iam_remplacer_codes_secours(p_user_id uuid, p_codes_secours text[])
RETURNS boolean
LANGUAGE plpgsql
VOLATILE
SECURITY DEFINER
SET search_path = public, pg_temp
AS $$
BEGIN
    IF COALESCE(cardinality(p_codes_secours), 0) NOT BETWEEN 1 AND 20
       OR EXISTS (SELECT 1 FROM unnest(p_codes_secours) AS c
                   WHERE c IS NULL OR c !~ '^[0-9a-f]{64}$')
       OR (SELECT count(DISTINCT c) FROM unnest(p_codes_secours) AS c)
          <> cardinality(p_codes_secours) THEN
        RETURN false;
    END IF;
    DELETE FROM public.mfa_recovery_codes WHERE user_id = p_user_id;
    INSERT INTO public.mfa_recovery_codes (user_id, code_hash)
    SELECT p_user_id, c FROM unnest(p_codes_secours) AS c;
    RETURN true;
END;
$$;

-- `p_remplacement_id` : remplacement ouvert par un lien, déjà prouvé par le mot de
-- passe. Sans lui, `p_session_id` ouvre le sien et annule tout autre.
CREATE FUNCTION iam_preparer_remplacement_mfa(
    p_user_id uuid,
    p_session_id uuid,
    p_remplacement_id uuid,
    p_secret_chiffre text
)
RETURNS boolean
LANGUAGE plpgsql
VOLATILE
SECURITY DEFINER
SET search_path = public, pg_temp
AS $$
BEGIN
    PERFORM 1
      FROM public.users u
      JOIN public.mfa_credentials mc ON mc.user_id = u.id AND mc.enabled_at IS NOT NULL
     WHERE u.id = p_user_id
       AND u.status = 'active'
       AND u.mfa_enabled
       FOR UPDATE OF u;
    IF NOT FOUND OR (p_session_id IS NULL) = (p_remplacement_id IS NULL) THEN
        RETURN false;
    END IF;

    IF p_session_id IS NOT NULL THEN
        UPDATE public.mfa_replacements
           SET closed_at = now(), secret_encrypted = NULL, secret_prepared_at = NULL
         WHERE user_id = p_user_id AND closed_at IS NULL;
        INSERT INTO public.mfa_replacements
            (user_id, session_id, secret_encrypted, secret_prepared_at)
        SELECT s.user_id, s.id, p_secret_chiffre, now()
          FROM public.sessions s
         WHERE s.id = p_session_id AND s.user_id = p_user_id AND s.status = 'active';
    ELSE
        UPDATE public.mfa_replacements
           SET secret_encrypted = p_secret_chiffre, secret_prepared_at = now()
         WHERE id = p_remplacement_id
           AND user_id = p_user_id
           AND link_hash IS NOT NULL
           AND closed_at IS NULL;
    END IF;
    RETURN FOUND;
END;
$$;

-- Secret en attente, chiffré : quinze minutes, pour ce même lien ou cette même session.
CREATE FUNCTION iam_secret_remplacement_mfa(
    p_user_id uuid,
    p_session_id uuid,
    p_remplacement_id uuid
)
RETURNS text
LANGUAGE sql
STABLE
SECURITY DEFINER
SET search_path = public, pg_temp
AS $$
    SELECT r.secret_encrypted
      FROM public.mfa_replacements r
     WHERE r.user_id = p_user_id
       AND r.closed_at IS NULL
       AND r.secret_prepared_at > now() - interval '15 minutes'
       AND (r.session_id = p_session_id OR r.id = p_remplacement_id);
$$;

-- `p_secret_chiffre` : le secret dont le code vient d'être vérifié. Un autre, préparé
-- entre-temps, n'est pas activé. Rend les sessions fermées (toutes, sauf celle qui
-- remplace), ou NULL si rien n'a changé.
CREATE FUNCTION iam_confirmer_remplacement_mfa(
    p_user_id uuid,
    p_session_id uuid,
    p_remplacement_id uuid,
    p_secret_chiffre text,
    p_step bigint,
    p_codes_secours text[]
)
RETURNS jsonb
LANGUAGE plpgsql
VOLATILE
SECURITY DEFINER
SET search_path = public, pg_temp
AS $$
DECLARE
    v_sessions jsonb;
BEGIN
    PERFORM 1
      FROM public.users u
     WHERE u.id = p_user_id AND u.status = 'active' AND u.mfa_enabled
       FOR UPDATE;
    IF NOT FOUND
       OR p_step IS NULL OR p_step < 0
       OR p_secret_chiffre IS NULL
       OR public.iam_secret_remplacement_mfa(p_user_id, p_session_id, p_remplacement_id)
          IS DISTINCT FROM p_secret_chiffre THEN
        RETURN NULL;
    END IF;
    IF NOT public.iam_remplacer_codes_secours(p_user_id, p_codes_secours) THEN
        RETURN NULL;
    END IF;

    UPDATE public.mfa_replacements
       SET closed_at = now(), secret_encrypted = NULL, secret_prepared_at = NULL
     WHERE user_id = p_user_id AND closed_at IS NULL;

    -- `enabled_at` repart de zéro : comme après une activation, un code ne confirme
    -- une identité à lui seul qu'après une connexion.
    UPDATE public.mfa_credentials
       SET secret_encrypted = p_secret_chiffre,
           enabled_at = now(),
           last_used_step = p_step,
           updated_at = now()
     WHERE user_id = p_user_id;
    DELETE FROM public.mfa_challenges WHERE user_id = p_user_id;
    UPDATE public.users
       SET updated_at = now(), version = version + 1
     WHERE id = p_user_id;

    WITH fermees AS (
        UPDATE public.sessions s
           SET status = 'revoked',
               revoked_at = now(),
               revoked_reason = 'mfa_replaced',
               version = s.version + 1
         WHERE s.user_id = p_user_id
           AND s.status = 'active'
           AND s.id IS DISTINCT FROM p_session_id
        RETURNING s.id, s.tenant_id, s.membership_id
    )
    SELECT COALESCE(
               jsonb_agg(jsonb_build_object(
                   'session_id', f.id,
                   'tenant_id', f.tenant_id,
                   'membership_id', f.membership_id) ORDER BY f.id),
               '[]'::jsonb)
      INTO v_sessions
      FROM fermees f;
    RETURN v_sessions;
END;
$$;

CREATE FUNCTION iam_renouveler_codes_secours(p_user_id uuid, p_codes_secours text[])
RETURNS boolean
LANGUAGE plpgsql
VOLATILE
SECURITY DEFINER
SET search_path = public, pg_temp
AS $$
BEGIN
    PERFORM 1
      FROM public.users u
      JOIN public.mfa_credentials mc ON mc.user_id = u.id AND mc.enabled_at IS NOT NULL
     WHERE u.id = p_user_id AND u.status = 'active' AND u.mfa_enabled
       FOR UPDATE OF u;
    IF NOT FOUND THEN
        RETURN false;
    END IF;
    RETURN public.iam_remplacer_codes_secours(p_user_id, p_codes_secours);
END;
$$;

-- Autorisation donnée par le support de la plateforme : un lien, rien de plus. Le
-- second facteur en place n'est pas touché.
CREATE FUNCTION iam_autoriser_remplacement_mfa(
    p_acteur uuid,
    p_email text,
    p_lien_hash text,
    p_minutes integer
)
RETURNS TABLE (statut text, user_id uuid, expire_le text)
LANGUAGE plpgsql
VOLATILE
SECURITY DEFINER
SET search_path = public, pg_temp
AS $$
DECLARE
    v_compte uuid;
    v_etat text;
    v_protege boolean;
    v_expire timestamptz := now() + make_interval(mins => p_minutes);
BEGIN
    IF NOT EXISTS (SELECT 1 FROM public.iam_permissions_globales_utilisateur(p_acteur) p
                    WHERE p.permission_code = 'saas.support.access') THEN
        RETURN QUERY SELECT 'permission_refusee'::text, NULL::uuid, NULL::text;
        RETURN;
    END IF;

    SELECT u.id, u.status,
           u.mfa_enabled AND EXISTS (SELECT 1 FROM public.mfa_credentials mc
                                      WHERE mc.user_id = u.id AND mc.enabled_at IS NOT NULL)
      INTO v_compte, v_etat, v_protege
      FROM public.users u
     WHERE lower(u.email) = lower(btrim(p_email))
       FOR UPDATE OF u;
    IF NOT FOUND THEN
        RETURN QUERY SELECT 'introuvable'::text, NULL::uuid, NULL::text;
        RETURN;
    END IF;
    IF v_compte = p_acteur THEN
        RETURN QUERY SELECT 'soi_meme'::text, v_compte, NULL::text;
        RETURN;
    END IF;
    -- Sans école ouverte, la personne ne pourrait pas se connecter et aucun journal
    -- ne garderait la trace de cette autorisation.
    IF v_etat <> 'active' OR NOT EXISTS (
        SELECT 1 FROM public.tenant_memberships tm
          JOIN public.tenants t ON t.id = tm.tenant_id AND t.status = 'active'
         WHERE tm.user_id = v_compte AND tm.status = 'active') THEN
        RETURN QUERY SELECT 'sans_acces'::text, v_compte, NULL::text;
        RETURN;
    END IF;
    IF NOT v_protege THEN
        RETURN QUERY SELECT 'sans_second_facteur'::text, v_compte, NULL::text;
        RETURN;
    END IF;

    UPDATE public.mfa_replacements r
       SET closed_at = now(), secret_encrypted = NULL, secret_prepared_at = NULL
     WHERE r.user_id = v_compte AND r.closed_at IS NULL;
    INSERT INTO public.mfa_replacements (user_id, link_hash, link_expires_at, authorized_by)
    VALUES (v_compte, p_lien_hash, v_expire, p_acteur);
    RETURN QUERY SELECT 'ok'::text, v_compte,
        to_char(v_expire AT TIME ZONE 'UTC', 'YYYY-MM-DD"T"HH24:MI:SS"Z"');
END;
$$;

-- Le lien désigne le compte ; son mot de passe reste à donner.
CREATE FUNCTION iam_lire_lien_remplacement_mfa(p_lien_hash text)
RETURNS TABLE (remplacement_id uuid, email text, expire boolean)
LANGUAGE sql
STABLE
SECURITY DEFINER
SET search_path = public, pg_temp
AS $$
    SELECT r.id, lower(u.email), r.link_expires_at <= now()
      FROM public.mfa_replacements r
      JOIN public.users u ON u.id = r.user_id AND u.status = 'active' AND u.mfa_enabled
     WHERE r.link_hash = p_lien_hash
       AND r.closed_at IS NULL;
$$;

-- ---------------------------------------------------------------------------
-- 2. Rôles qui agissent sur l'argent
-- ---------------------------------------------------------------------------

-- Encaisser, dépenser, fixer un prix, un taux ou un salaire, créer ou payer une
-- paie. Approuver une paie n'en fait pas partie : sans payer, elle ne sort rien.
CREATE FUNCTION iam_permission_d_argent(p_code text)
RETURNS boolean
LANGUAGE sql
IMMUTABLE
PARALLEL SAFE
SET search_path = public, pg_temp
AS $$
    SELECT COALESCE(
        p_code IN ('payroll.create', 'payroll.pay')
        OR (split_part(p_code, '.', 1)
                IN ('payment', 'expense', 'fee', 'exchange_rate', 'salary')
            AND p_code NOT LIKE '%.read'),
        false);
$$;

-- Même signature qu'en 0054 : seule change la condition sur les rôles.
CREATE OR REPLACE FUNCTION iam_etat_mfa_utilisateur(p_user_id uuid)
RETURNS TABLE (
    email text,
    mfa_active boolean,
    mfa_requis boolean,
    mfa_eprouve boolean,
    codes_secours_restants integer
)
LANGUAGE sql
STABLE
SECURITY DEFINER
SET search_path = public, pg_temp
AS $$
    SELECT lower(u.email),
           u.mfa_enabled AND mc.enabled_at IS NOT NULL,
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
                 AND t.status = 'active'
                 AND (tm.is_owner OR EXISTS (
                     SELECT 1
                     FROM public.membership_role_assignments ra
                     JOIN public.system_role_permissions sp ON sp.role_code = ra.role_code
                     WHERE ra.tenant_id = tm.tenant_id
                       AND ra.membership_id = tm.id
                       AND public.iam_permission_d_argent(sp.permission_code)
                 ) OR EXISTS (
                     SELECT 1
                     FROM public.membership_role_assignments ra
                     JOIN public.custom_roles r
                       ON r.tenant_id = ra.tenant_id AND r.id = ra.custom_role_id AND r.active
                     JOIN public.custom_role_permissions rp
                       ON rp.tenant_id = r.tenant_id AND rp.role_id = r.id
                     WHERE ra.tenant_id = tm.tenant_id
                       AND ra.membership_id = tm.id
                       AND public.iam_permission_d_argent(rp.permission_code)
                 ))
           )),
           COALESCE(u.mfa_enabled AND mc.enabled_at <= u.last_login_at, false),
           (SELECT count(*)::integer
              FROM public.mfa_recovery_codes rc
             WHERE rc.user_id = u.id
               AND rc.used_at IS NULL)
    FROM public.users u
    LEFT JOIN public.mfa_credentials mc ON mc.user_id = u.id
    WHERE u.id = p_user_id
      AND u.status = 'active';
$$;

-- ---------------------------------------------------------------------------
-- 3. Verrous : le compte, puis ses liens, puis ses sessions
-- ---------------------------------------------------------------------------

-- Une session s'ouvre après avoir verrouillé le compte : un changement de mot de
-- passe au même instant passe avant, et l'appelant le voit, ou après, et la ferme.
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

    PERFORM 1
      FROM public.users u
     WHERE u.id = p_user_id AND u.status = 'active'
       FOR NO KEY UPDATE;
    IF NOT FOUND THEN
        RETURN false;
    END IF;

    SELECT EXISTS (
        SELECT 1
        FROM public.tenant_memberships tm
        JOIN public.tenants t ON t.id = tm.tenant_id
        WHERE tm.id = p_membership_id
          AND tm.user_id = p_user_id
          AND tm.tenant_id = p_tenant_id
          AND tm.status = 'active'
          AND t.status = 'active'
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
    -- Le compte avant son lien : c'est l'ordre d'une invitation acceptée au même
    -- instant, qui consomme elle aussi ce lien.
    SELECT u.id, lower(u.email)
      INTO v_user_id, v_email
      FROM public.users u
     WHERE u.id = (SELECT prt.user_id FROM public.password_reset_tokens prt
                    WHERE prt.token_hash = p_token_hash)
       AND u.status = 'active'
       FOR UPDATE OF u;

    SELECT prt.expires_at, prt.consumed_at
      INTO v_expires, v_consumed
      FROM public.password_reset_tokens prt
     WHERE prt.token_hash = p_token_hash
       AND prt.user_id = v_user_id
       FOR UPDATE;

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
    -- Même ordre, pour la même raison.
    SELECT u.id, lower(u.email)
      INTO v_user_id, v_email
      FROM public.users u
     WHERE u.id = (SELECT ev.user_id FROM public.email_verifications ev
                    WHERE ev.token_hash = p_token_hash)
       AND u.status = 'active'
       FOR UPDATE OF u;

    SELECT ev.expires_at, ev.consumed_at
      INTO v_expires, v_consumed
      FROM public.email_verifications ev
     WHERE ev.token_hash = p_token_hash
       AND ev.user_id = v_user_id
       FOR UPDATE;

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

-- ---------------------------------------------------------------------------
-- 4. Changer son mot de passe
-- ---------------------------------------------------------------------------

-- `p_empreinte` : celle du mot de passe que la personne vient de donner. S'il a changé
-- depuis, ou si sa session est fermée, rien ne change (NULL). Rend les autres sessions,
-- toutes fermées.
CREATE FUNCTION iam_changer_mot_de_passe(
    p_user_id uuid,
    p_session_id uuid,
    p_empreinte text,
    p_password_hash text
)
RETURNS jsonb
LANGUAGE plpgsql
VOLATILE
SECURITY DEFINER
SET search_path = public, pg_temp
AS $$
DECLARE
    v_sessions jsonb;
BEGIN
    PERFORM 1
      FROM public.users u
     WHERE u.id = p_user_id AND u.status = 'active'
       FOR UPDATE;
    IF NOT FOUND
       OR p_password_hash IS NULL
       OR btrim(p_password_hash) = ''
       OR public.iam_empreinte_mot_de_passe(p_user_id) IS DISTINCT FROM p_empreinte
       OR NOT EXISTS (SELECT 1 FROM public.sessions s
                       WHERE s.id = p_session_id
                         AND s.user_id = p_user_id
                         AND s.status = 'active'
                         AND s.expires_at > now()) THEN
        RETURN NULL;
    END IF;

    UPDATE public.users
       SET password_hash = p_password_hash, updated_at = now(), version = version + 1
     WHERE id = p_user_id;
    -- Un lien de réinitialisation déjà parti ne doit plus rien changer.
    UPDATE public.password_reset_tokens
       SET consumed_at = now()
     WHERE user_id = p_user_id AND consumed_at IS NULL;

    SELECT COALESCE(jsonb_agg(to_jsonb(f) ORDER BY f.session_id), '[]'::jsonb)
      INTO v_sessions
      FROM public.iam_revoquer_autres_sessions(p_user_id, p_session_id, 'password_changed') f;
    RETURN v_sessions;
END;
$$;

-- ---------------------------------------------------------------------------
-- 5. Première invitation d'une école, vue de la plateforme
-- ---------------------------------------------------------------------------

-- `owned` : l'école a un propriétaire actif, plus rien n'est à renvoyer. L'adresse
-- n'est rendue que tant qu'elle peut encore être corrigée.
CREATE FUNCTION iam_premieres_invitations(p_acteur uuid, p_etablissements uuid[])
RETURNS TABLE (tenant_id uuid, statut text, email text, expire_le text, owned boolean)
LANGUAGE sql
STABLE
SECURITY DEFINER
SET search_path = public, pg_temp
AS $$
    SELECT t.id,
           CASE WHEN i.status = 'pending' AND i.expires_at <= now() THEN 'expired'
                ELSE i.status END,
           CASE WHEN NOT p.owned THEN i.email END,
           to_char(i.expires_at AT TIME ZONE 'UTC', 'YYYY-MM-DD"T"HH24:MI:SS"Z"'),
           p.owned
      FROM public.tenants t
     CROSS JOIN LATERAL (
           SELECT EXISTS (SELECT 1 FROM public.tenant_memberships tm
                           WHERE tm.tenant_id = t.id AND tm.is_owner
                             AND tm.status = 'active') AS owned) p
      LEFT JOIN LATERAL (
           SELECT ti.status, ti.email, ti.expires_at
             FROM public.tenant_invitations ti
            WHERE ti.tenant_id = t.id AND ti.is_initial_admin
            ORDER BY ti.created_at DESC, ti.id DESC
            LIMIT 1) i ON true
     WHERE t.id = ANY (p_etablissements)
       AND EXISTS (SELECT 1 FROM public.iam_permissions_globales_utilisateur(p_acteur) g
                    WHERE g.permission_code = 'saas.tenant.read');
$$;

-- ---------------------------------------------------------------------------
-- 6. Privilèges
-- ---------------------------------------------------------------------------

REVOKE ALL ON FUNCTION mfa_replacements_annuler() FROM PUBLIC;
REVOKE ALL ON FUNCTION iam_remplacer_codes_secours(uuid, text[]) FROM PUBLIC;
REVOKE ALL ON FUNCTION iam_preparer_remplacement_mfa(uuid, uuid, uuid, text) FROM PUBLIC;
REVOKE ALL ON FUNCTION iam_secret_remplacement_mfa(uuid, uuid, uuid) FROM PUBLIC;
REVOKE ALL ON FUNCTION iam_confirmer_remplacement_mfa(uuid, uuid, uuid, text, bigint, text[])
    FROM PUBLIC;
REVOKE ALL ON FUNCTION iam_renouveler_codes_secours(uuid, text[]) FROM PUBLIC;
REVOKE ALL ON FUNCTION iam_autoriser_remplacement_mfa(uuid, text, text, integer) FROM PUBLIC;
REVOKE ALL ON FUNCTION iam_lire_lien_remplacement_mfa(text) FROM PUBLIC;
REVOKE ALL ON FUNCTION iam_permission_d_argent(text) FROM PUBLIC;
REVOKE ALL ON FUNCTION iam_changer_mot_de_passe(uuid, uuid, text, text) FROM PUBLIC;
REVOKE ALL ON FUNCTION iam_premieres_invitations(uuid, uuid[]) FROM PUBLIC;

GRANT EXECUTE ON FUNCTION iam_preparer_remplacement_mfa(uuid, uuid, uuid, text) TO app_rw;
GRANT EXECUTE ON FUNCTION iam_secret_remplacement_mfa(uuid, uuid, uuid) TO app_rw;
GRANT EXECUTE ON FUNCTION iam_confirmer_remplacement_mfa(uuid, uuid, uuid, text, bigint, text[])
    TO app_rw;
GRANT EXECUTE ON FUNCTION iam_renouveler_codes_secours(uuid, text[]) TO app_rw;
GRANT EXECUTE ON FUNCTION iam_autoriser_remplacement_mfa(uuid, text, text, integer) TO app_rw;
GRANT EXECUTE ON FUNCTION iam_lire_lien_remplacement_mfa(text) TO app_rw;
GRANT EXECUTE ON FUNCTION iam_permission_d_argent(text) TO app_rw;
GRANT EXECUTE ON FUNCTION iam_changer_mot_de_passe(uuid, uuid, text, text) TO app_rw;
GRANT EXECUTE ON FUNCTION iam_premieres_invitations(uuid, uuid[]) TO app_rw;
