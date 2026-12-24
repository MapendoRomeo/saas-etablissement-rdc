-- Migration 0018 (US-05-01) : provisionnement d'un tenant par la plateforme
-- et administrateur initial (FR-SAAS-001..003, FR-SAAS-011, architecture § 6.5).
--
--   * tenants : champs d'identité de provisionnement `establishment_type`
--     (maternelle, primaire, secondaire, mixte), `country` (code ISO 3166-1
--     alpha-2 en majuscules) et `domain` (nom de domaine unique, normalisé en
--     minuscules). Ces colonnes restent nulles pour les tenants existants et
--     les insertions historiques (seed, tests) ; la contrainte
--     `tenants_configuration_complete_check` les exige dès que le statut vaut
--     `configuration`. Le statut `configuration` (« en configuration ») est
--     ajouté au cycle de vie du tenant.
--   * tenant_invitations : marqueur `is_initial_admin` porté par l'invitation
--     du premier administrateur. À l'acceptation, l'appartenance créée ou
--     réactivée devient propriétaire (`is_owner = true`) ; les invitations
--     ordinaires conservent `is_owner = false`.
--   * Fonctions SECURITY DEFINER (seuls chemins explicites de `app_rw` vers
--     les tables de plateforme, zéro privilège direct conservé) :
--       - `iam_permissions_globales_utilisateur(uuid)` : permissions globales
--         `saas.*` effectives d'un compte actif, lues dans
--         `global_role_assignments` et `saas_role_permissions` ;
--       - `iam_creer_tenant_plateforme(...)` : crée un tenant en état
--         `configuration` après revérification côté base que l'acteur actif
--         détient `saas.tenant.approve`. Retourne `false` sinon.
--
-- L'opération complète (tenant, invitation, audit) est réalisée dans une
-- transaction `TenantDb` portant le contexte du nouveau tenant : aucune donnée
-- métier d'un autre établissement n'est lue ni écrite.

ALTER TABLE tenants
    DROP CONSTRAINT tenants_status_check;

ALTER TABLE tenants
    ADD CONSTRAINT tenants_status_check
        CHECK (status IN ('configuration', 'pending', 'active', 'past_due', 'suspended', 'archived'));

ALTER TABLE tenants
    ADD COLUMN establishment_type text,
    ADD COLUMN country text,
    ADD COLUMN domain text;

ALTER TABLE tenants
    ADD CONSTRAINT tenants_establishment_type_check
        CHECK (establishment_type IS NULL OR establishment_type IN ('maternelle', 'primaire', 'secondaire', 'mixte')),
    ADD CONSTRAINT tenants_country_check
        CHECK (country IS NULL OR country ~ '^[A-Z]{2}$'),
    ADD CONSTRAINT tenants_domain_check
        CHECK (
            domain IS NULL
            OR (
                domain = lower(domain)
                AND char_length(domain) BETWEEN 4 AND 253
                AND domain ~ '^([a-z0-9]([a-z0-9-]{0,61}[a-z0-9])?\.)+[a-z]{2,63}$'
            )
        ),
    ADD CONSTRAINT tenants_domain_unique UNIQUE (domain),
    ADD CONSTRAINT tenants_configuration_complete_check
        CHECK (
            status <> 'configuration'
            OR (establishment_type IS NOT NULL AND country IS NOT NULL AND domain IS NOT NULL)
        );

COMMENT ON COLUMN tenants.establishment_type IS
    'Type d''établissement (maternelle, primaire, secondaire, mixte) — US-05-01';
COMMENT ON COLUMN tenants.country IS
    'Code pays ISO 3166-1 alpha-2 en majuscules — US-05-01';
COMMENT ON COLUMN tenants.domain IS
    'Domaine unique normalisé en minuscules — US-05-01';

ALTER TABLE tenant_invitations
    ADD COLUMN is_initial_admin boolean NOT NULL DEFAULT false;

ALTER TABLE tenant_invitations
    ADD CONSTRAINT tenant_invitations_initial_admin_check
        CHECK (NOT is_initial_admin OR role_code = 'PROMOTEUR');

COMMENT ON COLUMN tenant_invitations.is_initial_admin IS
    'Invitation du premier administrateur (propriétaire à l''acceptation) — US-05-01';

CREATE OR REPLACE FUNCTION iam_permissions_globales_utilisateur(p_user_id uuid)
RETURNS TABLE (permission_code text)
LANGUAGE sql
STABLE
SECURITY DEFINER
SET search_path = public, pg_temp
AS $$
    SELECT DISTINCT srp.permission_code
    FROM public.users u
    JOIN public.global_role_assignments gra ON gra.user_id = u.id
    JOIN public.saas_role_permissions srp ON srp.role_code = gra.role_code
    WHERE u.id = p_user_id
      AND u.status = 'active'
    ORDER BY srp.permission_code;
$$;

CREATE OR REPLACE FUNCTION iam_creer_tenant_plateforme(
    p_tenant_id uuid,
    p_code text,
    p_name text,
    p_establishment_type text,
    p_country text,
    p_domain text,
    p_actor_user_id uuid
)
RETURNS boolean
LANGUAGE plpgsql
VOLATILE
SECURITY DEFINER
SET search_path = public, pg_temp
AS $$
BEGIN
    IF NOT EXISTS (
        SELECT 1
        FROM public.users u
        JOIN public.global_role_assignments gra ON gra.user_id = u.id
        JOIN public.saas_role_permissions srp ON srp.role_code = gra.role_code
        WHERE u.id = p_actor_user_id
          AND u.status = 'active'
          AND srp.permission_code = 'saas.tenant.approve'
    ) THEN
        RETURN false;
    END IF;

    INSERT INTO public.tenants (
        id, code, name, status, establishment_type, country, domain
    )
    VALUES (
        p_tenant_id,
        lower(btrim(p_code)),
        btrim(p_name),
        'configuration',
        lower(btrim(p_establishment_type)),
        upper(btrim(p_country)),
        lower(btrim(p_domain))
    );
    RETURN true;
END;
$$;

REVOKE ALL ON FUNCTION iam_permissions_globales_utilisateur(uuid) FROM PUBLIC;
REVOKE ALL ON FUNCTION iam_creer_tenant_plateforme(uuid, text, text, text, text, text, uuid) FROM PUBLIC;

GRANT EXECUTE ON FUNCTION iam_permissions_globales_utilisateur(uuid) TO app_rw;
GRANT EXECUTE ON FUNCTION iam_creer_tenant_plateforme(uuid, text, text, text, text, text, uuid) TO app_rw;
