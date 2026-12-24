-- Migration 0019 (US-05-02) : cycle de vie d'un tenant depuis la plateforme
-- — suspension, réactivation, archivage, activation (FR-SAAS-004, FR-SAAS-005,
-- FR-AUTH-009, BR-TEN-03..05, UX-PLAT-02, architecture § 6.5).
--
-- Le statut du tenant (`tenants.status`) porte déjà l'autorisation d'accès :
-- `iam_session_valide`, `iam_autoriser_acces_tenant`, `iam_creer_session`,
-- `iam_rafraichir_session` et la sélection d'établissement exigent tous
-- `tenants.status = 'active'`. Suspendre ou archiver un tenant invalide donc
-- immédiatement ses jetons ; la fonction ci-dessous révoque en plus toutes ses
-- sessions actives (raison `tenant_suspended` ou `tenant_archived`) et
-- incrémente leur version.
--
-- Aucune donnée n'est supprimée : la suspension et l'archivage conservent
-- intégralement les lignes (FR-SAAS-005, politique de rétention) ; l'archivage
-- est un état terminal qui interdit toute nouvelle écriture (aucune session
-- valide, aucune connexion).
--
-- Deux fonctions SECURITY DEFINER, seuls chemins explicites de `app_rw` vers
-- les tables de plateforme (zéro privilège direct conservé) :
--   * `iam_lister_tenants_plateforme(uuid)` : liste les établissements pour un
--     acteur actif détenteur de `saas.tenant.read` ; retourne zéro ligne
--     sinon ;
--   * `iam_transitionner_tenant_plateforme(uuid, text, text, uuid)` : applique
--     une transition motivée (`activate`, `suspend`, `reactivate`, `archive`)
--     après :
--       - validation de la transition et du motif (5 à 500 caractères) ;
--       - revérification en base de la permission globale requise
--         (`saas.tenant.approve` pour `activate`, `saas.tenant.suspend` pour
--         `suspend` et `reactivate`, `saas.tenant.archive` pour `archive`) ;
--       - verrouillage de la ligne `tenants` (`FOR UPDATE`) et contrôle de la
--         matrice des transitions :
--             configuration | pending -> active (activate)
--             active | past_due      -> suspended (suspend)
--             suspended              -> active (reactivate)
--             configuration | pending | active | past_due | suspended
--                                    -> archived (archive)
--       - mise à jour des horodatages (`activated_at`, `suspended_at`,
--         `archived_at`), de `updated_at` et de `version` ;
--       - révocation de toutes les sessions actives du tenant lors d'une
--         suspension ou d'un archivage.
--
-- La réponse est un code stable `resultat` (`ok`, `permission_refusee`,
-- `motif_invalide`, `transition_invalide`, `transition_refusee`,
-- `introuvable`) accompagné de l'état du tenant et du nombre de sessions
-- révoquées. L'audit (`tenant.activated`, `tenant.suspended`,
-- `tenant.reactivated`, `tenant.archived`) est écrit par l'API dans la même
-- transaction `TenantDb`, portant le contexte du tenant cible ; un échec
-- d'audit annule la transition.

CREATE OR REPLACE FUNCTION iam_lister_tenants_plateforme(p_actor_user_id uuid)
RETURNS TABLE (
    tenant_id uuid,
    code text,
    name text,
    status text,
    establishment_type text,
    country text,
    domain text,
    activated_at text,
    suspended_at text,
    archived_at text,
    created_at text,
    updated_at text
)
LANGUAGE sql
STABLE
SECURITY DEFINER
SET search_path = public, pg_temp
AS $$
    SELECT t.id,
           t.code,
           t.name,
           t.status,
           t.establishment_type,
           t.country,
           t.domain,
           CASE WHEN t.activated_at IS NULL THEN NULL
                ELSE to_char(t.activated_at AT TIME ZONE 'UTC', 'YYYY-MM-DD"T"HH24:MI:SS"Z"')
           END,
           CASE WHEN t.suspended_at IS NULL THEN NULL
                ELSE to_char(t.suspended_at AT TIME ZONE 'UTC', 'YYYY-MM-DD"T"HH24:MI:SS"Z"')
           END,
           CASE WHEN t.archived_at IS NULL THEN NULL
                ELSE to_char(t.archived_at AT TIME ZONE 'UTC', 'YYYY-MM-DD"T"HH24:MI:SS"Z"')
           END,
           to_char(t.created_at AT TIME ZONE 'UTC', 'YYYY-MM-DD"T"HH24:MI:SS"Z"'),
           to_char(t.updated_at AT TIME ZONE 'UTC', 'YYYY-MM-DD"T"HH24:MI:SS"Z"')
    FROM public.tenants t
    WHERE EXISTS (
        SELECT 1
        FROM public.users u
        JOIN public.global_role_assignments gra ON gra.user_id = u.id
        JOIN public.saas_role_permissions srp ON srp.role_code = gra.role_code
        WHERE u.id = p_actor_user_id
          AND u.status = 'active'
          AND srp.permission_code = 'saas.tenant.read'
    )
    ORDER BY t.created_at DESC, t.id;
$$;

CREATE OR REPLACE FUNCTION iam_transitionner_tenant_plateforme(
    p_tenant_id uuid,
    p_transition text,
    p_motif text,
    p_actor_user_id uuid
)
RETURNS TABLE (
    resultat text,
    tenant_id uuid,
    tenant_code text,
    tenant_name text,
    establishment_type text,
    country text,
    domain text,
    statut_avant text,
    statut_apres text,
    sessions_revoquees integer,
    motif text,
    activated_at text,
    suspended_at text,
    archived_at text,
    created_at text,
    updated_at text
)
LANGUAGE plpgsql
VOLATILE
SECURITY DEFINER
SET search_path = public, pg_temp
AS $$
DECLARE
    v_transition text := lower(btrim(coalesce(p_transition, '')));
    v_motif text := btrim(coalesce(p_motif, ''));
    v_permission text;
    v_raison_session text;
    v_code text;
    v_name text;
    v_type text;
    v_pays text;
    v_domaine text;
    v_statut text;
    v_activated_at timestamptz;
    v_suspended_at timestamptz;
    v_archived_at timestamptz;
    v_created_at timestamptz;
    v_updated_at timestamptz;
    v_revoquees integer := 0;
BEGIN
    v_permission := CASE v_transition
        WHEN 'activate' THEN 'saas.tenant.approve'
        WHEN 'suspend' THEN 'saas.tenant.suspend'
        WHEN 'reactivate' THEN 'saas.tenant.suspend'
        WHEN 'archive' THEN 'saas.tenant.archive'
        ELSE NULL
    END;

    IF v_permission IS NULL THEN
        resultat := 'transition_invalide';
        RETURN NEXT;
        RETURN;
    END IF;

    IF p_actor_user_id IS NULL OR NOT EXISTS (
        SELECT 1
        FROM public.users u
        JOIN public.global_role_assignments gra ON gra.user_id = u.id
        JOIN public.saas_role_permissions srp ON srp.role_code = gra.role_code
        WHERE u.id = p_actor_user_id
          AND u.status = 'active'
          AND srp.permission_code = v_permission
    ) THEN
        resultat := 'permission_refusee';
        RETURN NEXT;
        RETURN;
    END IF;

    IF char_length(v_motif) < 5 OR char_length(v_motif) > 500 THEN
        resultat := 'motif_invalide';
        tenant_id := p_tenant_id;
        RETURN NEXT;
        RETURN;
    END IF;

    IF p_tenant_id IS NULL THEN
        resultat := 'introuvable';
        RETURN NEXT;
        RETURN;
    END IF;

    SELECT t.code,
           t.name,
           t.establishment_type,
           t.country,
           t.domain,
           t.status,
           t.activated_at,
           t.suspended_at,
           t.archived_at,
           t.created_at,
           t.updated_at
    INTO v_code,
         v_name,
         v_type,
         v_pays,
         v_domaine,
         v_statut,
         v_activated_at,
         v_suspended_at,
         v_archived_at,
         v_created_at,
         v_updated_at
    FROM public.tenants t
    WHERE t.id = p_tenant_id
    FOR UPDATE;

    IF NOT FOUND THEN
        resultat := 'introuvable';
        tenant_id := p_tenant_id;
        RETURN NEXT;
        RETURN;
    END IF;

    statut_avant := v_statut;

    IF v_transition = 'activate' AND v_statut IN ('configuration', 'pending') THEN
        v_statut := 'active';
        v_activated_at := coalesce(v_activated_at, now());
        v_suspended_at := NULL;
        v_archived_at := NULL;
    ELSIF v_transition = 'suspend' AND v_statut IN ('active', 'past_due') THEN
        v_statut := 'suspended';
        v_suspended_at := now();
        v_raison_session := 'tenant_suspended';
        UPDATE public.sessions s
        SET status = 'revoked',
            revoked_at = now(),
            revoked_reason = v_raison_session,
            version = s.version + 1
        WHERE s.tenant_id = p_tenant_id
          AND s.status = 'active';
        GET DIAGNOSTICS v_revoquees = ROW_COUNT;
    ELSIF v_transition = 'reactivate' AND v_statut = 'suspended' THEN
        v_statut := 'active';
        v_suspended_at := NULL;
    ELSIF v_transition = 'archive'
          AND v_statut IN ('configuration', 'pending', 'active', 'past_due', 'suspended') THEN
        v_statut := 'archived';
        v_archived_at := now();
        v_raison_session := 'tenant_archived';
        UPDATE public.sessions s
        SET status = 'revoked',
            revoked_at = now(),
            revoked_reason = v_raison_session,
            version = s.version + 1
        WHERE s.tenant_id = p_tenant_id
          AND s.status = 'active';
        GET DIAGNOSTICS v_revoquees = ROW_COUNT;
    ELSE
        resultat := 'transition_refusee';
        tenant_id := p_tenant_id;
        tenant_code := v_code;
        tenant_name := v_name;
        establishment_type := v_type;
        country := v_pays;
        domain := v_domaine;
        statut_avant := v_statut;
        statut_apres := v_statut;
        sessions_revoquees := 0;
        RETURN NEXT;
        RETURN;
    END IF;

    UPDATE public.tenants t
    SET status = v_statut,
        activated_at = v_activated_at,
        suspended_at = v_suspended_at,
        archived_at = v_archived_at,
        updated_at = now(),
        version = t.version + 1
    WHERE t.id = p_tenant_id
    RETURNING t.updated_at INTO v_updated_at;

    resultat := 'ok';
    tenant_id := p_tenant_id;
    tenant_code := v_code;
    tenant_name := v_name;
    establishment_type := v_type;
    country := v_pays;
    domain := v_domaine;
    statut_apres := v_statut;
    sessions_revoquees := v_revoquees;
    motif := v_motif;
    activated_at := CASE WHEN v_activated_at IS NULL THEN NULL
                         ELSE to_char(v_activated_at AT TIME ZONE 'UTC', 'YYYY-MM-DD"T"HH24:MI:SS"Z"')
                    END;
    suspended_at := CASE WHEN v_suspended_at IS NULL THEN NULL
                         ELSE to_char(v_suspended_at AT TIME ZONE 'UTC', 'YYYY-MM-DD"T"HH24:MI:SS"Z"')
                    END;
    archived_at := CASE WHEN v_archived_at IS NULL THEN NULL
                        ELSE to_char(v_archived_at AT TIME ZONE 'UTC', 'YYYY-MM-DD"T"HH24:MI:SS"Z"')
                   END;
    created_at := to_char(v_created_at AT TIME ZONE 'UTC', 'YYYY-MM-DD"T"HH24:MI:SS"Z"');
    updated_at := to_char(v_updated_at AT TIME ZONE 'UTC', 'YYYY-MM-DD"T"HH24:MI:SS"Z"');
    RETURN NEXT;
    RETURN;
END;
$$;

REVOKE ALL ON FUNCTION iam_lister_tenants_plateforme(uuid) FROM PUBLIC;
REVOKE ALL ON FUNCTION iam_transitionner_tenant_plateforme(uuid, text, text, uuid) FROM PUBLIC;

GRANT EXECUTE ON FUNCTION iam_lister_tenants_plateforme(uuid) TO app_rw;
GRANT EXECUTE ON FUNCTION iam_transitionner_tenant_plateforme(uuid, text, text, uuid) TO app_rw;
