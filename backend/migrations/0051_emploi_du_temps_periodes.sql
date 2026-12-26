-- Migration 0051 (US-09-02) : emploi du temps d'une période.
--
-- Une école change souvent de grille au second semestre. Un emploi du temps
-- peut désormais ne valoir que pour une période de son année. Sans période, il
-- vaut pour toute l'année : c'est le sens que gardent tous ceux déjà
-- enregistrés, aucune ligne n'est donc réécrite.

-- Cible de la clé étrangère ci-dessous : la période est de la même année que
-- l'emploi du temps, quoi que fasse le code.
ALTER TABLE academic_periods
    ADD CONSTRAINT academic_periods_annee_unique UNIQUE (tenant_id, academic_year_id, id);

ALTER TABLE timetables
    ADD COLUMN academic_period_id uuid,
    ADD CONSTRAINT timetables_period_fk
        FOREIGN KEY (tenant_id, academic_year_id, academic_period_id)
        REFERENCES academic_periods (tenant_id, academic_year_id, id);

-- Un seul publié et un seul brouillon par classe et par période, l'année
-- entière comptant pour une. La révision reste numérotée par classe : elle
-- désigne une version sans qu'il faille citer la période.
DROP INDEX timetables_publie_unique;
DROP INDEX timetables_brouillon_unique;
CREATE UNIQUE INDEX timetables_publie_unique
    ON timetables (tenant_id, class_id, academic_period_id) NULLS NOT DISTINCT
    WHERE status = 'published';
CREATE UNIQUE INDEX timetables_brouillon_unique
    ON timetables (tenant_id, class_id, academic_period_id) NULLS NOT DISTINCT
    WHERE status = 'draft';

-- Emplois du temps en vigueur un jour donné, un par classe : celui de la
-- période qui contient ce jour, la plus courte d'abord (une période prime sur
-- son semestre), à défaut celui de l'année. Avant la rentrée et après la fin de
-- l'année, le jour retenu est le premier ou le dernier de l'année : la grille
-- publiée pour le premier semestre se consulte dès l'été.
--
-- Tous les modules passent par cette fonction : la règle n'est écrite qu'ici.
-- Ni SECURITY DEFINER, qui échapperait à l'isolation, ni SET, qui empêcherait
-- PostgreSQL de fondre la fonction dans la requête appelante.
CREATE FUNCTION emplois_en_vigueur(p_tenant uuid, p_jour date)
RETURNS TABLE (timetable_id uuid)
LANGUAGE sql STABLE AS $$
    SELECT DISTINCT ON (t.class_id) t.id
    FROM public.timetables t
    JOIN public.academic_years y ON y.tenant_id = t.tenant_id AND y.id = t.academic_year_id
    LEFT JOIN public.academic_periods p
      ON p.tenant_id = t.tenant_id AND p.id = t.academic_period_id
    WHERE t.tenant_id = p_tenant AND t.status = 'published'
      AND (t.academic_period_id IS NULL
           OR least(greatest(p_jour, y.start_date), y.end_date)
              BETWEEN p.start_date AND p.end_date)
    ORDER BY t.class_id, t.academic_period_id IS NULL, p.parent_period_id IS NULL
$$;
REVOKE ALL ON FUNCTION emplois_en_vigueur(uuid, date) FROM PUBLIC;
GRANT EXECUTE ON FUNCTION emplois_en_vigueur(uuid, date) TO app_rw;
