-- Migration 0082 (BR-TTB-05, FR-TTB-004) : ce que l'école fait d'un cours planifié
-- au-delà de ses heures prévues.
--
-- Une ligne au plus par école ; sans ligne, le dépassement est signalé sans bloquer,
-- comme avant cette migration.

CREATE TABLE timetable_settings (
    id           uuid        NOT NULL,
    tenant_id    uuid        NOT NULL REFERENCES tenants (id),
    -- `warn` : le dépassement se lit avant de publier ; `block` : il empêche de publier.
    hours_policy text        NOT NULL,
    updated_by   uuid        NOT NULL REFERENCES users (id),
    created_at   timestamptz NOT NULL DEFAULT now(),
    updated_at   timestamptz NOT NULL DEFAULT now(),
    version      bigint      NOT NULL DEFAULT 1,
    PRIMARY KEY (tenant_id, id),
    CONSTRAINT timetable_settings_tenant_unique UNIQUE (tenant_id),
    CONSTRAINT timetable_settings_hours_check CHECK (hours_policy IN ('warn', 'block'))
);
SELECT isoler_table('timetable_settings');
