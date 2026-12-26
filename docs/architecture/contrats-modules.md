# Contrats des modules métier

| Élément | Valeur |
|---|---|
| Statut | Applicable — 2026-12-24 |
| Portée | Répartition des modules, conventions d'API, formes JSON partagées par le web, Android et iOS |
| Fait foi pour | Les chemins, noms de champs, permissions et codes ci-dessous. Un module peut ajouter des champs, jamais en renommer |
| Schéma | `backend/migrations/0020` à `0028` : toutes les tables existent déjà |

## 1. Principes

1. Un crate par module (`backend/crates/module-*`), qui ne dépend que de `socle`, `kernel`, `edition` et `tenant-db`. Exceptions : `module-sync` appelle l'évaluation et les présences ; `module-reporting` le stockage de `module-document` ; `module-cash`, `module-attendance` et `module-payroll` sa règle de lecture (`module_document::acces::est_lisible`), pour qu'une pièce citée soit une pièce lisible.
2. Un module écrit uniquement dans ses tables (§ 3) et peut **lire** celles des autres par SQL, dans la transaction cloisonnée.
3. Toute requête passe par `Acteur` → `ouvrir(&etat, "permission")` → `Operation`. Pas d'accès direct au pool.
4. **La permission ne suffit pas.** Un parent détient `student.read` : toute lecture ou écriture de données d'élèves filtre avec `op.perimetre("permission")` (`socle::perimetre`). Hors périmètre, on répond `404`, jamais `403`.
5. Toute écriture sensible est auditée (`op.auditer`) avec une action déclarée dans `socle::audit_modules`, dans la même transaction.
6. Les règles et montants inconnus ne sont jamais inventés : ils se configurent (taux, seuils, cotisations, décisions).

## 2. Conventions d'API

| Sujet | Règle |
|---|---|
| Préfixe | `/api/v1`, JSON `snake_case`, session `Authorization: Bearer` |
| Dates | `YYYY-MM-DD` ; horodatages RFC 3339 UTC ; heures `HH:MM` |
| Montants | entier en unité mineure + devise : `{"amount_minor": 125000, "currency": "CDF"}`. Exposants : USD 2 (centimes), **CDF 0** (francs entiers) |
| Décimaux | notes, coefficients, pourcentages, taux : **chaînes** (`"16.50"`). En entrée, chaîne ou nombre |
| Liste paginée | `?page=1&page_size=25` (100 au plus) → `{"items": [], "page": 1, "page_size": 25, "total": 0}` |
| Liste autrefois complète | même enveloppe, mais **cent** éléments sans `page_size` au lieu de vingt-cinq, car des téléphones déjà installés la lisent sans page : `/users`, `/invitations`, `/platform/tenants`, `/platform/subscriptions/unsubscribed`, `/staff/accounts`, `/staff/assignments/homeroom`, `/staff/assignments/courses`, `/finance/payments/credits`, `/assessment/courses`, `/payroll/variables`. Côté serveur : `Query<PaginationLarge>` |
| Recherche | `q=` : chaque mot doit s'y trouver, dans n'importe quel ordre, sans casse ni accents (`mots_recherche` et `contient_les_mots!` pour une liste d'école ; `persons.search_name` indexé pour les élèves) |
| Liste courte | `{"items": []}` (référentiels, moins de 200 lignes) |
| Création | `201` + ressource complète ; modification : `200` + ressource complète |
| Concurrence | les ressources modifiables portent `version` ; `PUT` le renvoie, sinon `409 VERSION_CONFLICT` |
| Idempotence | en-tête `Idempotency-Key` obligatoire : factures, paiements, remboursements, dépenses payées, paie (`Operation::reprendre` / `memoriser`) |
| Identité confirmée | en-tête `X-Step-Up-Token`, émis pour cinq minutes par `POST /auth/step-up` (mot de passe, code à usage unique ou code de secours), obligatoire pour chacun : approuver et verser une paie, verser une fiche restée due, signaler un virement revenu, noter le remboursement d'une avance, approuver l'annulation d'une paie, annuler un paiement, une facture ou une dépense payée, établir un avoir, approuver et verser un remboursement, préparer un gros export, ouvrir l'école au support, attribuer un rôle sensible, inviter avec un rôle sensible, modifier ou réactiver un rôle personnalisé sensible, ajouter un second facteur depuis une session ouverte ; sinon `401 STEP_UP_REQUIRED`. Un code ne confirme une identité qu'après une connexion qui l'a demandé ; avant, `409 MFA_FIRST_LOGIN_REQUIRED`, et c'est le mot de passe qui confirme |
| Débit | `429 TOO_MANY_REQUESTS` avec `Retry-After`. Avec une session ou un lien signé, on compte la personne et son école ; sinon, l'adresse. Trente secrets faux par minute et par adresse (mot de passe, second facteur, jeton de réinitialisation ou d'invitation) ferment ces quatre routes à l'adresse jusqu'à la fin de la minute |
| Donnée commune | une donnée commune à l'école ne s'écrit qu'avec un rôle qui vaut pour toute l'école, sinon `403 FORBIDDEN` : structure, campus, calendrier, catégories, barèmes, appréciations et règles de décision, modèle de bulletin, catégories d'élèves, niveaux d'enseignement, accès support |
| Erreurs | `{"code","message","details":["champ : message"],"request_id","trace_id","data"?}` |
| Statuts | `400` JSON illisible, `401` session, ou lien de téléchargement périmé (`DOWNLOAD_LINK_EXPIRED` : en redemander un, sans fermer la session), `403` permission, `404` absent ou hors périmètre, `409` conflit, `422` saisie ou règle métier, `429` débit |
| Tri | alphabétique par nom, post-nom, prénom (`persons.search_name`) sauf mention contraire |
| Année | `?year_id=` facultatif ; par défaut l'année active ; aucune année active → `409 NO_ACTIVE_YEAR` |

Listes rendues entières, et ce qui les borne :

- **Référentiel de l'école ou de la plateforme** : rôles, droits, niveaux, structure, classes, matières, offres de cours, années, campus, numérotation, catégories, barèmes, appréciations, règles de décision, modes de paiement, caisses et caissiers possibles, sessions de caisse ouvertes, frais, rubriques de paie, fonctions, types de contrat, salles, créneaux, cibles d'annonce, offres d'abonnement, modules. Les vues d'ensemble (présences du jour, affectations, emploi du temps) et les rapports à l'écran donnent une ligne par classe, mois ou catégorie.
- **Une classe** : élèves et matières de la classe, notes d'une évaluation, résultats, bulletins et leurs contrôles, emploi du temps.
- **Une personne ou un dossier** : sessions, rôles, enfants, présences d'un élève, frais d'une inscription, fiches de paie, contrats, charge, versions d'un frais, détail d'un cycle de paie.
- **Plafond annoncé** : cinquante derniers exports de l'appelant (`GET /reports/exports`), vingt-cinq dernières opérations du diagnostic de support. Deux réponses le portent dans `limit`, et l'écran le dit quand il est atteint : cinquante derniers taux de la plateforme (`GET /platform/invoices/exchange-rates`), cent dernières demandes du support (`GET /subscriptions/support`). `GET /audit/events` et `GET /sync/pull` ont leur propre pagination.

Formes partagées :

```jsonc
// PersonRef                                   // ClassRef
{"id": "…", "last_name": "Kabila",             {"id": "…", "display_name": "1re Électronique A"}
 "middle_name": null, "first_name": "Aline",   // StudentRef = PersonRef de l'élève + matricule
 "display_name": "Kabila Aline"}               {"id": "<student_id>", "matricule": "ELV-2026-00001", "display_name": "Kabila Aline"}
// Actor (auteur d'une écriture)
{"user_id": "…", "label": "Grâce Kalala"}      // via libelles_comptes(uuid[])
```

`display_name` = « Nom Post-nom Prénom ».

## 3. Répartition

| Crate | Tables écrites | Préfixes d'API |
|---|---|---|
| `module-tenant` | schools, school_images, campuses, academic_years, academic_periods, numbering_rules | `/school`, `/academics/years`, `/academics/periods` |
| `module-academic` | cycles, grades, sections, grade_sections, classes, subjects, subject_offerings, class_subjects | `/academics/{structure,cycles,grades,sections,classes,subjects,offerings}` |
| `module-people` | persons, students, student_categories, student_medical_info, guardians, guardian_students, enrollments, enrollment_class_history | `/students`, `/guardians`, `/enrollments` |
| `module-staff` | persons (personnel), employees, teachers, contract_types, contracts, salary_revisions, homeroom_assignments, teaching_assignments | `/staff` |
| `module-timetable` | rooms, time_slots, timetables, timetable_entries | `/timetable` |
| `module-attendance` | attendance_sessions, attendance_records, absence_justifications | `/attendance` |
| `module-assessment` | evaluation_categories, assessment_schemes, category_weights, appreciation_scales, decision_rules, evaluations, marks, mark_revisions, subject_results | `/assessment` |
| `module-reportcard` | report_card_templates, report_cards | `/report-cards` |
| `module-finance` | exchange_rates, fees, fee_versions, fee_applicabilities, fee_installments, discounts, invoices, invoice_lines, invoice_installments, credit_notes, payment_plans, payment_plan_installments | `/finance/{exchange-rates,fees,discounts,invoices,credit-notes,balances}` |
| `module-cash` | payment_methods, cash_registers, cash_register_cashiers, cash_sessions, payments, payment_allocations, student_credits, receipts, refunds, expense_categories, expenses | `/finance/{payment-methods,cash-registers,cash-sessions,payments,receipts,refunds,expenses,expense-categories}` |
| `module-payroll` | salary_components, contract_salary_components, employee_advances, employee_advance_repayments, payroll_* , payslips, payslip_payments | `/payroll` |
| `module-document` | documents | `/documents` |
| `module-notification` | notifications (lecture), notification_preferences, device_tokens, push_deliveries, outbox | `/notifications` |
| `module-reporting` | export_jobs | `/reports` |
| `module-platform` | tables SaaS (migration 0029) | `/platform/{plans,subscriptions,invoices,support}`, `/subscriptions` |
| `module-family` | aucune | `/family` |
| `module-sync` | aucune (via attendance et assessment) | `/sync` |
| `edition` | — | mise en page PDF partagée |

Migrations supplémentaires : numéros réservés `0029` platform, `0030` tenant, `0031` politique du propriétaire des tables, `0032` people, `0033` staff, `0034` timetable, `0035` attendance/sync, `0036` assessment, `0037` reportcard, `0038` finance, `0039` cash, `0040` payroll, `0041` document, `0042` notification, `0043` reporting, `0044` family, `0045` échéances signalées et appareils connus, `0046` éligibilité au repêchage, `0047` avoirs, `0048` frais d'une classe, versions d'un frais, échéance par ligne, `0049` pièces d'un paiement et d'une remise, `0050` logo et signature de l'école, `0051` emploi du temps d'une période, `0052` absences et heures de la paie, `0053` exports en arrière-plan, `0054` second facteur obligatoire, `0055` invitation qui prouve l'adresse, `0056` caissiers d'une caisse, `0058` mesures d'exploitation, `0059` versements par fiche de paie, `0060` cycle de paie inverse, `0061` échéanciers accordés, `0062` téléphones inscrits aux notifications. Ne jamais modifier une migration existante.

## 4. Endpoints

`P :` permission exigée. Les lectures de listes acceptent `?q=` (recherche sans accents) quand elles portent des personnes.

### 4.1 École et calendrier — `module-tenant`
- `GET|PUT /school` (P : `tenant.settings.read` | `.update`) → `{id, name, legal_name, school_code, approval_number, education_province, district, commune, address, phone, email, motto, base_currency, version}`. `GET` avant création : `200` avec `id: null` et le nom du tenant. S'y ajoutent `logo: {id, width, height} | null` et `signature: {id, signatory_name, signatory_title} | null`.
- `PUT /school/images/{logo|signature}` (P : `tenant.settings.update`, portée établissement) `{content_base64, signatory_name?, signatory_title?}` → `200` + l'école. PNG ou JPEG reconnus par leurs octets, 512 Ko et 2 000 px de côté au plus ; un JPEG est enregistré sans ses métadonnées (lieu, appareil), et refusé s'il est sans perte, arithmétique ou sur 12 bits. Signature : nom et fonction obligatoires ; `content_base64` absent = l'image en place est gardée. Refus : `422 VALIDATION_ERROR`, `409 SCHOOL_IDENTITY_MISSING` tant que l'identité n'a pas été enregistrée.
- `GET /school/images/logo` (toute session de l'école), `GET /school/images/signature` (P : `tenant.settings.read`) → le fichier, avec `ETag` (`If-None-Match` → `304`) ; `204` si l'école n'en a pas. `DELETE …` (P : `tenant.settings.update`) → `204`.
- `GET /school/setup` → `{steps: [{code, label, done, count, href}], completed}` : avancement réel de la configuration (identité, année, périodes, structure, matières, classes, barèmes, frais, utilisateurs).
- `GET|POST /school/campuses`, `PUT /school/campuses/{id}`.
- `GET|PUT /school/numbering` → `{items: [{document_type, prefix, padding, per_year, example, last_number}]}`.
- `GET|POST /academics/years`, `GET|PUT /academics/years/{id}`, `POST …/{id}/activate|close|reopen` (P : lecture `academic.class.read`, écriture `academic.year.manage`) → `{id, name, start_date, end_date, status, version, periods: [Period]}`.
- `POST /academics/years/{id}/periods`, `PUT|DELETE /academics/periods/{id}`, `POST /academics/periods/{id}/status` `{status}` → `Period = {id, academic_year_id, parent_period_id, name, sequence, period_type, start_date, end_date, status, grading_open_at, grading_close_at, version}`.

### 4.2 Structure pédagogique — `module-academic`
Lecture P : `academic.class.read` ; écriture `academic.structure.manage`, `academic.class.manage`, `academic.subject.manage`.
- `GET /academics/structure` → `{levels: [{id, code, name, cycles: [{id, code, name, sequence, active, version, grades: [{id, code, name, sequence, requires_section, active, version, section_ids: []}]}], sections: [{id, code, name, sequence, active, version}]}]}`.
- `POST /academics/structure/initialize` `{levels: ["primaire"]}` : propose cycles et grades usuels, sans écraser l'existant.
- `POST /academics/cycles|grades|sections`, `PUT …/{id}`.
- `GET /academics/classes?year_id=&grade_id=&q=` → `{items: [Class]}` ; `Class = {id, display_name, academic_year_id, grade: {id, name}, section: {id, name}|null, campus: {id, name}|null, parallel_code, capacity, status, student_count, homeroom_teacher: {id, display_name}|null, version}` ; filtrée par périmètre.
- `POST /academics/classes`, `GET|PUT /academics/classes/{id}`, `POST …/{id}/archive`.
- `GET /academics/classes/{id}/students` → `{items: [{enrollment_id, student: StudentRef, gender, birth_date, enrollment_date}]}`.
- `GET|POST /academics/classes/{id}/subjects`, `PUT /academics/class-subjects/{id}`, `POST …/{id}/deactivate` → `ClassSubject = {id, class_id, subject: {id, code, name}, is_optional, coefficient, coefficient_override, weekly_hours, active, teacher: {id, display_name}|null, version}` (`coefficient` = coefficient effectif).
- `GET|POST /academics/subjects`, `PUT …/{id}` ; `GET /academics/offerings?year_id=&grade_id=&section_id=`, `PUT /academics/offerings` (remplace l'offre d'un grade et d'une section).

### 4.3 Élèves, familles, inscriptions — `module-people`
- `GET /students?q=&class_id=&status=` (P : `student.read` + périmètre) → liste paginée de `{…StudentRef, gender, birth_date, status, class: ClassRef|null, category}`.
- `POST /students` (P : `student.create`) crée élève, tuteurs et, si `class_id`, l'inscription, en une transaction. `GET|PUT /students/{id}`, `POST …/archive|restore`.
- `GET /students/{id}` → identité, `enrollments`, `guardians: [{link_id, guardian_id, person: PersonRef, phone, email, relationship_type, is_primary, is_legal, verified, account_email}]`, `current_enrollment`.
- `GET|PUT /students/{id}/medical` (P : `student.medical.read`, écriture + `student.update`) : chaque lecture est auditée.
- `GET /guardians?q=`, `PUT /guardians/{id}`, `POST /students/{id}/guardians`, `PUT|DELETE /guardians/links/{link_id}`, `POST …/verify`, `POST /guardians/{id}/account` `{email}` (invitation PARENT ou rattachement). Rattacher un tuteur existant (`guardian_id`, ici ou à la création d'un élève) : `404 NOT_FOUND` s'il n'a aucun enfant dans les classes de l'acteur ; un rôle d'école entière rattache tout tuteur actif.
- `GET /enrollments?class_id=&status=`, `POST /enrollments`, `POST /enrollments/{id}/change-class|transfer|withdraw|complete`.
- `GET|POST /students/categories`.

### 4.4 Personnel — `module-staff`
P : `employee.*`, `teacher.*`, `contract.*`, `salary.*`, `assignment.manage`.
- `/staff/employees` (liste paginée, fiche, création, modification, `…/{id}/status`), `/staff/teachers` (`GET ?q=`, création depuis un employé ou une personne, `PUT`), `/staff/teachers/{id}/workload`.
- `/staff/contract-types`, `/staff/employees/{id}/contracts`, `/staff/contracts/{id}` + `/activate|end`, `/staff/contracts/{id}/salary-revisions`. **Les montants de salaire n'apparaissent qu'avec `salary.read`.**
- Affectations : `POST /staff/assignments/homeroom` `{class_id, teacher_id, start_date}`, `POST /staff/assignments/courses` (idem avec `class_subject_id`), `POST …/{id}/end`.
- `GET /staff/assignments/homeroom|courses?year_id=&class_id=&teacher_id=&class_subject_id=&status=&page=&page_size=` → `{year, items, page, page_size, total}`. Le total ne compte que les classes du périmètre.
- `GET /staff/accounts?q=&available=&page=&page_size=` → page de comptes actifs, les libres d'abord. `q` cherche dans l'adresse et le nom de la personne rattachée.

### 4.5 Emploi du temps — `module-timetable`
- `/timetable/rooms`, `/timetable/slots` (écriture `academic.timetable_slot.manage`).
- Un emploi du temps vaut pour toute l'année (`period: null`) ou pour une période de l'année de la classe (`period: {id, name, start_date, end_date}`). Une période sans le sien suit celui de son semestre, à défaut celui de l'année. La règle est dans la fonction SQL `emplois_en_vigueur(tenant, jour)` : tout module qui lit l'emploi du temps d'un jour passe par elle.
- `GET /timetable/classes/{id}?status=published|draft&period_id=<uuid>|year&revision=` → `{slots: [Slot], entries: [{id, slot_id, day_of_week, start_time, end_time, subject: {id, name}, class: ClassRef, teacher: {id, display_name}, room: {id, name}|null}], period, status, published_at}`. Sans `period_id` : celui en vigueur aujourd'hui, ou, avec `status=draft`, le brouillon de l'année. Pour qui élabore, s'ajoute `grids: [{period, parent_id, closed, published, draft, in_force, follows: "parent"|"year"|null}]` : l'année, puis chaque période.
- `GET /timetable/teachers/{id}`, `GET /timetable/rooms/{id}/week`, `GET /timetable/me`, `GET /family/children/{id}/timetable` : ce qui est en vigueur aujourd'hui, même forme.
- `PUT /timetable/classes/{id}/entries` `{slot_id, class_subject_id, room_id, period_id?}` ; `POST …/draft` `{period_id}` ouvre le brouillon d'une période avec les cours qu'elle suit déjà (`201`) ; `DELETE …/draft?period_id=` ; `GET …/options?slot_id=&period_id=` ; `GET …/review?period_id=` (`followed` : la version suivie jusque-là, quand la période n'a pas encore la sienne) ; `POST …/publish?version=&period_id=` (P : `timetable.publish`) ; `DELETE /timetable/entries/{id}`. `period_id` absent : toute l'année.
- `GET …/history` : chaque version porte `period: {id, name}|null` ; la révision est numérotée par classe. `GET /timetable/overview` : `published` et `draft` portent `period_name`.
- Erreurs : `409 TIMETABLE_CONFLICT` avec `data.conflicts` (`with.period` cite la période de l'autre classe), `409 PERIOD_CLOSED`, `409 DRAFT_EXISTS`, `409 TIMETABLE_EXISTS` (copie vers une période qui a déjà le sien), `422 NOTHING_TO_COPY`, `404` pour une période d'une autre année.

### 4.6 Présences — `module-attendance`
P : `attendance.read|create|update|justify` + périmètre.
- `GET /attendance/today?date=` → `{date, classes: [{class: ClassRef, student_count, session: {id, status, present, absent, late, submitted_at}|null}]}` : point d'entrée de l'enseignant.
- `POST /attendance/sessions` `{class_id, date, session_type, half_day?, slot_id?}` → crée ou renvoie la feuille.
- `GET /attendance/sessions/{id}` → `{id, class: ClassRef, date, session_type, status, version, records: [{enrollment_id, student: StudentRef, status|null, minutes_late, note, version}]}`.
- `PUT /attendance/sessions/{id}/records` `{records: [{enrollment_id, status, minutes_late?, note?, version?}]}`, `POST …/submit`, `POST …/lock` (P : `attendance.update`), `GET /attendance/sessions?class_id=&from=&to=`.
- `GET /attendance/students/{student_id}/history?from=&to=` → `{summary: {present, absent, justified, late, rate}, records: [{date, session_type, status, minutes_late, note}]}`.
- `GET|POST /attendance/justifications`, `POST …/{id}/review` `{status, note}`. `document_id` d'un justificatif : lisible par celui qui le dépose, sinon `422`, champ `document_id`.

### 4.7 Évaluations et notes — `module-assessment`
P : `exam.*` (évaluations), `grade.*` (notes) + périmètre (`cours`). Configuration : `tenant.settings.update`.
- `/assessment/categories`, `/assessment/schemes`, `/assessment/appreciations`, `/assessment/decision-rules`.
- Repêchage d'un barème : `remedial_enabled`, `remedial_rule` (`best` | `replace`) et `remedial_max_percentage` (`"50.00"` ou `null`). Un élève n'est éligible dans un cours que si son pourcentage, avant repêchage, est **inférieur** à ce seuil, ou s'il n'a pas de note d'examen ; sinon sa note de repêchage ne compte pas et la colonne n'apparaît ni dans ses résultats ni sur son bulletin. `null` (par défaut) : toute note de repêchage compte. En écriture, champ absent = inchangé, `null` = sans seuil ; `422` hors de ]0 ; 100]. Le seuil se fige avec la première note de repêchage publiée (`409 SCHEME_LOCKED`) et chaque changement figure au journal d'audit (`grading.scheme_saved`, avant et après).
- `GET /assessment/courses?year_id=&class_id=&can_create=&q=&page=&page_size=` → page de cours accessibles à l'acteur, par classe puis matière. `can_create=true` : seulement ceux où il peut créer une évaluation. `q` cherche dans la matière et la classe.
  - Un cours : `{items: [{class_subject_id, class: ClassRef, subject: {id, name}, coefficient, teacher}]}`.
- `GET /assessment/evaluations?class_subject_id=&period_id=`, `POST`, `GET|PUT|DELETE …/{id}`, `POST …/{id}/publish` (P : `grade.publish`) → `Evaluation = {id, title, class_subject_id, class: ClassRef, subject: {id, name}, period: {id, name, status}, category: {id, name, kind}, evaluation_date, max_score, weight, status, entered_count, student_count, version}`.
- `GET /assessment/evaluations/{id}/marks` → `{evaluation: Evaluation, editable, marks: [{enrollment_id, student: StudentRef, mark_id|null, score|null, is_absent, comment, status, version|null}]}`.
- `PUT …/{id}/marks` `{marks: [{enrollment_id, score|null, is_absent, comment?, version?}]}` ; une note publiée se corrige par `POST /assessment/marks/{mark_id}/correct` `{score, is_absent, reason, version}` ; `GET /assessment/marks/{id}/history`.
- `POST /assessment/results/compute` `{class_id, period_id}`, `GET /assessment/results?class_id=&period_id=` → matrice élèves × cours, moyenne pondérée, rang, notes manquantes.
- Codes : `GRADE_PERIOD_LOCKED`, `MARK_OUT_OF_RANGE`, `MARK_ALREADY_PUBLISHED`, `VERSION_CONFLICT`.

### 4.8 Bulletins — `module-reportcard`
P : `reportcard.*` + périmètre. `GET /report-cards?class_id=&period_id=`, `GET /report-cards/checks?class_id=&period_id=` (contrôles bloquants et avertissements), `POST /report-cards/generate`, `GET /report-cards/{id}` (snapshot), `GET /report-cards/{id}/pdf`, `PUT /report-cards/{id}/appraisal` `{conduct, application}`, `POST /report-cards/review|publish` `{ids: []}`, `POST /report-cards/{id}/amend` `{reason}`, `GET|PUT /report-cards/template`, `GET /report-cards/annual?class_id=`.
Ouvrir un bulletin (`GET /report-cards/{id}`) écrit `reportcard.viewed` au journal d'audit, le télécharger `reportcard.downloaded` : les écrans ne relisent pas le détail en boucle.
`GET /report-cards` demande un élève, ou une classe avec une période ou `type=annual` (`422` sinon). Ni elle ni `GET /report-cards/pdf` ne s'arrêtent en route : une classe et une période donnent un bulletin par élève.

### 4.9 Finances — `module-finance` et `module-cash`
- Taux : `GET|POST /finance/exchange-rates`, `POST …/{id}/validate`, `GET …/current?from=USD&to=CDF` (P : `exchange_rate.manage`, lecture `fee.read`).
- Frais : `GET|POST /finance/fees`, `PUT …/{id}` (avec `version`), `POST …/{id}/archive`, `GET …/{id}/versions`.
  - `applicabilities`, en lecture : `[{class: ClassRef|null, grade, section, student_category, campus}]` ; en écriture : `[{class_id?, grade_id?, section_id?, student_category_id?, campus_id?}]`, une classe par ligne. Un élève est concerné dès qu'une ligne correspond à **tous** ses critères renseignés ; sans ligne, le frais vaut pour toute l'école. La classe appartient à l'année du frais, sinon `422 VALIDATION_ERROR`.
  - `used_by_invoices` : factures non annulées qui portent ce frais, brouillons compris ; absent pour une famille.
  - `GET …/{id}/versions` (P : `fee.read`) → `{items: [{version, content, changed_by: Actor, changed_at}]}`, du plus récent au plus ancien. `content` est le frais tel qu'il était avant la modification. `404` pour une famille et pour une autre école.
- Remises : `GET|POST /finance/discounts`, `POST …/{id}/approve|reject` `{note?}`. `note` (500 caractères au plus) est le mot écrit à la famille, rendu dans `decision_note`. Avec `student_id` et sans `year_id`, la liste couvre toutes les années de l'élève ; `year: {id, name}` dit laquelle. Une famille ne reçoit que les remises décidées, sans qui les a demandées ni décidées ; pour elle, `applied` et `remaining_minor` ne comptent que les factures émises.
- Factures : `GET /finance/invoices?student_id=&class_id=&status=&overdue=true`, `POST /finance/invoices` (Idempotency-Key), `POST …/batch` (classe ou grade), `POST …/{id}/issue|void`, `GET …/{id}`, `GET …/{id}/pdf` → `Invoice = {id, number, student: StudentRef, class: ClassRef, issue_date, due_date, currency, subtotal_minor, discount_minor, total_minor, paid_minor, credited_minor, balance_minor, status, overdue, lines: [...], installments: [...], version}`. Chaque ligne porte `due_date` : dernière échéance du frais, jamais avant l'émission ni après l'échéance de la facture. `installments[].paid_minor` compte ce qui est couvert, par un paiement ou par un avoir.
  - Émettre (`…/issue`, ou `issue: true` à la création et en lot) demande `invoice.update` pour la classe de chaque facture. Hors de cette portée : `403 FORBIDDEN`, et rien n'est créé.
  - `payments[]` d'une facture et les encaissements de `balances/overview` suivent la portée de `payment.read`, pas celle de `invoice.read`.
  - `…/rebill` : une facture qu'un avoir a entièrement soldée ne compte plus comme « déjà facturée ». Une facture refaite puis soldée à son tour se refait encore.
- Avoirs : `POST /finance/invoices/{id}/credit-notes` (P : `invoice.void` ; `Idempotency-Key` et `X-Step-Up-Token`) `{amount_minor, reason, version}` → `201` + `Invoice`. Refus : `409 INVOICE_NOT_ISSUED`, `409 VERSION_CONFLICT`, `422 CREDIT_NOTE_EXCEEDS_INVOICE` (`data: {creditable_minor, currency}`), `409 PAYMENT_HAS_PENDING_REFUND`, `401 STEP_UP_REQUIRED`. `GET /finance/credit-notes/{id}/pdf` : même droit et même périmètre que la facture. `POST …/{id}/void` refuse une facture qui a un avoir : `409 INVOICE_HAS_CREDIT_NOTES`.
  - `payments[]` ne liste que ce qui règle encore la facture, et les paiements réellement annulés (`reversed_at`). L'avoir imprimé annonce le crédit dans la devise payée.
  - Le détail d'une facture gagne `credit_notes: [{id, number, amount_minor, released_minor, reason, issued_at, issued_by}]` ; `issued_by` est absent pour une famille. `released_minor` est la part déjà payée, rendue en crédit de l'élève.
  - `POST /finance/invoices/{id}/rebill` (P : `invoice.create` ; `Idempotency-Key`, sans corps) refait en brouillon une facture entièrement soldée par avoir : mêmes frais, au tarif du jour, remises comprises. Refus : `409 INVOICE_NOT_CREDITED`, `409 ALREADY_INVOICED`. La facturation ordinaire ne réclame jamais d'elle-même des frais soldés par avoir.
  - Partout, `invoiced_minor − credited_minor − paid_minor = balance_minor`. Une facture `paid` dont les avoirs couvrent tout le total se lit « Soldée par avoir ».
  - Un paiement peut porter plusieurs crédits (un trop-perçu, et un par avoir). `payment.credit`, `GET /finance/payments/credits` et le guichet en montrent **un seul par paiement**, somme de ses crédits.
- `GET /finance/payments/credits?student_id=&page=&page_size=` → page, du plus ancien au plus récent. Elle n'est plus coupée à 200.
- Échéancier d'une facture : `POST /finance/invoices/{id}/payment-plan` (P : `fee.manage`, périmètre de l'élève ; `Idempotency-Key`) `{reason, installments: [{due_date, amount_minor}], version}` → `201` + `Invoice`. 2 à 24 dates croissantes, la première pas avant aujourd'hui, au plus tard dans trois ans ; la somme égale exactement `balance_minor`. Un nouvel échéancier remplace celui en vigueur. `DELETE …/payment-plan` `{reason, version}` → `200` + `Invoice`, qui retrouve les échéances des frais.
  - Refus : `422 PAYMENT_PLAN_AMOUNT` (`data: {balance_minor, currency}`), `422 VALIDATION_ERROR`, `409 INVOICE_NOT_ISSUED`, `409 INVOICE_ALREADY_PAID`, `409 VERSION_CONFLICT`, `404` sans échéancier à retirer.
  - `Invoice.payment_plan: {amount_minor, reason, granted_at, granted_by} | null` dans le détail et dans la vue des familles ; `granted_by` est absent pour une famille. `installments`, `due_date`, `next_due_date` et `overdue` suivent les échéances en vigueur.
  - Contrat en base : la vue `echeances_en_vigueur` (`tenant_id, invoice_id, sequence, label, due_date, amount_minor, paid_minor`) est la seule source des échéances. Un module qui parle de retard ou de prochain paiement la lit, jamais `invoice_installments`.
  - Audit : `payment_plan.granted` et `payment_plan.removed`, avec les échéances avant et après, le motif et la facture. Déjà inscrites dans `audit_modules.rs`, sur le site et dans `docs/security/matrice-audit-actions-sensibles.md`.
- Soldes : `GET /finance/balances?class_id=&overdue=true`, `GET /finance/balances/students/{id}`.
- Caisse : `/finance/payment-methods`, `/finance/cash-registers`, `POST /finance/cash-sessions/open`, `GET …/current`, `POST …/{id}/close`.
  - Caissiers : une caisse porte `cashiers: [Actor]`, les seules personnes qui l'ouvrent ; `[]` = toute personne qui a `payment.create`. `can_open` dit si l'appelant peut l'ouvrir : il encaisse, et elle n'est pas réservée à d'autres. Il ne dit rien de l'état de la caisse (`active`, `open_session`).
  - `POST` et `PUT /finance/cash-registers…` acceptent `cashier_ids: [uuid]` : absent = inchangé, `[]` = toute personne qui encaisse. Un compte qui n'encaisse pas, suspendu ou d'une autre école : `422 VALIDATION_ERROR`, champ `cashier_ids`.
  - `GET /finance/cash-registers/cashiers` (P : `fee.manage`, tout l'établissement) → `{items: [Actor]}` : comptes actifs qui ont `payment.create`, rôle limité à une classe compris.
  - `POST /finance/cash-sessions/open` : `403 CASHIER_NOT_ALLOWED` si la caisse est réservée à d'autres. Retirer un caissier dont la session est ouverte est permis : il encaisse et clôture encore, puis n'en ouvre plus.
  - Audit `cash_register.saved` : `cashiers` y est la liste des identifiants de comptes, avant et après.
- Paiements : `POST /finance/payments` (Idempotency-Key) `{student_id, amount_minor, currency, payment_method_id, cash_register_id?, reference?, payer_name, exchange_rate_id?, allocations: [{invoice_id, amount_invoice_minor}]}` → paiement, reçu et affectations dans une transaction ; excédent → crédit. `GET /finance/payments`, `GET …/{id}`, `POST …/{id}/reverse`, `GET /finance/receipts/{id}` et `/pdf`.
- Remboursements : `/finance/refunds` + `/approve|reject|pay`. Dépenses : `/finance/expense-categories`, `/finance/expenses` + `/submit|approve|reject|pay` ; `document_id` lisible par celui qui le cite, sinon `404`.
- Contrats en base : `finance_utiliser_taux(tenant, taux)` puis `finance_recalculer_facture(tenant, facture)` dans la transaction du paiement ; cette fonction s'appelle aussi dans celle qui crée un avoir. Elle seule écrit `paid_minor` et `credited_minor`.
- Conversion : `USD→CDF` = `montant_usd × taux`, arrondi au plus proche à l'unité mineure de la devise cible, avec exposants 2 et 0 (`kernel::Devise`).

### 4.10 Paie — `module-payroll`
`/payroll/components`, `/payroll/contracts/{id}/components`, `/payroll/advances` + `/approve|cancel`, `/payroll/runs` + `/{id}/calculate|approve|pay|cancel|correct`, `/payroll/runs/{id}/items`, `/payroll/payslips/{id}` et `/pdf`, `GET /payroll/me/payslips`. Les totaux d'un cycle se lisent aussi avec `payroll.approve` (`totals_visible`), les montants de chacun avec `salary.read` seulement (`amounts_visible`). Aucune cotisation codée en dur (Q28) ; un cycle sans rubrique de retenue affiche un avertissement explicite.
- Absences et heures du mois (P : `payroll.create` pour les quatre routes, tout l'établissement) :
  - `GET /payroll/variables?month=2027-01&q=&run_id=&page=&page_size=` → `{items: [{id, employee: PersonRef + employee_number, month, kind: "absence" | "quantity", component: {id, name, unit_label} | null, quantity: "1.5", reason, locked, version}], page, page_size, total, summary: {absences, quantities, hours}, run: {id, status} | null}`. Aucun montant. Cent lignes sans `page_size`.
    - `q` cherche dans le nom et le matricule de l'employé.
    - `summary` compte tout le mois, quelles que soient la page et la recherche ; `hours` : celles des quantités dont l'unité est l'heure.
    - `run_id` : seulement ce que ce cycle reprend. Les employés qu'il écarte sortent des lignes, du total et du décompte.
  - `POST /payroll/variables` (Idempotency-Key) `{employee_id, month, kind, component_id?, quantity, reason?}` → `201`. `component_id` : rubrique `per_unit` active, exigée pour `quantity`, refusée pour `absence`. Une absence se compte en jours (demi-journée : `0.5`), deux décimales au plus.
  - `PUT /payroll/variables/{id}` `{quantity, reason?, version}` ; `DELETE …/{id}?version=` → `204`. L'employé, le mois et la rubrique ne changent pas.
  - `GET /payroll/employees?month=` ajoute qui est parti, mais avait un contrat ce mois-là.
  - Erreurs : `409 PAYROLL_VARIABLE_LOCKED`, `409 PAYROLL_VARIABLE_EXISTS`, `409 PAYROLL_RUN_STATUS`, `409 VERSION_CONFLICT`, `422 NO_ACTIVE_CONTRACT`, `422 PAYROLL_CURRENCY_MISMATCH`.
- Rubriques : `calculation_type` accepte `per_unit`, avec `default_amount_minor`, `currency` et `unit_label` obligatoires, jamais `mandatory`, jamais rattachée à un contrat (`422 PAYROLL_COMPONENT_PER_UNIT`).
- Cycles : `working_days` (chaîne, facultatif) à la création et dans le corps de `/calculate`, modifiable jusqu'à l'approbation. Constats : `WORKING_DAYS_REQUIRED` (bloquant) et `VARIABLE_WITHOUT_PAY` (avertissement). Une ligne modifiée après le calcul périme l'approbation (`409 PAYROLL_OUTDATED`).
- Lignes d'une paie et d'une fiche : `kind` accepte `absence` ; `quantity` donne les jours ou les unités payées. Une absence diminue `gross_minor` : elle n'est pas dans `deductions_minor`.
- **Versements** (P : `payroll.pay`, `Idempotency-Key`, `X-Step-Up-Token` ; ni l'auteur ni l'approbateur du cycle : `409 SEPARATION_OF_DUTIES`) :
  - `POST /payroll/runs/{id}/pay` accepte `failures: [{item_id, reason}]` : virements refusés. Ces fiches sont émises mais restent dues ; les autres sont versées. `item_id` est une ligne du cycle, avec un net non nul, une seule fois ; `reason` de 3 à 300 caractères.
  - `POST /payroll/payslips/{id}/payment` `{payment_method_id, reference, payment_date?, document_id?}` → `201` : verse une fiche restée due. Refus : `409 PAYSLIP_ALREADY_PAID`, `409 PAYSLIP_CANCELLED`, `409 PAYROLL_REVERSAL_PENDING`.
  - `POST /payroll/payslips/{id}/payment/fail` `{reason}` → `200` : la banque a renvoyé le virement ; la fiche redevient due, l'avance retenue est rétablie. Refus : `409 PAYSLIP_NOT_PAID`, `409 PAYSLIP_CANCELLED`, `422 PAYSLIP_NOTHING_TO_PAY`.
  - Réponse des deux : `{id, number, payment_status, payments: [{id, status: "paid" | "failed", payment_date, method, reference, document_id, recorded_at, failure_reason, failed_at}]}`, une ligne par tentative, la plus récente d'abord. C'est aussi `items[].payslip` de `GET /payroll/runs/{id}/items`, qui accepte `?payment_status=pending`.
  - `document_id` vaut `null` si l'appelant ne peut pas ouvrir la pièce : droit de lecture, ou pièce non disponible. `GET /payroll/payslips/{id}` le donne aussi, dans `payment.document_id`, à qui a `payroll.read` et `salary.read` ; jamais à l'employé qui lit sa propre fiche.
- `payment_status` d'une fiche : `paid`, `pending` (en attente de versement), `cancelled`. `GET /payroll/me/payslips` et `GET /payroll/payslips/{id}` le portent ; `payment_date` et `payment` sont `null` tant que rien n'est versé ; `cancelled_on` donne le jour d'une annulation. Le motif de la banque n'y figure jamais.
- `status` d'un cycle gagne `partially_paid` (versé, sauf des fiches restées dues) et `applied` (cycle inverse approuvé). Le cycle gagne `unpaid: [{currency, employee_count, net_minor}]` ; la liste des cycles, `unpaid_runs: [{id, period_label, employee_count}]`, quels que soient la page et le filtre.
- **Annulation** : `POST /payroll/runs/{id}/cancel` `{reason, version?}` annule aussitôt un brouillon ou un cycle calculé (`200`). Approuvé ou versé, même en partie, il crée un cycle inverse (`201`, P : `payroll.create` ou `payroll.approve`) : mêmes personnes, montants opposés, `reverses_run_id`, motif dans `correction_reason`, `status: "calculated"`. Il s'approuve par `POST …/{inverse}/approve`, aux mêmes règles qu'une paie, et se retire par `…/{inverse}/cancel`. Approuvé (`applied`), il passe l'original à `cancelled`.
  - Pendant la demande : ni versement, ni correctif de l'original (`409 PAYROLL_REVERSAL_PENDING`). Un correctif s'annule avant son original (`409 PAYROLL_HAS_CORRECTION`) ; un correctif dont le trop-perçu est déjà retenu ne s'annule plus (`409 PAYROLL_DEBT_STARTED`).
  - Le détail d'un cycle gagne `reversal` (l'annulation demandée ou approuvée), `reverses` (la paie qu'il annule) et `recovery: [{currency, employee_count, amount_minor, recovered_minor, repaid_minor, remaining_minor}]` : sommes à récupérer, ou qui le seront si la demande est approuvée.
- **Remboursement d'une avance ou d'un trop-perçu** : `POST /payroll/advances/{id}/repay` (P : `payroll.pay`, `Idempotency-Key`, `X-Step-Up-Token`) `{amount_minor, reference, repaid_on?}` → `201` + l'avance. Refus : `422 ADVANCE_REPAYMENT_TOO_HIGH` (`data: {repayable_minor, currency}`), `409 ADVANCE_NOT_DUE`, `409 SEPARATION_OF_DUTIES` (jamais la sienne). `GET /payroll/advances` accepte `?origin_run_id=` et rend `repayments` et `can_repay`.
- Montants d'une seule personne : `unpaid[].net_minor`, `recovery[].*_minor`, `payment.base_amount_minor` et `repayable_minor` valent `null` sans `salary.read`, même pour qui approuve la paie.
- Heures et absences d'une paie annulée : elles redeviennent libres et s'ajoutent à celles saisies depuis pour la même rubrique ; il n'y a qu'une ligne libre par rubrique et par mois.
- Correctif : constat bloquant `PAYSLIP_UNPAID` pour un employé dont le salaire du mois attend encore son versement.
- Accueil : action `payslips_to_pay`. Rapport de paie : états « Versement incomplet », « Annulé », « Annulation » ; les totaux excluent les salaires restés dus, et une paie annulée y compte avec son cycle inverse, pour zéro.

### 4.11 Documents, notifications, rapports, plateforme
- Documents : `POST /documents` → métadonnées + URL de téléversement signée ; `POST …/{id}/complete` ; `GET /documents?owner_type=&owner_id=&q=` ; `GET …/{id}/download` → `{url, expires_in}` ; `DELETE`. `owner_type` : `school`, `student`, `employee`, `contract`, `expense`, `justification`, `class`, `payment`, `discount`. `Document.owner` = `{type, id, label, year_id}`.
  - Pièces d'un paiement : lire avec `document.read` et `payment.read`, joindre avec `document.upload` et `payment.create`. D'une remise : lire avec `document.read` et `invoice.read`, joindre avec `document.upload` et `fee.manage`. Le droit d'agir ouvre aussi les pièces restreintes. Chaque droit ne vaut que pour les classes du rôle qui l'accorde ; jamais pour une famille (`access_level: "family"` → `422`).
  - Dépôt : `404` entité absente ou hors périmètre, `403` si le rôle lit l'entité sans pouvoir agir dessus, `422` catégorie ou niveau d'accès qui ne convient pas.
  - `owner_type = school` : déposer demande `document.upload`, supprimer `document.delete`, d'un rôle qui vaut pour toute l'école. Sinon `403 FORBIDDEN`. Lire reste ouvert à toute l'équipe ; `can_delete` suit la même règle.
- Notifications : `GET /notifications?unread=true` (paginée) → `{id, notification_type, title, body, link, data, read_at, created_at}` ; `GET /notifications/count` → `{unread}` ; `POST …/{id}/read`, `POST /notifications/read-all` ; `GET|PUT /notifications/preferences` ; `POST /notifications/announcements` (P : `notification.send`).
- `GET /notifications/{id}` → la notification, pour son seul destinataire dans l'école de la session. `404 NOT_FOUND` sinon ; `409 NOTIFICATION_OTHER_SCHOOL` avec `data: {tenant_id, tenant_name}` quand elle est à la même personne dans un autre de ses établissements.
- `POST /notifications/{id}/read?source=push` : lue depuis un message du téléphone ; comptée une fois par téléphone (celui de la session), et seulement si un message est parti.
- `POST /notifications/devices` `{platform: android|ios, token, device_name?, environment?: production|sandbox}` → `200 {id, platform, device_name, registered_at}`. Tout membre actif, pour lui-même. Même jeton : même `id`. Un jeton n'a qu'un compte, une école et une session ; il quitte les autres. `422 VALIDATION_ERROR`, `401 SESSION_INVALID`. Audit : `notification.device_registered` (nouvelle inscription seulement).
- `DELETE /notifications/devices/{id}` → `204`, rejouable ; `404` pour le téléphone d'un autre. Audit : `notification.device_removed`.
- `GET /notifications/preferences` : `channels.push` vrai si un fournisseur est en service, `push_platforms` dit lesquels. `push` se règle pour chaque type, même imposé dans l'application et par e-mail.
- Message au téléphone : titre figé par type (`TypeNotification::titre_telephone`), `notification_id`, `link`. Jamais le texte de la notification. Un nouveau type prend son libellé pour titre : il ne doit rien dire de personnel.
- Tables `device_tokens` et `push_deliveries` ; fonctions `telephone_preparer`, `telephones_retirer_echus`, `notification_telephones`, `notification_autre_ecole`, `push_mesures`.
- Types déposés, par destinataire (les familles seulement par un lien vérifié, jamais de montant, de motif ni de note dans le texte) :

  | `notification_type` | Destinataires | `link` | `data` |
  |---|---|---|---|
  | `enrollment.created`, `enrollment.class_changed` (changement de classe, transfert, retrait) | élève et parents | `/famille/{élève}` | `{student_id}` |
  | `attendance.absence`, `attendance.late` (une fois par élève et par jour) | parents | `/famille/{élève}?onglet=absences` | `{student_id, date}` |
  | `attendance.justification_submitted` | comptes qui justifient les absences de la classe, sauf l'auteur | `/scolarite/presences?onglet=justificatifs&status=pending` | `{justification_id}` |
  | `attendance.justification_reviewed` | parents | `/famille/{élève}?onglet=absences` | `{student_id}` |
  | `invoice.overdue` (worker, une fois par échéance ; un seul avis par compte et par passage) | parents | `/famille/{élève}?onglet=paiements`, ou `/famille` pour plusieurs factures | `{invoice_id, student_id}` ou `{}` |
  | `assignment.changed` | enseignant qui reçoit ou quitte le cours ou la classe | `/scolarite/classes/{classe}` ou `/espace` | `{class_id}` (`null` au retrait) |
  | `contract.expiring` (worker, 60 jours avant le terme, sans contrat suivant, une fois par terme) | comptes ayant `contract.update` pour tout l'établissement | `/personnel/{employé}`, ou `/rapports?rapport=staff` pour plusieurs contrats | `{contract_id, employee_id}` ou `{}` |
  | `invoice.discount` : remise accordée ou refusée | parents | `/famille/{élève}?onglet=paiements` | `{discount_id, student_id}` |
  | `payroll.payslip_updated` : salaire resté dû (virement refusé ou revenu), puis versé ; fiche annulée | employé concerné, s'il a un compte | `/compte/fiches-de-paie` | `{run_id}` |
  | `payroll.payment_failed` | comptes ayant `payroll.pay` pour tout l'établissement | `/personnel/paie/{cycle}` | `{run_id}` |
  | `payroll.run_reversed` | personne qui a demandé l'annulation | `/personnel/paie/{cycle inverse}` | `{run_id}` |
  | `account.roles_changed` | membre concerné, sauf l'auteur | `/espace` | `{}` |
  | `account.security` | titulaire du compte ; e-mail toujours envoyé | `/compte/sessions` | `{event: "password_changed" \| "mfa_enabled" \| "new_device"}` |

  `payroll.payslip_available` ne part qu'aux employés réellement versés : celui dont le virement est refusé reçoit à la place « Salaire en attente de versement ».

- Rapports : `GET /reports/dashboard?year_id=` (contenu selon les permissions), `GET /reports/{enrollments|attendance|results|finance|staff|payroll}` et `/export?format=csv|pdf` (P : `report.read`, `report.export`). Les pourcentages ont **quatre décimales** (`"94.3459"`) : le client arrondit une seule fois, à l'affichage. Le taux de recouvrement est `réglé ÷ (facturé − avoirs)`.
  - Chaque tableau d'un rapport porte `page: {page, page_size, total} | null`, nul quand il est entier. `GET /reports/payroll?run_id=&page=&page_size=` : `by_employee` se lit page par page (cent lignes au plus) ; les cycles, leurs totaux et la répartition par fonction couvrent toujours tout le cycle. `…/export` ignore `page` et rend toutes les lignes.
- Gros exports : `GET …/export` est remis aussitôt jusqu'à 20 000 lignes (CSV) ou 2 000 (PDF) ; au-delà, `422 EXPORT_TOO_LARGE` (`data.max_rows`).
  - `POST /reports/{rapport}/exports` (Idempotency-Key, X-Step-Up-Token) `{format, table?, filters}` → `202 {id, status: "queued"}`. L'année active est figée à la demande. Refus : `503 STORAGE_UNAVAILABLE`, `409 TOO_MANY_EXPORTS` (trois en préparation par personne), `409 NO_ACTIVE_YEAR`.
  - `GET /reports/exports` → cinquante exports de l'appelant, ceux préparés en arrière-plan d'abord : `{id, report, table, format, filters, status, row_count, size_bytes, file_name, error, requested_at, completed_at, expires_at, downloadable}` ; `status` : `queued`, `running`, `completed`, `failed`, `expired`.
  - `GET /reports/exports/{id}/download` → `{url, expires_at, file_name}` : adresse signée de cinq minutes, pour le demandeur seulement. Refus : `403` (permission retirée), `409 EXPORT_RIGHTS_CHANGED` (périmètre changé depuis l'écriture), `409 EXPORT_NOT_READY | EXPORT_FAILED | EXPORT_EXPIRED`.
  - Plafonds en arrière-plan : 200 000 lignes (CSV), 20 000 (PDF) ; au-delà, l'export échoue avec sa raison, sans fichier tronqué. Fichier effacé après sept jours. Notification `report.ready` au demandeur, que le fichier soit prêt ou n'ait pas pu l'être (`link` : `/rapports#fichiers`).
- Plateforme : `/platform/plans`, `/platform/subscriptions`, `/platform/invoices`, `/platform/support` (permissions `saas.*`) ; `GET /subscriptions/current` côté établissement (P : `tenant.subscription.read`).
  - `GET /platform/tenants?q=&status=&page=&page_size=` → page d'établissements, le plus récent d'abord. **L'enveloppe change** : `items` au lieu de `tenants`. `q` cherche dans le nom, le code et le domaine. `422` si le statut est inconnu.
  - `GET /platform/subscriptions/unsubscribed?q=&page=&page_size=` → page, par nom.

### 4.12 Famille — `module-family` (parent et élève, lecture seule)
Accès fondé sur le lien vérifié, quel que soit le rôle ; tout autre élève → `404`.
- `GET /family/children` → `{items: [{student: StudentRef, class: ClassRef|null, relationship_type, year: {id, name}, alerts: {absences_30d, unread_report_cards, overdue_invoices}}]}`.
- `GET /family/children/{id}/marks?period_id=` → `{periods: [...], subjects: [{subject: {id, name}, coefficient, teacher, evaluations: [{id, title, category, date, score, max_score, is_absent, comment}]}]}` : **notes publiées uniquement**.
- `GET /family/children/{id}/report-cards` → `{items: [{id, number, period, type, percentage, rank, class_size, decision, published_at}]}` ; PDF : `GET /report-cards/{id}/pdf`.
- `GET /family/children/{id}/attendance?from=&to=` (forme de `/attendance/students/{id}/history`).
- `GET /family/children/{id}/timetable` (forme de `/timetable/classes/{id}`).
- `GET /family/children/{id}/finance` → `{currency_totals: [{currency, invoiced_minor, credited_minor, paid_minor, balance_minor, overdue_minor}], invoices: [Invoice sans lignes, avec `payment_plan: {amount_minor, reason, granted_at} | null`], payments: [{id, number, paid_at, amount_minor, currency, method, receipt_id, receipt_number}]}` ; PDF : `GET /finance/receipts/{id}/pdf`.

### 4.13 Synchronisation — `module-sync` (Android, iOS)
- `POST /sync/push` `{mutations: [{client_mutation_id: uuid, type: "attendance.record" | "mark.record", base_version: int|null, recorded_at, payload}]}` (100 au plus) → `{results: [{client_mutation_id, status: "applied"|"duplicate"|"conflict"|"rejected", version, code, message, server}]}`, un résultat par mutation, dans l'ordre. Une mutation refusée n'empêche pas les autres.
  - `attendance.record` : `{class_id, date, session_type, half_day?, slot_id?, enrollment_id, status, minutes_late?, note?}`.
  - `mark.record` : `{evaluation_id, enrollment_id, score, is_absent, comment?}`.
  - `conflict` : `server` contient la valeur du serveur et sa `version`. L'utilisateur garde la valeur du serveur, ou renvoie la sienne avec `base_version` = version du serveur.
- `GET /sync/pull?cursor=` → `{cursor, has_more, classes: [...], students: [...], evaluations: [...], attendance: [...], marks: [...]}` : données du périmètre de l'enseignant modifiées depuis le curseur (sans curseur : tout). `revoked: true` si l'accès a été retiré : le client purge. `deleted` : évaluations supprimées des cours de l'acteur, par leur seul identifiant ; une suppression antérieure à la migration qui note le cours reste livrée à tous.

### 4.14 Comptes et rôles — `socle`
Seules figurent ici les règles ajoutées par la refonte ; le reste est dans [iam-auth.md](../runbooks/iam-auth.md).
- `POST /users/{id}/roles` : chaque permission accordée vient d'un seul et même rôle de l'acteur, dont la portée couvre celle demandée ; `ENSEIGNANT`, `PARENT` et `ELEVE` n'accordent que ce même rôle ; le propriétaire peut tout. Refus : `403 PRIVILEGE_ESCALATION`, puis `401 STEP_UP_REQUIRED` si le rôle est sensible. `DELETE …/{assignment_id}` suit la même règle, `POST /invitations` aussi, pour tout l'établissement.
- `PUT /roles/custom/{id}` : il faut pouvoir accorder le rôle tel qu'il est **et** tel qu'il devient. `POST …/activate`, `…/deactivate` et `DELETE` : il faut pouvoir l'accorder.
- Un rôle est **sensible** s'il donne au moins une permission autre qu'une lecture dans `role`, `user`, `tenant`, `payroll`, `salary`, `contract`, `payment`, `invoice`, `expense`, `fee` ou `exchange_rate`, ou l'une des lectures `salary.read`, `audit.read`, `student.medical.read` (`iam::octroi_sensible`). Parmi les rôles fournis : `COMPTABLE`, `DIRECTEUR` et `PROMOTEUR`.
- `POST /invitations` et `POST /platform/tenants` ne renvoient pas le lien : il ne part que par e-mail. `POST /invitations/accept` → `password_set` : faux quand le compte existait déjà avec une adresse vérifiée ; il garde alors son mot de passe, son second facteur et ses sessions. `tenant_active` : faux tant que la plateforme n'a pas ouvert l'établissement, dont la connexion serait refusée.
- `POST /platform/tenants/{id}/suspend|archive` : `409 OWN_TENANT` pour l'établissement de sa propre session.
- `GET /users?q=&status=&role=owner|member&sort=&page=&page_size=` → page de membres. **L'enveloppe change** : `items` au lieu de `users`, et les invitations ont leur route. `sort` : `name` (le nom de la personne, à défaut l'adresse), `status` ou `last_login_at`, avec `-` pour l'ordre inverse ; sans tri, du premier arrivé au dernier. `q` cherche dans l'adresse et le nom de la personne rattachée, rendu dans `display_name` (nul sans personne). `422` si le statut ou le rôle est inconnu.
- `GET /invitations?q=&page=&page_size=` (`user.read`, pour tout l'établissement) → page d'invitations en attente `{id, email, role_code, expires_at, created_at}`, la plus récente d'abord, sans jeton.
- `POST /invitations/accept` : `404 INVITATION_INVALID` aussi quand l'accès du membre a été retiré après l'invitation. Un membre désactivé ou archivé revient avec le seul rôle de l'invitation (journal : `roles_removed`).
- `POST /auth/login` : tout refus est rendu après 400 ms, avec ou sans compte.
- `POST /auth/mfa/verify` : `429 TOO_MANY_ATTEMPTS`, `Retry-After: 1`, si un autre code du même compte est en cours de vérification.
- `POST /auth/reset-password` : lève l'attente due aux essais manqués.
- `POST /auth/select-tenant` : `401 SELECTION_TICKET_INVALID` aussi si le mot de passe change pendant l'appel.
- `POST /auth/switch-tenant` : `401 SESSION_INVALID` si un second facteur est imposé au compte et pas encore actif : se reconnecter l'active. La session en cours reste ouverte.
- `POST /downloads` (toute session) `{path}` → `201 {url, expires_at}` : lien signé de cinq minutes vers un seul PDF. `url` est relative à la racine de l'API (`/api/v1/downloads/<jeton>`). Chemins admis, sans chaîne de requête : `/api/v1/report-cards/{id}/pdf`, `/api/v1/payroll/payslips/{id}/pdf`, `/api/v1/finance/receipts/{id}/pdf`, `/api/v1/finance/invoices/{id}/pdf`, `/api/v1/finance/credit-notes/{id}/pdf` ; tout autre → `422 VALIDATION_ERROR` (champ `path`). La demande ne vérifie ni l'existence du document, ni le droit : l'ouverture répond.
- `GET /downloads/{token}` (sans en-tête d'autorisation) → le PDF, avec les en-têtes de la route directe, qui reste ouverte. Session, abonnement, droit, périmètre et audit sont refaits à l'ouverture. Lien expiré, modifié, ou session fermée depuis → `401 DOWNLOAD_LINK_EXPIRED`, sans la raison ; droit retiré ou lien rompu → la réponse de la route directe (`403`, `404`). Une ouverture sans session compte pour l'adresse dans les limites de débit.
- `POST /auth/login` : `mfa_enrollment_required` pour la plateforme, le propriétaire, et les rôles `COMPTABLE` et `PROMOTEUR` d'une école active.
- `POST /auth/request-password-reset`, `POST /auth/resend-verification` : `202` identique pour toute adresse, rendu dans le même délai ; dans les deux minutes, une nouvelle demande n'envoie rien et laisse valable le lien déjà parti.

## 5. Web

- Pages dans `web/src/app/(app)/<section>/…`, écrans dans `web/src/features/<module>/…`, tests dans `web/tests/unit/<module>-*.test.tsx`.
- Appels par le relais générique `/api/v1/…` (même chemin que l'API) avec `useLecture` et `useEcriture` (`@/lib/api/requetes`), jamais de `fetch` direct ni de route BFF supplémentaire.
- Affichage conditionné par `usePermissions()` ; l'API reste seule juge.
- Apparence : [direction artistique](../ux/direction-artistique.md). Composants partagés de `web/src/components` ; un composant manquant se demande au socle web.

## 6. Tests exigés par module

`backend/crates/module-x/tests/api.rs`, avec `socle::banc::Banc`, `#[ignore]` pour les tests PostgreSQL comme dans le reste du projet :
1. parcours nominal de chaque endpoint ; 2. saisie invalide et règle métier ; 3. refus sans permission (`403`) ;
4. isolation : identifiants d'un autre établissement → `404` ; 5. périmètre : parent, élève et enseignant hors de leur périmètre → `404` ou liste vide ;
6. audit : `banc.audits("action")` ; 7. concurrence et idempotence pour les écritures financières.
