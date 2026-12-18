-- Migration initiale (EN-01-01) : socle multi-tenant minimal.
-- Trois tables alignées sur le modèle de domaine (§ 5.1 et § 5.2) :
--   * tenants            : frontière d'isolation et unité d'abonnement ;
--   * users              : compte global d'authentification (non rattaché à un tenant) ;
--   * tenant_memberships : appartenance d'un utilisateur à un tenant.
--
-- Conventions (architecture § 8.1) : identifiants UUIDv7 générés côté
-- application, horodatages timestamptz UTC, `version` pour la concurrence
-- optimiste. Les migrations sont forward-only : les stories S2/S3 étendront
-- ce schéma (rôles, permissions, sessions, RLS, Person…).

CREATE TABLE tenants (
    id              uuid PRIMARY KEY,
    code            text        NOT NULL,
    name            text        NOT NULL,
    status          text        NOT NULL DEFAULT 'pending',
    base_currency   text        NOT NULL DEFAULT 'USD',
    timezone        text        NOT NULL DEFAULT 'Africa/Kinshasa',
    activated_at    timestamptz,
    suspended_at    timestamptz,
    archived_at     timestamptz,
    created_at      timestamptz NOT NULL DEFAULT now(),
    updated_at      timestamptz NOT NULL DEFAULT now(),
    version         bigint      NOT NULL DEFAULT 1,
    CONSTRAINT tenants_code_unique UNIQUE (code),
    CONSTRAINT tenants_code_format CHECK (code ~ '^[a-z0-9]([a-z0-9-]*[a-z0-9])?$'),
    CONSTRAINT tenants_code_length CHECK (char_length(code) BETWEEN 2 AND 63),
    CONSTRAINT tenants_status_check
        CHECK (status IN ('pending', 'active', 'past_due', 'suspended', 'archived')),
    CONSTRAINT tenants_base_currency_check CHECK (base_currency IN ('USD', 'CDF'))
);

CREATE TABLE users (
    id                  uuid PRIMARY KEY,
    email               text        NOT NULL,
    password_hash       text        NOT NULL,
    email_verified_at   timestamptz,
    status              text        NOT NULL DEFAULT 'invited',
    mfa_enabled         boolean     NOT NULL DEFAULT false,
    last_login_at       timestamptz,
    created_at          timestamptz NOT NULL DEFAULT now(),
    updated_at          timestamptz NOT NULL DEFAULT now(),
    version             bigint      NOT NULL DEFAULT 1,
    CONSTRAINT users_status_check
        CHECK (status IN ('invited', 'active', 'disabled', 'locked'))
);

CREATE UNIQUE INDEX users_email_lower_unique ON users (lower(email));

CREATE TABLE tenant_memberships (
    id          uuid PRIMARY KEY,
    tenant_id   uuid        NOT NULL REFERENCES tenants (id),
    user_id     uuid        NOT NULL REFERENCES users (id),
    status      text        NOT NULL DEFAULT 'invited',
    is_owner    boolean     NOT NULL DEFAULT false,
    invited_by  uuid,
    joined_at   timestamptz,
    created_at  timestamptz NOT NULL DEFAULT now(),
    updated_at  timestamptz NOT NULL DEFAULT now(),
    version     bigint      NOT NULL DEFAULT 1,
    CONSTRAINT tenant_memberships_tenant_user_unique UNIQUE (tenant_id, user_id),
    CONSTRAINT tenant_memberships_status_check
        CHECK (status IN ('invited', 'active', 'suspended', 'revoked'))
);

CREATE INDEX tenant_memberships_user_id_idx ON tenant_memberships (user_id);
