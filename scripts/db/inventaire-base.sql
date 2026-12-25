-- Inventaire d'une base : structure, droits et contenu, une ligne par objet.
-- Deux bases identiques donnent deux fichiers identiques une fois triés :
--
--   psql "$URL" -f scripts/db/inventaire-base.sql | LC_ALL=C sort
--
-- À lancer avec un rôle qui passe outre la RLS : sinon les tables des écoles
-- paraissent vides. Lecture seule.
\set ON_ERROR_STOP on
\set QUIET on
\pset tuples_only on
\pset format unaligned
SET timezone = 'UTC';
SET default_transaction_read_only = on;

SELECT 'table|' || c.relname || '|rls=' || c.relrowsecurity || '|forcee=' || c.relforcerowsecurity || '|'
       || (SELECT string_agg(a.attname || ' ' || format_type(a.atttypid, a.atttypmod)
                             || CASE WHEN a.attnotnull THEN ' non nul' ELSE '' END
                             || coalesce(' = ' || pg_get_expr(d.adbin, d.adrelid), ''), ', ' ORDER BY a.attnum)
             FROM pg_attribute a
             LEFT JOIN pg_attrdef d ON d.adrelid = a.attrelid AND d.adnum = a.attnum
            WHERE a.attrelid = c.oid AND a.attnum > 0 AND NOT a.attisdropped)
  FROM pg_class c
 WHERE c.relnamespace = 'public'::regnamespace AND c.relkind IN ('r', 'p');

-- Sans parenthèses : PostgreSQL regroupe autrement les ET d'un CHECK qu'il relit.
SELECT 'contrainte|' || conrelid::regclass || '|' || conname || '|' || convalidated || '|'
       || translate(pg_get_constraintdef(oid), '()', '')
  FROM pg_constraint WHERE connamespace = 'public'::regnamespace;

SELECT 'index|' || tablename || '|' || indexdef FROM pg_indexes WHERE schemaname = 'public';

SELECT 'declencheur|' || tgrelid::regclass || '|' || tgname || '|' || tgenabled::text || '|' || pg_get_triggerdef(oid)
  FROM pg_trigger WHERE NOT tgisinternal;

-- Le propriétaire est nommé par son rôle : il change d'un serveur à l'autre.
SELECT 'politique|' || p.tablename || '|' || p.policyname || '|' || p.permissive || '|'
       || CASE WHEN p.roles = ARRAY[t.tableowner] THEN 'le propriétaire' ELSE p.roles::text END
       || '|' || p.cmd || '|' || coalesce(p.qual, '') || '|' || coalesce(p.with_check, '')
  FROM pg_policies p JOIN pg_tables t USING (schemaname, tablename)
 WHERE p.schemaname = 'public';

SELECT 'fonction|' || oid::regprocedure || '|' || md5(pg_get_functiondef(oid))
  FROM pg_proc WHERE pronamespace = 'public'::regnamespace AND prokind IN ('f', 'p');

-- Vues et séquences : aucune aujourd'hui, comptées pour ne pas les oublier.
SELECT 'vue|' || viewname || '|' || md5(definition) FROM pg_views WHERE schemaname = 'public';
SELECT 'sequence|' || sequencename || '|' || coalesce(last_value::text, '') FROM pg_sequences WHERE schemaname = 'public';

-- Droits de tous les rôles, sauf le propriétaire. Une liste absente vaut la liste
-- par défaut : une fonction sans liste est ouverte à tous (PUBLIC).
SELECT 'droit|' || x.genre || '|' || x.objet || '|' || coalesce(r.rolname, 'PUBLIC') || '|' || a.privilege_type
  FROM (SELECT 'table' AS genre, oid::regclass::text AS objet, relowner AS proprietaire,
               coalesce(relacl, acldefault('r', relowner)) AS liste
          FROM pg_class WHERE relnamespace = 'public'::regnamespace AND relkind IN ('r', 'p', 'v', 'm')
        UNION ALL
        SELECT 'colonne', c.oid::regclass || '.' || a.attname, c.relowner, a.attacl
          FROM pg_class c JOIN pg_attribute a ON a.attrelid = c.oid
         WHERE c.relnamespace = 'public'::regnamespace AND a.attacl IS NOT NULL
        UNION ALL
        SELECT 'fonction', oid::regprocedure::text, proowner, coalesce(proacl, acldefault('f', proowner))
          FROM pg_proc WHERE pronamespace = 'public'::regnamespace
        UNION ALL
        SELECT 'schema', nspname, nspowner, coalesce(nspacl, acldefault('n', nspowner))
          FROM pg_namespace WHERE nspname = 'public') x
  CROSS JOIN LATERAL aclexplode(x.liste) a
  LEFT JOIN pg_roles r ON r.oid = a.grantee
 WHERE a.grantee <> x.proprietaire;

-- Nombre de lignes et empreinte du contenu de chaque table.
SELECT 'contenu|' || c.relname || '|' || (xpath('/row/lignes/text()', x.resultat))[1]
       || '|' || (xpath('/row/empreinte/text()', x.resultat))[1]
  FROM pg_class c
  CROSS JOIN LATERAL query_to_xml(format(
       'SELECT count(*) AS lignes, md5(coalesce(string_agg(md5(t::text), '''' ORDER BY md5(t::text)), '''')) AS empreinte
          FROM public.%I t', c.relname), false, true, '') AS x (resultat)
 WHERE c.relnamespace = 'public'::regnamespace AND c.relkind IN ('r', 'p');
