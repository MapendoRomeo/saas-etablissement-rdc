-- Migration 0013 (US-03-02) : rôles personnalisés d'un établissement
-- (FR-IAM-005, BR-IAM-02, BR-IAM-03, EC-23, UC-IAM-002, UX-IAM-04/05,
-- architecture § 7.3).
--
-- Deux tables métier, soumises à la RLS de tenant (US-04-01) et aux clés
-- intra-tenant (US-04-02) :
--   * custom_roles             : rôles composés par l'établissement (code,
--     nom, description, actif). Le code est unique par tenant, au format
--     `^[A-Z][A-Z0-9_]{1,63}$`, et ne peut jamais reprendre un code de rôle
--     système de tenant ni un code de rôle global SaaS (`SUPER_ADMIN`,
--     `SUPER_COMPTABLE` — FR-IAM-012, BR-IAM-02).
--   * custom_role_permissions  : permissions accordées à un rôle personnalisé.
--     La clé étrangère composite `(permission_code, permission_global)` vers
--     `permissions(code, is_global)` avec `permission_global = false` interdit
--     déclarativement toute permission globale `saas.*` dans un rôle
--     d'établissement (BR-IAM-03, EC-23, DM-INV-019). La suppression d'un rôle
--     supprime ses lignes de permissions (`ON DELETE CASCADE`).
--
-- Les rôles système (migration 0012) restent en lecture seule et non
-- modifiables : cette migration ne les touche pas. Les permissions de portée
-- (école, campus, niveau, grade, section, classe) et l'attribution des rôles
-- aux utilisateurs arrivent avec US-03-03 et US-03-06 : à ce stade, un rôle
-- personnalisé porte la portée par défaut « Établissement » (le tenant).

CREATE TABLE custom_roles (
    id          uuid        NOT NULL,
    tenant_id   uuid        NOT NULL REFERENCES tenants (id),
    code        text        NOT NULL,
    name        text        NOT NULL,
    description text        NOT NULL,
    active      boolean     NOT NULL DEFAULT true,
    created_by  uuid        NOT NULL REFERENCES users (id),
    updated_by  uuid        NOT NULL REFERENCES users (id),
    created_at  timestamptz NOT NULL DEFAULT now(),
    updated_at  timestamptz NOT NULL DEFAULT now(),
    version     bigint      NOT NULL DEFAULT 1,
    PRIMARY KEY (tenant_id, id),
    CONSTRAINT custom_roles_code_unique UNIQUE (tenant_id, code),
    CONSTRAINT custom_roles_code_check
        CHECK (code ~ '^[A-Z][A-Z0-9_]{1,63}$'),
    CONSTRAINT custom_roles_code_reserved_check
        CHECK (code NOT IN (
            'PROMOTEUR',
            'DIRECTEUR',
            'PREFET_ETUDES',
            'DIRECTEUR_ETUDES',
            'DIRECTEUR_DISCIPLINES',
            'SURVEILLANT',
            'COMPTABLE',
            'BIBLIOTHECAIRE',
            'ENSEIGNANT',
            'PARENT',
            'ELEVE',
            'PERSONNEL',
            'SUPER_ADMIN',
            'SUPER_COMPTABLE'
        )),
    CONSTRAINT custom_roles_name_check
        CHECK (char_length(btrim(name)) BETWEEN 1 AND 100),
    CONSTRAINT custom_roles_description_check
        CHECK (char_length(btrim(description)) BETWEEN 1 AND 300)
);

CREATE TABLE custom_role_permissions (
    id                uuid        NOT NULL,
    tenant_id         uuid        NOT NULL REFERENCES tenants (id),
    role_id           uuid        NOT NULL,
    permission_code   text        NOT NULL,
    permission_global boolean     NOT NULL DEFAULT false,
    created_at        timestamptz NOT NULL DEFAULT now(),
    PRIMARY KEY (tenant_id, id),
    CONSTRAINT custom_role_permissions_unique
        UNIQUE (tenant_id, role_id, permission_code),
    CONSTRAINT custom_role_permissions_role_fk
        FOREIGN KEY (tenant_id, role_id)
        REFERENCES custom_roles (tenant_id, id) ON DELETE CASCADE,
    CONSTRAINT custom_role_permissions_permission_fk
        FOREIGN KEY (permission_code, permission_global)
        REFERENCES permissions (code, is_global),
    CONSTRAINT custom_role_permissions_tenant_only_check
        CHECK (permission_global = false)
);

ALTER TABLE custom_roles ENABLE ROW LEVEL SECURITY;
ALTER TABLE custom_roles FORCE ROW LEVEL SECURITY;

CREATE POLICY tenant_isolation ON custom_roles
    USING (tenant_id = current_setting('app.tenant_id')::uuid)
    WITH CHECK (tenant_id = current_setting('app.tenant_id')::uuid);

ALTER TABLE custom_role_permissions ENABLE ROW LEVEL SECURITY;
ALTER TABLE custom_role_permissions FORCE ROW LEVEL SECURITY;

CREATE POLICY tenant_isolation ON custom_role_permissions
    USING (tenant_id = current_setting('app.tenant_id')::uuid)
    WITH CHECK (tenant_id = current_setting('app.tenant_id')::uuid);

GRANT SELECT, INSERT, UPDATE, DELETE ON custom_roles TO app_rw;
GRANT SELECT, INSERT, UPDATE, DELETE ON custom_role_permissions TO app_rw;
