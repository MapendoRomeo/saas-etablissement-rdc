-- Migration 0068 (FR-EXM-003, FR-NOT-001, FR-RCP-012, UX-ASM-07) : notes.
--
--   * « Comptée » et « visible des familles » sont deux choses. Une évaluation publiée
--     est verrouillée et entre au bulletin ; `hidden_at` dit seulement que les familles
--     ne la voient pas (encore, ou plus). Le statut ne change pas : les téléphones déjà
--     installés, qui ne connaissent que ce champ, continuent de la lire.
--   * Une relance par évaluation et par jour : la date de la dernière est gardée ici.
--   * Le commentaire d'une note publiée se corrige aussi : l'historique garde l'ancien.
--   * Le maximum d'une catégorie peut différer d'une période à l'autre. Une ligne de
--     `category_period_maxima` est une exception ; sans elle, `category_weights` vaut
--     partout, comme avant.
--
-- Aucune donnée existante n'est modifiée : les évaluations déjà publiées restent
-- visibles, les barèmes gardent le même maximum toute l'année.

ALTER TABLE evaluations
    ADD COLUMN hidden_at     timestamptz,
    ADD COLUMN hidden_by     uuid REFERENCES users (id),
    -- Vide si l'évaluation n'a encore jamais été montrée aux familles.
    ADD COLUMN hidden_reason text,
    ADD COLUMN reminded_at   timestamptz,
    ADD COLUMN reminded_by   uuid REFERENCES users (id),
    ADD CONSTRAINT evaluations_hidden_check CHECK (
        (hidden_at IS NULL) = (hidden_by IS NULL)
        AND (hidden_at IS NOT NULL OR hidden_reason IS NULL)
        AND (hidden_at IS NULL OR status = 'published')),
    ADD CONSTRAINT evaluations_reminded_check
        CHECK ((reminded_at IS NULL) = (reminded_by IS NULL));

ALTER TABLE mark_revisions
    ADD COLUMN old_comment text,
    ADD COLUMN new_comment text;

CREATE TABLE category_period_maxima (
    id                   uuid         NOT NULL,
    tenant_id            uuid         NOT NULL REFERENCES tenants (id),
    assessment_scheme_id uuid         NOT NULL,
    category_id          uuid         NOT NULL,
    -- Période des travaux journaliers, ou semestre de l'examen.
    period_id            uuid         NOT NULL,
    max_score            numeric(6,2) NOT NULL,
    created_at           timestamptz  NOT NULL DEFAULT now(),
    PRIMARY KEY (tenant_id, id),
    -- Une exception disparaît avec le barème dont elle s'écarte.
    CONSTRAINT category_period_maxima_scheme_fk FOREIGN KEY (tenant_id, assessment_scheme_id)
        REFERENCES assessment_schemes (tenant_id, id) ON DELETE CASCADE,
    CONSTRAINT category_period_maxima_category_fk FOREIGN KEY (tenant_id, category_id)
        REFERENCES evaluation_categories (tenant_id, id),
    -- Une période se supprime tant qu'elle n'a servi à rien : son exception la suit.
    CONSTRAINT category_period_maxima_period_fk FOREIGN KEY (tenant_id, period_id)
        REFERENCES academic_periods (tenant_id, id) ON DELETE CASCADE,
    CONSTRAINT category_period_maxima_unique
        UNIQUE (tenant_id, assessment_scheme_id, category_id, period_id),
    CONSTRAINT category_period_maxima_values_check CHECK (max_score > 0)
);
SELECT isoler_table('category_period_maxima');
