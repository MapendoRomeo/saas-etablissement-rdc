-- Migration 0050 (US-06-01) : logo et signature de l'école sur les documents.
--
-- Les images sont en base et non dans le stockage objet : quelques dizaines de
-- kilo-octets, relues à chaque impression, qui doivent durer autant que les
-- documents qui les portent. Un bulletin ou un reçu déjà émis cite la sienne
-- par son identifiant ; la table est donc en ajout seul : changer de logo en
-- ajoute un autre, et l'ancien document se réimprime à l'identique.
CREATE TABLE school_images (
    id          uuid        NOT NULL,
    tenant_id   uuid        NOT NULL REFERENCES tenants (id),
    kind        text        NOT NULL,
    mime_type   text        NOT NULL,
    content     bytea       NOT NULL,
    sha256      text        NOT NULL,
    width       integer     NOT NULL,
    height      integer     NOT NULL,
    uploaded_by uuid        NOT NULL REFERENCES users (id),
    uploaded_at timestamptz NOT NULL DEFAULT now(),
    PRIMARY KEY (tenant_id, id),
    CONSTRAINT school_images_kind_check CHECK (kind IN ('logo', 'signature')),
    CONSTRAINT school_images_mime_check CHECK (mime_type IN ('image/png', 'image/jpeg')),
    CONSTRAINT school_images_content_check CHECK (octet_length(content) BETWEEN 1 AND 524288),
    CONSTRAINT school_images_dimensions_check
        CHECK (width BETWEEN 1 AND 2000 AND height BETWEEN 1 AND 2000)
);
SELECT isoler_table('school_images', true);

-- `logo_document_id` (0021), jamais remplie, reste en place : le module Documents
-- la consulte avant de supprimer un fichier.
ALTER TABLE schools
    ADD COLUMN logo_image_id      uuid,
    ADD COLUMN signature_image_id uuid,
    ADD COLUMN signatory_name     text,
    ADD COLUMN signatory_title    text,
    ADD CONSTRAINT schools_logo_image_fk
        FOREIGN KEY (tenant_id, logo_image_id) REFERENCES school_images (tenant_id, id),
    ADD CONSTRAINT schools_signature_image_fk
        FOREIGN KEY (tenant_id, signature_image_id) REFERENCES school_images (tenant_id, id),
    -- Une signature sans nom ni titre n'engage personne : les trois vont ensemble.
    ADD CONSTRAINT schools_signature_check
        CHECK (num_nonnulls(signature_image_id, signatory_name, signatory_title) IN (0, 3));
