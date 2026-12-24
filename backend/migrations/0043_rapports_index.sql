-- Migration 0043 (E-17) : index de lecture du tableau de bord. Gains mesurés sur
-- 1 500 élèves, 12 900 appels et 89 000 notes (module-reporting/benches/volume.sql).

-- Appels d'un jour, toutes classes : l'unicité existante commence par la classe.
CREATE INDEX attendance_sessions_jour_idx ON attendance_sessions (tenant_id, session_date);

-- Notes réellement saisies d'une évaluation, sans relire la table : c'est ce que
-- compte « notes manquantes », à l'accueil de chaque enseignant.
CREATE INDEX marks_saisies_idx ON marks (tenant_id, evaluation_id, enrollment_id)
    WHERE score IS NOT NULL OR is_absent;
