-- Accepter une invitation vérifie l'adresse (US-02-01, US-02-03, FR-AUTH-003).
--
-- Le lien d'activation ne part que par e-mail : qui le présente a ouvert cette
-- boîte. Un second message de vérification n'apprendrait rien de plus.
--
-- Première preuve de l'adresse : le compte repart sur ce que son titulaire
-- choisit à cet instant. Le mot de passe est celui qu'il vient de saisir, sans
-- second facteur, session ni lien antérieurs. Un compte déjà vérifié ne change
-- en rien : il garde son mot de passe et ses sessions.
--
-- La fonction ne reçoit ni compte ni adresse : elle les tire d'une invitation
-- encore valable de l'établissement courant, seule preuve admise. Aucune donnée
-- existante n'est modifiée par cette migration.

CREATE FUNCTION iam_prouver_adresse_par_invitation(
    p_token_hash text,
    p_password_hash text
)
RETURNS TABLE (
    premiere_preuve boolean,
    sessions_fermees integer,
    second_facteur_retire boolean
)
LANGUAGE plpgsql
VOLATILE
SECURITY DEFINER
SET search_path = public, pg_temp
AS $$
DECLARE
    v_user_id uuid;
    v_verifie boolean;
    v_sessions integer;
    v_mfa integer;
BEGIN
    IF p_password_hash IS NULL OR btrim(p_password_hash) = '' THEN
        RETURN;
    END IF;

    SELECT u.id, u.email_verified_at IS NOT NULL
      INTO v_user_id, v_verifie
      FROM public.tenant_invitations i
      JOIN public.users u ON lower(u.email) = lower(i.email)
     WHERE i.token_hash = p_token_hash
       AND i.tenant_id = current_setting('app.tenant_id')::uuid
       AND i.status = 'pending'
       AND i.expires_at > now()
       AND u.status = 'active'
       FOR UPDATE OF u;
    IF NOT FOUND THEN
        RETURN;
    END IF;

    IF v_verifie THEN
        RETURN QUERY SELECT false, 0, false;
        RETURN;
    END IF;

    UPDATE public.users
       SET password_hash = p_password_hash,
           email_verified_at = now(),
           -- Sans second facteur, plus bas : le compte peut en activer un autre.
           mfa_enabled = false,
           updated_at = now(),
           version = version + 1
     WHERE id = v_user_id;

    UPDATE public.email_verifications
       SET consumed_at = now()
     WHERE user_id = v_user_id AND consumed_at IS NULL;
    UPDATE public.password_reset_tokens
       SET consumed_at = now()
     WHERE user_id = v_user_id AND consumed_at IS NULL;

    DELETE FROM public.mfa_challenges WHERE user_id = v_user_id;
    DELETE FROM public.mfa_recovery_codes WHERE user_id = v_user_id;
    DELETE FROM public.mfa_credentials WHERE user_id = v_user_id;
    GET DIAGNOSTICS v_mfa = ROW_COUNT;

    UPDATE public.sessions
       SET status = 'revoked',
           revoked_at = now(),
           revoked_reason = 'address_verified',
           version = version + 1
     WHERE user_id = v_user_id AND status = 'active';
    GET DIAGNOSTICS v_sessions = ROW_COUNT;

    RETURN QUERY SELECT true, v_sessions, v_mfa > 0;
END;
$$;

REVOKE ALL ON FUNCTION iam_prouver_adresse_par_invitation(text, text) FROM PUBLIC;
GRANT EXECUTE ON FUNCTION iam_prouver_adresse_par_invitation(text, text) TO app_rw;
