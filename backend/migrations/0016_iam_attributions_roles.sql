-- Migration 0016 (US-03-06) : niveaux d'enseignement activés et attribution
-- des rôles aux membres (FR-IAM-003, FR-IAM-007, FR-IAM-009, FR-TNT-002,
-- BR-IAM-04, BR-IAM-06, BR-IAM-07, architecture § 7.3, UX-IAM-06).
--
-- Trois tables métier sous RLS de tenant (`tenant_isolation`) et clés
-- intra-tenant (US-04-01, US-04-02), avec GRANT à `app_rw` :
--   * `tenant_education_levels` : niveaux que l'école active (`maternelle`,
--     `primaire`, `secondaire` ; au moins un — FR-TNT-002). Représentation
--     minimale en attendant les entités scolaires (US-06-04) : le niveau
--     `secondaire` conditionne l'attribution des rôles système
--     `secondary_only` (FR-IAM-007, BR-IAM-04). Aucune ligne par défaut :
--     un établissement sans niveau configuré refuse les rôles
--     secondaire-only (échec fermé).
--   * `membership_role_assignments` : rôle attribué à une appartenance
--     (rôle système par `role_code` ou rôle personnalisé par
--     `custom_role_id`), auteur (`assigned_by`) et date (`assigned_at`).
--     La clé étrangère composite `(tenant_id, membership_id)` vers
--     `tenant_memberships (tenant_id, id)` et `(tenant_id, custom_role_id)`
--     vers `custom_roles (tenant_id, id)` interdit tout rattachement
--     inter-tenant ; `role_code` référence le catalogue de plateforme
--     `system_roles` (contrôle référentiel par le propriétaire de la table,
--     sans privilège direct pour `app_rw`). La suppression d'une appartenance
--     ou d'un rôle personnalisé supprime ses attributions (`ON DELETE
--     CASCADE`), ce qui rend le retrait effectif immédiatement (FR-IAM-009,
--     BR-IAM-06).
--   * `membership_role_scopes` : portée de l'attribution (école, campus,
--     niveau, grade, section, classe ; aucune ligne = portée Établissement).
--     Unicité `NULLS NOT DISTINCT` interdisant les doublons.
--
-- L'unicité `(tenant_id, membership_id, role_kind, role_code,
-- custom_role_id)` interdit d'attribuer deux fois le même rôle à un membre.
-- Les droits effectifs ne sont jamais portés par le jeton : ils sont
-- recalculés à chaque requête depuis ces tables (`charger_droits_acteur`),
-- si bien qu'un retrait prend effet sans attendre l'expiration du jeton.
--
-- Aucune table de plateforme ni fonction `SECURITY DEFINER` n'est ajoutée.

CREATE TABLE tenant_education_levels (
    id         uuid        NOT NULL,
    tenant_id  uuid        NOT NULL REFERENCES tenants (id),
    level_code text        NOT NULL,
    created_at timestamptz NOT NULL DEFAULT now(),
    PRIMARY KEY (tenant_id, id),
    CONSTRAINT tenant_education_levels_level_unique
        UNIQUE (tenant_id, level_code),
    CONSTRAINT tenant_education_levels_code_check
        CHECK (level_code IN ('maternelle', 'primaire', 'secondaire'))
);

ALTER TABLE tenant_education_levels ENABLE ROW LEVEL SECURITY;
ALTER TABLE tenant_education_levels FORCE ROW LEVEL SECURITY;

CREATE POLICY tenant_isolation ON tenant_education_levels
    USING (tenant_id = current_setting('app.tenant_id')::uuid)
    WITH CHECK (tenant_id = current_setting('app.tenant_id')::uuid);

GRANT SELECT, INSERT, UPDATE, DELETE ON tenant_education_levels TO app_rw;

CREATE TABLE membership_role_assignments (
    id             uuid        NOT NULL,
    tenant_id      uuid        NOT NULL REFERENCES tenants (id),
    membership_id  uuid        NOT NULL,
    role_kind      text        NOT NULL,
    role_code      text        NULL,
    custom_role_id uuid        NULL,
    assigned_by    uuid        NOT NULL REFERENCES users (id),
    assigned_at    timestamptz NOT NULL DEFAULT now(),
    PRIMARY KEY (tenant_id, id),
    CONSTRAINT membership_role_assignments_kind_check
        CHECK (role_kind IN ('system', 'custom')),
    CONSTRAINT membership_role_assignments_role_check
        CHECK (
            (role_kind = 'system' AND role_code IS NOT NULL AND custom_role_id IS NULL)
            OR (role_kind = 'custom' AND role_code IS NULL AND custom_role_id IS NOT NULL)
        ),
    CONSTRAINT membership_role_assignments_unique
        UNIQUE NULLS NOT DISTINCT (tenant_id, membership_id, role_kind, role_code, custom_role_id),
    CONSTRAINT membership_role_assignments_membership_fk
        FOREIGN KEY (tenant_id, membership_id)
        REFERENCES tenant_memberships (tenant_id, id) ON DELETE CASCADE,
    CONSTRAINT membership_role_assignments_system_role_fk
        FOREIGN KEY (role_code) REFERENCES system_roles (code) ON DELETE RESTRICT,
    CONSTRAINT membership_role_assignments_custom_role_fk
        FOREIGN KEY (tenant_id, custom_role_id)
        REFERENCES custom_roles (tenant_id, id) ON DELETE CASCADE
);

ALTER TABLE membership_role_assignments ENABLE ROW LEVEL SECURITY;
ALTER TABLE membership_role_assignments FORCE ROW LEVEL SECURITY;

CREATE POLICY tenant_isolation ON membership_role_assignments
    USING (tenant_id = current_setting('app.tenant_id')::uuid)
    WITH CHECK (tenant_id = current_setting('app.tenant_id')::uuid);

GRANT SELECT, INSERT, UPDATE, DELETE ON membership_role_assignments TO app_rw;

CREATE TABLE membership_role_scopes (
    id            uuid        NOT NULL,
    tenant_id     uuid        NOT NULL REFERENCES tenants (id),
    assignment_id uuid        NOT NULL,
    scope_type    text        NOT NULL,
    scope_id      uuid        NULL,
    created_at    timestamptz NOT NULL DEFAULT now(),
    PRIMARY KEY (tenant_id, id),
    CONSTRAINT membership_role_scopes_unique
        UNIQUE NULLS NOT DISTINCT (tenant_id, assignment_id, scope_type, scope_id),
    CONSTRAINT membership_role_scopes_assignment_fk
        FOREIGN KEY (tenant_id, assignment_id)
        REFERENCES membership_role_assignments (tenant_id, id) ON DELETE CASCADE,
    CONSTRAINT membership_role_scopes_type_check
        CHECK (scope_type IN (
            'school',
            'campus',
            'education_level',
            'grade',
            'section',
            'class'
        ))
);

ALTER TABLE membership_role_scopes ENABLE ROW LEVEL SECURITY;
ALTER TABLE membership_role_scopes FORCE ROW LEVEL SECURITY;

CREATE POLICY tenant_isolation ON membership_role_scopes
    USING (tenant_id = current_setting('app.tenant_id')::uuid)
    WITH CHECK (tenant_id = current_setting('app.tenant_id')::uuid);

GRANT SELECT, INSERT, UPDATE, DELETE ON membership_role_scopes TO app_rw;
