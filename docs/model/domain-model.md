# MODÈLE MÉTIER — SaaS de gestion d'établissements scolaires (RDC)

| Champ | Valeur |
|---|---|
| Document | Business Domain Model (BMAD — Phase 3 : Model) |
| Version | 1.4 — Modes de paiement et caisses configurables par le comptable |
| Date | 2026-10-17 |
| Statut | **Validé (Phase 11, PO, 2026-10-18)** — périmètre MVP verrouillé ; voir [validation Phase 11](../planning/validation-phase-11.md) |
| Entrées | Product Brief v0.7, PRD v1.4, Use Cases v1.4, décisions PO du 2026-10-17 |
| Public | Architecte, UX, agent développeur (via backlog) |

> **Décisions intégrées.** RDC ; USD + CDF ; français ; parité mobile utile ;
> authentification par **e-mail** ; taux USD/CDF **saisi et validé par le comptable** ;
> **frais, modes de paiement et caisses configurés par le comptable**, toute
> opération financière en ligne ; **bulletin officiel RDC**, **adaptable au nombre
> de cours et à leur pondération**,
> **cours optionnels propres à une classe**, **ex æquo départagés par ordre
> alphabétique**, **arrondi à une décimale**. En l'absence de spécimen officiel, le
> **format de référence `RDC-REF-V1`** est adopté par délégation du Product Owner et
> versionné (voir § 10 et § 14).
>
> **Convention.** Ce document est conceptuel : types indicatifs, aucun DDL, aucune
> API. « Note » désigne une note d'évaluation ; « Grade » désigne un niveau scolaire.
> « Parent » et « Guardian » sont synonymes dans ce document ; l'entité est `Guardian`.
> Les identifiants d'invariants (`DM-INV-*`) et de questions (`DM-Q*`) sont citables
> dans les stories et les tests.

---

## 1. Objectifs du modèle

1. Isoler strictement les données de chaque établissement (tenant).
2. Représenter fidèlement la structure scolaire congolaise, y compris les sections
   professionnelles et les classes parallèles illimitées.
3. Séparer **User**, **Person**, **Employee**, **Teacher**, **Guardian** et **Role**.
4. Rendre la finance **bi-devise** exacte, historisée et auditable.
5. Permettre la reproduction du **bulletin officiel RDC**, versionné et immuable
   après publication, en s'adaptant au **nombre réel de cours** et à la
   **pondération (coefficient)** de chaque cours.
6. Préserver l'historique : aucune donnée académique ou financière sensible n'est
   écrasée ou supprimée silencieusement.
7. Servir de base aux Phases 4 (architecture), 6 (Epics) et 7 (Stories).

---

## 2. Principes de modélisation

| ID | Principe | Conséquence |
|---|---|---|
| M-01 | **Tenant-first** | Toute entité métier porte `tenant_id` ; les clés étrangères composites incluent le tenant. |
| M-02 | **Identité ≠ compte ≠ rôle** | `Person` porte l'identité ; `User` le compte ; `Employee`/`Teacher`/`Guardian` les profils ; `Role` les permissions. |
| M-03 | **Configurable, jamais codé en dur** | Niveaux, sections, classes parallèles, périodes, catégories d'évaluation, barèmes, frais et modèles de bulletins sont des données. |
| M-04 | **Montants exacts** | Montants en unité mineure entière (`bigint`), devise explicite ; jamais de flottant. |
| M-05 | **Taux historisé** | Chaque transaction bi-devise référence un taux validé et immuable ; aucune conversion rétroactive. |
| M-06 | **Instantanés immuables** | Bulletins publiés, factures émises, paiements validés et paies approuvées sont immuables ; correction par avenant/contre-écriture. |
| M-07 | **Audit append-only** | Les actions sensibles produisent un événement non modifiable. |
| M-08 | **Suppression logique** | Les entités historiques s'archivent ; la suppression physique est réservée aux brouillons sans dépendance et aux procédures de rétention. |
| M-09 | **Temporalité explicite** | Toute relation qui peut changer dans le temps (affectation, classe, contrat, tarif) porte des dates d'effet. |
| M-10 | **Moindre privilège** | Les permissions sont atomiques et contextuelles ; un rôle ne donne jamais un accès inter-tenant. |
| M-11 | **Modèle extensible** | Les modules sont découplés pour permettre une extraction future en services. |
| M-12 | **Bulletin piloté par les données** | Les lignes du bulletin proviennent des `ClassSubject` actives de la classe (obligatoires et optionnels) ; le coefficient effectif vient de `ClassSubject.coefficient_override` sinon de `SubjectOffering.coefficient`. Le template répète les lignes et calcule les totaux pondérés sans liste ni nombre codé en dur. |

---

## 3. Contextes bornés (modules du monolithe)

| Module | Responsabilité | Entités principales | Dépendances |
|---|---|---|---|
| **SaaS Admin** | Tenants, demandes, plans, abonnements, facturation SaaS, support | TenantApplication, Tenant, Subscription, SaasInvoice | IAM |
| **IAM** | Comptes, memberships, rôles, permissions, sessions, MFA | User, TenantMembership, Role, Permission, Session | Tenant |
| **School Config** | École, campus, années, périodes, paramètres | School, Campus, AcademicYear, Period, SchoolSetting | Tenant |
| **Academic Structure** | Niveaux, cycles, grades, sections, classes, matières, salles, créneaux | EducationLevel, Cycle, Grade, Section, Class, Subject, Room, TimeSlot | School Config |
| **People** | Personnes, élèves, parents, employés, enseignants | Person, Student, Guardian, Employee, Teacher, Contract | IAM, School Config |
| **Enrollment** | Inscriptions, affectations de classe, historique | Enrollment, EnrollmentClassHistory | People, Academic Structure |
| **Teaching & Timetable** | Titulaires, affectations, emploi du temps, substitutions | HomeroomAssignment, TeachingAssignment, Timetable, TimetableEntry | People, Academic Structure |
| **Attendance** | Sessions, présences, justificatifs | AttendanceSession, AttendanceRecord, AbsenceJustification | Enrollment |
| **Assessment** | Évaluations, notes, moyennes, bulletins officiels | Exam, Evaluation, Note, ReportCard, ReportCardLine | Teaching, Enrollment |
| **Finance** | Frais, factures, paiements bi-devise, dépenses, taux | Fee, Invoice, Payment, Expense, ExchangeRate | Enrollment |
| **Payroll** | Employés, contrats, composantes, cycles de paie | Employee, Contract, PayrollRun, PayrollItem | People, Finance |
| **Library** | Catalogue, exemplaires, prêts | Book, BookCopy, Loan | People |
| **Notifications** | Notifications in-app/push/e-mail, appareils | Notification, NotificationTemplate, DeviceToken | IAM |
| **Documents** | Fichiers, générations PDF, URLs signées | Document, ExportJob | IAM |
| **Audit** | Journal immuable des actions sensibles | AuditLog | Tous |
| **Reporting** | Agrégats, exports, tableaux de bord | ExportJob, vues/agrégats | Tous |

> Les flèches de dépendance sont unidirectionnelles. Aucun module ne lit les tables
> d'un autre module directement : il passe par une interface de module (Phase 4).

---

## 4. Conventions communes

### 4.1 Identifiants et colonnes d'audit

| Élément | Convention conceptuelle |
|---|---|
| Clé primaire | `id` opaque (UUID/ULID — choix Phase 4) |
| Tenant | `tenant_id` obligatoire sur les tables métier, immuable |
| Traçabilité | `created_at`, `created_by`, `updated_at`, `updated_by` |
| Concurrence | `version` incrémental pour les mises à jour sensibles |
| Suppression | `deleted_at` uniquement sur les entités autorisées ; pas sur les écritures financières/audit |
| Dates | `date` pour les dates calendaires, `timestamptz` pour les événements |
| Fuseau | Stockage UTC ; affichage `Africa/Kinshasa` |

### 4.2 Value objects

| Value object | Composition | Règles |
|---|---|---|
| `Money` | `amount_minor: bigint`, `currency: char(3)` | Devise supportée ; arrondi au centime selon la devise |
| `ExchangeRateSnapshot` | `rate_id`, `from`, `to`, `rate: decimal(18,8)`, `effective_at`, `source`, `validated_by` | Immuable après utilisation |
| `DateRange` | `start_date`, `end_date` | `start ≤ end` |
| `AcademicPeriodRef` | `academic_year_id`, `period_id` | Même école |
| `PersonName` | `first_name`, `middle_name`, `last_name` | Normalisation pour recherche |
| `Contact` | `email`, `phone` | E-mail unique pour l'authentification |
| `Address` | `province`, `district`, `commune`, `street`, `details` | Champs adaptés à la RDC |
| `Percentage` | `value: decimal(5,2)` | 0–100 |
| `GradeValue` | `score: decimal(6,2)`, `max_score: decimal(6,2)` | `0 ≤ score ≤ max_score` |

### 4.3 Statuts et énumérations

Les statuts sont explicites dans les tables métier ; aucun statut booléen ambigu.
Les machines à états sont décrites au § 8.

---

## 5. Catalogue des entités

> Les attributs listés sont les attributs métier structurants. Les colonnes techniques
> (`id`, `tenant_id`, audit, `version`) sont implicites sauf mention contraire.
> Les champs marqués **[S]** sont sensibles et soumis à des permissions dédiées.

### 5.1 SaaS, tenants et abonnements

| Entité | Rôle | Attributs clés | Contraintes principales |
|---|---|---|---|
| `TenantApplication` | Demande d'onboarding d'un établissement | `legal_name`, `trade_name`, `levels[]`, `estimated_students`, `province`, `district`, `commune`, `contact_name`, `contact_email`, `contact_phone`, `status`, `rejection_reason`, `reviewed_by`, `reviewed_at` | Statut parmi `submitted`, `under_review`, `info_required`, `approved`, `rejected` ; e-mail de contact valide |
| `Tenant` | Frontière d'isolation et unité d'abonnement | `code`, `name`, `status`, `establishment_type`, `country`, `domain`, `base_currency`, `timezone`, `activated_at`, `suspended_at`, `archived_at` | `code` unique ; `domain` unique (minuscule, format validé) ; `country` ISO alpha-2 majuscule ; `establishment_type ∈ {maternelle, primaire, secondaire, mixte}` ; `base_currency ∈ {USD, CDF}` ; statut `pending`, `configuration` (provisionnement US-05-01), `active`, `past_due`, `suspended`, `archived` ; `establishment_type`, `country` et `domain` requis en `configuration` ; cycle de vie US-05-02 : `configuration|pending → active` (activation), `active|past_due → suspended`, `suspended → active` (réactivation), arrivée en `archived` depuis tout état non archivé (état terminal, écritures interdites, données conservées) ; suspension et archivage révoquent les sessions actives ; motif de 5 à 500 caractères obligatoire et audité |
| `TenantStatusHistory` | Historique des transitions de tenant | `from_status`, `to_status`, `reason`, `actor_user_id`, `created_at` | Append-only |
| `SubscriptionPlan` | Plan commercial | `code`, `name`, `billing_interval`, `base_price_usd_minor`, `included_students`, `max_students`, `active`, `version` | `code` unique ; version immuable une fois souscrite |
| `Module` | Module commercial (Finance, Paie, Bibliothèque…) | `code`, `name`, `description`, `active` | `code` unique |
| `PlanModule` | Modules inclus dans un plan | `plan_id`, `module_id` | Clé composite ; pas de doublon |
| `Subscription` | Abonnement d'un tenant | `tenant_id`, `plan_id`, `status`, `start_date`, `end_date`, `trial_end`, `student_count_basis`, `price_usd_minor`, `billing_interval`, `auto_renew` | Un abonnement courant par tenant ; statut `trial`, `active`, `past_due`, `suspended`, `cancelled`, `expired` |
| `SaasInvoice` | Facture émise par l'éditeur | `number`, `tenant_id`, `subscription_id`, `period_start`, `period_end`, `amount_minor`, `currency`, `due_date`, `status`, `issued_at`, `paid_at` | Numéro unique plateforme ; montant USD ; statut `draft`, `issued`, `partially_paid`, `paid`, `overdue`, `void` |
| `SaasInvoiceLine` | Ligne de facture SaaS | `invoice_id`, `description`, `quantity`, `unit_amount_minor`, `total_minor` | Total = quantité × prix |
| `SaasPayment` | Paiement d'abonnement | `invoice_id`, `amount_minor`, `currency`, `platform_rate_id`, `base_amount_usd_minor`, `method`, `reference`, `paid_at`, `status`, `idempotency_key`, `recorded_by` | Idempotent ; devises USD/CDF ; taux plateforme snapshoté |
| `PlatformExchangeRate` | Taux USD/CDF de l'éditeur | `from_currency`, `to_currency`, `rate`, `effective_at`, `source`, `status`, `validated_by` | Immuable après usage ; validé par SUPER_COMPTABLE |
| `PlatformExpense` | Dépense de l'éditeur | `category`, `vendor`, `amount_minor`, `currency`, `base_amount_usd_minor`, `rate_id`, `expense_date`, `status`, `document_id` | Justificatif obligatoire pour paiement |
| `SupportAccessGrant` | Accès support temporaire à un tenant | `tenant_id`, `admin_user_id`, `reason`, `scope`, `starts_at`, `expires_at`, `approved_by_tenant_user_id`, `revoked_at` | Durée limitée ; audit obligatoire |
| `GlobalSetting` | Paramètres globaux SaaS | `key`, `value_json`, `updated_by` | `key` unique |
| `SchoolSetting` | Paramètres par école | `school_id`, `key`, `value_json`, `updated_by` | `key` unique par école |

### 5.2 Identités, rôles et sessions

| Entité | Rôle | Attributs clés | Contraintes principales |
|---|---|---|---|
| `User` | Compte global d'authentification | `email`, `password_hash`, `email_verified_at`, `status`, `mfa_enabled`, `last_login_at` | `email` unique global ; mot de passe Argon2id ; statut `invited`, `active`, `disabled`, `locked` |
| `TenantMembership` | Appartenance d'un utilisateur à un tenant | `tenant_id`, `user_id`, `person_id`, `status`, `is_owner`, `invited_by`, `joined_at` | Unique (`tenant_id`, `user_id`) ; `person_id` rattaché au tenant ; statut `invited`, `active`, `suspended`, `revoked` |
| `Person` | Identité métier dans un tenant | `first_name`, `middle_name`, `last_name`, `gender`, `birth_date`, `birth_place`, `national_id`, `phone`, `email`, `address_json`, `photo_document_id` | Appartient à un seul tenant ; e-mail de contact optionnel ; `national_id` unique si renseigné |
| `Role` | Rôle système ou personnalisé | `tenant_id` (null = système), `code`, `name`, `description`, `is_system`, `active` | `code` unique par tenant ; les rôles système ne sont pas modifiables |
| `Permission` | Permission atomique globale | `code`, `domain`, `description`, `is_global` | `code` unique ; catalogue global en lecture seule |
| `RolePermission` | Permission accordée par rôle | `role_id`, `permission_id` | Clé composite ; interdiction de permission SaaS dans un rôle tenant |
| `UserRole` | Attribution d'un rôle | `membership_id`, `role_id`, `assigned_by`, `assigned_at`, `expires_at`, `status` | Unique (`membership_id`, `role_id`) ; règle d'applicabilité vérifiée |
| `UserRoleScope` | Portée de données d'une attribution | `user_role_id`, `scope_type` (`education_level`, `grade`, `section`, `class`, `campus`), `scope_id` | La portée est portée par l'attribution, pas par le rôle ; objet du même tenant ; pas de doublon |
| `GlobalRoleAssignment` | Rôle global SaaS | `user_id`, `role_code` (`SUPER_ADMIN`, `SUPER_COMPTABLE`), `granted_by`, `granted_at` | Aucune appartenance tenant implicite |
| `TenantInvitation` | Invitation à rejoindre un tenant | `tenant_id`, `email`, `person_id`, `invited_by`, `token_hash`, `expires_at`, `accepted_at`, `revoked_at`, `is_initial_admin` | E-mail valide ; jeton à usage unique ; aucune invitation active en double pour un e-mail/tenant ; `is_initial_admin` implique `role_code = 'PROMOTEUR'` et donne `is_owner = true` à l'acceptation (US-05-01) |
| `Session` | Session de connexion | `user_id`, `tenant_id`, `device_id`, `device_name`, `ip`, `user_agent`, `created_at`, `last_seen_at`, `expires_at`, `revoked_at` | Révocable ; un utilisateur multi-tenant a un contexte par session |
| `RefreshToken` | Jeton de rafraîchissement | `session_id`, `token_hash`, `family_id`, `issued_at`, `expires_at`, `rotated_at`, `revoked_at`, `reuse_detected` | Hash uniquement ; rotation ; réutilisation → révocation de la famille |
| `MfaCredential` | Facteur MFA | `user_id`, `type` (`totp`), `secret_encrypted`, `recovery_codes_hashed`, `enabled_at` | Secret chiffré ; codes à usage unique |
| `PasswordResetToken` | Jeton de réinitialisation | `user_id`, `token_hash`, `expires_at`, `used_at` | Usage unique ; expiration courte |
| `EmailVerificationToken` | Vérification d'e-mail | `user_id`, `token_hash`, `expires_at`, `used_at` | Usage unique |
| `DeviceToken` | Jeton push mobile | `user_id`, `platform` (`android`, `ios`), `token`, `active`, `last_seen_at` | Token unique et révocable |

### 5.3 École, années et structure académique

| Entité | Rôle | Attributs clés | Contraintes principales |
|---|---|---|---|
| `School` | Identité de l'établissement | `tenant_id` (1:1), `name`, `legal_name`, `school_code`, `province_educationnelle`, `district`, `commune`, `address_json`, `phone`, `email`, `logo_document_id`, `language` | Un `School` par tenant au MVP ; langue `fr` ; **devise de référence et fuseau hérités du `Tenant`** (source unique de vérité) |
| `Campus` | Site de l'école | `school_id`, `code`, `name`, `address_json`, `phone`, `active` | `code` unique par école |
| `AcademicYear` | Année scolaire | `school_id`, `name`, `start_date`, `end_date`, `status`, `is_current`, `closed_at`, `closed_by` | Nom unique par école ; une seule année `active` ; statut `planned`, `active`, `closed`, `archived` |
| `Period` | Période/semestre d'évaluation | `academic_year_id`, `parent_period_id`, `name`, `sequence`, `period_type` (`semester`, `trimester`, `term`, `custom`), `start_date`, `end_date`, `status`, `grading_open_at`, `grading_close_at` | Pas de chevauchement entre périodes sœurs ; statut `planned`, `open`, `closed`, `locked` ; `parent_period_id` permet 2 semestres × 2 périodes |
| `EducationLevel` | Maternelle, primaire, secondaire | `code`, `name`, `sequence`, `active` | Code `maternelle`, `primaire`, `secondaire` (ou configurable) ; unique par tenant |
| `Cycle` | Sous-ensemble d'un niveau | `education_level_id`, `code`, `name`, `sequence`, `active` | Unique par niveau |
| `Grade` | Niveau scolaire (1re primaire, 7e C.O.…) | `cycle_id`, `code`, `name`, `sequence`, `requires_section`, `active` | Unique par cycle ; `requires_section` vrai au secondaire le cas échéant |
| `Section` | Filière/option du secondaire | `education_level_id`, `code`, `name`, `sequence`, `active` | Configurable ; rattachée au secondaire ; aucune valeur codée en dur |
| `GradeSection` | Sections proposées par un grade | `grade_id`, `section_id`, `active` | Clé composite ; section cohérente avec le niveau |
| `Class` | Classe d'une année | `academic_year_id`, `grade_id`, `section_id`, `parallel_code`, `display_name`, `campus_id`, `capacity`, `status` | Unique (`academic_year_id`, `grade_id`, `section_id`, `parallel_code`) ; `parallel_code` non vide libre ; statut `planned`, `active`, `locked`, `archived` |
| `Subject` | Matière | `code`, `name`, `default_coefficient`, `weekly_hours`, `active` | Code unique par tenant |
| `SubjectOffering` | Offre de référence d'une matière pour un grade/section/année | `academic_year_id`, `grade_id`, `section_id`, `subject_id`, `coefficient`, `weekly_hours`, `active` | Unique (`year`, `grade`, `section`, `subject`) ; section cohérente ; `coefficient > 0` ; sert de catalogue par défaut |
| `ClassSubject` | Cours réellement suivi par une classe (obligatoire ou optionnel) | `class_id`, `subject_offering_id`, `is_optional`, `coefficient_override`, `weekly_hours_override`, `active`, `created_by` | Unique (`class_id`, `subject_offering_id`) ; offre cohérente avec le grade/section/année de la classe ; coefficient effectif = `coefficient_override` sinon `SubjectOffering.coefficient` ; **les cours optionnels propres à une classe sont autorisés** ; **le nombre de branches du bulletin = nombre de `ClassSubject` actives** |
| `Room` | Salle | `campus_id`, `code`, `name`, `capacity`, `room_type`, `active` | Code unique par campus |
| `TimeSlot` | Créneau horaire | `education_level_id`, `day_of_week`, `start_time`, `end_time`, `label`, `sequence`, `active` | Pas de chevauchement dans un même niveau |
| `CalendarEvent` | Événement scolaire | `academic_year_id`, `title`, `event_type`, `start_date`, `end_date`, `audience` | Dates cohérentes avec l'année |

> **Classes parallèles.** Le modèle ne prévoit aucune limite A/B/C : `parallel_code`
> est une chaîne libre (A, B, C, D, Bis…), validée uniquement sur sa non-vacuité et
> son unicité.
>
> **Cours par classe.** `SubjectOffering` décrit l'offre de référence d'un
> grade/section. `ClassSubject` matérialise la liste réelle des cours d'une classe :
> cours obligatoires repris de l'offre et **cours optionnels propres à la classe**.
> Le bulletin et les totaux se basent exclusivement sur les `ClassSubject` actives.

### 5.4 Personnes, élèves, parents, employés

| Entité | Rôle | Attributs clés | Contraintes principales |
|---|---|---|---|
| `Student` | Profil élève | `person_id`, `matricule`, `permit_number`, `student_status`, `admission_date`, `notes` | Matricule unique par tenant ; `permit_number` optionnel ; statut `active`, `inactive`, `archived` |
| `StudentMedicalInfo` **[S]** | Informations médicales | `student_id`, `blood_type`, `allergies`, `conditions`, `emergency_contact_name`, `emergency_contact_phone`, `consent_at`, `updated_by` | Accès restreint ; non inclus dans les exports génériques |
| `Guardian` | Parent/tuteur | `person_id`, `occupation`, `address_json`, `status` | Statut `active`, `inactive`, `archived` ; une personne peut être guardian |
| `GuardianStudent` | Lien parent-enfant | `guardian_id`, `student_id`, `relationship_type`, `is_primary`, `is_legal`, `verified_at`, `verified_by`, `status` | Unique (`guardian_id`, `student_id`) ; lien vérifié avant accès |
| `Employee` | Travailleur rémunéré | `person_id`, `employee_number`, `function_title`, `hire_date`, `end_date`, `status` | Numéro unique par tenant ; statut `active`, `on_leave`, `suspended`, `terminated`, `archived` ; aucun compte requis |
| `Teacher` | Profil pédagogique | `person_id`, `employee_id`, `code`, `teacher_type` (`fundamental`, `secondary`, `both`), `qualifications`, `status` | Code unique ; `employee_id` optionnel mais requis si l'enseignant est rémunéré ; un profil par personne et par tenant |
| `TeacherQualification` | Diplôme/qualification | `teacher_id`, `label`, `institution`, `year`, `document_id` | Optionnel, P1 |
| `Contract` | Contrat de travail | `employee_id`, `contract_type_id`, `start_date`, `end_date`, `base_salary_minor`, `currency`, `weekly_hours`, `status`, `signed_document_id` | Pas de chevauchement interdit ; statut `draft`, `active`, `suspended`, `ended`, `terminated` ; devise USD/CDF |
| `ContractType` | Type de contrat | `code`, `name`, `description`, `active` | Configurable |
| `SalaryRevision` | Historique de salaire | `contract_id`, `effective_date`, `base_salary_minor`, `currency`, `reason`, `approved_by` | Append-only ; jamais de modification rétroactive silencieuse |
| `SalaryComponent` | Composante de paie | `code`, `name`, `kind` (`earning`, `deduction`, `employer_contribution`), `calculation_type` (`fixed`, `percentage`), `taxable`, `active` | Tenant ou catalogue global |
| `EmployeeSalaryComponent` | Composante attachée à un contrat | `contract_id`, `component_id`, `amount_minor`, `percentage`, `effective_from`, `effective_to`, `status` | Dates cohérentes |
| `EmployeeAdvance` | Avance sur salaire | `employee_id`, `amount_minor`, `currency`, `request_date`, `approved_by`, `remaining_minor`, `status` | Reste ≥ 0 ; statut `requested`, `approved`, `deducted`, `repaid`, `cancelled` |

### 5.5 Inscriptions

| Entité | Rôle | Attributs clés | Contraintes principales |
|---|---|---|---|
| `Enrollment` | Inscription d'un élève à une année | `academic_year_id`, `student_id`, `class_id`, `campus_id`, `enrollment_date`, `status`, `exit_date`, `exit_reason` | Unique inscription active (`student_id`, `academic_year_id`) ; classe de la même année/école ; statut `draft`, `active`, `transferred`, `withdrawn`, `completed`, `archived` |
| `EnrollmentClassHistory` | Historique des changements de classe | `enrollment_id`, `class_id`, `start_date`, `end_date`, `reason`, `changed_by` | Pas de chevauchement incohérent ; la première ligne correspond à l'affectation initiale |
| `StudentNote` | Note libre interne | `student_id`, `author_user_id`, `visibility`, `content`, `created_at` | Visible selon permission ; P1 |

### 5.6 Enseignement et emploi du temps

| Entité | Rôle | Attributs clés | Contraintes principales |
|---|---|---|---|
| `HomeroomAssignment` | Titulaire d'une classe fondamentale | `class_id`, `teacher_id`, `academic_year_id`, `start_date`, `end_date`, `status`, `created_by` | Au plus un titulaire actif par classe à une date ; statut `active`, `replaced`, `ended` |
| `TeachingAssignment` | Affectation enseignant/cours/classe | `class_subject_id`, `teacher_id`, `academic_year_id`, `weekly_hours`, `start_date`, `end_date`, `status`, `created_by` | Unique affectation active (`class_subject_id`) ; `ClassSubject` active de la même année ; statut `active`, `suspended`, `ended` |
| `Timetable` | Version d'emploi du temps d'une classe | `academic_year_id`, `class_id`, `version`, `status`, `published_at`, `published_by` | Une version publiée à la fois par classe ; statut `draft`, `published`, `archived` |
| `TimetableEntry` | Cours planifié | `timetable_id`, `class_subject_id`, `teacher_id`, `room_id`, `time_slot_id`, `valid_from`, `valid_to`, `status` | Conflits enseignant/classe/salle interdits ; affectation active requise ; la classe est dérivée du `ClassSubject` |
| `Substitution` | Remplacement ponctuel | `timetable_entry_id`, `date`, `original_teacher_id`, `substitute_teacher_id`, `reason`, `created_by` | Date dans la période de l'entrée ; substitution historisée |

### 5.7 Présences et discipline

| Entité | Rôle | Attributs clés | Contraintes principales |
|---|---|---|---|
| `AttendanceSession` | Session d'appel | `class_id`, `academic_year_id`, `date`, `time_slot_id`, `subject_offering_id`, `session_type` (`daily`, `half_day`, `course`), `status`, `taken_by`, `taken_at` | Unique par classe/date/créneau ; statut `open`, `submitted`, `locked` |
| `AttendanceRecord` | Statut d'un élève | `session_id`, `enrollment_id`, `status` (`present`, `absent`, `absent_justified`, `late`), `minutes_late`, `note`, `recorded_by`, `recorded_at`, `client_mutation_id`, `synced_at`, `idempotency_key` | Unique (`session_id`, `enrollment_id`) ; élève actif dans la classe ; clé d'idempotence pour la synchronisation hors ligne |
| `AbsenceJustification` | Justificatif d'absence | `enrollment_id`, `start_date`, `end_date`, `reason`, `document_id`, `status`, `submitted_by`, `reviewed_by`, `reviewed_at` | Statut `pending`, `accepted`, `rejected` ; dates cohérentes |
| `DisciplineIncident` | Incident disciplinaire | `student_id`, `date`, `incident_type`, `description`, `action_taken`, `reported_by`, `status` | P2 ; visible selon permission |

### 5.8 Évaluation et bulletins

| Entité | Rôle | Attributs clés | Contraintes principales |
|---|---|---|---|
| `EvaluationCategory` | Catégorie d'évaluation (TJ, examen, repêchage…) | `academic_year_id`, `code`, `name`, `kind` (`continuous`, `exam`, `remedial`), `sequence`, `active` | Configurable ; code unique par année |
| `AssessmentScheme` | Paramètres de notation d'une matière | `academic_year_id`, `grade_id`, `section_id`, `subject_id`, `scale_max`, `pass_threshold`, `maxima_scheme` (`10_10_20_40`, `20_20_40_80`, `custom`), `remedial_enabled`, `active` | Unique (`year`, `grade`, `section`, `subject`) ; **le coefficient effectif est porté par `ClassSubject` (override) sinon `SubjectOffering`** ; la pondération des catégories est portée par `CategoryWeight` ; l'arrondi d'affichage à une décimale est fixe dans le produit |
| `CategoryWeight` | Pondération d'une catégorie (TJ, examen, repêchage) | `assessment_scheme_id`, `category_id`, `weight`, `max_score`, `sequence` | Unique (`scheme`, `category`) ; `weight > 0` ; `max_score > 0` ; optionnel selon le bulletin |
| `AppreciationScale` | Échelle d'appréciations | `min_percentage`, `max_percentage`, `label`, `sequence` | Pas de chevauchement ; couvre 0–100 |
| `DecisionRule` | Règle de décision annuelle | `academic_year_id`, `grade_id`, `section_id`, `name`, `pass_percentage`, `conditions_json`, `decision_labels_json`, `active` | Configurable ; section optionnelle ; aucun seuil ni libellé de décision codé en dur ; configuration obligatoire avant publication ; snapshot dans le bulletin |
| `RankingRule` | Règle de classement | `academic_year_id`, `name`, `rank_basis` (`weighted_percentage`), `tie_break` (`alphabetical`), `rounding_decimals` (1), `active` | Une règle active par année ; ex æquo départagés par ordre alphabétique ; arrondi final à 1 décimale ; snapshot dans le bulletin |
| `Exam` | Examen ou regroupement d'épreuves | `academic_year_id`, `period_id`, `name`, `exam_type` (`internal`, `official`, `national`), `start_date`, `end_date`, `status` | Optionnel ; permet les examens officiels |
| `Evaluation` | Évaluation d'un cours/classe | `academic_year_id`, `class_subject_id`, `period_id`, `exam_id`, `category_id`, `title`, `evaluation_date`, `max_score`, `weight`, `status`, `created_by` | Période ouverte ; `max_score > 0` ; `weight > 0` ; statut `draft`, `open`, `closed`, `published` |
| `Note` | Note d'un élève | `evaluation_id`, `enrollment_id`, `score`, `is_absent`, `status`, `entered_by`, `entered_at`, `validated_by`, `published_at`, `comment`, `client_mutation_id`, `synced_at`, `idempotency_key` | Unique (`evaluation_id`, `enrollment_id`) ; `0 ≤ score ≤ max_score` ; statut `draft`, `submitted`, `validated`, `published`, `corrected` ; clé d'idempotence pour la synchronisation |
| `NoteRevision` | Historique d'une correction | `note_id`, `old_score`, `new_score`, `reason`, `changed_by`, `changed_at` | Append-only |
| `SubjectResult` | Résultat calculé par cours/période | `enrollment_id`, `class_subject_id`, `subject_id`, `period_id`, `category_totals_json`, `total`, `max_total`, `percentage`, `coefficient`, `weighted_points`, `weighted_max`, `rank`, `computed_at`, `is_published` | Recalculé à partir des notes ; snapshot lors de la génération du bulletin ; `coefficient` = coefficient effectif ; `weighted_max = max_total × coefficient` |
| `ReportCardTemplate` | Modèle de bulletin versionné | `tenant_id` (null = modèle éditeur), `format_code` (`RDC-REF-V1`), `code`, `name`, `jurisdiction`, `version`, `conformity_status` (`reference`, `certified`), `level_applicability`, `layout_schema_json`, `annual_aggregation` (`annual_weighted_percentage`, `average_semester_percentages`), `dynamic_subject_rows`, `supports_page_breaks`, `supports_remedial`, `is_official`, `active`, `valid_from`, `valid_to`, `checksum` | Version immuable une fois utilisée ; `RDC-REF-V1` adopté par délégation PO (référence interne, non certifiée) ; un spécimen officiel ultérieur crée une nouvelle version sans réécrire les bulletins publiés ; **aucune liste de branches codée en dur** |
| `ReportCard` | Bulletin d'un élève | `enrollment_id`, `academic_year_id`, `period_id`, `report_card_type` (`periodic`, `semester`, `annual`, `final`), `template_id`, `template_version`, `status`, `subject_count`, `general_total`, `general_max`, `general_percentage`, `rank`, `class_size`, `decision`, `snapshot_json`, `pdf_document_id`, `generated_at`, `published_at`, `published_by`, `version` | Unique (`enrollment_id`, `period_id`, `report_card_type`) pour un bulletin publié ; `subject_count` = nombre de `ClassSubject` actives ; les champs de synthèse doivent correspondre au snapshot ; statut `draft`, `generated`, `reviewed`, `published`, `amended` ; immuable après publication |
| `ReportCardLine` | Ligne cours d'un bulletin | `report_card_id`, `class_subject_id`, `subject_id`, `subject_label`, `is_optional`, `category_marks_json`, `total`, `max_total`, `percentage`, `coefficient`, `weighted_points`, `weighted_max`, `rank`, `appreciation`, `teacher_name` | Snapshot figé ; nombre de lignes = nombre de `ClassSubject` actives ; `is_optional` distingue les cours optionnels ; `weighted_max = max_total × coefficient` |
| `ReportCardAmendment` | Avenant de correction | `report_card_id`, `reason`, `changes_json`, `new_pdf_document_id`, `amended_by`, `amended_at`, `published_at` | Aucune modification directe du bulletin publié |

### 5.9 Finance

| Entité | Rôle | Attributs clés | Contraintes principales |
|---|---|---|---|
| `StudentCategory` | Catégorie de tarification | `code`, `name`, `active` | Configurable |
| `Fee` | Définition d'un frais | `academic_year_id`, `code`, `name`, `fee_type`, `amount_minor`, `currency`, `mandatory`, `active` | Montant ≥ 0 ; devise USD/CDF |
| `FeeApplicability` | Applicabilité d'un frais | `fee_id`, `grade_id`, `section_id`, `student_category_id`, `campus_id` | Au moins un critère ; pas de doublon |
| `FeeInstallmentTemplate` | Échéancier de frais | `fee_id`, `sequence`, `label`, `due_date` ou `due_offset_days`, `amount_minor` ou `percentage` | Somme cohérente avec le montant ou 100 % |
| `PaymentMethod` | Mode de paiement configurable | `code`, `name`, `kind` (`cash`, `transfer`, `mobile_money`, `card`, `other`), `requires_reference`, `active` | Créé et activé par le comptable ; non supprimable s'il est utilisé ; versionné |
| `CashRegister` | Caisse d'encaissement | `code`, `name`, `campus_id`, `currency`, `active` | Code unique par tenant ; activée par le comptable ; non supprimable si utilisée |
| `CashRegisterCashier` | Caissier d'une caisse | `cash_register_id`, `membership_id` | Unique par caisse ; aucune ligne : toute personne qui encaisse ouvre la caisse |
| `Discount` | Réduction/bourse | `student_id`, `academic_year_id`, `fee_id`, `discount_type` (`percentage`, `fixed`), `value`, `reason`, `approved_by`, `status`, `effective_from`, `effective_to` | Statut `pending`, `approved`, `rejected` ; plafond configurable |
| `Invoice` | Facture élève | `academic_year_id`, `student_id`, `enrollment_id`, `number`, `issue_date`, `due_date`, `currency`, `subtotal_minor`, `discount_minor`, `total_minor`, `paid_minor`, `balance_minor`, `status`, `void_reason`, `voided_by` | Numéro unique par tenant/année ; `balance = total - paid` ; statut `draft`, `issued`, `partially_paid`, `paid`, `overdue`, `void` |
| `InvoiceLine` | Ligne de facture | `invoice_id`, `fee_id`, `description`, `quantity`, `unit_amount_minor`, `discount_minor`, `total_minor` | Total ≥ 0 |
| `InvoiceInstallment` | Échéance de facture | `invoice_id`, `sequence`, `due_date`, `amount_minor`, `paid_minor`, `status` | Somme des échéances = total ; statut `pending`, `partially_paid`, `paid`, `overdue` |
| `Payment` | Encaissement | `academic_year_id`, `number`, `payer_person_id`, `payer_type`, `amount_minor`, `currency`, `payment_method_id`, `cash_register_id`, `reference`, `payment_date`, `exchange_rate_id`, `base_amount_minor`, `status`, `cashier_user_id`, `receipt_document_id`, `idempotency_key` | Numéro/reçu unique ; montant > 0 ; mode et caisse actifs au moment de l'encaissement ; statut `recorded`, `validated`, `reversed`, `refunded` ; jamais supprimé |
| `PaymentAllocation` | Affectation d'un paiement à une facture | `payment_id`, `invoice_id`, `amount_payment_minor`, `amount_invoice_minor`, `amount_base_minor`, `exchange_rate_id` | Somme des allocations ≤ montant du paiement ; allocation ≤ solde facture |
| `StudentCredit` | Crédit/trop-perçu | `student_id`, `payer_person_id`, `currency`, `amount_minor`, `remaining_minor`, `source_payment_id`, `status` | Reste ≥ 0 ; statut `available`, `used`, `refunded`, `expired` |
| `Refund` | Remboursement | `payment_id`, `amount_minor`, `currency`, `rate_id`, `base_amount_minor`, `reason`, `status`, `requested_by`, `approved_by`, `paid_at`, `document_id` | Montant ≤ paiement ; permission dédiée ; statut `requested`, `approved`, `paid`, `rejected` |
| `ExpenseCategory` | Catégorie de dépense | `code`, `name`, `active` | Configurable |
| `Expense` | Dépense de l'école | `academic_year_id`, `category_id`, `vendor`, `description`, `amount_minor`, `currency`, `rate_id`, `base_amount_minor`, `expense_date`, `status`, `approved_by`, `paid_by`, `paid_at`, `document_id` | Statut `draft`, `submitted`, `approved`, `paid`, `rejected` ; justificatif recommandé ; écriture validée immuable |
| `ExchangeRate` | Taux USD/CDF du tenant | `from_currency`, `to_currency`, `rate`, `effective_at`, `source`, `status`, `entered_by`, `validated_by`, `used_at` | Saisi/validé par le comptable ; immuable après usage ; statut `draft`, `validated`, `locked` |
| `CashSession` | Session de caisse | `cash_register_id`, `cashier_user_id`, `opened_at`, `closed_at`, `opening_balance_minor`, `closing_balance_minor`, `currency`, `difference_minor`, `status`, `notes` | Différence expliquée ; une session ouverte par caisse |
| `DocumentSequence` | Séquence de numérotation | `academic_year_id`, `document_type`, `prefix`, `next_number` | Transactionnelle ; aucun recul |

### 5.10 Paie

| Entité | Rôle | Attributs clés | Contraintes principales |
|---|---|---|---|
| `PayrollRun` | Cycle de paie | `period_label`, `period_start`, `period_end`, `payment_date`, `status`, `base_currency`, `totals_base_minor`, `created_by`, `approved_by`, `paid_by`, `approved_at`, `paid_at`, `version` | Statut `draft`, `calculated`, `approved`, `paid`, `closed`, `cancelled` ; un cycle par période/tenant |
| `PayrollItem` | Ligne de paie d'un employé | `payroll_run_id`, `employee_id`, `contract_id`, `base_salary_minor`, `currency`, `exchange_rate_id`, `gross_minor`, `deductions_minor`, `advances_minor`, `net_minor`, `base_net_minor` | Unique (`run`, `employee`) ; net ≥ 0 |
| `PayrollItemDetail` | Détail d'une ligne | `payroll_item_id`, `component_id`, `label`, `kind`, `amount_minor`, `currency`, `base_amount_minor`, `reference` | Somme cohérente avec les totaux |
| `PayrollPayment` | Paiement d'un cycle | `payroll_run_id`, `amount_minor`, `currency`, `payment_method_id`, `rate_id`, `base_amount_minor`, `reference`, `paid_at`, `paid_by`, `status`, `idempotency_key` | Un seul paiement par cycle ; idempotent ; toujours en ligne |
| `Payslip` | Bulletin de paie | `payroll_item_id`, `document_id`, `generated_at`, `version` | PDF immuable ; accès restreint |

### 5.11 Bibliothèque

| Entité | Rôle | Attributs clés | Contraintes principales |
|---|---|---|---|
| `Book` | Ouvrage | `isbn`, `title`, `author`, `publisher`, `category`, `description`, `active` | ISBN optionnel ; titre obligatoire |
| `BookCopy` | Exemplaire | `book_id`, `inventory_code`, `status` | Code unique ; statut `available`, `on_loan`, `lost`, `damaged`, `withdrawn` |
| `Loan` | Prêt | `copy_id`, `borrower_person_id`, `borrower_type`, `loan_date`, `due_date`, `return_date`, `status`, `created_by`, `returned_by` | Un exemplaire actif par prêt ; statut `active`, `returned`, `overdue`, `lost` |

### 5.12 Notifications, documents, audit et exports

| Entité | Rôle | Attributs clés | Contraintes principales |
|---|---|---|---|
| `NotificationTemplate` | Modèle de notification | `tenant_id` (null = global), `code`, `channel`, `subject`, `body_template`, `active`, `version` | Versionné ; rendu contrôlé |
| `Notification` | Notification envoyée | `recipient_user_id`, `template_code`, `title`, `body`, `channel`, `status`, `sent_at`, `read_at`, `data_json` | Statut `queued`, `sent`, `failed`, `read` ; aucune fuite inter-tenant |
| `NotificationPreference` | Préférences | `user_id`, `notification_type`, `in_app`, `push`, `email`, `sms`, `whatsapp` | P2 ; communications obligatoires non désactivables |
| `Document` | Fichier stocké | `owner_type`, `owner_id`, `category`, `original_filename`, `mime_type`, `size_bytes`, `storage_key`, `checksum`, `access_level`, `uploaded_by`, `retention_until`, `status` | Type/taille limités ; antivirus ; URL signée ; statut `uploaded`, `scanned`, `quarantined`, `available`, `deleted` |
| `ExportJob` | Export asynchrone | `requested_by`, `report_type`, `filters_json`, `format`, `status`, `document_id`, `requested_at`, `completed_at`, `error` | Statut `queued`, `running`, `completed`, `failed` ; accès contrôlé |
| `AuditLog` | Journal d'audit | `tenant_id` (null = plateforme), `actor_user_id`, `actor_type`, `action`, `resource_type`, `resource_id`, `old_value_json`, `new_value_json`, `ip`, `user_agent`, `device_id`, `request_id`, `created_at` | Append-only ; aucune mise à jour/suppression applicative |

---

## 6. ERD — diagrammes Mermaid

> **Lecture.** `School` est en 1:1 avec `Tenant` au MVP. Les relations tracées depuis
> `School` représentent le rattachement au tenant lorsque l'entité porte `tenant_id` ;
> elles ne créent pas de clé étrangère vers `School` si l'entité est tenant-scopée.
> Les cardinalités exactes et les clés composites seront fixées en Phase 4.

### 6.1 Socle SaaS, IAM et tenants

```mermaid
erDiagram
    TENANT_APPLICATION ||--o| TENANT : "devient"
    TENANT ||--o{ TENANT_STATUS_HISTORY : "historise"
    TENANT ||--o{ TENANT_MEMBERSHIP : "regroupe"
    USER ||--o{ TENANT_MEMBERSHIP : "appartient"
    USER ||--o{ SESSION : "ouvre"
    USER ||--o{ GLOBAL_ROLE_ASSIGNMENT : "recoit"
    SESSION ||--o{ REFRESH_TOKEN : "emet"
    USER ||--o{ MFA_CREDENTIAL : "configure"

    TENANT_MEMBERSHIP ||--o{ USER_ROLE : "porte"
    ROLE ||--o{ USER_ROLE : "attribue"
    USER_ROLE ||--o{ USER_ROLE_SCOPE : "borne"
    ROLE ||--o{ ROLE_PERMISSION : "accorde"
    PERMISSION ||--o{ ROLE_PERMISSION : "compose"
    TENANT ||--o{ TENANT_INVITATION : "invite"

    TENANT ||--o{ SUBSCRIPTION : "souscrit"
    SUBSCRIPTION_PLAN ||--o{ SUBSCRIPTION : "definit"
    SUBSCRIPTION_PLAN ||--o{ PLAN_MODULE : "inclut"
    MODULE ||--o{ PLAN_MODULE : "compose"
    TENANT ||--o{ SAAS_INVOICE : "facture"
    SAAS_INVOICE ||--o{ SAAS_INVOICE_LINE : "detaillee"
    SAAS_INVOICE ||--o{ SAAS_PAYMENT : "reglee"
    PLATFORM_EXCHANGE_RATE ||--o{ SAAS_PAYMENT : "convertit"
    TENANT ||--o{ SUPPORT_ACCESS_GRANT : "autorise"
    USER ||--o{ SUPPORT_ACCESS_GRANT : "beneficie"
```

### 6.2 École, structure académique et personnes

```mermaid
erDiagram
    TENANT ||--|| SCHOOL : "identifie"
    SCHOOL ||--o{ CAMPUS : "possede"
    SCHOOL ||--o{ ACADEMIC_YEAR : "ouvre"
    ACADEMIC_YEAR ||--o{ PERIOD : "decoupe"
    PERIOD ||--o{ PERIOD : "sous-periode"

    SCHOOL ||--o{ EDUCATION_LEVEL : "propose"
    EDUCATION_LEVEL ||--o{ CYCLE : "contient"
    CYCLE ||--o{ GRADE : "contient"
    EDUCATION_LEVEL ||--o{ SECTION : "definit"
    GRADE ||--o{ GRADE_SECTION : "propose"
    SECTION ||--o{ GRADE_SECTION : "specialise"

    ACADEMIC_YEAR ||--o{ CLASS : "ouvre"
    GRADE ||--o{ CLASS : "instancie"
    SECTION ||--o{ CLASS : "specialise"
    CAMPUS ||--o{ CLASS : "heberge"
    ACADEMIC_YEAR ||--o{ SUBJECT_OFFERING : "offre"
    GRADE ||--o{ SUBJECT_OFFERING : "decline"
    SUBJECT ||--o{ SUBJECT_OFFERING : "compose"
    CLASS ||--o{ CLASS_SUBJECT : "suit"
    SUBJECT_OFFERING ||--o{ CLASS_SUBJECT : "instancie"
    CAMPUS ||--o{ ROOM : "equipe"
    EDUCATION_LEVEL ||--o{ TIME_SLOT : "planifie"

    TENANT ||--o{ PERSON : "contient"
    PERSON ||--o| STUDENT : "profil"
    PERSON ||--o| GUARDIAN : "profil"
    PERSON ||--o| EMPLOYEE : "profil"
    PERSON ||--o| TEACHER : "profil"
    STUDENT ||--o| STUDENT_MEDICAL_INFO : "sante"
    GUARDIAN ||--o{ GUARDIAN_STUDENT : "lien"
    STUDENT ||--o{ GUARDIAN_STUDENT : "lien"
    EMPLOYEE ||--o{ CONTRACT : "signe"
    CONTRACT_TYPE ||--o{ CONTRACT : "type"
    CONTRACT ||--o{ SALARY_REVISION : "revele"

    STUDENT ||--o{ ENROLLMENT : "inscrit"
    ACADEMIC_YEAR ||--o{ ENROLLMENT : "concerne"
    CLASS ||--o{ ENROLLMENT : "accueille"
    ENROLLMENT ||--o{ ENROLLMENT_CLASS_HISTORY : "historise"
```

### 6.3 Enseignement, présences et évaluation

```mermaid
erDiagram
    CLASS ||--o{ HOMEROOM_ASSIGNMENT : "titulaire"
    TEACHER ||--o{ HOMEROOM_ASSIGNMENT : "assume"
    CLASS_SUBJECT ||--o{ TEACHING_ASSIGNMENT : "affecte"
    TEACHER ||--o{ TEACHING_ASSIGNMENT : "enseigne"
    ACADEMIC_YEAR ||--o{ TIMETABLE : "planifie"
    CLASS ||--o{ TIMETABLE : "possede"
    TIMETABLE ||--o{ TIMETABLE_ENTRY : "contient"
    CLASS_SUBJECT ||--o{ TIMETABLE_ENTRY : "planifie"
    TEACHING_ASSIGNMENT ||--o{ TIMETABLE_ENTRY : "alimente"
    ROOM ||--o{ TIMETABLE_ENTRY : "accueille"
    TIME_SLOT ||--o{ TIMETABLE_ENTRY : "place"
    TIMETABLE_ENTRY ||--o{ SUBSTITUTION : "remplace"

    CLASS ||--o{ ATTENDANCE_SESSION : "appelle"
    ACADEMIC_YEAR ||--o{ ATTENDANCE_SESSION : "couvre"
    ATTENDANCE_SESSION ||--o{ ATTENDANCE_RECORD : "note"
    ENROLLMENT ||--o{ ATTENDANCE_RECORD : "concerne"
    ENROLLMENT ||--o{ ABSENCE_JUSTIFICATION : "justifie"

    ACADEMIC_YEAR ||--o{ EVALUATION_CATEGORY : "definit"
    ACADEMIC_YEAR ||--o{ ASSESSMENT_SCHEME : "parametre"
    ACADEMIC_YEAR ||--o{ RANKING_RULE : "classe"
    ASSESSMENT_SCHEME ||--o{ CATEGORY_WEIGHT : "pondere"
    EVALUATION_CATEGORY ||--o{ CATEGORY_WEIGHT : "pese"
    CLASS_SUBJECT ||--o{ EVALUATION : "evalue"
    PERIOD ||--o{ EVALUATION : "situe"
    EVALUATION_CATEGORY ||--o{ EVALUATION : "classe"
    EXAM ||--o{ EVALUATION : "regroupe"
    EVALUATION ||--o{ NOTE : "produit"
    ENROLLMENT ||--o{ NOTE : "recoit"
    NOTE ||--o{ NOTE_REVISION : "corrige"

    ENROLLMENT ||--o{ SUBJECT_RESULT : "calcule"
    CLASS_SUBJECT ||--o{ SUBJECT_RESULT : "produit"
    PERIOD ||--o{ SUBJECT_RESULT : "couvre"
    ENROLLMENT ||--o{ REPORT_CARD : "recoit"
    REPORT_CARD_TEMPLATE ||--o{ REPORT_CARD : "gabarit"
    REPORT_CARD ||--o{ REPORT_CARD_LINE : "detaillee"
    CLASS_SUBJECT ||--o{ REPORT_CARD_LINE : "trace"
    SUBJECT ||--o{ REPORT_CARD_LINE : "compose"
    REPORT_CARD ||--o{ REPORT_CARD_AMENDMENT : "corrige"
    APPRECIATION_SCALE ||--o{ REPORT_CARD_LINE : "apprecie"
```

### 6.4 Finance et paie

```mermaid
erDiagram
    ACADEMIC_YEAR ||--o{ FEE : "tarife"
    FEE ||--o{ FEE_APPLICABILITY : "s applique"
    FEE ||--o{ FEE_INSTALLMENT_TEMPLATE : "echelonne"
    STUDENT ||--o{ DISCOUNT : "beneficie"
    FEE ||--o{ DISCOUNT : "reduit"

    ENROLLMENT ||--o{ INVOICE : "facture"
    INVOICE ||--o{ INVOICE_LINE : "detaillee"
    INVOICE ||--o{ INVOICE_INSTALLMENT : "echelonnee"
    INVOICE ||--o{ PAYMENT_ALLOCATION : "reglee"
    PAYMENT ||--o{ PAYMENT_ALLOCATION : "affecte"
    EXCHANGE_RATE ||--o{ PAYMENT : "convertit"
    EXCHANGE_RATE ||--o{ PAYMENT_ALLOCATION : "fige"
    PAYMENT ||--o{ REFUND : "rembourse"
    PAYMENT ||--o| STUDENT_CREDIT : "genere"
    ACADEMIC_YEAR ||--o{ EXPENSE : "impute"
    EXPENSE_CATEGORY ||--o{ EXPENSE : "classe"
    EXCHANGE_RATE ||--o{ EXPENSE : "convertit"

    EMPLOYEE ||--o{ PAYROLL_ITEM : "paye"
    CONTRACT ||--o{ PAYROLL_ITEM : "base"
    PAYROLL_RUN ||--o{ PAYROLL_ITEM : "contient"
    PAYROLL_ITEM ||--o{ PAYROLL_ITEM_DETAIL : "detaillee"
    PAYROLL_ITEM ||--o| PAYSLIP : "documente"
    PAYROLL_RUN ||--o| PAYROLL_PAYMENT : "regle"
    EXCHANGE_RATE ||--o{ PAYROLL_PAYMENT : "convertit"
    SALARY_COMPONENT ||--o{ PAYROLL_ITEM_DETAIL : "compose"
    EMPLOYEE ||--o{ EMPLOYEE_ADVANCE : "emprunte"
```

### 6.5 Support, documents et audit

```mermaid
erDiagram
    BOOK ||--o{ BOOK_COPY : "exemplaire"
    BOOK_COPY ||--o{ LOAN : "pret"
    PERSON ||--o{ LOAN : "emprunte"

    USER ||--o{ NOTIFICATION : "recoit"
    NOTIFICATION_TEMPLATE ||--o{ NOTIFICATION : "gabarit"
    USER ||--o{ DEVICE_TOKEN : "enregistre"
    USER ||--o{ NOTIFICATION_PREFERENCE : "configure"

    DOCUMENT }o--|| TENANT : "appartient"
    REPORT_CARD ||--o| DOCUMENT : "pdf"
    PAYMENT ||--o| DOCUMENT : "recu"
    PAYSLIP ||--o| DOCUMENT : "pdf"
    EXPORT_JOB ||--o| DOCUMENT : "export"

    TENANT ||--o{ AUDIT_LOG : "trace"
    USER ||--o{ AUDIT_LOG : "agit"
```

> Les cardinalités exactes (0..1, 1..*, etc.) et les contraintes de clés étrangères
> composites seront formalisées dans la Phase 4. Les diagrammes ci-dessus constituent
> l'ERD de référence de la Phase 3.

---

## 7. Invariants et contraintes majeures

| ID | Invariant | Application |
|---|---|---|
| DM-INV-001 | Toute entité métier possède un `tenant_id` non nul et immuable. | Application + base |
| DM-INV-002 | Une clé étrangère entre entités métier ne peut franchir un tenant. | Contraintes composites + RLS |
| DM-INV-003 | Une classe est unique par (année, grade, section, parallèle). | Contrainte unique |
| DM-INV-004 | Une seule année scolaire est `active` par école. | Index partiel unique |
| DM-INV-005 | Les périodes sœurs ne se chevauchent pas. | Validation transactionnelle |
| DM-INV-006 | Au plus une inscription active par élève et par année. | Index partiel unique |
| DM-INV-007 | La classe d'une inscription appartient à la même année et à la même école. | Clé composite / validation |
| DM-INV-008 | Au plus un titulaire actif par classe à une date donnée. | Contrainte d'exclusion temporelle |
| DM-INV-009 | Une affectation active est unique par (classe, matière, année). | Index partiel unique |
| DM-INV-010 | Une entrée d'emploi du temps ne crée aucun conflit enseignant/classe/salle. | Service + contrainte temporelle |
| DM-INV-011 | Une session de présence a un enregistrement unique par élève. | Unique (session, enrollment) |
| DM-INV-012 | Une note est unique par (évaluation, élève) et bornée par la note maximale. | Unique + check |
| DM-INV-013 | Un bulletin publié est immuable ; correction uniquement par avenant. | Statut + service |
| DM-INV-014 | Une allocation de paiement ne dépasse ni le paiement ni le solde de la facture. | Validation transactionnelle |
| DM-INV-015 | La somme des allocations d'un paiement ≤ son montant. | Agrégat + service |
| DM-INV-016 | Un taux utilisé par une transaction est immuable. | Statut `locked` |
| DM-INV-017 | Un cycle de paie n'a qu'un paiement et ne peut être payé deux fois. | Unique + idempotence |
| DM-INV-018 | L'approbateur d'une paie n'est pas son créateur ou bénéficiaire. | Service + permission |
| DM-INV-019 | Un rôle de tenant ne contient aucune permission globale SaaS. | Contrainte + service |
| DM-INV-020 | Un acteur ne peut attribuer une permission qu'il ne possède pas. | Service |
| DM-INV-021 | Un lien parent-enfant actif est unique. | Unique |
| DM-INV-022 | Un parent n'accède qu'aux élèves liés et actifs. | Service + RLS |
| DM-INV-023 | Les écritures financières validées ne sont jamais supprimées. | Statut + audit |
| DM-INV-024 | Une entité historique est archivée, pas écrasée. | Politique de suppression |
| DM-INV-025 | Le bulletin publié correspond exactement au snapshot généré. | Checksum + stockage |
| DM-INV-026 | Une version de template utilisée est immuable. | Version + hash |
| DM-INV-027 | Le journal d'audit est append-only. | Permissions DB |
| DM-INV-028 | Un utilisateur ne peut pas s'auto-attribuer un rôle non autorisé. | Service |
| DM-INV-029 | La numérotation des factures/reçus ne recule jamais. | Séquence transactionnelle |
| DM-INV-030 | Un paiement ne peut être saisi hors ligne. | Client + API |
| DM-INV-031 | Un e-mail de connexion est unique ; un e-mail familial partagé donne un compte unique. | Unique global + validation |
| DM-INV-032 | Une invitation est à usage unique et expire. | Token hash + statut |
| DM-INV-033 | Une affectation, une entrée d'emploi du temps ou une évaluation ne peut viser qu'un `ClassSubject` actif, cohérent avec la classe, l'année, le grade et la section. | Validation transactionnelle |
| DM-INV-034 | Une note ne peut concerner qu'un élève inscrit et actif dans la classe de l'évaluation à la date de celle-ci. | Validation + historique d'inscription |
| DM-INV-035 | Un bulletin ne peut référencer qu'une inscription, une année et une période cohérentes. | Clés + validation |
| DM-INV-036 | Le nombre de lignes d'un bulletin égale le nombre de `ClassSubject` actives de la classe, sauf exclusion explicitement tracée ; les cours optionnels sont inclus ; aucune liste de branches n'est codée en dur. | Service + snapshot |
| DM-INV-037 | Chaque cours a un coefficient effectif > 0 (`ClassSubject.coefficient_override` sinon `SubjectOffering.coefficient`) ; le total général pondéré est Σ(total × coefficient) et le maximum général Σ(maximum × coefficient) ; le pourcentage en découle. | Validation + calcul |
| DM-INV-038 | Les coefficients effectifs, maxima, formule, règle de classement, arrondi et décision sont figés dans le snapshot du bulletin publié et ne peuvent pas être recalculés rétroactivement. | Snapshot + statut |
| DM-INV-039 | Toutes les lignes d'un bulletin utilisent la même année, la même période et la même version de template. | Clés + validation |
| DM-INV-040 | Le nombre de branches peut varier par niveau, section et classe ; aucun nombre fixe n'est supposé par le modèle, le template ou le calcul. | Conception + tests |
| DM-INV-041 | Un cours optionnel propre à une classe est représenté par un `ClassSubject` avec `is_optional = true` ; il est inclus dans le nombre de branches et dans les totaux. | Modèle + validation |
| DM-INV-042 | En cas d'égalité de pourcentage général pondéré, les élèves sont classés par ordre alphabétique (nom, puis prénom, puis post-nom) ; le pourcentage général affiché est arrondi à une décimale, sans arrondi intermédiaire. | Service + snapshot |
| DM-INV-043 | `RDC-REF-V1` est immuable dès qu'un bulletin publié l'utilise ; chaque bulletin conserve `format_code`, `template_version`, `checksum` et son snapshot ; un spécimen officiel ultérieur crée une nouvelle version sans réécriture rétroactive. | Version + checksum + snapshot |
| DM-INV-044 | Le pourcentage annuel utilise par défaut Σ(total × coefficient) annuels ÷ Σ(max × coefficient) annuels × 100 ; toute autre règle autorisée est explicitement configurée, affichée et snapshotée. Aucun total annuel n'est inventé si la règle manque. | Calcul + snapshot |
| DM-INV-045 | Les seuils et libellés de décision proviennent de `DecisionRule` ; aucun libellé ni seuil n'est codé en dur ; la règle complète est snapshotée dans le bulletin publié. | Validation + snapshot |
| DM-INV-046 | Le repêchage n'est affiché que si le schéma d'évaluation l'active ; sa note, son total et son pourcentage rectifiés sont snapshotés. S'il est inactif, aucune colonne ni mention n'apparaît. | Configuration + snapshot |

---

## 8. Machines à états

### 8.1 Tenant

```mermaid
stateDiagram-v2
    [*] --> pending
    pending --> active: validation + activation
    pending --> rejected: refus
    active --> past_due: impayé
    past_due --> active: régularisation
    past_due --> suspended: fin de grâce
    suspended --> active: régularisation
    active --> archived: procédure
    suspended --> archived: procédure
    archived --> [*]
```

### 8.2 Cycle de vie d'une année et d'une inscription

| Entité | États | Transitions autorisées |
|---|---|---|
| `AcademicYear` | `planned` → `active` → `closed` → `archived` | Activation si aucune autre active ; clôture après validation ; réouverture exceptionnelle auditée |
| `Enrollment` | `draft` → `active` → `transferred` / `withdrawn` / `completed` → `archived` | Activation si classe valide ; transfert si classe cible ; retrait motivé ; fin d'année → `completed` |
| `Class` | `planned` → `active` → `locked` → `archived` | Suppression interdite si dépendances |

### 8.3 Note et bulletin

```mermaid
stateDiagram-v2
    [*] --> draft
    draft --> submitted: enseignant soumet
    submitted --> validated: contrôle
    validated --> published: publication
    published --> corrected: correction motivée
    corrected --> published: nouvelle version
    published --> [*]
```

| Entité | États | Règles |
|---|---|---|
| `Note` | `draft`, `submitted`, `validated`, `published`, `corrected` | Période ouverte pour saisie ; permission + motif pour correction après publication |
| `ReportCard` | `draft`, `generated`, `reviewed`, `published`, `amended` | Publication verrouille la période ; avenant pour correction ; snapshot immuable |
| `Invoice` | `draft`, `issued`, `partially_paid`, `paid`, `overdue`, `void` | Statut dérivé des paiements et échéances ; annulation par contre-écriture |
| `Payment` | `recorded`, `validated`, `reversed`, `refunded` | Jamais supprimé ; remboursement partiel possible |
| `PayrollRun` | `draft`, `calculated`, `approved`, `paid`, `closed`, `cancelled` | Modification interdite après `approved` ; un seul paiement |
| `Subscription` | `trial`, `active`, `past_due`, `suspended`, `cancelled`, `expired` | Piloté par dates et paiements ; données conservées |
| `Document` | `uploaded`, `scanned`, `quarantined`, `available`, `deleted` | `quarantined` si analyse échouée ; suppression logique |

---

## 9. Modèle bi-devise et gouvernance du taux

### 9.1 Règles de représentation

1. Tout montant est stocké en **unité mineure entière** + code devise. Aucun flottant.
2. La devise de référence du tenant (`Tenant.base_currency`) sert aux rapports
   consolidés ; elle ne remplace pas la devise d'origine. Le `School` hérite de cette
   devise afin d'éviter une double source de vérité.
3. Chaque transaction financière conserve :
   - son montant et sa devise d'origine ;
   - le taux utilisé (`ExchangeRate` snapshot) ;
   - son équivalent dans la devise de référence au moment de la transaction.
4. Un taux est défini par `(from_currency, to_currency, rate, effective_at)`.
   `rate` exprime combien d'unités de `to_currency` valent 1 unité de `from_currency`.
5. Un taux est saisi et validé par le comptable. Il devient `locked` dès qu'il est
   utilisé par une transaction ; il n'est plus modifiable.
6. Une correction de taux crée un nouveau taux avec une nouvelle date d'effet ;
   aucun historique n'est recalculé.
7. Les rapports bi-devise indiquent le taux (ou le taux moyen pondéré) utilisé ;
   aucune somme consolidée sans taux n'est présentée.
8. Les remboursements et annulations utilisent le taux d'origine du paiement, pas le
   taux courant, afin de préserver l'équilibre comptable.

### 9.2 Flux de conversion d'un paiement CDF sur une facture USD

```mermaid
flowchart LR
    A[Facture USD 100] --> B[Paiement CDF 250 000]
    B --> C[Taux validé 1 USD = 2 500 CDF]
    C --> D[Équivalent 100 USD]
    D --> E[Allocation facture 100 USD]
    E --> F[Reçu mentionnant CDF et USD]
    F --> G[Audit + snapshot du taux]
```

### 9.3 Champs de contrôle

| Entité | Snapshot | Immuabilité |
|---|---|---|
| `Payment` | `exchange_rate_id`, `base_amount_minor` | Paiement validé non modifiable |
| `PaymentAllocation` | `amount_payment_minor`, `amount_invoice_minor`, `amount_base_minor`, `exchange_rate_id` | Allocation figée |
| `Expense` | `rate_id`, `base_amount_minor` | Dépense approuvée/payée figée |
| `PayrollItem` | `currency`, `exchange_rate_id`, `base_net_minor` | Cycle approuvé figé |
| `SaasPayment` | `platform_rate_id`, `base_amount_usd_minor` | Paiement validé figé |

---

## 10. Bulletin officiel RDC — modèle détaillé

### 10.1 Structure cible

Le bulletin de référence `RDC-REF-V1` est un **document versionné** produit à partir
des résultats d'une période, d'un semestre ou de l'année :

- en-tête administratif : RDC, ministère, province éducationnelle, école et code,
  identification de l'élève, classe, section, année scolaire, numéro de permis ;
- tableau par **branche** (matière), avec un **nombre de branches variable** selon le
  niveau, la section et la classe, **y compris les cours optionnels propres à la
  classe** ;
- **coefficient de pondération** par branche, utilisé dans le total général ;
- **deux semestres**, chacun composé de **deux périodes de travaux journaliers**,
  puis d'un **examen**, puis d'un **total** ;
- colonnes de **maxima** par branche et par colonne ;
- **examen de repêchage**, **total général pondéré**, **pourcentage** ;
- bas de bulletin : maxima généraux, totaux, pourcentage, décision
  (libellé configuré dans `DecisionRule`), place et effectif, application, conduite,
  signatures et sceau.

> **Décision PO (2026-10-17)** : en l'absence de spécimen officiel, `RDC-REF-V1` est
> adopté par délégation comme format de référence interne, versionné et non
> certifié. Un spécimen officiel ultérieur donnera lieu à une nouvelle version de
> format ; les bulletins publiés conservent leur version et leur snapshot. Les
> libellés, maxima, règles de repêchage et seuils restent configurables et
> snapshotés, jamais inventés dans le code.

### 10.2 Chaîne de calcul

```mermaid
flowchart TD
    A[Période ouverte] --> B[Évaluations TJ et Examens]
    B --> C[Notes par élève et par branche]
    C --> D[Totaux par catégorie et période]
    D --> E[Total branche / maximum]
    E --> F[Coefficient de la branche]
    F --> G[Points pondérés et moyenne générale]
    G --> H[Pourcentage et appréciation]
    H --> I[Rang et statistiques de classe]
    I --> J[Génération du bulletin - brouillon]
    J --> K[Vérification et publication]
    K --> L[Snapshot immuable + PDF]
    L --> M[Notification parents/élèves]
```

### 10.3 Mapping modèle → bulletin

| Élément du bulletin | Source dans le modèle |
|---|---|
| En-tête école/province/code | `School` + `SchoolSetting` |
| Identité et permis de l'élève | `Person`, `Student`, `Enrollment` |
| Classe, section, année | `Class`, `Section`, `AcademicYear` |
| Branches | `ClassSubject` (obligatoires + optionnels) / `Subject` — **liste dynamique, N variable** |
| Cours optionnel | `ClassSubject.is_optional = true`, inclus dans N et les totaux |
| Coefficient de branche | `ClassSubject.coefficient_override` sinon `SubjectOffering.coefficient` → snapshot `ReportCardLine.coefficient` |
| Travaux journaliers | `Evaluation` de catégorie `continuous`, agrégées par période |
| Examens | `Evaluation` de catégorie `exam` |
| Maxima | `AssessmentScheme` + `CategoryWeight` + `Evaluation.max_score` + configuration du template |
| Totaux et pourcentage | `SubjectResult` / `ReportCardLine` |
| Total général pondéré | Σ(`total × coefficient`) / Σ(`max × coefficient`) |
| Repêchage | `Evaluation` de catégorie `remedial` |
| Rang et effectif | `RankingRule` (ex æquo alphabétique) + calcul de classe au moment de la génération |
| Décision | `DecisionRule` + snapshot annuel |
| Conduite/application | Appréciations saisies et snapshotées |
| Signatures | Noms des enseignants + espace de signature du template |
| Sceau | Rendu du template / impression |

### 10.4 Templates et versions

- `ReportCardTemplate` porte un `format_code` (`RDC-REF-V1` pour la référence
  actuelle), un `version`, un `checksum`, un `conformity_status` (`reference` ou
  `certified`) et un `layout_schema_json`.
- **Décision PO (2026-10-17)** : `RDC-REF-V1` est adopté comme référence interne
  par délégation, en l'absence de spécimen officiel. Il n'est pas déclaré certifié.
- Un spécimen officiel ultérieur crée `RDC-REF-V2` (ou une version suivante) ; une
  version utilisée par un bulletin publié est **immuable** et reste reproductible.
- Le template supporte `annual_aggregation`
  (`annual_weighted_percentage` par défaut, `average_semester_percentages` en
  option), l'affichage conditionnel du repêchage (`supports_remedial`) et la
  pagination (`supports_page_breaks`).
- Le template **répète dynamiquement la ligne de branche** : il ne contient aucune
  liste de matières ni aucun nombre de branches codé en dur
  (`dynamic_subject_rows = true`).
- Le template supporte un rendu HTML/PDF et un PDF d'impression aligné sur le
  support cartonné.
- Les champs configurables (logo, signatures, mentions, dimensions) sont séparés
  des champs de structure du format.
- Un bulletin publié conserve le `format_code`, le `template_version` et le
  `snapshot_json` ; même si un nouveau modèle sort, l'ancien bulletin reste
  reproductible à l'identique.

### 10.5 Snapshot de bulletin

`ReportCard.snapshot_json` contient au minimum :

- identité de l'élève et métadonnées de l'école ;
- année, période, classe, section ;
- **nombre de branches (`subject_count`)** et **coefficient effectif de chaque
  branche** ;
- **cours optionnels** identifiés (`is_optional`) et inclus dans les totaux ;
- lignes par branche avec valeurs par catégorie, maxima, totaux, pourcentage,
  coefficient effectif, points pondérés, maximum pondéré, appréciation, rang ;
- **total général pondéré, maximum général pondéré, pourcentage général** et
  **formule/version de calcul** utilisée ;
- **règle annuelle** et pourcentage annuel si le bulletin est annuel ;
- **règle de classement et arrondi** : ex æquo alphabétique, une décimale ;
- **décision** : seuils, libellés configurés et résultat ;
- **repêchage** : activation, notes, total et pourcentage rectifiés ;
- statistiques de classe (effectif, moyenne, min, max, rang) ;
- absences, retards, conduite, application ;
- décision et mentions ;
- `format_code`, `template_version`, `conformity_status`, date de génération, auteur ;
- empreinte (checksum) du document.

> Le snapshot est la source de vérité du bulletin publié ; il ne dépend pas des
> données opérationnelles qui pourraient évoluer ensuite.

### 10.6 Support officiel

Le logiciel ne produit pas le **carton sécurisé** lui-même. Il produit :

- les données et le PDF conformes au modèle officiel ;
- une mise en page compatible avec l'impression sur le support officiel ;
- un registre des numéros/séries si l'école les gère ;
- une trace de publication et de retrait éventuel.

L'impression sur support cartonné et la codification par couleur restent des
opérations de l'école ou de l'autorité compétente, à documenter dans le runbook
d'exploitation.

### 10.7 Pondération des cours et nombre variable de branches

#### Principe

Le bulletin ne contient **aucune liste de branches ni aucun nombre de branches
prédéfini**. Il est construit à partir des `ClassSubject` actives de la classe :

- **N = nombre de cours actifs de la classe** ; N peut varier d'un niveau, d'une
  section et d'une classe à l'autre (par exemple 7 cours en scientifique, 9 en
  commerciale, plus les **cours optionnels propres à la classe**).
- Les cours obligatoires sont instanciés depuis les `SubjectOffering` du
  grade/section/année ; les cours optionnels sont ajoutés à la classe via
  `ClassSubject` avec `is_optional = true`. Ils comptent dans N et dans les totaux.
- La liste est figée au moment de la génération du bulletin. L'ajout ou la
  désactivation d'un cours après publication ne modifie pas les bulletins
  antérieurs ; un nouveau bulletin ou un avenant est nécessaire.
- Chaque cours porte un **coefficient effectif** : `ClassSubject.coefficient_override`
  s'il est renseigné, sinon `SubjectOffering.coefficient`. Valeur décimale > 0 ;
  elle peut donc être ajustée pour un cours optionnel ou une classe particulière.
- Les **maxima** par cours et par catégorie (TJ, examen, repêchage) restent
  configurables séparément ; ils déterminent les colonnes officielles du bulletin.
- Le **coefficient** ne remplace pas les maxima : il pondère la contribution du
  cours dans le total général.

#### Formule de référence

Pour chaque cours *i* :

- `total_i` = somme des points obtenus dans le cours pour la période ;
- `max_i` = somme des maxima du cours pour la période ;
- `pct_i = total_i / max_i × 100` ;
- `coefficient_i` = coefficient effectif (`ClassSubject` sinon `SubjectOffering`) ;
- `points_pondérés_i = total_i × coefficient_i` ;
- `max_pondéré_i = max_i × coefficient_i`.

Pour le bulletin :

- `total_général_pondéré = Σ points_pondérés_i` ;
- `maximum_général_pondéré = Σ max_pondéré_i` ;
- `pourcentage_général = total_général_pondéré / maximum_général_pondéré × 100`.

Formule équivalente sur les pourcentages :
`pourcentage_général = Σ(pct_i × coefficient_i) / Σ(coefficient_i)`.

> Si tous les maxima sont identiques, les deux formules donnent le même pourcentage.
> Lorsque les maxima diffèrent (ex. 20 pour un cours, 40 pour un autre), le calcul
> pondéré par les maxima évite qu'un cours sur 40 pèse automatiquement deux fois
> plus qu'un cours sur 20 indépendamment de son coefficient.

#### Exemple avec N = 3, dont un cours optionnel

| Cours | Optionnel | Total | Maximum | Pourcentage | Coefficient effectif | Points pondérés | Maximum pondéré |
|---|---|---:|---:|---:|---:|---:|---:|
| Mathématiques | Non | 16 | 20 | 80 % | 2 | 32 | 40 |
| Français | Non | 12 | 20 | 60 % | 1 | 12 | 20 |
| Informatique | **Oui** | 15 | 20 | 75 % | 1,5 | 22,5 | 30 |
| **Total** | | | | | **4,5** | **66,5** | **90** |

`pourcentage_général = 66,5 / 90 × 100 = 73,89 %`, affiché **73,9 %** (une décimale).

Si la classe ajoute un quatrième cours optionnel, le template ajoute une ligne, N
passe à 4 et les totaux sont recalculés : aucune modification du modèle ni du code
n'est nécessaire.

#### Rang, arrondi et ex æquo

- Le rang est calculé sur le **pourcentage général pondéré**, en ordre décroissant.
- **Ex æquo** : à pourcentage égal, les élèves sont départagés par **ordre
  alphabétique** (nom, puis prénom, puis post-nom), selon la collation française,
  insensible à la casse et aux accents. Le rang affiché suit cet ordre.
- **Arrondi** : le pourcentage général affiché est arrondi à **une décimale**
  (ex. 73,89 % → 73,9 %). Les calculs intermédiaires ne sont pas arrondis ; seules
  les valeurs affichées le sont. Les notes brutes conservent leur précision de
  saisie.
- La règle est portée par `RankingRule` (`tie_break = alphabetical`,
  `rounding_decimals = 1`) et snapshotée dans le bulletin.
- La décision s'appuie sur `DecisionRule` : seuil général pondéré et conditions par
  cours configurables. Les libellés (réussi, sous condition, non réussi ou
  équivalents) sont configurables et snapshotés ; aucun libellé ni seuil n'est codé
  en dur. La configuration est obligatoire avant publication.
- Un cours sans notes est signalé ; il ne peut pas être silencieusement compté comme
  zéro sans règle explicite.

#### Synthèse annuelle

Par défaut, le pourcentage annuel est calculé sur l'ensemble des semestres :

```text
pourcentage_annuel =
  Σ_semestres Σ_cours (total_cours × coefficient_cours)
  ─────────────────────────────────────────────────────── × 100
  Σ_semestres Σ_cours (max_cours × coefficient_cours)
```

- Cette formule pondère chaque semestre par ses maxima et coefficients réels ; si
  les semestres ont les mêmes maxima, elle équivaut à leur moyenne pondérée.
- Une règle alternative autorisée (`average_semester_percentages` : moyenne simple
  des pourcentages semestriels) peut être choisie dans le template.
- La règle utilisée et le pourcentage annuel sont affichés et snapshotés. Sans
  règle configurée, aucun total annuel n'est produit.

#### Repêchage

- Le repêchage est activé par `AssessmentScheme.remedial_enabled` et matérialisé par
  une `EvaluationCategory` de type `remedial`.
- S'il est actif, la note, le total et le pourcentage rectifiés sont calculés selon
  la règle configurée, affichés dans le bulletin et snapshotés.
- S'il est inactif, aucune colonne, ligne ou mention de repêchage n'apparaît.
- L'activation et le résultat sont figés dans le bulletin publié ; une modification
  ultérieure ne réécrit pas un bulletin antérieur.

#### Immuabilité

Les coefficients effectifs, maxima, formule, règle de classement, arrondi, rang,
effectif, règle annuelle, repêchage et décision utilisés sont figés dans
`ReportCard.snapshot_json` et `ReportCardLine`. Une modification ultérieure des
coefficients ne réécrit jamais un bulletin publié ; toute correction passe par un
`ReportCardAmendment`.

> **Décision PO (2026-10-17)** : le format `RDC-REF-V1`, la formule pondérée,
> l'ordre alphabétique des ex æquo, l'arrondi à une décimale et la synthèse annuelle
> par défaut sont actés. Un spécimen officiel ultérieur crée une nouvelle version
> de format, sans réécriture des bulletins publiés.

### 10.8 Format de référence `RDC-REF-V1`

Le modèle implémente le format adopté par délégation du Product Owner, documenté
dans [`docs/ux/report-card-design-proposal.md`](../ux/report-card-design-proposal.md) :

- **Support** : A4 portrait, noir et blanc, marges 10–12 mm, tableau 8–9 pt.
- **En-tête et identité** : pays, ministère, établissement, année, niveau, section,
  option, élève, matricule, permis, classe, effectif, titulaire, période.
- **Tableau** : une ligne par `ClassSubject` active ; colonnes Cours, Max, TJ1, TJ2,
  Examen, Repêchage (conditionnel), Total, %, Coefficient, Points pondérés, Max
  pondéré ; cours optionnels marqués `(O)`.
- **Maxima** : 10/10/20/40 par défaut ; variantes 20/20/40/80 ou valeurs propres à la
  branche, configurables.
- **Coefficients** : coefficient effectif par cours ; aucune table nationale codée
  en dur ; valeurs saisies par l'école et snapshotées.
- **Calculs** : formule pondérée semestrielle et annuelle ci-dessus, affichage à une
  décimale, sans arrondi intermédiaire.
- **Rang** : `RankingRule`, ex æquo alphabétique.
- **Décision** : `DecisionRule`, seuils et libellés configurés.
- **Bas de bulletin** : place/effectif, conduite, application, absences, signatures
  (titulaire, préfet/directeur, sceau), date, référence, pagination.
- **Versionnement** : code, version, checksum et `conformity_status = reference` ;
  immuable après premier usage publié.

---

## 11. Multi-tenancy et Row-Level Security

| Couche | Règle |
|---|---|
| Contexte | Le serveur résout le tenant depuis la session/membership ; aucun `tenant_id` client n'est accepté sans vérification. |
| Application | Toute requête métier est scopée par le module tenant ; rejet si contexte absent. |
| Base de données | `tenant_id` obligatoire ; contraintes composites ; RLS activée sur les tables métier. |
| Rôles DB | Le compte applicatif n'est pas superuser ; les politiques RLS s'appliquent. |
| Jobs | Chaque job porte un tenant et le vérifie avant d'écrire. |
| Cache | Clés Redis préfixées par tenant ; invalidation à la révocation d'appartenance. |
| Stockage | Préfixes S3 par tenant ; URLs signées de courte durée. |
| Audit | Chaque événement porte le tenant ou `null` pour la plateforme. |
| Tests | Jeu de tests croisés systématique (voir UC-SUP-001). |

**Cas particuliers**

- `User`, `Permission`, `SubscriptionPlan`, `Module`, `ReportCardTemplate` de
  référence (`RDC-REF-V1`, global, `tenant_id = null`) et `GlobalSetting` sont
  globaux (sans `tenant_id` ou avec `tenant_id` nullable selon l'entité) ; un tenant
  peut avoir ses propres versions de template.
- `Role` système a `tenant_id = null` ; il est global mais son assignation est
  tenant-scopée.
- `AuditLog` de plateforme a `tenant_id = null` ; l'accès est réservé aux rôles SaaS.
- Un utilisateur multi-tenant possède une `TenantMembership` par tenant et une
  `Person` par tenant (isolation de l'identité métier).

---

## 12. Cycle de vie, historique et rétention

### 12.1 Politique de suppression

| Catégorie | Politique |
|---|---|
| Entités de référence (frais, matières, sections) | Désactivation logique (`active = false`) ; suppression interdite si utilisées |
| Élèves, parents, employés, enseignants | Archivage ; restauration possible ; suppression physique soumise à la rétention |
| Classes, années | Archivage ; jamais de suppression avec dépendances |
| Notes, bulletins, paiements, factures, paies | Jamais de suppression ; correction/avenant/contre-écriture |
| Audit | Jamais de suppression applicative ; purge selon politique légale |
| Documents | Suppression logique ; fichier purgé selon rétention, audit conservé |

### 12.2 Rétention et anonymisation **[À VALIDER]**

- Données académiques : conservation longue (au moins la scolarité + délai légal).
- Données financières : conservation légale à définir avec un conseil congolais.
- Données médicales : durée limitée, accès restreint.
- Audit : conservation supérieure aux données opérationnelles.
- Anonymisation : procédure explicite, irréversible, sur demande légitime, avec audit.

### 12.3 Historique minimal

- Changement de classe : `EnrollmentClassHistory`.
- Changement de salaire : `SalaryRevision`.
- Changement de note : `NoteRevision` + `AuditLog`.
- Correction de bulletin : `ReportCardAmendment`.
- Affectations : dates de début/fin et statut.
- Contrats : dates et statut, jamais écrasés.
- Taux : nouveaux enregistrements, jamais de mutation.
- Rôles : `AuditLog` avec ancienne/nouvelle valeur.

### 12.4 Synchronisation hors ligne

Le serveur ne stocke pas la file d'attente mobile : celle-ci vit dans Room (Android)
et SwiftData (iOS). Le modèle serveur fournit les garanties nécessaires :

| Exigence | Traduction dans le modèle |
|---|---|
| Idempotence | `idempotency_key` sur les mutations rejouables (notes, présences, justificatifs) ; unicité côté serveur |
| Pas de doublon | Contrainte métier (`évaluation` + `élève`, `session` + `élève`) |
| Priorité serveur | Le serveur arbitre les conflits ; le client reçoit la version gagnante |
| Verrouillage | Période fermée → rejet explicite, pas de fusion silencieuse |
| Traçabilité | `client_mutation_id`, `recorded_at` et `synced_at` distinguent la saisie de la synchronisation |
| Paiements/paies | Jamais hors ligne (DM-INV-030) |
| États client | `SYNCED`, `PENDING`, `SYNCING`, `FAILED` — stockés côté client uniquement |

Les règles de résolution de conflit et les files seront détaillées en Phase 4
(architecture offline), sans modifier les invariants métier ci-dessus.

---

## 13. Audit

- `AuditLog` est la seule source d'historique transverse.
- Événements obligatoires : authentification sensible, changement de rôle/permission,
  création/désactivation d'utilisateur, modification de note, publication de
  bulletin, paiement, remboursement, annulation, salaire, paie, dépense, archivage/
  suppression d'élève, modification de configuration sensible, accès support.
- Chaque entrée contient l'acteur, le tenant, l'action, la ressource, les valeurs
  avant/après, l'IP, l'appareil, le `request_id` et l'horodatage.
- Les valeurs sensibles (mot de passe, secret MFA, numéro de compte bancaire complet)
  ne sont jamais stockées en clair dans l'audit.
- L'audit est consultable avec `audit.read` et exportable ; il n'est jamais modifiable
  par l'application.

---

## 14. Points ouverts et entrées manquantes

| ID | Point | Impact | Recommandation |
|---|---|---|---|
| DM-Q01 | **Spécimen officiel du bulletin RDC** (tous niveaux) | **Résolu par délégation PO (2026-10-17)** : le format `RDC-REF-V1` est adopté comme référence interne versionnée. Un spécimen officiel ultérieur donnera lieu à une nouvelle version, sans réécriture des bulletins publiés | Non |
| DM-Q02 | Maxima par branche, catégories et règles de repêchage | **Résolu v1** : maxima par défaut 10/10/20/40 (variantes 20/20/40/80 ou personnalisées) ; repêchage activable par `AssessmentScheme` ; valeurs propres à chaque école, snapshotées | Non |
| DM-Q03 | Seuils de décision et mentions | **Politique v1** : seuils et libellés configurés dans `DecisionRule`, aucun libellé ni seuil codé en dur ; configuration obligatoire avant publication | Non |
| DM-Q04 | Échelle de notation par défaut (ex. /20) | **Politique v1** : échelle configurable, aucun défaut imposé ; l'école configure avant la première évaluation ; les exemples du format utilisent /10, /20 et /40 | Non |
| DM-Q05 | Le modèle `Person` partagé est-il accepté ? | Impacte People/IAM | Recommandé : identité unique par tenant, profils multiples |
| DM-Q06 | Tout enseignant est-il obligatoirement un employé rémunéré ? | Impacte Teacher/Employee/Paie | Recommandé : `employee_id` obligatoire pour les enseignants payés, optionnel pour les bénévoles/stagiaires |
| DM-Q07 | Un tenant peut-il gérer plusieurs écoles ? | Impacte School/Tenant | MVP : une école par tenant ; multi-écoles en P2/P3 |
| DM-Q08 | Gestion des campus multiples | Impacte classes/élèves | MVP : campus par défaut + rattachement simple |
| DM-Q09 | Examens nationaux / Examen d'État | Impacte Exam et bulletin | MVP : export ; gestion complète P2 |
| DM-Q10 | Numéros de permis et registres officiels | Impacte Student/School | Champs prévus ; règles à valider |
| DM-Q11 | Politique de rétention et anonymisation | Impacte suppression | Conseil juridique congolais |
| DM-Q12 | Accès support SUPER_ADMIN | Impacte audit/sécurité | Autorisation explicite, durée limitée, trace |
| DM-Q13 | E-mail familial partagé par plusieurs parents | Impacte comptes et audit individuel | **Règle proposée** : un e-mail = un compte ; le compte familial gère tous les enfants liés. Deux parents distincts doivent utiliser deux adresses. À valider avec le PO |
| DM-Q14 | Un enseignant peut-il exercer dans plusieurs écoles/tenants ? | Impacte memberships multi-tenant | Recommandé : oui, via une `Person` et une appartenance distinctes par tenant |
| DM-Q15 | **Coefficients par cours et formule de moyenne** | **Résolu par délégation PO (2026-10-17)** : coefficients effectifs configurés par école (offre/classe), formule pondérée semestrielle et annuelle définie en § 10.7, arrondi à une décimale, ex æquo alphabétique. Aucune table nationale de coefficients n'est codée en dur ; les valeurs utilisées sont snapshotées | Non |

---

## 15. Traçabilité et suite

| Élément du modèle | Exigences PRD couvertes |
|---|---|
| Tenant, School, Subscription, SaaS | FR-SAAS-*, FR-SBS-*, BR-TEN-* |
| Structure académique | FR-ACD-*, BR-ACD-* |
| IAM, rôles, permissions | FR-IAM-*, FR-AUTH-*, BR-IAM-* |
| Person, Student, Guardian, Employee, Teacher | FR-STD-*, FR-TCH-*, FR-HR-*, BR-STD-*, BR-TCH-* |
| Enrollment, class history | FR-STD-005..008, BR-STD-02..07 |
| Attendance | FR-ATT-*, BR-ATT-* |
| Evaluation, Note, ReportCard | FR-EXM-*, FR-NOT-*, FR-RCP-*, BR-NOT-* |
| Bulletin adaptatif (nombre de cours, coefficients) | FR-RCP-014..017, DRC-016, DM-INV-036..040 |
| Timetable | FR-TTB-*, BR-TTB-* |
| Finance | FR-FIN-*, BR-FIN-* |
| Payroll | FR-PAY-*, BR-PAY-* |
| Documents, notifications, audit | FR-DOC-*, FR-NTF-*, FR-AUD-* |
| Offline | FR-OFF-* (le modèle de synchronisation sera précisé en Phase 4) |
| Multi-tenancy | MT-* |

**Validation** : le modèle est validé par le Product Owner le 2026-10-18 dans le
cadre de la Phase 11 (voir [validation Phase 11](../planning/validation-phase-11.md)).
L'[architecture](../architecture/architecture.md) est la référence technique du
MVP ; les points ouverts non bloquants sont suivis avant la story concernée.

> **Phases 1 à 11 validées.** Le développement (Phase 12) démarre au sprint S1,
> le 2026-11-09. Aucun code de production n'est écrit avant cette date.
