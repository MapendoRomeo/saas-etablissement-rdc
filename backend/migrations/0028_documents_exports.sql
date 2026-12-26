-- Migration 0028 (E-15, E-17) : documents et exports. Le contenu vit dans le
-- stockage objet privé ; seules les métadonnées sont en base.

CREATE TABLE documents (
    id                uuid        NOT NULL,
    tenant_id         uuid        NOT NULL REFERENCES tenants (id),
    owner_type        text        NOT NULL,
    owner_id          uuid,
    category          text        NOT NULL,
    title             text        NOT NULL,
    original_filename text        NOT NULL,
    mime_type         text        NOT NULL,
    size_bytes        bigint      NOT NULL,
    storage_path      text        NOT NULL,
    checksum_sha256   text,
    access_level      text        NOT NULL DEFAULT 'staff',
    status            text        NOT NULL DEFAULT 'pending',
    scan_result       text,
    scanned_at        timestamptz,
    uploaded_by       uuid        NOT NULL REFERENCES users (id),
    deleted_at        timestamptz,
    deleted_by        uuid        REFERENCES users (id),
    created_at        timestamptz NOT NULL DEFAULT now(),
    updated_at        timestamptz NOT NULL DEFAULT now(),
    PRIMARY KEY (tenant_id, id),
    CONSTRAINT documents_storage_unique UNIQUE (tenant_id, storage_path),
    CONSTRAINT documents_owner_check CHECK (owner_type IN
        ('school', 'student', 'employee', 'contract', 'expense', 'justification', 'class')),
    CONSTRAINT documents_size_check CHECK (size_bytes BETWEEN 1 AND 20971520),
    CONSTRAINT documents_mime_check CHECK (mime_type IN
        ('application/pdf', 'image/jpeg', 'image/png')),
    CONSTRAINT documents_access_check CHECK (access_level IN ('staff', 'family', 'restricted')),
    -- pending : URL émise ; uploaded : reçu, en attente d'analyse ;
    -- available : analysé sain ; quarantined : refusé ou non analysable.
    CONSTRAINT documents_status_check CHECK (status IN
        ('pending', 'uploaded', 'available', 'quarantined', 'deleted'))
);
CREATE INDEX documents_proprietaire_idx ON documents (tenant_id, owner_type, owner_id, status);
SELECT isoler_table('documents');

CREATE TABLE export_jobs (
    id           uuid        NOT NULL,
    tenant_id    uuid        NOT NULL REFERENCES tenants (id),
    requested_by uuid        NOT NULL REFERENCES users (id),
    report_type  text        NOT NULL,
    format       text        NOT NULL,
    filters      jsonb       NOT NULL DEFAULT '{}'::jsonb,
    row_count    integer,
    status       text        NOT NULL DEFAULT 'completed',
    error        text,
    requested_at timestamptz NOT NULL DEFAULT now(),
    completed_at timestamptz,
    PRIMARY KEY (tenant_id, id),
    CONSTRAINT export_jobs_format_check CHECK (format IN ('csv', 'pdf')),
    CONSTRAINT export_jobs_status_check CHECK (status IN ('queued', 'running', 'completed', 'failed'))
);
CREATE INDEX export_jobs_demandeur_idx ON export_jobs (tenant_id, requested_by, requested_at DESC);
SELECT isoler_table('export_jobs');
