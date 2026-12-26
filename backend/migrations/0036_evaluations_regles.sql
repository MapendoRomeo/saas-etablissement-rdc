-- Migration 0036 (E-11) : règles de calcul configurables et précision des
-- résultats.

-- BR-NOT-06, FR-NOT-008 : le traitement d'une absence est un choix de l'école
-- (évaluation neutralisée ou zéro), jamais une valeur implicite. Une note
-- manquante n'est, elle, jamais comptée : elle est signalée.
-- FR-RCP-021 : le repêchage remplace l'examen, toujours ou s'il est meilleur.
ALTER TABLE assessment_schemes
    ADD COLUMN absence_rule  text NOT NULL DEFAULT 'exclude',
    ADD COLUMN remedial_rule text NOT NULL DEFAULT 'best',
    ADD CONSTRAINT assessment_schemes_absence_check
        CHECK (absence_rule IN ('exclude', 'zero')),
    ADD CONSTRAINT assessment_schemes_remedial_check
        CHECK (remedial_rule IN ('best', 'replace'));

-- DM-INV-042 : pas d'arrondi intermédiaire. Six décimales suffisaient à séparer
-- deux élèves à égalité (tiers de points) et à fausser le départage.
ALTER TABLE subject_results
    ALTER COLUMN total           TYPE numeric(28,16),
    ALTER COLUMN max_total       TYPE numeric(28,16),
    ALTER COLUMN percentage      TYPE numeric(28,16),
    ALTER COLUMN weighted_points TYPE numeric(28,16),
    ALTER COLUMN weighted_max    TYPE numeric(28,16);

CREATE INDEX mark_revisions_note_idx ON mark_revisions (tenant_id, mark_id, changed_at);
