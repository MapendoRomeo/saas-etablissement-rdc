-- Migration 0035 (E-10, E-20) : ce dont dépendent l'appel et le tirage
-- incrémental `GET /sync/pull`.

-- Élèves d'une classe à une date : la table n'était indexée que par inscription.
CREATE INDEX enrollment_class_history_classe_idx
    ON enrollment_class_history (tenant_id, class_id, start_date);
CREATE INDEX absence_justifications_inscription_idx
    ON absence_justifications (tenant_id, enrollment_id);

-- Parcours par date de modification, départagé par l'identifiant.
CREATE INDEX attendance_sessions_modification_idx
    ON attendance_sessions (tenant_id, updated_at, id);
CREATE INDEX attendance_records_modification_idx
    ON attendance_records (tenant_id, updated_at, id);
CREATE INDEX marks_modification_idx ON marks (tenant_id, updated_at, id);

-- Le tirage ne voit une modification que par `updated_at` : un UPDATE qui
-- l'oublie laisserait les appareils sur une ancienne valeur, sans erreur. Une
-- date fixée explicitement est respectée.
CREATE FUNCTION horodater_modification()
RETURNS trigger LANGUAGE plpgsql SET search_path = public, pg_temp AS $$
BEGIN
    NEW.updated_at := now();
    RETURN NEW;
END;
$$;
DO $$
DECLARE v_table text;
BEGIN
    FOREACH v_table IN ARRAY ARRAY[
        'persons', 'students', 'enrollments', 'classes', 'subjects', 'class_subjects',
        'academic_periods', 'evaluation_categories', 'evaluations', 'marks',
        'attendance_sessions', 'attendance_records']
    LOOP
        EXECUTE format(
            'CREATE TRIGGER %1$s_horodater BEFORE UPDATE ON %1$s FOR EACH ROW
                 WHEN (NEW.updated_at IS NOT DISTINCT FROM OLD.updated_at
                       AND NEW.* IS DISTINCT FROM OLD.*)
                 EXECUTE FUNCTION horodater_modification()', v_table);
    END LOOP;
END;
$$;
