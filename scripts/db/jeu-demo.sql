-- Jeu de démonstration : une école complète de RDC, pour le développement local.
--
-- Prérequis : migrations appliquées, puis `seed-demo` (établissement « demo » et
-- compte admin@demo.rdc). Chargement :
--
--   psql "$DATABASE_URL" -v environnement=developpement -f scripts/db/jeu-demo.sql
--
-- * Toutes les données sont fictives. Le script n'écrit que dans
--   l'établissement « demo » et refuse tout autre contexte.
-- * Rejouable : un jeu déjà présent n'est pas modifié. Pour repartir de zéro,
--   recréer la base.
-- * Aucun mot de passe ici : les comptes de démonstration reçoivent une copie du
--   condensat du compte administrateur, donc le même mot de passe que lui.
-- * Les numéros passent par `prochain_numero` et les soldes de factures par
--   `finance_recalculer_facture`, comme dans l'application.

\set ON_ERROR_STOP on
\encoding UTF8
\if :{?environnement}
\else
  \set environnement ''
\endif
SELECT :'environnement' = 'developpement' AS autorise \gset
\if :autorise
\else
  \warn 'Refus : ce jeu est réservé au développement (-v environnement=developpement).'
  DO $$ BEGIN RAISE EXCEPTION 'jeu de démonstration refusé'; END $$;
\endif

-- ---------------------------------------------------------------------------
-- Outils de session : identifiants stables, tirages reproductibles
-- ---------------------------------------------------------------------------
CREATE OR REPLACE FUNCTION pg_temp.t() RETURNS uuid LANGUAGE sql STABLE AS
$$ SELECT id FROM public.tenants WHERE code = 'demo' $$;

-- UUID stable et bien formé (version 8, variante RFC 9562).
CREATE OR REPLACE FUNCTION pg_temp.ident(cle text) RETURNS uuid LANGUAGE sql STABLE AS
$$ SELECT overlay(overlay(md5('jeu-demo:' || pg_temp.t() || ':' || cle)
                 PLACING '8' FROM 13) PLACING 'a' FROM 17)::uuid $$;

-- Entier stable dans [0, n[.
CREATE OR REPLACE FUNCTION pg_temp.alea(cle text, n integer) RETURNS integer LANGUAGE sql IMMUTABLE AS
$$ SELECT ((('x' || substr(md5(cle), 1, 8))::bit(32)::bigint & 2147483647) % n)::integer $$;

CREATE OR REPLACE FUNCTION pg_temp.compte(adresse text) RETURNS uuid LANGUAGE sql STABLE AS
$$ SELECT id FROM public.users WHERE lower(email) = adresse || '@demo.rdc' $$;

-- Même règle que kernel::texte::cle_recherche.
CREATE OR REPLACE FUNCTION pg_temp.cle_recherche(nom text, post_nom text, prenom text)
RETURNS text LANGUAGE sql IMMUTABLE AS
$$ SELECT btrim(regexp_replace(translate(lower(concat_ws(' ', nom, post_nom, prenom)),
       'àáâãäåçèéêëìíîïñòóôõöùúûüýÿ''’-_.,', 'aaaaaaceeeeiiiinooooouuuuyy      '), '\s+', ' ', 'g')) $$;

DO $$
BEGIN
    IF pg_temp.t() IS NULL THEN
        RAISE EXCEPTION 'établissement « demo » absent : lancer d''abord seed-demo';
    END IF;
    IF NOT EXISTS (SELECT 1 FROM tenant_memberships m JOIN users u ON u.id = m.user_id
                    WHERE m.tenant_id = pg_temp.t() AND m.is_owner
                      AND lower(u.email) = 'admin@demo.rdc') THEN
        RAISE EXCEPTION 'l''établissement « demo » n''est pas celui de seed-demo : rien n''est chargé';
    END IF;
END $$;

-- ---------------------------------------------------------------------------
-- 1. Comptes et rôles (validés à part : utilisables même sans le reste)
-- ---------------------------------------------------------------------------
BEGIN;
DO $$ BEGIN PERFORM set_config('app.tenant_id', pg_temp.t()::text, true); END $$;

INSERT INTO tenant_education_levels (id, tenant_id, level_code)
SELECT pg_temp.ident('niveau:' || n), pg_temp.t(), n
  FROM unnest(ARRAY['primaire', 'secondaire']) n
ON CONFLICT DO NOTHING;

CREATE TEMP TABLE demo_comptes (adresse text PRIMARY KEY, role text);
INSERT INTO demo_comptes VALUES
    ('directeur', 'DIRECTEUR'), ('prefet', 'PREFET_ETUDES'), ('comptable', 'COMPTABLE'),
    ('surveillant', 'SURVEILLANT'), ('enseignant', 'ENSEIGNANT'), ('enseignant2', 'ENSEIGNANT'),
    ('enseignant3', 'ENSEIGNANT'), ('enseignant4', 'ENSEIGNANT'), ('enseignant5', 'ENSEIGNANT'),
    ('enseignant6', 'ENSEIGNANT'), ('enseignant7', 'ENSEIGNANT'), ('enseignant8', 'ENSEIGNANT'),
    ('parent', 'PARENT'), ('parent2', 'PARENT'), ('eleve', 'ELEVE'),
    ('superadmin', NULL), ('supercomptable', NULL);

INSERT INTO users (id, email, password_hash, email_verified_at, status)
SELECT pg_temp.ident('compte:' || c.adresse), c.adresse || '@demo.rdc', a.password_hash, now(), 'active'
  FROM demo_comptes c, users a
 WHERE lower(a.email) = 'admin@demo.rdc'
ON CONFLICT DO NOTHING;

INSERT INTO tenant_memberships (id, tenant_id, user_id, status, is_owner, joined_at)
SELECT pg_temp.ident('membre:' || adresse), pg_temp.t(), pg_temp.compte(adresse), 'active', false, now()
  FROM demo_comptes
ON CONFLICT DO NOTHING;

INSERT INTO membership_role_assignments (id, tenant_id, membership_id, role_kind, role_code, assigned_by)
SELECT pg_temp.ident('role:' || c.adresse), pg_temp.t(), m.id, 'system', c.role, pg_temp.compte('admin')
  FROM demo_comptes c
  JOIN tenant_memberships m ON m.tenant_id = pg_temp.t() AND m.user_id = pg_temp.compte(c.adresse)
 WHERE c.role IS NOT NULL
ON CONFLICT DO NOTHING;

-- Membre sans rôle dans l'école : il n'y voit aucune donnée, seulement les
-- écrans de la plateforme.
INSERT INTO global_role_assignments (user_id, role_code, granted_by)
VALUES (pg_temp.compte('superadmin'), 'SUPER_ADMIN', pg_temp.compte('admin')),
       (pg_temp.compte('supercomptable'), 'SUPER_COMPTABLE', pg_temp.compte('admin'))
ON CONFLICT DO NOTHING;
COMMIT;

SELECT EXISTS (SELECT 1 FROM students WHERE tenant_id = pg_temp.t()
                AND id = pg_temp.ident('eleve:1')) AS deja_charge \gset
\if :deja_charge
  \echo 'Jeu de démonstration déjà présent : aucune modification.'
  \quit
\endif

-- ---------------------------------------------------------------------------
-- 2. École complète (une seule transaction)
-- ---------------------------------------------------------------------------
BEGIN;
DO $$ BEGIN PERFORM set_config('app.tenant_id', pg_temp.t()::text, true); END $$;

-- Date de référence : aujourd'hui, ramené dans l'année scolaire 2026-2027.
CREATE TEMP TABLE demo_date AS
SELECT least(greatest(current_date, DATE '2026-12-24'), DATE '2027-06-30') AS jour;

-- 2.1 Établissement et calendrier -------------------------------------------
INSERT INTO schools (id, tenant_id, name, legal_name, school_code, approval_number,
                     education_province, district, commune, address, phone, email, motto)
VALUES (pg_temp.ident('ecole'), pg_temp.t(), 'École de démonstration',
        'Complexe scolaire de démonstration', 'DEMO-001', '0000/DEMO (fictif)',
        'Kinshasa — Mont-Amba', 'Mont-Amba', 'Lemba', 'Avenue de la Science 12, quartier Salongo',
        '+243 990 000 001', 'ecole@demo.rdc', 'Savoir, discipline, travail')
ON CONFLICT DO NOTHING;

-- Une base plus ancienne que la migration 0071 y a reçu un campus « Principal ».
DELETE FROM campuses WHERE tenant_id = pg_temp.t() AND code = 'PRINCIPAL';
INSERT INTO campuses (id, tenant_id, code, name, address, phone, is_main)
VALUES (pg_temp.ident('campus'), pg_temp.t(), 'LEMBA', 'Campus de Lemba',
        'Avenue de la Science 12, quartier Salongo', '+243 990 000 001', true);

INSERT INTO academic_years (id, tenant_id, name, start_date, end_date, status, closed_at, closed_by)
VALUES (pg_temp.ident('annee:2025'), pg_temp.t(), '2025-2026', '2025-09-01', '2026-07-02', 'closed',
        '2026-07-10 09:00+01', pg_temp.compte('directeur')),
       (pg_temp.ident('annee'), pg_temp.t(), '2026-2027', '2026-09-07', '2027-07-02', 'active', NULL, NULL);

INSERT INTO academic_periods (id, tenant_id, academic_year_id, parent_period_id, name, sequence,
                              period_type, start_date, end_date, status, grading_open_at, grading_close_at)
VALUES
    (pg_temp.ident('S1'), pg_temp.t(), pg_temp.ident('annee'), NULL, 'Semestre 1', 1, 'semester',
     '2026-09-07', '2027-01-30', 'open', '2026-09-07 00:00+01', '2027-02-13 23:59+01'),
    (pg_temp.ident('S2'), pg_temp.t(), pg_temp.ident('annee'), NULL, 'Semestre 2', 2, 'semester',
     '2027-02-01', '2027-07-02', 'planned', NULL, NULL),
    (pg_temp.ident('P1'), pg_temp.t(), pg_temp.ident('annee'), pg_temp.ident('S1'), 'Période 1', 1, 'term',
     '2026-09-07', '2026-11-07', 'closed', '2026-09-07 00:00+01', '2026-11-21 23:59+01'),
    (pg_temp.ident('P2'), pg_temp.t(), pg_temp.ident('annee'), pg_temp.ident('S1'), 'Période 2', 2, 'term',
     '2026-11-08', '2027-01-30', 'open', '2026-11-08 00:00+01', '2027-02-13 23:59+01'),
    (pg_temp.ident('P3'), pg_temp.t(), pg_temp.ident('annee'), pg_temp.ident('S2'), 'Période 3', 3, 'term',
     '2027-02-01', '2027-04-10', 'planned', NULL, NULL),
    (pg_temp.ident('P4'), pg_temp.t(), pg_temp.ident('annee'), pg_temp.ident('S2'), 'Période 4', 4, 'term',
     '2027-04-11', '2027-07-02', 'planned', NULL, NULL);

-- 2.2 Structure (mêmes codes que la structure usuelle proposée par l'API) -----
INSERT INTO cycles (id, tenant_id, education_level_id, code, name, sequence)
SELECT pg_temp.ident('cycle:' || c.code), pg_temp.t(), n.id, c.code, c.nom, c.rang
  FROM (VALUES ('primaire', 'ELEM', 'Degré élémentaire', 1), ('primaire', 'MOY', 'Degré moyen', 2),
               ('primaire', 'TERM', 'Degré terminal', 3), ('secondaire', 'EB', 'Éducation de base', 1),
               ('secondaire', 'HUM', 'Humanités', 2)) AS c (niveau, code, nom, rang)
  JOIN tenant_education_levels n ON n.tenant_id = pg_temp.t() AND n.level_code = c.niveau;

INSERT INTO grades (id, tenant_id, cycle_id, code, name, sequence, requires_section)
SELECT pg_temp.ident('grade:' || g.code), pg_temp.t(), pg_temp.ident('cycle:' || g.cycle),
       g.code, g.nom, g.rang, g.cycle = 'HUM'
  FROM (VALUES ('ELEM', '1P', '1re primaire', 1), ('ELEM', '2P', '2e primaire', 2),
               ('MOY', '3P', '3e primaire', 1), ('MOY', '4P', '4e primaire', 2),
               ('TERM', '5P', '5e primaire', 1), ('TERM', '6P', '6e primaire', 2),
               ('EB', '7EB', '7e éducation de base', 1), ('EB', '8EB', '8e éducation de base', 2),
               ('HUM', '1H', '1re humanités', 1), ('HUM', '2H', '2e humanités', 2),
               ('HUM', '3H', '3e humanités', 3), ('HUM', '4H', '4e humanités', 4))
       AS g (cycle, code, nom, rang);

INSERT INTO sections (id, tenant_id, education_level_id, code, name, sequence)
SELECT pg_temp.ident('section:' || s.code), pg_temp.t(), n.id, s.code, s.nom, s.rang
  FROM (VALUES ('ELEC', 'Électronique', 1), ('SCI', 'Scientifique', 2),
               ('COM', 'Commerciale et gestion', 3)) AS s (code, nom, rang)
  JOIN tenant_education_levels n ON n.tenant_id = pg_temp.t() AND n.level_code = 'secondaire';

INSERT INTO grade_sections (id, tenant_id, grade_id, section_id)
SELECT pg_temp.ident('gs:' || g || ':' || s), pg_temp.t(), pg_temp.ident('grade:' || g), pg_temp.ident('section:' || s)
  FROM unnest(ARRAY['1H', '2H', '3H', '4H']) g, unnest(ARRAY['ELEC', 'SCI', 'COM']) s;

INSERT INTO rooms (id, tenant_id, campus_id, code, name, capacity, room_type)
SELECT pg_temp.ident('salle:' || code), pg_temp.t(), pg_temp.ident('campus'), code, nom, places, genre
  FROM (VALUES ('S1', 'Salle 1', 35, 'classroom'), ('S2', 'Salle 2', 35, 'classroom'),
               ('S3', 'Salle 3', 40, 'classroom'), ('S4', 'Salle 4', 35, 'classroom'),
               ('S5', 'Salle 5', 35, 'classroom'), ('S6', 'Salle 6', 35, 'classroom'),
               ('LABO', 'Laboratoire de sciences', 30, 'laboratory'),
               ('INFO', 'Salle informatique', 28, 'computer'),
               ('ATEL', 'Atelier d''électronique', 25, 'workshop'),
               ('SPORT', 'Terrain de sport', 120, 'sports'),
               ('BIBLIO', 'Bibliothèque', 40, 'library')) AS s (code, nom, places, genre);

CREATE TEMP TABLE demo_classes (
    code text PRIMARY KEY, rang integer, grade text, section text, nom text,
    places integer, effectif integer, titulaire text, salle text, naissance integer);
INSERT INTO demo_classes VALUES
    ('3P',  1, '3P',  NULL,   '3e primaire A',                35, 24, 'E2', 'S1', 2018),
    ('6P',  2, '6P',  NULL,   '6e primaire A',                35, 26, 'E3', 'S2', 2015),
    ('7EB', 3, '7EB', NULL,   '7e éducation de base A',       40, 25, 'E4', 'S3', 2014),
    ('1EL', 4, '1H',  'ELEC', '1re Électronique A',           35, 22, 'E1', 'S4', 2012),
    ('3SC', 5, '3H',  'SCI',  '3e Scientifique A',            35, 23, 'E7', 'S5', 2010),
    ('3CO', 6, '3H',  'COM',  '3e Commerciale et gestion A',  35, 20, 'E8', 'S6', 2010);

INSERT INTO classes (id, tenant_id, academic_year_id, grade_id, section_id, campus_id,
                     parallel_code, display_name, capacity, status)
SELECT pg_temp.ident('classe:' || code), pg_temp.t(), pg_temp.ident('annee'), pg_temp.ident('grade:' || grade),
       CASE WHEN section IS NOT NULL THEN pg_temp.ident('section:' || section) END,
       pg_temp.ident('campus'), 'A', nom, places, 'active'
  FROM demo_classes;

INSERT INTO subjects (id, tenant_id, code, name, default_coefficient)
SELECT pg_temp.ident('matiere:' || code), pg_temp.t(), code, nom, coefficient
  FROM (VALUES ('FR', 'Français', 3), ('MATH', 'Mathématiques', 4), ('ANG', 'Anglais', 2),
               ('LNC', 'Langue nationale (lingala)', 2), ('HIST', 'Histoire', 1),
               ('GEO', 'Géographie', 1), ('ECM', 'Éducation civique et morale', 1),
               ('SVT', 'Sciences naturelles', 2), ('PHY', 'Physique', 3), ('CHI', 'Chimie', 2),
               ('INFO', 'Informatique', 1.5), ('ELEC', 'Électronique générale', 5),
               ('COMPTA', 'Comptabilité générale', 5), ('EPS', 'Éducation physique', 1))
       AS m (code, nom, coefficient);

-- Emploi du temps : une ligne par classe et par jour (lundi à vendredi), six
-- heures de cours ; « - » = heure libre. Aucun enseignant n'a deux cours à la fois.
CREATE TEMP TABLE demo_semaine (classe text, jour integer, cours text);
INSERT INTO demo_semaine VALUES
    ('3P', 1, 'FR FR MATH LNC EPS -'),        ('3P', 2, 'FR MATH MATH LNC ECM -'),
    ('3P', 3, 'FR FR MATH SVT LNC -'),        ('3P', 4, 'FR FR MATH SVT EPS GEO'),
    ('3P', 5, 'FR MATH MATH SVT HIST -'),
    ('6P', 1, 'FR MATH MATH SVT HIST -'),     ('6P', 2, 'FR FR MATH GEO HIST ECM'),
    ('6P', 3, 'FR MATH MATH SVT LNC -'),      ('6P', 4, 'FR FR MATH SVT EPS -'),
    ('6P', 5, 'FR FR MATH GEO LNC -'),
    ('7EB', 1, 'FR INFO MATH HIST GEO EPS'),  ('7EB', 2, 'FR ANG MATH PHY SVT -'),
    ('7EB', 3, 'FR GEO MATH SVT PHY -'),      ('7EB', 4, 'FR ANG MATH HIST ECM -'),
    ('7EB', 5, 'FR ANG SVT MATH INFO -'),
    ('1EL', 1, 'ELEC MATH FR INFO EPS CHI'),  ('1EL', 2, 'ELEC MATH ECM FR PHY -'),
    ('1EL', 3, 'ELEC MATH PHY FR CHI -'),     ('1EL', 4, 'ELEC MATH ANG PHY INFO -'),
    ('1EL', 5, 'ELEC ELEC MATH FR ANG -'),
    ('3SC', 1, 'MATH FR PHY ANG CHI -'),      ('3SC', 2, 'MATH FR PHY CHI ECM -'),
    ('3SC', 3, 'MATH FR SVT INFO HIST EPS'),  ('3SC', 4, 'MATH FR PHY ANG SVT -'),
    ('3SC', 5, 'MATH MATH PHY GEO CHI SVT'),
    ('3CO', 1, 'ANG COMPTA COMPTA MATH HIST -'), ('3CO', 2, 'ANG INFO FR GEO COMPTA -'),
    ('3CO', 3, 'ECM COMPTA FR MATH EPS -'),   ('3CO', 4, 'COMPTA INFO FR MATH - -'),
    ('3CO', 5, 'ANG FR COMPTA COMPTA MATH -');

CREATE TEMP TABLE demo_heures AS
SELECT s.classe, s.jour, h.rang::integer AS heure, h.matiere
  FROM demo_semaine s, unnest(string_to_array(s.cours, ' ')) WITH ORDINALITY AS h (matiere, rang)
 WHERE h.matiere <> '-';

-- Cours de chaque classe : coefficient, heures (comptées dans l'emploi du
-- temps), enseignant. Au primaire, le titulaire donne tous les cours.
CREATE TEMP TABLE demo_cours AS
SELECT c.code AS classe, x.matiere, x.coefficient, x.optionnel,
       (SELECT count(*) FROM demo_heures h WHERE h.classe = c.code AND h.matiere = x.matiere) AS heures,
       CASE WHEN c.code IN ('3P', '6P') THEN c.titulaire
            WHEN x.matiere IN ('FR', 'HIST') THEN 'E4'
            WHEN x.matiere = 'MATH' OR (x.matiere = 'PHY' AND c.code = '7EB') THEN 'E1'
            WHEN x.matiere IN ('ANG', 'GEO', 'ECM') THEN 'E5'
            WHEN x.matiere IN ('ELEC', 'INFO', 'PHY') THEN 'E6'
            WHEN x.matiere IN ('CHI', 'SVT') THEN 'E7'
            ELSE 'E8' END AS enseignant
  FROM demo_classes c
  JOIN (VALUES
    ('3P', 'FR', 4, false), ('3P', 'MATH', 4, false), ('3P', 'LNC', 2, false), ('3P', 'SVT', 2, false),
    ('3P', 'HIST', 1, false), ('3P', 'GEO', 1, false), ('3P', 'ECM', 1, false), ('3P', 'EPS', 1, false),
    ('6P', 'FR', 4, false), ('6P', 'MATH', 4, false), ('6P', 'LNC', 2, false), ('6P', 'SVT', 2, false),
    ('6P', 'HIST', 1, false), ('6P', 'GEO', 1, false), ('6P', 'ECM', 1, false), ('6P', 'EPS', 1, false),
    ('7EB', 'FR', 4, false), ('7EB', 'MATH', 4, false), ('7EB', 'ANG', 2, false), ('7EB', 'HIST', 1, false),
    ('7EB', 'GEO', 1, false), ('7EB', 'ECM', 1, false), ('7EB', 'SVT', 2, false), ('7EB', 'PHY', 2, false),
    ('7EB', 'INFO', 1, false), ('7EB', 'EPS', 1, false),
    ('1EL', 'ELEC', 5, false), ('1EL', 'MATH', 4, false), ('1EL', 'FR', 3, false), ('1EL', 'PHY', 3, false),
    ('1EL', 'ANG', 2, false), ('1EL', 'CHI', 2, false), ('1EL', 'ECM', 1, false), ('1EL', 'EPS', 1, false),
    ('1EL', 'INFO', 1.5, true),
    ('3SC', 'MATH', 5, false), ('3SC', 'PHY', 4, false), ('3SC', 'CHI', 3, false), ('3SC', 'SVT', 3, false),
    ('3SC', 'FR', 3, false), ('3SC', 'ANG', 2, false), ('3SC', 'HIST', 1, false), ('3SC', 'GEO', 1, false),
    ('3SC', 'ECM', 1, false), ('3SC', 'EPS', 1, false), ('3SC', 'INFO', 1.5, true),
    ('3CO', 'COMPTA', 5, false), ('3CO', 'MATH', 3, false), ('3CO', 'FR', 3, false), ('3CO', 'ANG', 2, false),
    ('3CO', 'INFO', 2, false), ('3CO', 'HIST', 1, false), ('3CO', 'GEO', 1, false), ('3CO', 'ECM', 1, false),
    ('3CO', 'EPS', 1, false)) AS x (classe, matiere, coefficient, optionnel) ON x.classe = c.code;

INSERT INTO subject_offerings (id, tenant_id, academic_year_id, grade_id, section_id, subject_id,
                               coefficient, weekly_hours)
SELECT pg_temp.ident('offre:' || k.classe || ':' || k.matiere), pg_temp.t(), pg_temp.ident('annee'),
       pg_temp.ident('grade:' || c.grade),
       CASE WHEN c.section IS NOT NULL THEN pg_temp.ident('section:' || c.section) END,
       pg_temp.ident('matiere:' || k.matiere), k.coefficient, k.heures
  FROM demo_cours k JOIN demo_classes c ON c.code = k.classe;

INSERT INTO class_subjects (id, tenant_id, class_id, subject_offering_id, is_optional, created_by)
SELECT pg_temp.ident('cours:' || classe || ':' || matiere), pg_temp.t(), pg_temp.ident('classe:' || classe),
       pg_temp.ident('offre:' || classe || ':' || matiere), optionnel, pg_temp.compte('directeur')
  FROM demo_cours;

-- 2.3 Personnel --------------------------------------------------------------
CREATE TEMP TABLE demo_personnel (
    cle text PRIMARY KEY, adresse text, nom text, post_nom text, prenom text, sexe text,
    naissance date, fonction text, embauche date, type_ens text, diplome text,
    contrat text, salaire bigint, devise text, heures numeric);
INSERT INTO demo_personnel VALUES
    ('DIR', 'directeur', 'Mukendi', 'Tshimanga', 'Jean-Pierre', 'M', '1971-04-18', 'Directeur', '2014-09-01', NULL, NULL, 'CDI', 65000, 'USD', 40),
    ('PRE', 'prefet', 'Kapinga', 'Ntumba', 'Marie-Claire', 'F', '1976-11-02', 'Préfète des études', '2016-09-01', NULL, NULL, 'CDI', 52000, 'USD', 40),
    ('CPT', 'comptable', 'Nsimba', 'Makiese', 'Béatrice', 'F', '1984-06-25', 'Comptable', '2018-01-15', NULL, NULL, 'CDI', 45000, 'USD', 40),
    ('SUR', 'surveillant', 'Ilunga', 'Kasongo', 'Patrick', 'M', '1988-09-09', 'Surveillant', '2020-09-01', NULL, NULL, 'CDD', 650000, 'CDF', 40),
    ('E1', 'enseignant', 'Kalala', 'Mutombo', 'Dieudonné', 'M', '1982-03-14', 'Enseignant', '2015-09-01', 'secondary', 'Licence en mathématiques et physique', 'CDI', 40000, 'USD', 22),
    ('E2', 'enseignant2', 'Ngalula', 'Mbuyi', 'Thérèse', 'F', '1979-12-01', 'Institutrice', '2012-09-01', 'fundamental', 'Diplôme d''État en pédagogie générale', 'CDI', 32000, 'USD', 26),
    ('E3', 'enseignant3', 'Bolamba', 'Iyolo', 'Faustin', 'M', '1985-07-19', 'Instituteur', '2019-09-02', 'fundamental', 'Graduat en pédagogie', 'CDI', 32000, 'USD', 26),
    ('E4', 'enseignant4', 'Masika', 'Kavira', 'Solange', 'F', '1987-02-27', 'Enseignante', '2017-09-04', 'secondary', 'Licence en français et langues africaines', 'CDI', 40000, 'USD', 21),
    ('E5', 'enseignant5', 'Byamungu', 'Cirhuza', 'Espoir', 'M', '1990-05-30', 'Enseignant', '2021-09-06', 'secondary', 'Licence en anglais et culture africaine', 'CDD', 36000, 'USD', 18),
    ('E6', 'enseignant6', 'Lukoki', 'Matondo', 'Freddy', 'M', '1983-10-11', 'Enseignant technique', '2016-09-05', 'secondary', 'Ingénieur technicien en électronique', 'CDI', 44000, 'USD', 20),
    ('E7', 'enseignant7', 'Tshiala', 'Kabeya', 'Josiane', 'F', '1992-01-22', 'Enseignante', '2022-09-05', 'secondary', 'Licence en biologie et chimie', 'CDD', 34000, 'USD', 11),
    ('E8', 'enseignant8', 'Paluku', 'Muhindo', 'Moïse', 'M', '1989-08-05', 'Enseignant', '2020-09-07', 'secondary', 'Licence en sciences commerciales', 'VAC', 24000, 'USD', 11);

INSERT INTO persons (id, tenant_id, user_id, last_name, middle_name, first_name, gender, birth_date,
                     birth_place, nationality, phone, email, address, search_name)
SELECT pg_temp.ident('personne:' || cle), pg_temp.t(), pg_temp.compte(adresse), nom, post_nom, prenom, sexe,
       naissance, 'Kinshasa', 'Congolaise', '+243 990 000 ' || lpad((100 + row_number() OVER (ORDER BY cle))::text, 3, '0'),
       adresse || '@demo.rdc', 'Kinshasa, commune de Lemba', pg_temp.cle_recherche(nom, post_nom, prenom)
  FROM demo_personnel;

INSERT INTO employees (id, tenant_id, person_id, employee_number, function_title, hire_date)
SELECT pg_temp.ident('employe:' || cle), pg_temp.t(), pg_temp.ident('personne:' || cle),
       prochain_numero(pg_temp.t(), 'employee', 2026), fonction, embauche
  FROM (SELECT * FROM demo_personnel ORDER BY embauche, cle) p;

INSERT INTO teachers (id, tenant_id, person_id, employee_id, code, teacher_type, qualifications)
SELECT pg_temp.ident('enseignant:' || cle), pg_temp.t(), pg_temp.ident('personne:' || cle),
       pg_temp.ident('employe:' || cle), 'ENS-' || lpad(substr(cle, 2), 3, '0'), type_ens, diplome
  FROM demo_personnel WHERE type_ens IS NOT NULL;

INSERT INTO contract_types (id, tenant_id, code, name, description)
VALUES (pg_temp.ident('ct:CDI'), pg_temp.t(), 'CDI', 'Durée indéterminée', NULL),
       (pg_temp.ident('ct:CDD'), pg_temp.t(), 'CDD', 'Durée déterminée', 'Un an, renouvelable'),
       (pg_temp.ident('ct:VAC'), pg_temp.t(), 'VAC', 'Vacation', 'Payé selon les heures prévues');

INSERT INTO contracts (id, tenant_id, employee_id, contract_type_id, start_date, end_date,
                       base_salary_minor, currency, weekly_hours, status, created_by)
SELECT pg_temp.ident('contrat:' || cle), pg_temp.t(), pg_temp.ident('employe:' || cle), pg_temp.ident('ct:' || contrat),
       CASE contrat WHEN 'CDI' THEN embauche ELSE DATE '2026-09-01' END,
       CASE contrat WHEN 'CDI' THEN NULL ELSE DATE '2027-07-31' END,
       salaire, devise, heures, 'active', pg_temp.compte('directeur')
  FROM demo_personnel;

INSERT INTO salary_revisions (id, tenant_id, contract_id, effective_date, base_salary_minor, currency, reason, approved_by)
VALUES (pg_temp.ident('revision:E1'), pg_temp.t(), pg_temp.ident('contrat:E1'), '2026-09-01', 42000, 'USD',
        'Ancienneté de dix ans', pg_temp.compte('admin'));

INSERT INTO salary_components (id, tenant_id, code, name, kind, calculation_type, base,
                               default_percentage, default_amount_minor, currency, sequence)
VALUES (pg_temp.ident('rub:TRANSPORT'), pg_temp.t(), 'TRANSPORT', 'Indemnité de transport', 'earning', 'fixed', 'base_salary', NULL, 3000, 'USD', 1),
       (pg_temp.ident('rub:TITULAIRE'), pg_temp.t(), 'TITULAIRE', 'Prime de titulaire', 'earning', 'percentage', 'base_salary', 5, NULL, NULL, 2);

INSERT INTO contract_salary_components (id, tenant_id, contract_id, component_id, percentage, amount_minor, effective_from)
SELECT pg_temp.ident('csc:T:' || cle), pg_temp.t(), pg_temp.ident('contrat:' || cle), pg_temp.ident('rub:TRANSPORT'), NULL, 3000, DATE '2026-09-01'
  FROM demo_personnel WHERE devise = 'USD' AND contrat <> 'VAC'
UNION ALL
SELECT pg_temp.ident('csc:P:' || titulaire), pg_temp.t(), pg_temp.ident('contrat:' || titulaire), pg_temp.ident('rub:TITULAIRE'), 5, NULL, DATE '2026-09-01'
  FROM demo_classes;

INSERT INTO homeroom_assignments (id, tenant_id, academic_year_id, class_id, teacher_id, start_date, created_by)
SELECT pg_temp.ident('titulaire:' || code), pg_temp.t(), pg_temp.ident('annee'), pg_temp.ident('classe:' || code),
       pg_temp.ident('enseignant:' || titulaire), DATE '2026-09-07', pg_temp.compte('directeur')
  FROM demo_classes;

INSERT INTO teaching_assignments (id, tenant_id, academic_year_id, class_subject_id, teacher_id,
                                  weekly_hours, start_date, created_by)
SELECT pg_temp.ident('affectation:' || classe || ':' || matiere), pg_temp.t(), pg_temp.ident('annee'),
       pg_temp.ident('cours:' || classe || ':' || matiere), pg_temp.ident('enseignant:' || enseignant),
       heures, DATE '2026-09-07', pg_temp.compte('prefet')
  FROM demo_cours;

-- 2.4 Emploi du temps publié --------------------------------------------------
INSERT INTO time_slots (id, tenant_id, day_of_week, start_time, end_time, label, sequence)
SELECT pg_temp.ident('creneau:' || j || ':' || h.rang), pg_temp.t(), j, h.debut::time, h.fin::time, h.nom, h.rang
  FROM generate_series(1, 5) j,
       (VALUES (1, '07:30', '08:20', '1re heure'), (2, '08:20', '09:10', '2e heure'),
               (3, '09:10', '10:00', '3e heure'), (4, '10:20', '11:10', '4e heure'),
               (5, '11:10', '12:00', '5e heure'), (6, '12:00', '12:50', '6e heure')) AS h (rang, debut, fin, nom);

INSERT INTO timetables (id, tenant_id, academic_year_id, class_id, revision, status, published_at, published_by, created_by)
SELECT pg_temp.ident('horaire:' || code), pg_temp.t(), pg_temp.ident('annee'), pg_temp.ident('classe:' || code), 1,
       'published', '2026-09-04 15:00+01', pg_temp.compte('directeur'), pg_temp.compte('prefet')
  FROM demo_classes;

INSERT INTO timetable_entries (id, tenant_id, timetable_id, class_subject_id, teacher_id, room_id, time_slot_id)
SELECT pg_temp.ident('seance:' || h.classe || ':' || h.jour || ':' || h.heure), pg_temp.t(), pg_temp.ident('horaire:' || h.classe),
       pg_temp.ident('cours:' || h.classe || ':' || h.matiere), pg_temp.ident('enseignant:' || k.enseignant),
       CASE WHEN h.matiere = 'ELEC' THEN pg_temp.ident('salle:ATEL')
            WHEN h.matiere = 'INFO' THEN pg_temp.ident('salle:INFO')
            WHEN h.matiere IN ('CHI', 'SVT') AND h.classe IN ('7EB', '1EL', '3SC') THEN pg_temp.ident('salle:LABO')
            WHEN h.matiere = 'EPS' AND h.classe NOT IN ('3P', '6P') THEN pg_temp.ident('salle:SPORT')
            ELSE pg_temp.ident('salle:' || c.salle) END,
       pg_temp.ident('creneau:' || h.jour || ':' || h.heure)
  FROM demo_heures h
  JOIN demo_cours k ON k.classe = h.classe AND k.matiere = h.matiere
  JOIN demo_classes c ON c.code = h.classe;

-- 2.5 Familles et élèves -------------------------------------------------------
-- 90 familles : dix de trois enfants, trente de deux, cinquante d'un seul.
CREATE TEMP TABLE demo_noms AS SELECT
    ARRAY['Kabongo','Mbuyi','Ilunga','Tshibangu','Mutombo','Kalala','Ngoy','Kasongo','Mukendi','Lukusa',
          'Banza','Kazadi','Mwamba','Kabeya','Mulumba','Ntumba','Bakambu','Makiese','Nsimba','Lukoki',
          'Matondo','Mbemba','Nzuzi','Luzolo','Mavungu','Phanzu','Khonde','Bokungu','Ekofo','Lokwa',
          'Bolamba','Iyolo','Byamungu','Cirhuza','Mushagalusa','Kambale','Paluku','Katembo','Muhindo',
          'Kakule','Ombeni','Shabani','Ramazani','Kitenge','Mwepu','Kayembe','Mputu','Nkulu','Tshilombo',
          'Badibanga','Luboya','Ngandu','Biayi','Kanyinda','Mpiana','Lelo','Nlandu','Kiala','Mayele',
          'Ndombe','Elonga'] AS noms,
    ARRAY['Tshimanga','Kalonji','Mujinga','Ntambwe','Kapinga','Bilonda','Odia','Mbombo','Kanku','Meta',
          'Mulanga','Kabamba','Mutamba','Luamba','Mpoyi','Kadima','Beya','Lumbala','Diyoka','Makaya',
          'Nsona','Mabiala','Ngoma','Bikindu','Lutete','Nsumbu','Bofando','Lisasi','Engbondu','Bahati',
          'Amani','Baraka','Neema','Kahindo','Kasereka','Mumbere','Kyungu','Numbi','Monga','Kilolo',
          'Mwenze','Umba','Kisimba','Zola','Mabika','Sefu','Tambwe'] AS post_noms,
    ARRAY['Grâce','Merveille','Divine','Naomie','Ruth','Esther','Rachel','Chancelvie','Dorcas','Priscille',
          'Sarah','Déborah','Espérance','Bénédicte','Rebecca','Judith','Noëlla','Céleste','Francine',
          'Micheline','Ornella','Prisca','Ketsia','Keren','Tabitha','Syntyche','Acsa','Bernadette',
          'Blessing','Carine','Emmanuella','Florence','Gracia','Jemima','Josiane','Laetitia',
          'Marie-Louise','Mireille','Nadège','Raïssa','Solange','Tatiana','Vanessa'] AS filles,
    ARRAY['Exaucé','Dieumerci','Béni','Josué','Plamedi','Jérémie','Emmanuel','Christian','Patrick','Junior',
          'Héritier','Trésor','Fiston','Aimé','Joël','Samuel','Daniel','Nathan','Gédéon','Élie','Israël',
          'Olivier','Cédric','Jonathan','Michel','Yannick','Glody','Landry','Rodrigue','Mardochée',
          'Arsène','Benoît','Caleb','Denis','Ézéchiel','Fabrice','Hervé','Isaac','Jordan','Kevin','Luc',
          'Merdi','Néhémie'] AS garcons,
    ARRAY['Commerçante','Infirmière','Enseignante','Couturière','Agent de l''État','Médecin','Restauratrice',
          'Secrétaire'] AS metiers_f,
    ARRAY['Commerçant','Chauffeur','Agent de l''État','Mécanicien','Informaticien','Entrepreneur','Pasteur',
          'Électricien'] AS metiers_h;

CREATE TEMP TABLE demo_eleves AS
WITH base AS (
    SELECT i, CASE WHEN i <= 30 THEN (i + 2) / 3 WHEN i <= 90 THEN 10 + (i - 29) / 2 ELSE i - 50 END AS famille,
           (i * 37) % 140 AS place
      FROM generate_series(1, 140) i
), bornes AS (
    SELECT code, naissance, coalesce(sum(effectif) OVER (ORDER BY rang ROWS BETWEEN UNBOUNDED PRECEDING AND 1 PRECEDING), 0) AS debut,
           sum(effectif) OVER (ORDER BY rang) AS fin
      FROM demo_classes
)
SELECT b.i, b.famille, c.code AS classe,
       n.noms[1 + (b.famille * 17) % cardinality(n.noms)] AS nom,
       n.post_noms[1 + (b.i * 23) % cardinality(n.post_noms)] AS post_nom,
       CASE WHEN pg_temp.alea('sexe:' || b.i, 100) < 51 THEN 'F' ELSE 'M' END AS sexe,
       make_date(c.naissance, 1 + pg_temp.alea('mois:' || b.i, 12), 1 + pg_temp.alea('jour:' || b.i, 28)) AS naissance,
       45 + pg_temp.alea('niveau:' || b.i, 45) AS aptitude
  FROM base b
  JOIN bornes c ON b.place >= c.debut AND b.place < c.fin
  CROSS JOIN demo_noms n;
ALTER TABLE demo_eleves ADD COLUMN prenom text;
UPDATE demo_eleves e
   SET prenom = CASE e.sexe WHEN 'F' THEN n.filles[1 + (e.i * 13) % cardinality(n.filles)]
                            ELSE n.garcons[1 + (e.i * 11) % cardinality(n.garcons)] END
  FROM demo_noms n;

INSERT INTO student_categories (id, tenant_id, code, name)
VALUES (pg_temp.ident('cat:ORD'), pg_temp.t(), 'ORD', 'Ordinaire'),
       (pg_temp.ident('cat:BOURSE'), pg_temp.t(), 'BOURSE', 'Boursier'),
       (pg_temp.ident('cat:PERS'), pg_temp.t(), 'PERS', 'Enfant du personnel');

INSERT INTO persons (id, tenant_id, user_id, last_name, middle_name, first_name, gender, birth_date,
                     birth_place, nationality, address, search_name)
SELECT pg_temp.ident('personne:eleve:' || i), pg_temp.t(), CASE WHEN i = 3 THEN pg_temp.compte('eleve') END,
       nom, post_nom, prenom, sexe, naissance,
       (ARRAY['Kinshasa', 'Kinshasa', 'Matadi', 'Lubumbashi', 'Mbuji-Mayi', 'Goma', 'Kisangani', 'Kananga'])[1 + pg_temp.alea('lieu:' || i, 8)],
       'Congolaise',
       'Kinshasa, commune de ' || (ARRAY['Lemba', 'Ngaba', 'Matete', 'Limete', 'Kisenso', 'Makala'])[1 + famille % 6],
       pg_temp.cle_recherche(nom, post_nom, prenom)
  FROM demo_eleves;

INSERT INTO students (id, tenant_id, person_id, matricule, category_id, admission_date)
SELECT pg_temp.ident('eleve:' || i), pg_temp.t(), pg_temp.ident('personne:eleve:' || i),
       prochain_numero(pg_temp.t(), 'student', 2026),
       pg_temp.ident('cat:' || CASE WHEN i % 23 = 0 THEN 'BOURSE' WHEN i % 47 = 0 THEN 'PERS' ELSE 'ORD' END),
       DATE '2026-08-17' + pg_temp.alea('inscrit:' || i, 19)
  FROM (SELECT * FROM demo_eleves ORDER BY i) e;

INSERT INTO enrollments (id, tenant_id, academic_year_id, student_id, class_id, number, enrollment_date, created_by)
SELECT pg_temp.ident('inscription:' || i), pg_temp.t(), pg_temp.ident('annee'), pg_temp.ident('eleve:' || i),
       pg_temp.ident('classe:' || classe), prochain_numero(pg_temp.t(), 'enrollment', 2026),
       DATE '2026-08-17' + pg_temp.alea('inscrit:' || i, 19), pg_temp.compte('directeur')
  FROM (SELECT * FROM demo_eleves ORDER BY pg_temp.alea('inscrit:' || i, 19), i) e;

INSERT INTO enrollment_class_history (id, tenant_id, enrollment_id, class_id, start_date, changed_by)
SELECT pg_temp.ident('historique:' || i), pg_temp.t(), pg_temp.ident('inscription:' || i), pg_temp.ident('classe:' || classe),
       DATE '2026-09-07', pg_temp.compte('directeur')
  FROM demo_eleves;

-- Un départ en cours d'année.
UPDATE enrollments SET status = 'withdrawn', exit_date = '2026-11-27', exit_reason = 'Déménagement de la famille à Matadi',
       updated_at = '2026-11-27 11:00+01', version = version + 1
 WHERE tenant_id = pg_temp.t() AND id = pg_temp.ident('inscription:140');
UPDATE enrollment_class_history SET end_date = '2026-11-27', reason = 'Départ de l''établissement'
 WHERE tenant_id = pg_temp.t() AND id = pg_temp.ident('historique:140');

-- Tuteurs : une mère ou un père référent par famille, un second parent dans
-- trois familles sur cinq. La mère garde son propre nom.
CREATE TEMP TABLE demo_tuteurs AS
SELECT f.famille, r.rang,
       CASE WHEN (f.famille + r.rang) % 3 = 0 THEN 'M' ELSE 'F' END AS sexe_voulu, f.nom
  FROM (SELECT DISTINCT famille, nom FROM demo_eleves) f
  CROSS JOIN generate_series(1, 2) r (rang)
 WHERE r.rang = 1 OR f.famille % 5 < 3;
ALTER TABLE demo_tuteurs ADD COLUMN sexe text, ADD COLUMN post_nom text, ADD COLUMN prenom text, ADD COLUMN metier text;
UPDATE demo_tuteurs SET sexe = CASE WHEN rang = 1 THEN CASE WHEN famille % 3 = 0 THEN 'M' ELSE 'F' END
                                    ELSE CASE WHEN famille % 3 = 0 THEN 'F' ELSE 'M' END END;
UPDATE demo_tuteurs t
   SET nom = CASE t.sexe WHEN 'M' THEN t.nom ELSE n.noms[1 + (t.famille * 29 + 7) % cardinality(n.noms)] END,
       post_nom = n.post_noms[1 + (t.famille * 19 + t.rang * 5) % cardinality(n.post_noms)],
       prenom = CASE t.sexe WHEN 'F' THEN n.filles[1 + (t.famille * 7 + 3) % cardinality(n.filles)]
                            ELSE n.garcons[1 + (t.famille * 5 + 9) % cardinality(n.garcons)] END,
       metier = CASE t.sexe WHEN 'F' THEN n.metiers_f[1 + (t.famille * 3) % 8] ELSE n.metiers_h[1 + (t.famille * 3) % 8] END
  FROM demo_noms n;

INSERT INTO persons (id, tenant_id, user_id, last_name, middle_name, first_name, gender, nationality,
                     phone, email, address, search_name)
SELECT pg_temp.ident('personne:tuteur:' || famille || ':' || rang), pg_temp.t(),
       CASE WHEN rang = 1 AND famille = 1 THEN pg_temp.compte('parent')
            WHEN rang = 1 AND famille = 11 THEN pg_temp.compte('parent2') END,
       nom, post_nom, prenom, sexe, 'Congolaise',
       '+243 990 ' || lpad((100 + famille)::text, 3, '0') || ' ' || lpad((200 + rang)::text, 3, '0'),
       CASE WHEN rang = 1 AND famille = 1 THEN 'parent@demo.rdc' WHEN rang = 1 AND famille = 11 THEN 'parent2@demo.rdc' END,
       'Kinshasa, commune de ' || (ARRAY['Lemba', 'Ngaba', 'Matete', 'Limete', 'Kisenso', 'Makala'])[1 + famille % 6],
       pg_temp.cle_recherche(nom, post_nom, prenom)
  FROM demo_tuteurs;

INSERT INTO guardians (id, tenant_id, person_id, occupation)
SELECT pg_temp.ident('tuteur:' || famille || ':' || rang), pg_temp.t(),
       pg_temp.ident('personne:tuteur:' || famille || ':' || rang), metier
  FROM demo_tuteurs;

INSERT INTO guardian_students (id, tenant_id, guardian_id, student_id, relationship_type, is_primary,
                               is_legal, verified_at, verified_by)
SELECT pg_temp.ident('lien:' || t.famille || ':' || t.rang || ':' || e.i), pg_temp.t(),
       pg_temp.ident('tuteur:' || t.famille || ':' || t.rang), pg_temp.ident('eleve:' || e.i),
       CASE t.sexe WHEN 'F' THEN 'mother' ELSE 'father' END, t.rang = 1, true,
       '2026-09-10 10:00+01', pg_temp.compte('directeur')
  FROM demo_tuteurs t JOIN demo_eleves e ON e.famille = t.famille;
-- Lien déclaré mais non vérifié : ne donne aucun accès au compte parent.
INSERT INTO guardian_students (id, tenant_id, guardian_id, student_id, relationship_type)
VALUES (pg_temp.ident('lien:non-verifie'), pg_temp.t(), pg_temp.ident('tuteur:1:1'), pg_temp.ident('eleve:100'), 'uncle_aunt');

INSERT INTO student_medical_info (id, tenant_id, student_id, blood_type, allergies, conditions,
                                  emergency_contact_name, emergency_contact_phone, consent_at, updated_by)
SELECT pg_temp.ident('sante:' || x.i), pg_temp.t(), pg_temp.ident('eleve:' || x.i), x.groupe, x.allergies, x.affections,
       p.first_name || ' ' || p.last_name, p.phone, '2026-09-10 10:00+01', pg_temp.compte('directeur')
  FROM (VALUES (1, 'O+', 'Arachides', NULL), (8, 'A+', NULL, 'Asthme léger, inhalateur dans le sac'),
               (31, 'O+', 'Pénicilline', NULL), (52, 'B+', NULL, 'Drépanocytose suivie à l''hôpital'),
               (77, 'AB+', NULL, NULL), (101, 'O-', 'Piqûres d''abeille', NULL)) AS x (i, groupe, allergies, affections)
  JOIN demo_eleves e ON e.i = x.i
  JOIN persons p ON p.tenant_id = pg_temp.t() AND p.id = pg_temp.ident('personne:tuteur:' || e.famille || ':1');

-- 2.6 Présences : trente derniers jours de classe avant la date de référence ---
CREATE TEMP TABLE demo_jours AS
SELECT j::date AS jour, row_number() OVER (ORDER BY j DESC) AS recul
  FROM demo_date d, generate_series(d.jour - 60, d.jour - 1, interval '1 day') j
 WHERE extract(isodow FROM j) < 6 AND j >= DATE '2026-09-07'
 ORDER BY j DESC LIMIT 30;

INSERT INTO attendance_sessions (id, tenant_id, academic_year_id, class_id, session_date, session_type, status,
                                 taken_by, taken_at, submitted_at, locked_at, locked_by)
SELECT pg_temp.ident('appel:' || c.code || ':' || j.jour), pg_temp.t(), pg_temp.ident('annee'),
       pg_temp.ident('classe:' || c.code), j.jour, 'daily',
       CASE WHEN j.recul > 5 THEN 'locked' ELSE 'submitted' END, pg_temp.compte(p.adresse),
       (j.jour + time '07:40') AT TIME ZONE 'Africa/Kinshasa', (j.jour + time '07:55') AT TIME ZONE 'Africa/Kinshasa',
       CASE WHEN j.recul > 5 THEN (j.jour + 7 + time '16:00') AT TIME ZONE 'Africa/Kinshasa' END,
       CASE WHEN j.recul > 5 THEN pg_temp.compte('prefet') END
  FROM demo_classes c JOIN demo_personnel p ON p.cle = c.titulaire CROSS JOIN demo_jours j;

INSERT INTO attendance_records (id, tenant_id, session_id, enrollment_id, status, minutes_late, note, recorded_by, recorded_at)
SELECT pg_temp.ident('presence:' || x.i || ':' || x.jour), pg_temp.t(), pg_temp.ident('appel:' || x.classe || ':' || x.jour),
       pg_temp.ident('inscription:' || x.i), x.statut,
       CASE x.statut WHEN 'late' THEN 5 + 5 * pg_temp.alea('minutes:' || x.i || x.jour, 6) END,
       CASE x.statut WHEN 'absent_justified' THEN 'Certificat médical remis au surveillant' END,
       pg_temp.compte(p.adresse), (x.jour + time '07:45') AT TIME ZONE 'Africa/Kinshasa'
  FROM (SELECT e.i, e.classe, j.jour,
               CASE -- Enfants du compte parent@demo.rdc : une absence et un retard à lire.
                    WHEN e.i = 1 AND j.recul = 8 THEN 'absent'
                    WHEN e.i = 1 AND j.recul = 3 THEN 'late'
                    WHEN e.i = 2 AND j.recul = 12 THEN 'absent_justified'
                    WHEN e.i <= 3 THEN 'present'
                    -- Un élève sur dix-neuf est souvent absent.
                    WHEN e.i % 19 = 0 AND pg_temp.alea('p:' || e.i || j.jour, 100) < 22 THEN 'absent'
                    WHEN pg_temp.alea('p:' || e.i || j.jour, 100) < 92 THEN 'present'
                    WHEN pg_temp.alea('p:' || e.i || j.jour, 100) < 95 THEN 'absent'
                    WHEN pg_temp.alea('p:' || e.i || j.jour, 100) < 97 THEN 'absent_justified'
                    ELSE 'late' END AS statut
          FROM demo_eleves e CROSS JOIN demo_jours j
         WHERE e.i <> 140 OR j.jour <= DATE '2026-11-27') x
  JOIN demo_classes c ON c.code = x.classe
  JOIN demo_personnel p ON p.cle = c.titulaire;

INSERT INTO absence_justifications (id, tenant_id, enrollment_id, start_date, end_date, reason, status,
                                    submitted_by, reviewed_by, reviewed_at, review_note)
SELECT pg_temp.ident('justif:1'), pg_temp.t(), pg_temp.ident('inscription:1'), jour, jour,
       'Forte fièvre, consultation au centre de santé', 'pending', pg_temp.compte('parent'), NULL, NULL, NULL
  FROM demo_jours WHERE recul = 8
UNION ALL
SELECT pg_temp.ident('justif:2'), pg_temp.t(), pg_temp.ident('inscription:2'), jour, jour,
       'Rendez-vous médical', 'accepted', pg_temp.compte('parent'), pg_temp.compte('prefet'),
       (jour + 1 + time '10:00') AT TIME ZONE 'Africa/Kinshasa', NULL
  FROM demo_jours WHERE recul = 12
UNION ALL
SELECT pg_temp.ident('justif:' || r.i), pg_temp.t(), pg_temp.ident('inscription:' || r.i), r.jour, r.jour,
       r.motif, r.statut, pg_temp.compte('surveillant'),
       CASE WHEN r.statut <> 'pending' THEN pg_temp.compte('prefet') END,
       CASE WHEN r.statut <> 'pending' THEN (r.jour + 1 + time '10:00') AT TIME ZONE 'Africa/Kinshasa' END,
       CASE r.statut WHEN 'rejected' THEN 'Pièce illisible, à représenter' END
  FROM (SELECT e.i, max(j.jour) AS jour,
               (ARRAY['Deuil familial', 'Maladie', 'Voyage familial à l''intérieur du pays'])[1 + (row_number() OVER (ORDER BY e.i))::integer % 3] AS motif,
               (ARRAY['accepted', 'pending', 'rejected'])[1 + (row_number() OVER (ORDER BY e.i))::integer % 3] AS statut
          FROM demo_eleves e CROSS JOIN demo_jours j
         WHERE e.i % 19 = 0 AND pg_temp.alea('p:' || e.i || j.jour, 100) < 22
         GROUP BY e.i) r;

-- 2.7 Évaluations et notes -----------------------------------------------------
INSERT INTO evaluation_categories (id, tenant_id, academic_year_id, code, name, kind, sequence)
VALUES (pg_temp.ident('categorie:TJ'), pg_temp.t(), pg_temp.ident('annee'), 'TJ', 'Travaux journaliers', 'continuous', 1),
       (pg_temp.ident('categorie:EXAM'), pg_temp.t(), pg_temp.ident('annee'), 'EXAM', 'Examen', 'exam', 2),
       (pg_temp.ident('categorie:REP'), pg_temp.t(), pg_temp.ident('annee'), 'REP', 'Repêchage', 'remedial', 3);

INSERT INTO assessment_schemes (id, tenant_id, academic_year_id, grade_id, section_id, pass_threshold, maxima_scheme)
SELECT pg_temp.ident('bareme:' || code), pg_temp.t(), pg_temp.ident('annee'), pg_temp.ident('grade:' || grade),
       CASE WHEN section IS NOT NULL THEN pg_temp.ident('section:' || section) END, 50, '10_10_20_40'
  FROM demo_classes;

INSERT INTO category_weights (id, tenant_id, assessment_scheme_id, category_id, max_score, sequence)
SELECT pg_temp.ident('poids:' || c.code || ':' || k.code), pg_temp.t(), pg_temp.ident('bareme:' || c.code),
       pg_temp.ident('categorie:' || k.code), k.maximum, k.rang
  FROM demo_classes c, (VALUES ('TJ', 10, 1), ('EXAM', 20, 2)) AS k (code, maximum, rang);

INSERT INTO appreciation_scales (id, tenant_id, min_percentage, max_percentage, label)
SELECT pg_temp.ident('appreciation:' || mini), pg_temp.t(), mini, maxi, libelle
  FROM (VALUES (0, 40, 'Insuffisant'), (40, 50, 'Médiocre'), (50, 60, 'Satisfaisant'),
               (60, 70, 'Assez bien'), (70, 80, 'Bien'), (80, 90, 'Très bien'), (90, 100, 'Excellent'))
       AS a (mini, maxi, libelle);

INSERT INTO decision_rules (id, tenant_id, academic_year_id, name, pass_percentage, conditions, decision_labels)
VALUES (pg_temp.ident('decision'), pg_temp.t(), pg_temp.ident('annee'), 'Règle de l''établissement', 50, '{}'::jsonb,
        '{"passed": "Réussite", "failed": "Échec"}'::jsonb);

-- Deux évaluations par cours et par période. La période 1 est close et publiée ;
-- dans la période 2, le second devoir est en cours de saisie.
CREATE TEMP TABLE demo_evaluations AS
SELECT k.classe, k.matiere, v.numero, v.periode, v.titre, v.maximum, v.poids, p.adresse AS auteur,
       v.debut + pg_temp.alea('date:' || k.classe || k.matiere || v.numero, 5) AS jour,
       v.publiee, pg_temp.alea('saisie:' || k.classe || k.matiere, 100) < 60 AS saisie
  FROM demo_cours k
  JOIN demo_personnel p ON p.cle = k.enseignant
  CROSS JOIN (VALUES (1, 'P1', 'Interrogation 1', 10, 1, DATE '2026-10-05', true),
                     (2, 'P1', 'Devoir 1', 20, 2, DATE '2026-10-26', true),
                     (3, 'P2', 'Interrogation 2', 10, 1, DATE '2026-11-23', true),
                     (4, 'P2', 'Devoir 2', 20, 2, DATE '2026-12-14', false))
       AS v (numero, periode, titre, maximum, poids, debut, publiee);

INSERT INTO evaluations (id, tenant_id, academic_year_id, class_subject_id, period_id, category_id, title,
                         evaluation_date, max_score, weight, status, published_at, published_by, created_by, created_at)
SELECT pg_temp.ident('evaluation:' || classe || ':' || matiere || ':' || numero), pg_temp.t(), pg_temp.ident('annee'),
       pg_temp.ident('cours:' || classe || ':' || matiere), pg_temp.ident(periode), pg_temp.ident('categorie:TJ'),
       titre, jour, maximum, poids, CASE WHEN publiee THEN 'published' ELSE 'open' END,
       CASE WHEN publiee THEN (jour + 4 + time '14:00') AT TIME ZONE 'Africa/Kinshasa' END,
       CASE WHEN publiee THEN pg_temp.compte(auteur) END, pg_temp.compte(auteur),
       (jour - 3 + time '14:00') AT TIME ZONE 'Africa/Kinshasa'
  FROM demo_evaluations;

INSERT INTO marks (id, tenant_id, evaluation_id, enrollment_id, score, is_absent, comment, status,
                   entered_by, entered_at, published_at)
SELECT pg_temp.ident('note:' || x.i || ':' || x.matiere || ':' || x.numero), pg_temp.t(),
       pg_temp.ident('evaluation:' || x.classe || ':' || x.matiere || ':' || x.numero), pg_temp.ident('inscription:' || x.i),
       CASE WHEN NOT x.absent THEN round(x.maximum * x.reussite / 100.0 * 2) / 2 END, x.absent,
       CASE WHEN NOT x.absent AND x.reussite >= 92 THEN 'Excellent travail'
            WHEN NOT x.absent AND x.reussite < 35 THEN 'À revoir avec l''enseignant' END,
       CASE WHEN x.publiee THEN 'published' ELSE 'draft' END, pg_temp.compte(x.auteur),
       (x.jour + 2 + time '15:00') AT TIME ZONE 'Africa/Kinshasa',
       CASE WHEN x.publiee THEN (x.jour + 4 + time '14:00') AT TIME ZONE 'Africa/Kinshasa' END
  FROM (SELECT e.i, v.*, pg_temp.alea('abs:' || e.i || v.matiere || v.numero, 100) < 2 AS absent,
               least(100, greatest(15, e.aptitude - 12 + pg_temp.alea('mat:' || e.i || v.matiere, 25)
                                       - 9 + pg_temp.alea('note:' || e.i || v.matiere || v.numero, 19))) AS reussite
          FROM demo_eleves e JOIN demo_evaluations v ON v.classe = e.classe
         WHERE (v.publiee OR v.saisie) AND (e.i <> 140 OR v.jour <= DATE '2026-11-27')) x;

-- Une correction motivée, avec son historique.
UPDATE marks SET score = score - 0.5, status = 'corrected', version = version + 1
 WHERE tenant_id = pg_temp.t() AND id = pg_temp.ident('note:1:MATH:1') AND score >= 1;
INSERT INTO mark_revisions (id, tenant_id, mark_id, old_score, new_score, old_absent, new_absent, reason, changed_by, changed_at)
SELECT pg_temp.ident('correction:1'), pg_temp.t(), id, score + 0.5, score, false, false,
       'Erreur d''addition signalée par l''élève', entered_by, '2026-10-20 10:00+01'
  FROM marks WHERE tenant_id = pg_temp.t() AND id = pg_temp.ident('note:1:MATH:1') AND status = 'corrected';

-- 2.8 Finances -------------------------------------------------------------------
INSERT INTO exchange_rates (id, tenant_id, from_currency, to_currency, rate, effective_at, source, status,
                            entered_by, validated_by, validated_at)
SELECT pg_temp.ident('taux:' || r.cle), pg_temp.t(), 'USD', 'CDF', r.taux, r.effet, 'Taux du jour relevé au guichet (fictif)',
       'validated', pg_temp.compte('comptable'), pg_temp.compte('directeur'), r.effet
  FROM (VALUES ('1', 2400, timestamptz '2026-09-01 08:00+01'), ('2', 2350, timestamptz '2026-10-19 08:00+01'),
               ('3', 2300, timestamptz '2026-12-07 08:00+01')) AS r (cle, taux, effet);

INSERT INTO fees (id, tenant_id, academic_year_id, code, name, fee_type, amount_minor, currency, mandatory)
SELECT pg_temp.ident('frais:' || code), pg_temp.t(), pg_temp.ident('annee'), code, nom, genre, montant, devise, obligatoire
  FROM (VALUES ('INSCR', 'Frais d''inscription', 'registration', 1500, 'USD', true),
               ('SCOLP', 'Frais scolaires du primaire', 'tuition', 27000, 'USD', true),
               ('SCOLS', 'Frais scolaires du secondaire', 'tuition', 39000, 'USD', true),
               ('LABO', 'Atelier et laboratoire', 'other', 3000, 'USD', true),
               ('UNIF', 'Uniforme', 'uniform', 45000, 'CDF', false)) AS f (code, nom, genre, montant, devise, obligatoire);

INSERT INTO fee_applicabilities (id, tenant_id, fee_id, grade_id, section_id)
SELECT pg_temp.ident('applicable:' || f || ':' || g), pg_temp.t(), pg_temp.ident('frais:' || f), pg_temp.ident('grade:' || g), NULL
  FROM (SELECT 'SCOLP' AS f, unnest(ARRAY['1P', '2P', '3P', '4P', '5P', '6P']) AS g
        UNION ALL SELECT 'SCOLS', unnest(ARRAY['7EB', '8EB', '1H', '2H', '3H', '4H'])) x
UNION ALL
SELECT pg_temp.ident('applicable:LABO:' || s), pg_temp.t(), pg_temp.ident('frais:LABO'), NULL, pg_temp.ident('section:' || s)
  FROM unnest(ARRAY['ELEC', 'SCI']) s;

INSERT INTO fee_installments (id, tenant_id, fee_id, sequence, label, due_date, amount_minor)
SELECT pg_temp.ident('tranche:' || code || ':' || rang), pg_temp.t(), pg_temp.ident('frais:' || code), rang, libelle, echeance, montant
  FROM (VALUES ('INSCR', 1, 'Inscription', DATE '2026-09-15', 1500),
               ('SCOLP', 1, '1re tranche', DATE '2026-10-10', 9000), ('SCOLP', 2, '2e tranche', DATE '2027-01-15', 9000),
               ('SCOLP', 3, '3e tranche', DATE '2027-04-16', 9000),
               ('SCOLS', 1, '1re tranche', DATE '2026-10-10', 13000), ('SCOLS', 2, '2e tranche', DATE '2027-01-15', 13000),
               ('SCOLS', 3, '3e tranche', DATE '2027-04-16', 13000),
               ('LABO', 1, 'Atelier et laboratoire', DATE '2026-11-16', 3000),
               ('UNIF', 1, 'Uniforme', DATE '2026-10-15', 45000)) AS f (code, rang, libelle, echeance, montant);

INSERT INTO payment_methods (id, tenant_id, code, name, kind, requires_reference)
SELECT pg_temp.ident('mode:' || code), pg_temp.t(), code, nom, genre, reference
  FROM (VALUES ('ESPECES', 'Espèces', 'cash', false), ('MOBILE', 'Mobile money', 'mobile_money', true),
               ('BANQUE', 'Virement bancaire', 'transfer', true)) AS m (code, nom, genre, reference);

INSERT INTO cash_registers (id, tenant_id, campus_id, code, name, currency)
VALUES (pg_temp.ident('caisse:USD'), pg_temp.t(), pg_temp.ident('campus'), 'CAISSE-USD', 'Caisse principale (USD)', 'USD'),
       (pg_temp.ident('caisse:CDF'), pg_temp.t(), pg_temp.ident('campus'), 'CAISSE-CDF', 'Caisse principale (CDF)', 'CDF');

-- Remise de fratrie : 10 % des frais scolaires pour le troisième enfant.
INSERT INTO discounts (id, tenant_id, student_id, academic_year_id, fee_id, discount_type, percentage,
                       reason, status, requested_by, decided_by, decided_at)
SELECT pg_temp.ident('remise:' || i), pg_temp.t(), pg_temp.ident('eleve:' || i), pg_temp.ident('annee'),
       pg_temp.ident('frais:' || CASE WHEN classe IN ('3P', '6P') THEN 'SCOLP' ELSE 'SCOLS' END), 'percentage', 10,
       'Troisième enfant de la fratrie', 'approved', pg_temp.compte('comptable'), pg_temp.compte('directeur'), '2026-09-11 11:00+01'
  FROM demo_eleves WHERE i <= 30 AND i % 3 = 0
UNION ALL
SELECT pg_temp.ident('remise:' || x.i), pg_temp.t(), pg_temp.ident('eleve:' || x.i), pg_temp.ident('annee'),
       NULL, 'percentage', x.taux, x.motif, x.statut, pg_temp.compte('comptable'),
       CASE x.statut WHEN 'rejected' THEN pg_temp.compte('directeur') END,
       CASE x.statut WHEN 'rejected' THEN timestamptz '2026-11-05 11:00+01' END
  FROM (VALUES (95, 25, 'Perte d''emploi du père, dossier social joint', 'pending'),
               (110, 50, 'Demande sans pièce justificative', 'rejected')) AS x (i, taux, motif, statut);

-- Une facture annuelle en USD par élève inscrit (inscription, scolarité, atelier).
CREATE TEMP TABLE demo_lignes AS
SELECT e.i, f.code AS frais, f.nom, f.montant,
       CASE WHEN f.code LIKE 'SCOL%' AND e.i <= 30 AND e.i % 3 = 0 THEN f.montant / 10 ELSE 0 END AS remise
  FROM demo_eleves e
  JOIN demo_classes c ON c.code = e.classe
  JOIN (VALUES ('INSCR', 'Frais d''inscription', 1500), ('SCOLP', 'Frais scolaires du primaire', 27000),
               ('SCOLS', 'Frais scolaires du secondaire', 39000), ('LABO', 'Atelier et laboratoire', 3000)) AS f (code, nom, montant)
    ON f.code = 'INSCR' OR (f.code = 'SCOLP' AND c.code IN ('3P', '6P'))
       OR (f.code = 'SCOLS' AND c.code NOT IN ('3P', '6P')) OR (f.code = 'LABO' AND c.section IN ('ELEC', 'SCI'));

CREATE TEMP TABLE demo_factures AS
SELECT i, sum(montant) AS brut, sum(remise) AS remise, sum(montant - remise) AS total FROM demo_lignes GROUP BY i;

INSERT INTO invoices (id, tenant_id, academic_year_id, student_id, enrollment_id, currency,
                      subtotal_minor, discount_minor, total_minor, created_by, created_at)
SELECT pg_temp.ident('facture:' || i), pg_temp.t(), pg_temp.ident('annee'), pg_temp.ident('eleve:' || i),
       pg_temp.ident('inscription:' || i), 'USD', brut, remise, total, pg_temp.compte('comptable'), '2026-09-14 09:00+01'
  FROM demo_factures;
INSERT INTO invoice_lines (id, tenant_id, invoice_id, fee_id, description, unit_amount_minor, discount_minor, total_minor)
SELECT pg_temp.ident('ligne:' || i || ':' || frais), pg_temp.t(), pg_temp.ident('facture:' || i), pg_temp.ident('frais:' || frais),
       nom, montant, remise, montant - remise
  FROM demo_lignes;
INSERT INTO invoice_installments (id, tenant_id, invoice_id, sequence, label, due_date, amount_minor)
SELECT pg_temp.ident('echeance:' || i || ':' || echeance), pg_temp.t(), pg_temp.ident('facture:' || i),
       row_number() OVER (PARTITION BY i ORDER BY echeance), libelle, echeance, montant
  FROM (SELECT l.i, t.due_date AS echeance, string_agg(t.label, ' + ' ORDER BY t.label) AS libelle,
               sum(t.amount_minor * (l.montant - l.remise) / l.montant) AS montant
          FROM demo_lignes l
          JOIN fee_installments t ON t.tenant_id = pg_temp.t() AND t.fee_id = pg_temp.ident('frais:' || l.frais)
         GROUP BY l.i, t.due_date) x;
-- Trace des remises appliquées (migration 0038).
DO $$
BEGIN
    IF to_regclass('public.invoice_line_discounts') IS NOT NULL THEN
        INSERT INTO invoice_line_discounts (id, tenant_id, invoice_id, invoice_line_id, discount_id, amount_minor)
        SELECT pg_temp.ident('ligne-remise:' || i), pg_temp.t(), pg_temp.ident('facture:' || i),
               pg_temp.ident('ligne:' || i || ':' || frais), pg_temp.ident('remise:' || i), remise
          FROM demo_lignes WHERE remise > 0;
    END IF;
END $$;

-- Uniformes facturés en francs congolais à un élève sur quatre.
INSERT INTO invoices (id, tenant_id, academic_year_id, student_id, enrollment_id, currency,
                      subtotal_minor, discount_minor, total_minor, created_by, created_at)
SELECT pg_temp.ident('facture-u:' || i), pg_temp.t(), pg_temp.ident('annee'), pg_temp.ident('eleve:' || i),
       pg_temp.ident('inscription:' || i), 'CDF', 45000, 0, 45000, pg_temp.compte('comptable'), '2026-09-21 09:00+01'
  FROM demo_eleves WHERE i % 4 = 1;
INSERT INTO invoice_lines (id, tenant_id, invoice_id, fee_id, description, unit_amount_minor, discount_minor, total_minor)
SELECT pg_temp.ident('ligne-u:' || i), pg_temp.t(), pg_temp.ident('facture-u:' || i), pg_temp.ident('frais:UNIF'), 'Uniforme', 45000, 0, 45000
  FROM demo_eleves WHERE i % 4 = 1;
INSERT INTO invoice_installments (id, tenant_id, invoice_id, sequence, label, due_date, amount_minor)
SELECT pg_temp.ident('echeance-u:' || i), pg_temp.t(), pg_temp.ident('facture-u:' || i), 1, 'Uniforme', DATE '2026-10-15', 45000
  FROM demo_eleves WHERE i % 4 = 1;

-- Émission, dans l'ordre des numéros. Trois factures restent en brouillon.
-- (Boucle : la numérotation suit l'ordre d'émission, une seule fois par facture.)
DO $$
DECLARE f record;
BEGIN
    FOR f IN SELECT v.id, v.created_at::date AS emission,
                    (SELECT max(e.due_date) FROM invoice_installments e
                      WHERE e.tenant_id = v.tenant_id AND e.invoice_id = v.id) AS echeance
               FROM invoices v
              WHERE v.tenant_id = pg_temp.t()
                AND v.id <> ALL (ARRAY[pg_temp.ident('facture-u:129'), pg_temp.ident('facture-u:133'), pg_temp.ident('facture-u:137')])
              ORDER BY v.created_at, v.id
    LOOP
        UPDATE invoices
           SET status = 'issued', number = prochain_numero(tenant_id, 'invoice', 2026), issue_date = f.emission,
               due_date = f.echeance, issued_by = pg_temp.compte('comptable'), updated_at = f.emission, version = version + 1
         WHERE tenant_id = pg_temp.t() AND id = f.id;
    END LOOP;
END $$;

-- Paiements. `part` : inscription et première tranche (100), moitié (50), année
-- entière (300) ; un élève sur huit n'a rien payé.
CREATE TEMP TABLE demo_paiements AS
SELECT p.*
  FROM (
    SELECT 'p1:' || f.i AS cle, f.i, 'facture:' || f.i AS facture, s.mode, s.devise,
           ((DATE '2026-09-16' + 2 * pg_temp.alea('jour-p:' || f.i, 12)) + time '09:00'
             + make_interval(mins => pg_temp.alea('min-p:' || f.i, 300))) AT TIME ZONE 'Africa/Kinshasa' AS instant,
           CASE s.part WHEN 300 THEN f.total WHEN 50 THEN 5000 ELSE t.du END AS montant_facture
      FROM demo_factures f
      JOIN LATERAL (SELECT sum(amount_minor) AS du FROM invoice_installments
                     WHERE tenant_id = pg_temp.t() AND invoice_id = pg_temp.ident('facture:' || f.i) AND sequence <= 2) t ON true
      JOIN LATERAL (SELECT pg_temp.alea('profil:' || f.i, 100) AS a) h ON true
      JOIN LATERAL (SELECT CASE WHEN f.i = 1 THEN 'ESPECES' WHEN h.a < 60 THEN 'ESPECES' WHEN h.a < 72 THEN 'MOBILE' WHEN h.a < 80 THEN 'BANQUE' ELSE 'ESPECES' END AS mode,
                           CASE WHEN h.a BETWEEN 40 AND 59 AND f.i <> 1 THEN 'CDF' ELSE 'USD' END AS devise,
                           CASE WHEN f.i = 1 THEN 100 WHEN h.a BETWEEN 72 AND 79 THEN 300 WHEN h.a BETWEEN 80 AND 87 THEN 50 ELSE 100 END AS part) s ON true
     WHERE (h.a < 88 OR f.i IN (1, 2)) AND f.i <> 3
    UNION ALL
    -- Uniformes, au comptant en francs.
    SELECT 'pu:' || i, i, 'facture-u:' || i, 'ESPECES', 'CDF',
           ((DATE '2026-09-28' + 2 * pg_temp.alea('jour-u:' || i, 6)) + time '10:30') AT TIME ZONE 'Africa/Kinshasa', 45000
      FROM demo_eleves WHERE i % 4 = 1 AND i < 120
    UNION ALL
    -- Quelques familles avancent la deuxième tranche en décembre.
    SELECT 'p2:' || f.i, f.i, 'facture:' || f.i, 'ESPECES', 'USD',
           ((DATE '2026-12-07' + pg_temp.alea('jour-d:' || f.i, 5)) + time '11:00') AT TIME ZONE 'Africa/Kinshasa', 5000
      FROM demo_factures f
     WHERE pg_temp.alea('profil:' || f.i, 100) < 72 AND pg_temp.alea('avance:' || f.i, 100) < 25 AND f.i <> 3) p;
ALTER TABLE demo_paiements ADD COLUMN taux_cle text, ADD COLUMN taux numeric, ADD COLUMN montant bigint, ADD COLUMN base bigint;
-- Le week-end, la caisse est fermée.
UPDATE demo_paiements SET instant = instant + interval '2 days' WHERE extract(isodow FROM instant AT TIME ZONE 'Africa/Kinshasa') > 5;
UPDATE demo_paiements p
   SET taux_cle = r.cle, taux = r.rate
  FROM (SELECT x.cle, r.rate, r.effective_at, lead(r.effective_at, 1, 'infinity') OVER (ORDER BY r.effective_at) AS fin
          FROM exchange_rates r JOIN (VALUES ('1'), ('2'), ('3')) AS x (cle) ON r.id = pg_temp.ident('taux:' || x.cle)
         WHERE r.tenant_id = pg_temp.t()) r
 WHERE p.instant >= r.effective_at AND p.instant < r.fin;
-- Un paiement en francs d'une facture en dollars : montants entiers de dollars,
-- donc conversion exacte. Une facture en francs garde son montant.
UPDATE demo_paiements
   SET montant = CASE WHEN devise = 'USD' THEN montant_facture
                      WHEN facture LIKE 'facture-u:%' THEN montant_facture
                      ELSE montant_facture / 100 * taux END,
       base = CASE WHEN facture LIKE 'facture-u:%' THEN round(montant_facture / taux * 100) ELSE montant_facture END;
ALTER TABLE demo_paiements ADD COLUMN credit bigint NOT NULL DEFAULT 0;
-- Trop-perçu conservé en crédit pour l'élève 40.
UPDATE demo_paiements SET credit = 2500, montant = montant + 2500, base = base + 2500
 WHERE cle = (SELECT cle FROM demo_paiements WHERE cle LIKE 'p1:%' AND devise = 'USD' AND mode = 'ESPECES' AND i > 30 ORDER BY i LIMIT 1);

-- Numéros de paiement et de reçu dans l'ordre des encaissements.
ALTER TABLE demo_paiements ADD PRIMARY KEY (cle), ADD COLUMN numero text, ADD COLUMN numero_recu text;
DO $$
DECLARE p record;
BEGIN
    FOR p IN SELECT cle FROM demo_paiements ORDER BY instant, cle LOOP
        UPDATE demo_paiements
           SET numero = prochain_numero(pg_temp.t(), 'payment', 2026),
               numero_recu = prochain_numero(pg_temp.t(), 'receipt', 2026)
         WHERE cle = p.cle;
    END LOOP;
END $$;

-- Dépenses, dont une réglée par la caisse.
CREATE TEMP TABLE demo_depenses (rang integer, categorie text, fournisseur text, objet text, montant bigint, devise text,
                                 jour date, statut text, caisse boolean);
INSERT INTO demo_depenses VALUES
    (1, 'FOURN', 'Papeterie du Campus', 'Craies, registres d''appel et cahiers de cotes', 18500, 'USD', '2026-09-09', 'paid', false),
    (2, 'ENTR', 'Menuiserie Mbala', 'Réparation de douze bancs', 24000, 'USD', '2026-09-17', 'paid', false),
    (3, 'ENER', 'Station du rond-point', 'Carburant du groupe électrogène, septembre', 192000, 'CDF', '2026-09-30', 'paid', true),
    (4, 'COMM', 'Opérateur Internet', 'Abonnement Internet, octobre à décembre', 13500, 'USD', '2026-10-02', 'paid', false),
    (5, 'FOURN', 'Comptoir électronique', 'Résistances, plaques d''essai et multimètres', 31200, 'USD', '2026-10-21', 'paid', false),
    (6, 'ENER', 'Station du rond-point', 'Carburant du groupe électrogène, novembre', 210000, 'CDF', '2026-11-12', 'approved', false),
    (7, 'ENTR', 'Plomberie Lemba', 'Remplacement de deux robinets et d''une chasse d''eau', 7800, 'USD', '2026-12-03', 'submitted', false),
    (8, 'FOURN', 'Imprimerie Salongo', 'Impression des bulletins cartonnés', 26000, 'USD', '2026-12-15', 'submitted', false),
    (9, 'TRANS', 'Location de bus', 'Visite de l''atelier de l''Institut technique', 12000, 'USD', '2026-11-20', 'rejected', false),
    (10, 'ENTR', NULL, 'Peinture de la salle 4', 9500, 'USD', '2026-12-21', 'draft', false);

INSERT INTO expense_categories (id, tenant_id, code, name)
SELECT pg_temp.ident('depcat:' || code), pg_temp.t(), code, nom
  FROM (VALUES ('FOURN', 'Fournitures'), ('ENTR', 'Entretien et réparations'), ('ENER', 'Électricité et carburant'),
               ('COMM', 'Communication'), ('TRANS', 'Transport')) AS c (code, nom);

-- Une session de caisse par jour et par devise, close le soir même. Les
-- paiements par mobile money et par banque ne passent pas par la caisse.
CREATE TEMP TABLE demo_sessions AS
SELECT devise, jour, CASE devise WHEN 'USD' THEN 10000 ELSE 100000 END AS ouverture, sum(entree)::bigint AS mouvement
  FROM (SELECT devise, (instant AT TIME ZONE 'Africa/Kinshasa')::date AS jour, montant AS entree FROM demo_paiements WHERE mode = 'ESPECES'
        UNION ALL SELECT devise, jour, -montant FROM demo_depenses WHERE caisse) m
 GROUP BY devise, jour;

INSERT INTO cash_sessions (id, tenant_id, cash_register_id, cashier_user_id, opened_at, closed_at, closed_by,
                           opening_balance_minor, expected_balance_minor, closing_balance_minor, difference_minor, status, notes)
SELECT pg_temp.ident('session:' || s.devise || ':' || s.jour), pg_temp.t(), pg_temp.ident('caisse:' || s.devise), pg_temp.compte('comptable'),
       (s.jour + time '08:00') AT TIME ZONE 'Africa/Kinshasa', (s.jour + time '16:30') AT TIME ZONE 'Africa/Kinshasa', pg_temp.compte('comptable'),
       s.ouverture, s.ouverture + s.mouvement, s.ouverture + s.mouvement - s.manque, -s.manque, 'closed',
       CASE WHEN s.manque > 0 THEN 'Erreur de rendu de monnaie, signalée à la direction' END
  FROM (SELECT x.*, CASE WHEN x.devise = 'USD' AND x.jour = (SELECT max(jour) FROM demo_sessions WHERE devise = 'USD' AND jour < '2026-11-01') THEN 500 ELSE 0 END AS manque
          FROM demo_sessions x) s;

INSERT INTO payments (id, tenant_id, academic_year_id, number, student_id, payer_name, amount_minor, currency,
                      payment_method_id, cash_register_id, cash_session_id, reference, paid_at, exchange_rate_id,
                      base_currency, base_amount_minor, cashier_user_id, created_at)
SELECT pg_temp.ident('paiement:' || p.cle), pg_temp.t(), pg_temp.ident('annee'), p.numero,
       pg_temp.ident('eleve:' || p.i), t.first_name || ' ' || t.last_name, p.montant, p.devise, pg_temp.ident('mode:' || p.mode),
       CASE WHEN p.mode = 'ESPECES' THEN pg_temp.ident('caisse:' || p.devise) END,
       CASE WHEN p.mode = 'ESPECES' THEN pg_temp.ident('session:' || p.devise || ':' || (p.instant AT TIME ZONE 'Africa/Kinshasa')::date) END,
       CASE p.mode WHEN 'MOBILE' THEN 'MM' || to_char(p.instant, 'YYMMDD') || lpad(p.i::text, 4, '0')
                   WHEN 'BANQUE' THEN 'VIR-' || to_char(p.instant, 'YYYYMMDD') || '-' || lpad(p.i::text, 3, '0') END,
       p.instant, CASE WHEN p.devise = 'CDF' THEN pg_temp.ident('taux:' || p.taux_cle) END, 'USD', p.base, pg_temp.compte('comptable'), p.instant
  FROM demo_paiements p
  JOIN demo_eleves e ON e.i = p.i
  JOIN persons t ON t.tenant_id = pg_temp.t() AND t.id = pg_temp.ident('personne:tuteur:' || e.famille || ':1');

INSERT INTO payment_allocations (id, tenant_id, payment_id, invoice_id, amount_payment_minor, amount_invoice_minor,
                                 amount_base_minor, exchange_rate_id, created_at)
SELECT pg_temp.ident('affecte:' || cle), pg_temp.t(), pg_temp.ident('paiement:' || cle), pg_temp.ident(facture),
       montant - credit, montant_facture, base - credit, CASE WHEN devise = 'CDF' THEN pg_temp.ident('taux:' || taux_cle) END, instant
  FROM demo_paiements;

INSERT INTO student_credits (id, tenant_id, student_id, source_payment_id, currency, amount_minor, remaining_minor)
SELECT pg_temp.ident('credit:' || i), pg_temp.t(), pg_temp.ident('eleve:' || i), pg_temp.ident('paiement:' || cle), 'USD', credit, credit
  FROM demo_paiements WHERE credit > 0;

DO $$
BEGIN
    PERFORM finance_utiliser_taux(pg_temp.t(), pg_temp.ident('taux:' || x.taux_cle))
       FROM (SELECT DISTINCT taux_cle FROM demo_paiements WHERE devise = 'CDF') x;
    PERFORM finance_recalculer_facture(pg_temp.t(), pg_temp.ident(x.facture))
       FROM (SELECT DISTINCT facture FROM demo_paiements) x;
END $$;

-- Reçus : le contenu est figé à l'émission.
INSERT INTO receipts (id, tenant_id, payment_id, number, snapshot, checksum, issued_by, issued_at)
SELECT pg_temp.ident('recu:' || r.cle), pg_temp.t(), r.paiement, r.numero, r.contenu,
       encode(sha256(convert_to(r.contenu::text, 'UTF8')), 'hex'), pg_temp.compte('comptable'), r.instant
  FROM (SELECT p.cle, p.instant, y.id AS paiement, p.numero_recu AS numero,
               jsonb_build_object(
                   'version', 1, 'receipt_number', p.numero_recu, 'payment_number', y.number, 'paid_at', y.paid_at,
                   'local_date', to_char(y.paid_at AT TIME ZONE 'Africa/Kinshasa', 'DD/MM/YYYY'),
                   'local_time', to_char(y.paid_at AT TIME ZONE 'Africa/Kinshasa', 'HH24:MI'),
                   'school', (SELECT jsonb_build_object('name', k.name, 'legal_name', k.legal_name,
                                     'approval_number', k.approval_number, 'address', k.address, 'commune', k.commune,
                                     'province', k.education_province, 'phone', k.phone, 'email', k.email, 'motto', k.motto)
                                FROM schools k WHERE k.tenant_id = y.tenant_id),
                   'academic_year', (SELECT a.name FROM academic_years a
                                      WHERE a.tenant_id = y.tenant_id AND a.id = y.academic_year_id),
                   'student', jsonb_build_object('id', s.id, 'matricule', s.matricule,
                                                 'display_name', concat_ws(' ', e.nom, e.post_nom, e.prenom)),
                   'class_name', c.nom, 'payer_name', y.payer_name,
                   'amount_minor', y.amount_minor, 'currency', y.currency,
                   'base_amount_minor', y.base_amount_minor, 'base_currency', y.base_currency,
                   'exchange_rate', (SELECT jsonb_build_object('from_currency', t.from_currency,
                                            'to_currency', t.to_currency, 'rate', trim_scale(t.rate)::text,
                                            'effective_on', to_char(t.effective_at AT TIME ZONE 'Africa/Kinshasa', 'DD/MM/YYYY'))
                                       FROM exchange_rates t WHERE t.tenant_id = y.tenant_id AND t.id = y.exchange_rate_id),
                   'method', jsonb_build_object('name', m.name, 'kind', m.kind), 'reference', y.reference,
                   'cash_register', (SELECT g.name FROM cash_registers g
                                      WHERE g.tenant_id = y.tenant_id AND g.id = y.cash_register_id),
                   'cashier', (SELECT concat_ws(' ', q.first_name, q.last_name) FROM persons q
                                WHERE q.tenant_id = y.tenant_id AND q.user_id = y.cashier_user_id),
                   'allocations', jsonb_build_array(jsonb_build_object(
                       'invoice_number', f.number, 'invoice_currency', f.currency,
                       'amount_invoice_minor', p.montant_facture, 'amount_payment_minor', p.montant - p.credit,
                       'balance_after_minor', f.total_minor - sum(p.montant_facture)
                                              OVER (PARTITION BY p.facture ORDER BY p.instant, p.cle))),
                   'credit_minor', p.credit) AS contenu
          FROM demo_paiements p
          JOIN payments y ON y.tenant_id = pg_temp.t() AND y.id = pg_temp.ident('paiement:' || p.cle)
          JOIN payment_methods m ON m.tenant_id = y.tenant_id AND m.id = y.payment_method_id
          JOIN invoices f ON f.tenant_id = y.tenant_id AND f.id = pg_temp.ident(p.facture)
          JOIN demo_eleves e ON e.i = p.i
          JOIN demo_classes c ON c.code = e.classe
          JOIN students s ON s.tenant_id = y.tenant_id AND s.id = y.student_id) r;

INSERT INTO expenses (id, tenant_id, academic_year_id, number, category_id, vendor, description, amount_minor, currency,
                      exchange_rate_id, base_amount_minor, expense_date, status, created_by, decided_by, decided_at,
                      decision_note, paid_by, paid_at, cash_session_id, created_at)
SELECT pg_temp.ident('depense:' || d.rang), pg_temp.t(), pg_temp.ident('annee'), prochain_numero(pg_temp.t(), 'expense', 2026),
       pg_temp.ident('depcat:' || d.categorie), d.fournisseur, d.objet, d.montant, d.devise,
       CASE WHEN d.devise = 'CDF' THEN r.id END,
       CASE WHEN d.devise = 'CDF' THEN round(d.montant / r.rate * 100) ELSE d.montant END,
       d.jour, d.statut, pg_temp.compte('comptable'),
       CASE WHEN d.statut IN ('approved', 'paid', 'rejected') THEN pg_temp.compte('directeur') END,
       CASE WHEN d.statut IN ('approved', 'paid', 'rejected') THEN (d.jour + time '10:00') AT TIME ZONE 'Africa/Kinshasa' END,
       CASE d.statut WHEN 'rejected' THEN 'Sortie reportée au second semestre' END,
       CASE d.statut WHEN 'paid' THEN pg_temp.compte('comptable') END,
       CASE d.statut WHEN 'paid' THEN (d.jour + time '14:00') AT TIME ZONE 'Africa/Kinshasa' END,
       CASE WHEN d.caisse THEN pg_temp.ident('session:' || d.devise || ':' || d.jour) END,
       (d.jour + time '09:00') AT TIME ZONE 'Africa/Kinshasa'
  FROM (SELECT * FROM demo_depenses ORDER BY jour, rang) d
  JOIN LATERAL (SELECT id, rate FROM exchange_rates
                 WHERE tenant_id = pg_temp.t() AND effective_at <= (d.jour + time '12:00') AT TIME ZONE 'Africa/Kinshasa'
                 ORDER BY effective_at DESC LIMIT 1) r ON true;

-- 2.9 Notifications -----------------------------------------------------------
INSERT INTO notifications (id, tenant_id, recipient_user_id, notification_type, title, body, link, read_at, created_at)
SELECT pg_temp.ident('notif:' || n.rang), pg_temp.t(), pg_temp.compte(n.compte), n.genre, n.titre, n.texte, n.lien,
       CASE WHEN n.lue THEN (d.jour - n.age + time '18:00') AT TIME ZONE 'Africa/Kinshasa' END,
       (d.jour - n.age + time '09:00') AT TIME ZONE 'Africa/Kinshasa'
  FROM demo_date d,
       (VALUES
        (1, 'parent', 'attendance.absence', 'Absence à l''appel', 'Votre enfant a été noté absent à l''appel du matin.', '/famille', 11, false),
        (2, 'parent', 'evaluation.published', 'Notes publiées', 'Les notes d''Interrogation 2 en mathématiques sont disponibles.', '/famille', 24, true),
        (3, 'parent', 'invoice.overdue', 'Échéance dépassée', 'La première tranche des frais scolaires n''est pas réglée.', '/famille', 6, false),
        (4, 'parent2', 'evaluation.published', 'Notes publiées', 'Les notes d''Interrogation 2 en français sont disponibles.', '/famille', 23, false),
        (5, 'eleve', 'evaluation.published', 'Notes publiées', 'Les notes d''Interrogation 2 en mathématiques sont disponibles.', '/famille', 24, false),
        (6, 'enseignant', 'timetable.published', 'Emploi du temps publié', 'L''emploi du temps de la 1re Électronique A est publié.', '/scolarite/emploi-du-temps', 100, true),
        (7, 'prefet', 'attendance.justification_submitted', 'Justificatif à traiter', 'Un parent a transmis un justificatif d''absence.', '/scolarite/presences', 10, false),
        (8, 'directeur', 'announcement.published', 'Conseil de classe', 'Le conseil de classe de la période 1 se tient vendredi à 14 h.', '/espace', 14, true)
       ) AS n (rang, compte, genre, titre, texte, lien, age, lue);

COMMIT;
ANALYZE;
\echo 'Jeu de démonstration chargé.'
