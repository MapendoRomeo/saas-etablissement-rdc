-- Migration 0064 (FR-ATT-001, US-10-03) : une journée ne se compte qu'une fois.
--
-- Une école peut faire l'appel de la journée et celui de chaque cours. Les
-- additionner donnerait sept absences à l'élève qui a manqué un seul jour. Pour
-- une classe et un jour, l'appel validé le plus large fait donc foi : la journée,
-- sinon les demi-journées, sinon les cours. Les autres feuilles restent dans
-- l'historique, avec leur heure ; elles n'entrent pas dans les totaux.
--
-- Tous les totaux passent par cette fonction : assiduité, accueil, rapports,
-- bulletins, espace famille. Elle rend les feuilles entières pour se substituer à
-- la table dans une requête. Comme `emplois_en_vigueur`, ni SECURITY DEFINER, qui
-- échapperait à l'isolation, ni SET, qui empêcherait PostgreSQL de la fondre dans
-- la requête appelante.
CREATE FUNCTION appels_comptes(p_tenant uuid)
RETURNS SETOF attendance_sessions
LANGUAGE sql STABLE AS $$
    SELECT f.*
    FROM public.attendance_sessions f
    WHERE f.tenant_id = p_tenant AND f.status IN ('submitted', 'locked')
      -- Un NOT EXISTS seul, sans OR autour : PostgreSQL en fait une jointure, et lit
      -- une année d'appels de cours vingt fois plus vite.
      AND NOT EXISTS (
          SELECT 1 FROM public.attendance_sessions g
          WHERE g.tenant_id = f.tenant_id AND g.class_id = f.class_id
            AND g.session_date = f.session_date AND g.status IN ('submitted', 'locked')
            AND f.session_type <> 'daily' AND g.session_type <> 'course'
            AND (f.session_type = 'course' OR g.session_type = 'daily'))
$$;
REVOKE ALL ON FUNCTION appels_comptes(uuid) FROM PUBLIC;
GRANT EXECUTE ON FUNCTION appels_comptes(uuid) TO app_rw;
