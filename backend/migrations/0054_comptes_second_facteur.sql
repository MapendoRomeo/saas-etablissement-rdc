-- Second facteur du comptable, liens de compte et tickets de connexion
-- (FR-AUTH-004, FR-AUTH-005, FR-AUTH-006).
--
--   * Le second facteur devient obligatoire pour le comptable et le promoteur
--     d'une école active, comme pour son propriétaire : ils l'activent à leur
--     prochaine connexion. Les sessions déjà ouvertes ne sont pas coupées.
--   * `mfa_eprouve` : le second facteur a servi à une connexion depuis son
--     activation. Une connexion demande aussi le mot de passe ; c'est donc à
--     partir de là qu'un code peut, à lui seul, confirmer une identité.
--   * Un lien de réinitialisation ou de vérification envoyé depuis moins de deux
--     minutes reste le bon : une nouvelle demande n'en prépare pas d'autre et ne
--     l'annule pas. Le délai se lit sur les liens déjà émis : rien de plus n'est
--     retenu sur l'adresse.
--   * `iam_empreinte_mot_de_passe` : empreinte courte du mot de passe haché. Un
--     ticket de connexion porte celle du mot de passe qui l'a obtenu ; il ne vaut
--     plus rien dès que le compte en a un autre. Le haché n'y figure jamais.
--
-- Aucune donnée n'est modifiée.

-- Une colonne de plus : la fonction est recréée, et ses droits reposés.
DROP FUNCTION iam_etat_mfa_utilisateur(uuid);

CREATE FUNCTION iam_etat_mfa_utilisateur(p_user_id uuid)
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
                     WHERE ra.tenant_id = tm.tenant_id
                       AND ra.membership_id = tm.id
                       AND ra.role_code IN ('COMPTABLE', 'PROMOTEUR')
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

REVOKE ALL ON FUNCTION iam_etat_mfa_utilisateur(uuid) FROM PUBLIC;
GRANT EXECUTE ON FUNCTION iam_etat_mfa_utilisateur(uuid) TO app_rw;

CREATE FUNCTION iam_empreinte_mot_de_passe(p_user_id uuid)
RETURNS text
LANGUAGE sql
STABLE
SECURITY DEFINER
SET search_path = public, pg_temp
AS $$
    SELECT left(encode(sha256(convert_to(u.password_hash, 'UTF8')), 'hex'), 16)
    FROM public.users u
    WHERE u.id = p_user_id;
$$;

REVOKE ALL ON FUNCTION iam_empreinte_mot_de_passe(uuid) FROM PUBLIC;
GRANT EXECUTE ON FUNCTION iam_empreinte_mot_de_passe(uuid) TO app_rw;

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
BEGIN
    IF p_expiration_minutes IS NULL OR p_expiration_minutes < 1 THEN
        RETURN false;
    END IF;

    -- Le verrou départage deux demandes simultanées : une seule prépare un lien.
    PERFORM 1
      FROM public.users u
     WHERE u.id = p_user_id
       AND u.status = 'active'
       FOR UPDATE;
    IF NOT FOUND THEN
        RETURN false;
    END IF;

    PERFORM 1
      FROM public.password_reset_tokens prt
     WHERE prt.user_id = p_user_id
       AND prt.consumed_at IS NULL
       AND prt.created_at > now() - interval '2 minutes';
    IF FOUND THEN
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
BEGIN
    IF p_expiration_heures IS NULL OR p_expiration_heures < 1 THEN
        RETURN false;
    END IF;

    PERFORM 1
      FROM public.users u
     WHERE u.id = p_user_id
       AND u.status = 'active'
       AND u.email_verified_at IS NULL
       FOR UPDATE;
    IF NOT FOUND THEN
        RETURN false;
    END IF;

    PERFORM 1
      FROM public.email_verifications ev
     WHERE ev.user_id = p_user_id
       AND ev.consumed_at IS NULL
       AND ev.created_at > now() - interval '2 minutes';
    IF FOUND THEN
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
