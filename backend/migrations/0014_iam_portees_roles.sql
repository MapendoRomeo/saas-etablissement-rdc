-- Migration 0014 (US-03-03) : portée contextuelle des rôles personnalisés
-- d'établissement (FR-IAM-008, FR-IAM-014, architecture § 7.3, UX-IAM-05/06).
--
-- Une ligne de `custom_role_scopes` restreint un rôle personnalisé à une cible
-- de portée : école (`school`), campus (`campus`), niveau (`education_level`),
-- grade (`grade`), section (`section`) ou classe (`class`). `scope_id`
-- facultatif cible une entité précise ; `NULL` couvre toutes les entités du
-- type dans le tenant. L'absence de ligne pour un rôle = portée
-- « Établissement » (le tenant entier).
--
-- Table métier soumise à la RLS de tenant (US-04-01) et aux clés intra-tenant
-- (US-04-02) : la clé étrangère composite `(tenant_id, role_id)` vers
-- `custom_roles (tenant_id, id)` avec `ON DELETE CASCADE` interdit toute
-- portée rattachée au rôle d'un autre tenant et supprime les portées avec le
-- rôle ; l'unicité `NULLS NOT DISTINCT` interdit les doublons, y compris pour
-- une cible sans identifiant.
--
-- Limite : les tables de structure scolaire (`schools`, `campuses`,
-- `education_levels`, `grades`, `sections`, `classes`) n'existent pas encore
-- (stories US-06-*) ; `scope_id` n'a donc pas de clé étrangère vers ces tables
-- et reste validé côté applicatif (UUID, type connu, unicité, rôle du tenant
-- courant). Cette migration n'ajoute aucune table de plateforme ni fonction
-- `SECURITY DEFINER`.

CREATE TABLE custom_role_scopes (
    id         uuid        NOT NULL,
    tenant_id  uuid        NOT NULL REFERENCES tenants (id),
    role_id    uuid        NOT NULL,
    scope_type text        NOT NULL,
    scope_id   uuid        NULL,
    created_at timestamptz NOT NULL DEFAULT now(),
    PRIMARY KEY (tenant_id, id),
    CONSTRAINT custom_role_scopes_unique
        UNIQUE NULLS NOT DISTINCT (tenant_id, role_id, scope_type, scope_id),
    CONSTRAINT custom_role_scopes_role_fk
        FOREIGN KEY (tenant_id, role_id)
        REFERENCES custom_roles (tenant_id, id) ON DELETE CASCADE,
    CONSTRAINT custom_role_scopes_type_check
        CHECK (scope_type IN (
            'school',
            'campus',
            'education_level',
            'grade',
            'section',
            'class'
        ))
);

ALTER TABLE custom_role_scopes ENABLE ROW LEVEL SECURITY;
ALTER TABLE custom_role_scopes FORCE ROW LEVEL SECURITY;

CREATE POLICY tenant_isolation ON custom_role_scopes
    USING (tenant_id = current_setting('app.tenant_id')::uuid)
    WITH CHECK (tenant_id = current_setting('app.tenant_id')::uuid);

GRANT SELECT, INSERT, UPDATE, DELETE ON custom_role_scopes TO app_rw;
