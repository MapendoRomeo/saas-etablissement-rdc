-- Établissement de mesure : 1 500 élèves, 60 classes, une année de présences
-- (~320 000 pointages), 90 000 notes, 20 000 paiements. À exécuter avec le rôle
-- propriétaire, après avoir posé `volume.tenant` et `volume.auteur` :
--   SELECT set_config('volume.tenant', '<uuid>', false), set_config('volume.auteur', '<uuid>', false);
-- Les dates sont relatives au jour courant : l'année a commencé il y a 300 jours.
-- `replica` suspend triggers et clés étrangères le temps du chargement ; les
-- totaux de factures sont donc calculés ici de façon cohérente.

SET session_replication_role = replica;

CREATE TEMP TABLE v AS
SELECT current_setting('volume.tenant')::uuid AS t, current_setting('volume.auteur')::uuid AS u,
       (now() AT TIME ZONE 'Africa/Kinshasa')::date AS jour, gen_random_uuid() AS annee;

INSERT INTO academic_years (id, tenant_id, name, start_date, end_date, status)
SELECT annee, t, 'Année de mesure', jour - 300, jour + 30, 'active' FROM v;

CREATE TEMP TABLE v_periodes AS
SELECT gen_random_uuid() AS id, n, CASE WHEN n <= 2 THEN 'locked' WHEN n = 3 THEN 'open' ELSE 'planned' END AS statut,
       jour - 300 + (n - 1) * 82 AS debut, jour - 300 + n * 82 - 1 AS fin
FROM v, generate_series(1, 4) n;
UPDATE v_periodes SET fin = (SELECT jour + 10 FROM v) WHERE n = 3;
UPDATE v_periodes SET debut = (SELECT jour + 11 FROM v), fin = (SELECT jour + 30 FROM v) WHERE n = 4;
INSERT INTO academic_periods (id, tenant_id, academic_year_id, name, sequence, period_type, start_date, end_date, status)
SELECT p.id, v.t, v.annee, 'Période ' || n, n, 'term', debut, fin, statut FROM v_periodes p, v;

-- Structure : primaire (6 années × 4 parallèles) et secondaire (6 × 3 sections × 2).
CREATE TEMP TABLE v_cycles AS
SELECT gen_random_uuid() AS id, l.id AS niveau, l.level_code AS code
FROM tenant_education_levels l, v WHERE l.tenant_id = v.t AND l.level_code IN ('primaire', 'secondaire');
INSERT INTO cycles (id, tenant_id, education_level_id, code, name)
SELECT c.id, v.t, c.niveau, upper(c.code), initcap(c.code) FROM v_cycles c, v;
CREATE TEMP TABLE v_grades AS
SELECT gen_random_uuid() AS id, c.id AS cycle, c.code AS niveau, n FROM v_cycles c, generate_series(1, 6) n;
INSERT INTO grades (id, tenant_id, cycle_id, code, name, sequence, requires_section)
SELECT g.id, v.t, g.cycle, upper(left(g.niveau, 1)) || g.n, g.n || 'e ' || g.niveau, g.n, g.niveau = 'secondaire' FROM v_grades g, v;
CREATE TEMP TABLE v_sections AS
SELECT gen_random_uuid() AS id, code, nom FROM (VALUES ('SCI', 'Scientifique'), ('PED', 'Pédagogique'), ('COM', 'Commerciale')) s(code, nom);
INSERT INTO sections (id, tenant_id, education_level_id, code, name)
SELECT s.id, v.t, c.niveau, s.code, s.nom FROM v_sections s, v, v_cycles c WHERE c.code = 'secondaire';
CREATE TEMP TABLE v_classes AS
SELECT gen_random_uuid() AS id, grade, section, parallele, nom, (row_number() OVER (ORDER BY nom))::int AS n
FROM (SELECT g.id AS grade, NULL::uuid AS section, p AS parallele, g.n || 'e primaire ' || p AS nom
        FROM v_grades g, unnest(ARRAY['A','B','C','D']) p WHERE g.niveau = 'primaire'
      UNION ALL
      SELECT g.id, s.id, p, g.n || 'e ' || s.nom || ' ' || p
        FROM v_grades g, v_sections s, unnest(ARRAY['A','B']) p WHERE g.niveau = 'secondaire') x;
INSERT INTO classes (id, tenant_id, academic_year_id, grade_id, section_id, parallel_code, display_name, capacity)
SELECT c.id, v.t, v.annee, c.grade, c.section, c.parallele, c.nom, 40 FROM v_classes c, v;

-- Dix matières par classe, soixante-dix enseignants, cent employés.
CREATE TEMP TABLE v_matieres AS SELECT gen_random_uuid() AS id, n FROM generate_series(1, 10) n;
INSERT INTO subjects (id, tenant_id, code, name, default_coefficient)
SELECT m.id, v.t, 'M' || m.n, 'Matière ' || m.n, 1 + m.n % 3 FROM v_matieres m, v;
CREATE TEMP TABLE v_offres AS
SELECT gen_random_uuid() AS id, grade, section, m.id AS matiere, m.n
FROM (SELECT DISTINCT grade, section FROM v_classes) g, v_matieres m;
INSERT INTO subject_offerings (id, tenant_id, academic_year_id, grade_id, section_id, subject_id, coefficient, weekly_hours)
SELECT o.id, v.t, v.annee, o.grade, o.section, o.matiere, 1 + o.n % 3, 4 FROM v_offres o, v;
CREATE TEMP TABLE v_cours AS
SELECT gen_random_uuid() AS id, c.id AS classe, o.id AS offre, o.n, c.n AS nc
FROM v_classes c JOIN v_offres o ON o.grade = c.grade AND o.section IS NOT DISTINCT FROM c.section;
INSERT INTO class_subjects (id, tenant_id, class_id, subject_offering_id)
SELECT c.id, v.t, c.classe, c.offre FROM v_cours c, v;

CREATE TEMP TABLE v_employes AS
SELECT gen_random_uuid() AS personne, gen_random_uuid() AS employe, gen_random_uuid() AS enseignant,
       gen_random_uuid() AS contrat, n FROM generate_series(1, 100) n;
INSERT INTO persons (id, tenant_id, last_name, first_name, gender, search_name)
SELECT e.personne, v.t, 'Agent' || lpad(n::text, 3, '0'), 'Prénom', CASE WHEN n % 3 = 0 THEN 'F' ELSE 'M' END,
       'agent' || lpad(n::text, 3, '0') || ' prenom' FROM v_employes e, v;
INSERT INTO employees (id, tenant_id, person_id, employee_number, function_title, hire_date)
SELECT e.employe, v.t, e.personne, 'VOL-' || n, CASE WHEN n <= 70 THEN 'Enseignant' WHEN n <= 90 THEN 'Administration' ELSE 'Entretien' END,
       v.jour - 1000 FROM v_employes e, v;
INSERT INTO teachers (id, tenant_id, person_id, employee_id, code, teacher_type)
SELECT e.enseignant, v.t, e.personne, e.employe, 'VOL-' || n, 'both' FROM v_employes e, v WHERE n <= 70;
CREATE TEMP TABLE v_types AS SELECT gen_random_uuid() AS id;
INSERT INTO contract_types (id, tenant_id, code, name) SELECT id, t, 'CDI', 'Durée indéterminée' FROM v_types, v;
INSERT INTO contracts (id, tenant_id, employee_id, contract_type_id, start_date, end_date, base_salary_minor, currency, status, created_by)
SELECT e.contrat, v.t, e.employe, ty.id, v.jour - 1000, CASE WHEN n % 20 = 0 THEN v.jour + 20 END,
       CASE WHEN n % 4 = 0 THEN 600000 ELSE 25000 END, CASE WHEN n % 4 = 0 THEN 'CDF' ELSE 'USD' END, 'active', v.u
FROM v_employes e, v_types ty, v;
INSERT INTO teaching_assignments (id, tenant_id, academic_year_id, class_subject_id, teacher_id, created_by, start_date)
SELECT gen_random_uuid(), v.t, v.annee, c.id, e.enseignant, v.u, v.jour - 300
FROM v_cours c JOIN v_employes e ON e.n = 1 + (c.nc * 7 + c.n) % 70, v WHERE (c.nc + c.n) % 20 <> 0;
INSERT INTO homeroom_assignments (id, tenant_id, academic_year_id, class_id, teacher_id, created_by, start_date)
SELECT gen_random_uuid(), v.t, v.annee, c.id, e.enseignant, v.u, v.jour - 300
FROM v_classes c JOIN v_employes e ON e.n = c.n, v WHERE c.n % 20 <> 0;

-- 1 500 élèves inscrits, 25 par classe.
CREATE TEMP TABLE v_eleves AS
SELECT gen_random_uuid() AS personne, gen_random_uuid() AS eleve, gen_random_uuid() AS inscription,
       c.id AS classe, c.n AS nc, (c.n - 1) * 25 + r AS n
FROM v_classes c, generate_series(1, 25) r;
CREATE UNIQUE INDEX ON v_eleves (inscription);
CREATE INDEX ON v_eleves (classe);
INSERT INTO persons (id, tenant_id, last_name, first_name, gender, birth_date, search_name)
SELECT e.personne, v.t, 'Eleve' || lpad(n::text, 4, '0'), 'Prénom', CASE WHEN n % 2 = 0 THEN 'F' ELSE 'M' END,
       v.jour - 4000 - n, 'eleve' || lpad(n::text, 4, '0') || ' prenom' FROM v_eleves e, v;
INSERT INTO students (id, tenant_id, person_id, matricule) SELECT eleve, t, personne, 'VOL-' || lpad(n::text, 5, '0') FROM v_eleves, v;
INSERT INTO enrollments (id, tenant_id, academic_year_id, student_id, class_id, created_by, number, enrollment_date)
SELECT inscription, t, annee, eleve, classe, u, 'VOL-' || n, jour - 300 FROM v_eleves, v;

-- Un appel par classe et par jour ouvrable ; trois classes n'ont rien fait aujourd'hui.
CREATE TEMP TABLE v_seances AS
SELECT gen_random_uuid() AS id, c.id AS classe, c.n AS nc, d::date AS jour
FROM v_classes c, v, generate_series(v.jour - 300, v.jour, interval '1 day') d
WHERE extract(isodow FROM d) < 6 AND NOT (d::date = v.jour AND c.n % 20 = 1);
INSERT INTO attendance_sessions (id, tenant_id, academic_year_id, class_id, session_date, status, taken_by, taken_at, submitted_at)
SELECT s.id, v.t, v.annee, s.classe, s.jour, 'submitted', v.u, s.jour, s.jour FROM v_seances s, v;
INSERT INTO attendance_records (id, tenant_id, session_id, enrollment_id, status, minutes_late, recorded_by)
SELECT gen_random_uuid(), v.t, s.id, e.inscription, x.statut, CASE WHEN x.statut = 'late' THEN 10 END, v.u
FROM v_seances s JOIN v_eleves e ON e.classe = s.classe, v,
     LATERAL (SELECT CASE (e.n * 31 + (s.jour - DATE '2020-01-01') * 17) % 40 WHEN 0 THEN 'absent' WHEN 1 THEN 'absent_justified'
                          WHEN 2 THEN 'late' ELSE 'present' END AS statut) x;
INSERT INTO absence_justifications (id, tenant_id, enrollment_id, start_date, end_date, reason, status, submitted_by)
SELECT gen_random_uuid(), v.t, e.inscription, v.jour - 5, v.jour - 5, 'Maladie',
       CASE WHEN e.n % 100 = 0 THEN 'pending' ELSE 'accepted' END, v.u FROM v_eleves e, v WHERE e.n % 5 = 0;

-- Emploi du temps publié : six jours de six créneaux.
CREATE TEMP TABLE v_creneaux AS
SELECT gen_random_uuid() AS id, j, h FROM generate_series(1, 6) j, generate_series(1, 6) h;
INSERT INTO time_slots (id, tenant_id, day_of_week, start_time, end_time, label, sequence)
SELECT c.id, v.t, c.j, make_time(6 + c.h, 30, 0), make_time(7 + c.h, 20, 0), 'Cours ' || c.h, c.h FROM v_creneaux c, v;
CREATE TEMP TABLE v_horaires AS SELECT gen_random_uuid() AS id, id AS classe, n FROM v_classes;
INSERT INTO timetables (id, tenant_id, academic_year_id, class_id, status, published_at, published_by, created_by)
SELECT h.id, v.t, v.annee, h.classe, 'published', now(), v.u, v.u FROM v_horaires h, v;
INSERT INTO timetable_entries (id, tenant_id, timetable_id, class_subject_id, teacher_id, time_slot_id)
SELECT gen_random_uuid(), v.t, h.id, c.id, ta.teacher_id, s.id
FROM v_horaires h JOIN v_cours c ON c.classe = h.classe
JOIN v_creneaux s ON (s.j * 6 + s.h) % 10 + 1 = c.n
JOIN teaching_assignments ta ON ta.class_subject_id = c.id, v;

-- Deux évaluations par cours et par période échue ; 3 % de notes manquent en période 3.
CREATE TEMP TABLE v_categories AS SELECT gen_random_uuid() AS id;
INSERT INTO evaluation_categories (id, tenant_id, academic_year_id, code, name, kind)
SELECT c.id, v.t, v.annee, 'TJ', 'Travaux journaliers', 'continuous' FROM v_categories c, v;
CREATE TEMP TABLE v_evaluations AS
SELECT gen_random_uuid() AS id, c.id AS cours, c.classe, p.id AS periode, p.n AS np, r, p.debut + 20 * r AS jour
FROM v_cours c, v_periodes p, generate_series(1, 2) r WHERE p.n <= 3;
INSERT INTO evaluations (id, tenant_id, academic_year_id, class_subject_id, period_id, category_id, title, evaluation_date, max_score, status, created_by)
SELECT e.id, v.t, v.annee, e.cours, e.periode, k.id, 'Interrogation ' || e.r, e.jour, 20,
       CASE WHEN e.np < 3 THEN 'published' ELSE 'open' END, v.u FROM v_evaluations e, v_categories k, v;
INSERT INTO marks (id, tenant_id, evaluation_id, enrollment_id, score, status, entered_by)
SELECT gen_random_uuid(), v.t, e.id, s.inscription, 4 + (s.n * 7 + e.r * 3 + e.np) % 17,
       CASE WHEN e.np < 3 THEN 'published' ELSE 'draft' END, v.u
FROM v_evaluations e JOIN v_eleves s ON s.classe = e.classe, v
WHERE NOT (e.np = 3 AND e.r = 2 AND (s.n + e.r) % 17 = 0);
INSERT INTO subject_results (id, tenant_id, enrollment_id, class_subject_id, period_id, total, max_total, percentage,
                             coefficient, weighted_points, weighted_max)
SELECT gen_random_uuid(), v.t, s.inscription, c.id, p.id, x.total, 20, x.total * 5, 1 + c.n % 3, x.total * (1 + c.n % 3), 20 * (1 + c.n % 3)
FROM v_cours c JOIN v_eleves s ON s.classe = c.classe, v_periodes p, v,
     LATERAL (SELECT (6 + (s.n * 7 + c.n * 3 + p.n) % 14)::numeric AS total) x WHERE p.n <= 2;
CREATE TEMP TABLE v_modele AS SELECT gen_random_uuid() AS id;
INSERT INTO report_card_templates (id, tenant_id, name, created_by) SELECT m.id, v.t, 'Bulletin', v.u FROM v_modele m, v;
INSERT INTO decision_rules (id, tenant_id, academic_year_id, name, pass_percentage, decision_labels)
SELECT gen_random_uuid(), t, annee, 'Règle générale', 50, '{"passed": "Réussi", "failed": "Non réussi"}' FROM v;
INSERT INTO report_cards (id, tenant_id, number, enrollment_id, academic_year_id, class_id, period_id, report_card_type,
                          template_id, template_version, status, subject_count, general_total, general_max, general_percentage,
                          rank, class_size, snapshot, checksum, generated_by, published_at)
SELECT gen_random_uuid(), v.t, 'VOL-' || p.n || '-' || s.n, s.inscription, v.annee, s.classe, p.id, 'periodic', m.id, 1,
       CASE WHEN p.n = 1 OR s.nc % 3 <> 0 THEN 'published' WHEN s.nc % 2 = 0 THEN 'reviewed' ELSE 'generated' END,
       10, 40 + s.n % 55, 100, 40 + s.n % 55, 1 + s.n % 25, 25,
       jsonb_build_object('lignes', repeat('x', 6000)), 'x', v.u, now()
FROM v_eleves s, v_periodes p, v_modele m, v WHERE p.n <= 2;

-- Finances : quatre factures par élève, 20 000 paiements affectés.
CREATE TEMP TABLE v_taux AS SELECT gen_random_uuid() AS id;
INSERT INTO exchange_rates (id, tenant_id, from_currency, to_currency, rate, effective_at, source, status, entered_by, validated_by, validated_at)
SELECT x.id, v.t, 'USD', 'CDF', 2800, now() - interval '300 days', 'Banque centrale', 'locked', v.u, v.u, now() FROM v_taux x, v;
INSERT INTO exchange_rates (id, tenant_id, from_currency, to_currency, rate, effective_at, source, entered_by)
SELECT gen_random_uuid(), t, 'USD', 'CDF', 2850, now(), 'Banque centrale', u FROM v;
CREATE TEMP TABLE v_modes AS
SELECT gen_random_uuid() AS id, code, nom, genre, n FROM (VALUES ('ESP', 'Espèces', 'cash', 0), ('MPESA', 'M-Pesa', 'mobile_money', 1),
       ('VIR', 'Virement', 'transfer', 2)) x(code, nom, genre, n);
INSERT INTO payment_methods (id, tenant_id, code, name, kind) SELECT m.id, v.t, m.code, m.nom, m.genre FROM v_modes m, v;
CREATE TEMP TABLE v_factures AS
SELECT gen_random_uuid() AS id, e.eleve, e.inscription, e.n, r,
       CASE WHEN r = 4 THEN 'CDF' ELSE 'USD' END AS devise, CASE WHEN r = 4 THEN 280000 ELSE 10000 END::bigint AS total,
       CASE WHEN (e.n + r) % 6 = 0 THEN 2 WHEN (e.n + r) % 3 = 0 THEN 3 ELSE 4 END AS parts
FROM v_eleves e, generate_series(1, 4) r;
CREATE TEMP TABLE v_paiements AS
SELECT gen_random_uuid() AS id, f.id AS facture, f.eleve, f.n, f.r, p, f.devise, f.total / 4 AS montant,
       row_number() OVER (ORDER BY f.n, f.r, p) AS rang
FROM v_factures f, generate_series(1, 4) p WHERE p <= f.parts;
INSERT INTO invoices (id, tenant_id, academic_year_id, student_id, enrollment_id, number, issue_date, due_date, currency,
                      subtotal_minor, total_minor, paid_minor, status, issued_by, created_by)
SELECT f.id, v.t, v.annee, f.eleve, f.inscription, 'VOL-' || f.n || '-' || f.r, v.jour - 290 + f.r * 30, v.jour - 200 + f.r * 60, f.devise,
       f.total, f.total, f.total / 4 * f.parts, CASE WHEN f.parts = 4 THEN 'paid' ELSE 'partially_paid' END, v.u, v.u FROM v_factures f, v;
INSERT INTO invoice_installments (id, tenant_id, invoice_id, sequence, label, due_date, amount_minor, paid_minor)
SELECT gen_random_uuid(), v.t, f.id, s, 'Tranche ' || s, v.jour - 260 + f.r * 60 + (s - 1) * 60, f.total / 2,
       least(f.total / 2, greatest(0, f.total / 4 * f.parts - (s - 1) * f.total / 2)) FROM v_factures f, generate_series(1, 2) s, v;
INSERT INTO payments (id, tenant_id, academic_year_id, number, student_id, payer_name, amount_minor, currency, payment_method_id,
                      paid_at, exchange_rate_id, base_currency, base_amount_minor, cashier_user_id)
SELECT p.id, v.t, v.annee, 'VOL-' || p.rang, p.eleve, 'Parent ' || p.n, p.montant, p.devise, m.id,
       now() - make_interval(mins => ((p.rang * 7919) % 400000)::int), CASE WHEN p.devise = 'CDF' THEN x.id END, 'USD',
       CASE WHEN p.devise = 'CDF' THEN p.montant / 28 ELSE p.montant END, v.u
FROM v_paiements p JOIN v_modes m ON m.n = p.rang % 3, v_taux x, v;
INSERT INTO payment_allocations (id, tenant_id, payment_id, invoice_id, amount_payment_minor, amount_invoice_minor, amount_base_minor)
SELECT gen_random_uuid(), v.t, p.id, p.facture, p.montant, p.montant, CASE WHEN p.devise = 'CDF' THEN p.montant / 28 ELSE p.montant END
FROM v_paiements p, v;
CREATE TEMP TABLE v_rubriques AS SELECT gen_random_uuid() AS id, n FROM generate_series(1, 8) n;
INSERT INTO expense_categories (id, tenant_id, code, name) SELECT r.id, v.t, 'C' || r.n, 'Rubrique ' || r.n FROM v_rubriques r, v;
INSERT INTO expenses (id, tenant_id, academic_year_id, number, category_id, description, amount_minor, currency, exchange_rate_id,
                      base_amount_minor, expense_date, status, created_by, paid_at)
SELECT gen_random_uuid(), v.t, v.annee, 'VOL-' || k, r.id, 'Achat ' || k, CASE WHEN k % 3 = 0 THEN 140000 ELSE 4500 END,
       CASE WHEN k % 3 = 0 THEN 'CDF' ELSE 'USD' END, CASE WHEN k % 3 = 0 THEN x.id END, CASE WHEN k % 3 = 0 THEN 5000 ELSE 4500 END,
       v.jour - k % 300, CASE WHEN k % 200 = 0 THEN 'submitted' ELSE 'paid' END, v.u,
       CASE WHEN k % 200 <> 0 THEN now() - make_interval(days => k % 300) END
FROM generate_series(1, 2000) k JOIN v_rubriques r ON r.n = 1 + k % 8, v_taux x, v;

-- Dix cycles de paie versés.
CREATE TEMP TABLE v_cyclespaie AS SELECT gen_random_uuid() AS id, n FROM generate_series(1, 10) n;
INSERT INTO payroll_runs (id, tenant_id, period_label, period_start, period_end, base_currency, exchange_rate_id, status, created_by)
SELECT c.id, v.t, 'Paie ' || c.n, v.jour - c.n * 30, v.jour - (c.n - 1) * 30 - 1, 'USD', x.id, CASE WHEN c.n = 1 THEN 'calculated' ELSE 'paid' END, v.u
FROM v_cyclespaie c, v_taux x, v;
INSERT INTO payroll_items (id, tenant_id, payroll_run_id, employee_id, contract_id, currency, base_salary_minor, gross_minor,
                           deductions_minor, net_minor, base_net_minor)
SELECT gen_random_uuid(), v.t, c.id, e.employe, e.contrat, s.devise, s.brut, s.brut, s.brut / 10, s.brut - s.brut / 10,
       CASE WHEN s.devise = 'CDF' THEN (s.brut - s.brut / 10) / 28 ELSE s.brut - s.brut / 10 END
FROM v_cyclespaie c, v_employes e, v, LATERAL (SELECT CASE WHEN e.n % 4 = 0 THEN 'CDF' ELSE 'USD' END AS devise,
                                                      CASE WHEN e.n % 4 = 0 THEN 600000 ELSE 25000 END::bigint AS brut) s;

SET session_replication_role = origin;
ANALYZE;
