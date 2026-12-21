-- Migration 0015 (US-03-05) : cycle de vie des membres d'un établissement
-- (invitation, désactivation, archivage, révocation des sessions d'un membre)
-- — FR-IAM-001, FR-IAM-011, FR-IAM-015, UX-IAM-01/02/03.
--
-- Le cycle de vie agit sur l'appartenance (`tenant_memberships`) :
--   * actif (`active`) → désactivé (`suspended`) : l'accès au tenant est
--     retiré immédiatement (login, sélection de tenant, `iam_session_valide`
--     et `iam_rafraichir_session` exigent une appartenance active) et toutes
--     les sessions actives du membre sont révoquées en incrémentant leur
--     version ;
--   * archivage (`revoked`) : suppression logique du point de vue de l'accès.
--     La ligne d'appartenance, le compte `users` et tout l'historique
--     (`audit_events`, invitations, sessions révoquées) sont conservés : rien
--     n'est supprimé physiquement (FR-IAM-015, FR-AUD-002).
--
-- `tenant_memberships` reste la seule table modifiée ; aucune table de
-- plateforme n'est créée. Les fonctions ci-dessous sont SECURITY DEFINER
-- (seul chemin explicite vers `sessions` et `tenant_memberships` hors contexte
-- tenant pour la lecture transverse d'un membre) et toujours bornées par le
-- `p_tenant_id` fourni par l'appelant, qui provient du jeton de session
-- validé côté serveur (jamais d'un en-tête client).
--
-- Limites : l'archivage exige la permission `user.disable` (le catalogue de
-- permissions de la migration 0012 ne contient pas encore `user.archive`) ;
-- la garde « dernier administrateur actif » est sérialisée par verrouillage
-- des lignes `tenant_memberships` des propriétaires actifs dans la transaction
-- applicative.

CREATE OR REPLACE FUNCTION iam_lister_membres_tenant(p_tenant_id uuid)
RETURNS TABLE (
    membership_id uuid,
    user_id uuid,
    email text,
    statut text,
    est_proprietaire boolean,
    derniere_connexion_le text,
    rejoint_le text,
    invite_par uuid,
    cree_le text,
    mis_a_jour_le text
)
LANGUAGE sql
STABLE
SECURITY DEFINER
SET search_path = public, pg_temp
AS $$
    SELECT tm.id,
           tm.user_id,
           lower(u.email),
           tm.status,
           tm.is_owner,
           CASE WHEN u.last_login_at IS NULL THEN NULL
                ELSE to_char(u.last_login_at AT TIME ZONE 'UTC', 'YYYY-MM-DD"T"HH24:MI:SS"Z"')
           END,
           CASE WHEN tm.joined_at IS NULL THEN NULL
                ELSE to_char(tm.joined_at AT TIME ZONE 'UTC', 'YYYY-MM-DD"T"HH24:MI:SS"Z"')
           END,
           tm.invited_by,
           to_char(tm.created_at AT TIME ZONE 'UTC', 'YYYY-MM-DD"T"HH24:MI:SS"Z"'),
           to_char(tm.updated_at AT TIME ZONE 'UTC', 'YYYY-MM-DD"T"HH24:MI:SS"Z"')
    FROM public.tenant_memberships tm
    JOIN public.users u ON u.id = tm.user_id
    JOIN public.tenants t ON t.id = tm.tenant_id
    WHERE tm.tenant_id = p_tenant_id
      AND t.status = 'active'
    ORDER BY tm.created_at, tm.id;
$$;

CREATE OR REPLACE FUNCTION iam_lire_membre(p_tenant_id uuid, p_user_id uuid)
RETURNS TABLE (
    membership_id uuid,
    user_id uuid,
    email text,
    statut text,
    est_proprietaire boolean,
    derniere_connexion_le text,
    rejoint_le text,
    invite_par uuid,
    cree_le text,
    mis_a_jour_le text
)
LANGUAGE sql
STABLE
SECURITY DEFINER
SET search_path = public, pg_temp
AS $$
    SELECT tm.id,
           tm.user_id,
           lower(u.email),
           tm.status,
           tm.is_owner,
           CASE WHEN u.last_login_at IS NULL THEN NULL
                ELSE to_char(u.last_login_at AT TIME ZONE 'UTC', 'YYYY-MM-DD"T"HH24:MI:SS"Z"')
           END,
           CASE WHEN tm.joined_at IS NULL THEN NULL
                ELSE to_char(tm.joined_at AT TIME ZONE 'UTC', 'YYYY-MM-DD"T"HH24:MI:SS"Z"')
           END,
           tm.invited_by,
           to_char(tm.created_at AT TIME ZONE 'UTC', 'YYYY-MM-DD"T"HH24:MI:SS"Z"'),
           to_char(tm.updated_at AT TIME ZONE 'UTC', 'YYYY-MM-DD"T"HH24:MI:SS"Z"')
    FROM public.tenant_memberships tm
    JOIN public.users u ON u.id = tm.user_id
    JOIN public.tenants t ON t.id = tm.tenant_id
    WHERE tm.tenant_id = p_tenant_id
      AND tm.user_id = p_user_id
      AND t.status = 'active'
    LIMIT 1;
$$;

CREATE OR REPLACE FUNCTION iam_lister_sessions_membre(
    p_tenant_id uuid,
    p_user_id uuid,
    p_membership_id uuid
)
RETURNS TABLE (
    session_id uuid,
    creee_le text,
    derniere_activite_le text,
    expire_le text,
    adresse_ip text,
    agent text
)
LANGUAGE sql
STABLE
SECURITY DEFINER
SET search_path = public, pg_temp
AS $$
    SELECT s.id,
           to_char(s.created_at AT TIME ZONE 'UTC', 'YYYY-MM-DD"T"HH24:MI:SS"Z"'),
           to_char(s.last_activity_at AT TIME ZONE 'UTC', 'YYYY-MM-DD"T"HH24:MI:SS"Z"'),
           to_char(s.expires_at AT TIME ZONE 'UTC', 'YYYY-MM-DD"T"HH24:MI:SS"Z"'),
           host(s.ip_address),
           s.user_agent
    FROM public.sessions s
    JOIN public.tenant_memberships tm
      ON tm.id = s.membership_id
     AND tm.user_id = s.user_id
     AND tm.tenant_id = s.tenant_id
    JOIN public.tenants t ON t.id = s.tenant_id
    WHERE s.tenant_id = p_tenant_id
      AND s.user_id = p_user_id
      AND s.membership_id = p_membership_id
      AND s.status = 'active'
      AND s.expires_at > now()
      AND s.refresh_expires_at > now()
      AND t.status = 'active'
    ORDER BY s.last_activity_at DESC, s.created_at DESC, s.id;
$$;

CREATE OR REPLACE FUNCTION iam_revoquer_sessions_membre(
    p_tenant_id uuid,
    p_user_id uuid,
    p_membership_id uuid,
    p_raison text
)
RETURNS TABLE (session_id uuid)
LANGUAGE plpgsql
VOLATILE
SECURITY DEFINER
SET search_path = public, pg_temp
AS $$
BEGIN
    IF p_tenant_id IS NULL
       OR p_user_id IS NULL
       OR p_membership_id IS NULL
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
    WHERE s.tenant_id = p_tenant_id
      AND s.user_id = p_user_id
      AND s.membership_id = p_membership_id
      AND s.status = 'active'
    RETURNING s.id;
END;
$$;

REVOKE ALL ON FUNCTION iam_lister_membres_tenant(uuid) FROM PUBLIC;
REVOKE ALL ON FUNCTION iam_lire_membre(uuid, uuid) FROM PUBLIC;
REVOKE ALL ON FUNCTION iam_lister_sessions_membre(uuid, uuid, uuid) FROM PUBLIC;
REVOKE ALL ON FUNCTION iam_revoquer_sessions_membre(uuid, uuid, uuid, text) FROM PUBLIC;

GRANT EXECUTE ON FUNCTION iam_lister_membres_tenant(uuid) TO app_rw;
GRANT EXECUTE ON FUNCTION iam_lire_membre(uuid, uuid) TO app_rw;
GRANT EXECUTE ON FUNCTION iam_lister_sessions_membre(uuid, uuid, uuid) TO app_rw;
GRANT EXECUTE ON FUNCTION iam_revoquer_sessions_membre(uuid, uuid, uuid, text) TO app_rw;
