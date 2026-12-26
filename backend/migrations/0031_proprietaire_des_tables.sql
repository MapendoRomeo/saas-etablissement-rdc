-- Migration 0031 : le propriétaire des tables voit toutes les écoles.
--
-- La RLS est forcée : elle s'applique aussi au propriétaire des tables, le compte
-- qui migre, qui sauvegarde, et dont les fonctions SECURITY DEFINER prennent les
-- droits. Un superutilisateur y échappe, d'où l'absence d'erreur sur les postes et
-- en CI. Le compte maître d'Amazon RDS n'en est pas un et ne peut pas le devenir :
-- ajouter une clé étrangère, se connecter et sauvegarder échouaient.
--
-- Une politique nommée le permet, au lieu de retirer FORCE : elle ne vise que le
-- propriétaire de la table, jamais `app_rw`, et tout autre compte reste isolé.

CREATE FUNCTION ouvrir_au_proprietaire(p_table regclass)
RETURNS void
LANGUAGE plpgsql
SET search_path = public, pg_temp
AS $$
DECLARE
    v_proprietaire regrole;
BEGIN
    SELECT relowner::regrole INTO STRICT v_proprietaire FROM pg_class WHERE oid = p_table;
    IF EXISTS (SELECT 1 FROM pg_policy WHERE polrelid = p_table AND polname = 'proprietaire') THEN
        EXECUTE format('DROP POLICY proprietaire ON %s', p_table);
    END IF;
    EXECUTE format(
        'CREATE POLICY proprietaire ON %s TO %s USING (true) WITH CHECK (true)',
        p_table, v_proprietaire);
END;
$$;
REVOKE ALL ON FUNCTION ouvrir_au_proprietaire(regclass) FROM PUBLIC;

-- Les tables à venir : mêmes règles qu'en 0020, plus celle-ci.
CREATE OR REPLACE FUNCTION isoler_table(p_table regclass, p_ajout_seul boolean DEFAULT false)
RETURNS void
LANGUAGE plpgsql
SET search_path = public, pg_temp
AS $$
BEGIN
    EXECUTE format('ALTER TABLE %s ENABLE ROW LEVEL SECURITY', p_table);
    EXECUTE format('ALTER TABLE %s FORCE ROW LEVEL SECURITY', p_table);
    EXECUTE format(
        'CREATE POLICY tenant_isolation ON %s
             USING (tenant_id = current_setting(''app.tenant_id'')::uuid)
             WITH CHECK (tenant_id = current_setting(''app.tenant_id'')::uuid)', p_table);
    PERFORM ouvrir_au_proprietaire(p_table);
    IF p_ajout_seul THEN
        EXECUTE format('GRANT SELECT, INSERT ON %s TO app_rw', p_table);
    ELSE
        EXECUTE format('GRANT SELECT, INSERT, UPDATE, DELETE ON %s TO app_rw', p_table);
    END IF;
END;
$$;

-- Les tables déjà là.
DO $$
BEGIN
    PERFORM ouvrir_au_proprietaire(c.oid)
       FROM pg_class c
       JOIN pg_namespace n ON n.oid = c.relnamespace
      WHERE n.nspname = 'public' AND c.relforcerowsecurity;
END;
$$;
