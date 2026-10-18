# PRD — SaaS de gestion d'établissements scolaires (RDC)

| Champ | Valeur |
|---|---|
| Document | Product Requirements Document (BMAD — Phase 2 : Analysis) |
| Version | 1.4 — Hébergement AWS `af-south-1`, paiements en ligne, frais configurables par le comptable et versions mobiles actés |
| Date | 2026-10-17 |
| Statut | **Validé (Phase 11, PO, 2026-10-18)** — périmètre MVP verrouillé ; voir [validation Phase 11](../planning/validation-phase-11.md) |
| Entrées | `docs/business/product-brief.md` v0.7 (décisions PO du 2026-10-17) |
| Documents liés | `docs/requirements/use-cases.md` |
| Public | Product Owner, architecte, UX, agent développeur (via backlog) |

> **Décisions déjà actées.** Pays : **RDC**. Devises : **USD et CDF**. Langue :
> **français uniquement**. Mobile : **parité fonctionnelle utile** Android/iOS
> (tâches utiles au rôle ; tâches administratives lourdes web-first), séquencement
> défini en Phase 9. **Bulletins : format officiel RDC, adaptatif au
> nombre de cours et à leur coefficient.** Architecture cible : monolithe modulaire
> Rust, multi-tenant strict, web Next.js, natifs Kotlin/Compose et Swift/SwiftUI.
>
> **Convention de priorité.** `P0` = indispensable au MVP ; `P1` = important ;
> `P2` = utile ; `P3` = futur. Le terme **« Grade »** désigne un **niveau scolaire**
> (1re primaire, 7e C.O.) ; une note d'évaluation est appelée **« Note »**.
> Le terme **« Tenant »** désigne l'établissement, frontière d'isolation des données.

---

## 1. Objet et portée

Ce PRD transforme la vision validée en exigences fonctionnelles et non
fonctionnelles testables. Il couvre l'ensemble du produit (MVP et au-delà), chaque
exigence étant priorisée. Il ne définit ni schéma de base de données, ni API détaillée,
ni code : ces éléments relèvent des Phases 3 et 4.

Le système doit permettre à plusieurs établissements congolais d'utiliser la même
plateforme avec des données totalement isolées, de gérer le cycle scolaire complet
(structure, inscriptions, vie scolaire, évaluation, bulletins, emplois du temps,
bibliothèque, finances, paie, rapports) et d'être administré par un back-office SaaS
(validation, abonnements, facturation, supervision).

---

## 2. Décisions, hypothèses et contraintes

### 2.1 Décisions actées

| ID | Décision | Conséquence |
|---|---|---|
| D1 | Marché initial : RDC | Conformité, calendrier, bulletins, paie et paiements ancrés en RDC |
| D2 | Devises USD et CDF | Toute opération financière porte une devise et un taux historisé ; rapports bi-devise |
| D3 | Interface en français uniquement | Textes centralisés, formats `dd/MM/yyyy`, séparateurs français ; i18n technique préparée |
| D4 | Parité fonctionnelle web / Android / iOS | Chaque exigence listée est due sur les trois clients, selon les permissions du rôle |
| D5 | Isolation multi-tenant stricte | Invariant de sécurité vérifié à chaque requête et en base |
| D6 | Auth : JWT + refresh rotatif, Argon2id | Sessions révocables, MFA pour les rôles sensibles, biométrie locale mobile |

### 2.2 Hypothèses à confirmer pendant la Phase 2

| ID | Hypothèse | Impact si fausse |
|---|---|---|
| H-01 | Les frais sont souvent libellés en USD et réglés en CDF (ou inversement) | Modèle financier à adapter |
| H-02 | Les écoles utilisent majoritairement espèces, virements et mobile money | Priorisation des intégrations |
| H-03 | Les barèmes et formats de bulletins varient entre établissements | Configuration et modèles multiples |
| H-04 | Les parents disposent majoritairement d'un smartphone Android | Priorité UX et canaux |
| H-05 | L'Examen d'État doit être géré ou exporté | Périmètre académique avancé |
| H-06 | Les écoles acceptent un hébergement cloud hors RDC | Localisation des données à revoir |
| H-07 | Les parents disposent d'une adresse e-mail valide et consultable au MVP ; un e-mail = un compte (un e-mail familial partagé donne un compte familial unique) | Les comptes parents et la communication seraient bloqués ; prévoir un accompagnement de création de compte et une règle claire pour les parents distincts |

### 2.3 Contraintes

- Multi-tenant strict ; aucune fuite inter-tenant tolérée.
- Permissions vérifiées côté serveur ; le client n'est jamais autoritaire.
- OWASP Top 10 appliqué ; uploads sécurisés ; secrets externalisés.
- Applications natives séparées ; Flutter et React Native interdits.
- Backend Rust / Axum / Tokio / SQLx / PostgreSQL / Redis / S3-compatible.
- Monolithe modulaire ; pas de microservices au MVP.
- Offline mobile limité aux parcours critiques au MVP (présences, notes,
  consultations), avec file d'attente idempotente.
- Montants financiers en unité mineure entière, jamais en flottant.

---

## 3. Glossaire

| Terme | Définition |
|---|---|
| **Tenant** | Établissement scolaire, frontière d'isolation des données et unité d'abonnement |
| **School** | Entité portant l'identité de l'établissement (nom, logo, adresse, niveaux) |
| **Campus** | Site géographique optionnel d'un établissement |
| **AcademicYear** | Année scolaire avec dates, statut et périodes |
| **Period** | Période d'évaluation (trimestre/semestre) configurable |
| **EducationLevel** | Maternelle, primaire ou secondaire |
| **Cycle** | Sous-ensemble d'un niveau (ex. cycle d'orientation, humanités) |
| **Grade** | Niveau scolaire (1re maternelle, 3e primaire, 7e C.O., 1re secondaire…) |
| **Section** | Filière/option du secondaire (Électronique, Construction…), configurable |
| **ParallelClass** | Indicateur de classe parallèle (A, B, C, D…), chaîne libre |
| **Class** | Classe d'une année : Grade + Section éventuelle + ParallelClass |
| **Enrollment** | Inscription d'un élève à une année scolaire, avec affectation de classe |
| **Guardian / Parent** | Responsable légal ou tuteur lié à un ou plusieurs élèves |
| **Employee** | Personne rémunérée par l'établissement, avec ou sans compte utilisateur |
| **User** | Compte d'authentification, distinct de l'employé et des rôles |
| **Role** | Ensemble de permissions assignable à un utilisateur, avec portée |
| **Permission** | Action atomique autorisée, identifiée par un code (`student.create`) |
| **TeachingAssignment** | Affectation enseignant + matière + classe + année + volume horaire |
| **HomeroomAssignment** | Titulaire principal d'une classe de maternelle/primaire |
| **Note** | Résultat d'une évaluation, lié à un élève, une matière et une période |
| **ReportCard** | Bulletin périodique généré et publié |
| **Payroll** | Cycle de paie calculé, validé et payé |
| **Base currency** | Devise de référence de l'établissement pour ses rapports |
| **Exchange rate** | Taux USD/CDF historisé, appliqué à une transaction |
| **Tenant context** | Contexte serveur immuable identifiant le tenant de la requête |
| **Idempotency key** | Clé client garantissant qu'une action n'est exécutée qu'une fois |

---

## 4. Acteurs

| Acteur | Contexte | Portée |
|---|---|---|
| SUPER_ADMIN | Éditeur SaaS | Global, back-office |
| SUPER_COMPTABLE | Éditeur SaaS | Global, finances de la plateforme |
| Promoteur | Établissement privé | Tenant, direction et abonnement |
| Préfet des études | Secondaire | Tenant, académique |
| Directeur | Maternelle/primaire | Tenant, établissement |
| Directeur des études | Secondaire | Tenant, académique |
| Directeur des disciplines | Secondaire | Tenant, vie scolaire |
| Surveillant | Secondaire | Classes affectées |
| Comptable | Établissement | Finances, paie |
| Bibliothécaire | Établissement | Bibliothèque |
| Enseignant | Établissement | Classes/matières affectées |
| Parent / Tuteur | Établissement | Ses enfants uniquement |
| Élève | Établissement | Lui-même |
| Personnel | Établissement | Selon permissions personnalisées |
| Rôle personnalisé | Établissement | Permissions composées par le tenant |

> Les acteurs techniques (service de notifications, passerelle de paiement) ne sont
> pas des acteurs métier et n'ont aucun accès autonome aux données.

---

## 5. Périmètre

### 5.1 Dans le MVP (P0)

Onboarding SaaS, multi-tenant, auth, RBAC, rôles personnalisés, configuration de
l'école et de l'année, structure académique complète (niveaux, cycles, grades,
sections, classes parallèles), utilisateurs/employés, élèves/inscriptions/parents,
enseignants/affectations, présences, notes, bulletins de base, emplois du temps avec
détection de conflits, frais/factures/paiements (bi-devise), dépenses, employés,
contrats, paie simple, notifications de base, documents, rapports essentiels, audit,
back-office SaaS et abonnements. Parité fonctionnelle mobile cible, offline sur les
parcours critiques.

### 5.2 Hors MVP (P1–P3)

Bibliothèque complète (P2), SMS/WhatsApp (P2), intégrations mobile money/carte
automatisées (P2/P3), analytique avancée (P3), offline administratif complet (P3),
marketplace/API publique (P3), gestion complète de l'Examen d'État (à statuer),
messagerie interne et devoirs (P2), portail élève avancé (P2), consolidation de
groupes d'établissements (P2/P3).

---

## 6. Modèle de domaine conceptuel

```mermaid
erDiagram
    TENANT ||--|| SCHOOL : contains
    SCHOOL ||--o{ CAMPUS : has
    SCHOOL ||--o{ ACADEMIC_YEAR : runs
    ACADEMIC_YEAR ||--o{ PERIOD : divided_into
    SCHOOL ||--o{ EDUCATION_LEVEL : offers
    EDUCATION_LEVEL ||--o{ CYCLE : contains
    CYCLE ||--o{ GRADE : contains
    GRADE ||--o{ SECTION : offers
    ACADEMIC_YEAR ||--o{ CLASS : opens
    GRADE ||--o{ CLASS : instantiates
    SECTION ||--o{ CLASS : specializes
    CLASS ||--o{ ENROLLMENT : receives
    STUDENT ||--o{ ENROLLMENT : has
    GUARDIAN ||--o{ GUARDIAN_STUDENT : linked
    STUDENT ||--o{ GUARDIAN_STUDENT : linked
    TEACHER ||--o{ TEACHING_ASSIGNMENT : holds
    CLASS ||--o{ TEACHING_ASSIGNMENT : receives
    SUBJECT ||--o{ TEACHING_ASSIGNMENT : taught
    CLASS ||--o{ HOMEROOM_ASSIGNMENT : has
    TEACHER ||--o{ HOMEROOM_ASSIGNMENT : assumes
    CLASS ||--o{ ATTENDANCE_SESSION : holds
    ATTENDANCE_SESSION ||--o{ ATTENDANCE_RECORD : records
    STUDENT ||--o{ ATTENDANCE_RECORD : receives
    SUBJECT ||--o{ EVALUATION : includes
    EVALUATION ||--o{ NOTE : produces
    ENROLLMENT ||--o{ NOTE : receives
    ENROLLMENT ||--o{ REPORT_CARD : receives
    EMPLOYEE ||--o{ CONTRACT : has
    CONTRACT ||--o{ PAYROLL_ITEM : contributes
    PAYROLL ||--o{ PAYROLL_ITEM : contains
    ENROLLMENT ||--o{ INVOICE : billed
    INVOICE ||--o{ PAYMENT_ALLOCATION : settled_by
    PAYMENT ||--o{ PAYMENT_ALLOCATION : allocates
    USER ||--o{ USER_ROLE : holds
    ROLE ||--o{ USER_ROLE : assigned
    ROLE ||--o{ ROLE_PERMISSION : grants
    TENANT ||--o{ USER_MEMBERSHIP : includes
    USER ||--o{ USER_MEMBERSHIP : joins
```

> Ce diagramme est conceptuel. Les contraintes, index et choix de modélisation
> (notamment la séparation Note/Évaluation, Paiement affecté et montants bi-devise)
> seront précisés en Phase 3.

---

## 7. Exigences fonctionnelles

### 7.1 Socle SaaS et tenants (`FR-SAAS`)

| ID | Exigence | Prio |
|---|---|---|
| FR-SAAS-001 | Un visiteur peut soumettre une demande d'inscription d'établissement (nom, adresse, contacts, niveaux, effectif estimé, informations du responsable). | P0 |
| FR-SAAS-002 | Le SUPER_ADMIN peut consulter, accepter, refuser ou mettre en attente une demande, avec motif obligatoire en cas de refus. | P0 |
| FR-SAAS-003 | L'acceptation crée un tenant en état `pending_activation` et un compte administrateur initial. | P0 |
| FR-SAAS-004 | Le SUPER_ADMIN peut activer, suspendre, réactiver et archiver un tenant ; chaque transition est auditée. | P0 |
| FR-SAAS-005 | Un tenant suspendu n'autorise plus les connexions métier ; les données restent conservées et exportables selon la politique définie. | P0 |
| FR-SAAS-006 | Le SUPER_ADMIN gère les plans, les périodes d'abonnement et les paramètres globaux de la plateforme. | P0 |
| FR-SAAS-007 | Le SUPER_COMPTABLE gère les factures SaaS, paiements, revenus, dépenses et rapports financiers de la plateforme. | P0 |
| FR-SAAS-008 | Le SUPER_ADMIN consulte des statistiques globales agrégées (tenants actifs, effectifs, usage) sans accéder aux données métier individuelles. | P0 |
| FR-SAAS-009 | Tout accès de support aux données d'un tenant exige une autorisation explicite, une durée limitée et une trace d'audit. | P1 |
| FR-SAAS-010 | L'éditeur peut envoyer des notifications transactionnelles aux administrateurs de tenant (suspension, échéance, incident). | P1 |
| FR-SAAS-011 | Le back-office permet de gérer les comptes SUPER_ADMIN/SUPER_COMPTABLE et leurs permissions globales séparément des rôles de tenant. | P0 |
| FR-SAAS-012 | Un tableau de bord SaaS présente l'état des abonnements, échéances, impayés et incidents. | P1 |

### 7.2 Abonnements (`FR-SBS`)

| ID | Exigence | Prio |
|---|---|---|
| FR-SBS-001 | Un établissement active un plan d'abonnement (essai, mensuel, annuel) avec période de début/fin et modules inclus. | P0 |
| FR-SBS-002 | Le système calcule le montant selon le palier d'élèves actifs et les modules souscrits. | P1 |
| FR-SBS-003 | Les factures SaaS sont numérotées, libellées en USD, réglables en CDF au taux du jour, avec historique et reçus. | P0 |
| FR-SBS-004 | Une période de grâce configurable précède la suspension pour impayé ; l'établissement est prévenu. | P1 |
| FR-SBS-005 | Un changement de plan est historisé ; aucun changement ne supprime l'historique de facturation. | P1 |
| FR-SBS-006 | L'abonnement n'a aucun impact sur la propriété des données de l'établissement (export garanti). | P0 |

### 7.3 Configuration de l'établissement (`FR-TNT`)

| ID | Exigence | Prio |
|---|---|---|
| FR-TNT-001 | L'administrateur autorisé peut consulter et modifier l'identité de l'école (nom, logo, adresse, contacts) et la devise de référence du tenant. | P0 |
| FR-TNT-002 | L'école active les niveaux qu'elle propose (maternelle, primaire, secondaire), au moins un. | P0 |
| FR-TNT-003 | L'école configure ses années scolaires (libellé, date début/fin, statut). Une seule année est `active` à la fois. | P0 |
| FR-TNT-004 | L'école configure ses périodes d'évaluation, non chevauchantes, rattachées à une année. | P0 |
| FR-TNT-005 | L'école configure ses campus (au moins un par défaut) et rattache classes/élèves à un campus. | P1 |
| FR-TNT-006 | Le tenant configure sa devise de référence (USD ou CDF), héritée par l'école, et son mode de taux de change. | P0 |
| FR-TNT-007 | L'école peut consulter l'état de son abonnement et ses factures SaaS. | P0 |
| FR-TNT-008 | L'école configure ses paramètres de notation (échelle, seuils, coefficients) sans code ; l'arrondi d'affichage à une décimale est une règle produit fixe. | P0 |
| FR-TNT-009 | L'école configure ses types de frais, catégories de dépenses et types de contrats. | P0 |
| FR-TNT-010 | Toute modification sensible de configuration est auditée avec ancienne et nouvelle valeur. | P0 |

### 7.4 Structure académique (`FR-ACD`)

| ID | Exigence | Prio |
|---|---|---|
| FR-ACD-001 | Le système fournit des modèles de niveaux RDC (maternelle 1–3, primaire 1–6, secondaire 7e/8e C.O. et 1re–4e) activables par l'école. | P0 |
| FR-ACD-002 | Chaque niveau est rattaché à un EducationLevel et à un Cycle configurables ; l'ordre d'affichage est défini. | P0 |
| FR-ACD-003 | L'école peut créer/modifier/désactiver des sections du secondaire, sans limite de nombre et sans codage en dur. | P0 |
| FR-ACD-004 | Une section peut être restreinte à certains grades ; un grade peut proposer plusieurs sections. | P0 |
| FR-ACD-005 | L'école crée des classes par année : Grade + Section (si applicable) + ParallelClass ; la chaîne de parallèle est libre (A, B, C, Bis…). | P0 |
| FR-ACD-006 | Unicité : pour une année, un couple Grade + Section + ParallelClass ne peut exister qu'une fois. | P0 |
| FR-ACD-007 | Le nom d'affichage d'une classe suit un modèle configurable (ex. « 1re Électronique A ») et reste modifiable dans les limites de l'unicité. | P0 |
| FR-ACD-008 | Une classe possède une capacité optionnelle ; le dépassement produit un avertissement, ou un blocage si configuré. | P1 |
| FR-ACD-009 | Une classe peut être active, verrouillée ou archivée ; une classe contenant des élèves ne peut être supprimée. | P0 |
| FR-ACD-010 | Une classe est rattachée à un campus et à une année scolaire. | P1 |
| FR-ACD-011 | Les matières sont définies par l'école, avec code, libellé, coefficient optionnel et volume horaire hebdomadaire. | P0 |
| FR-ACD-012 | Une matière peut être associée à des grades/sections ; les associations sont historisées par année. | P1 |
| FR-ACD-013 | Les salles sont configurables (nom, capacité, type) pour l'emploi du temps. | P1 |
| FR-ACD-014 | Les créneaux horaires (jours, heures, pauses) sont configurables par école et par niveau. | P1 |
| FR-ACD-015 | Toute suppression structurelle est bloquée si des données dépendantes existent ; l'archivage est privilégié. | P0 |
| FR-ACD-016 | Chaque classe dispose de sa propre liste de cours (obligatoires et **optionnels propres à la classe**), matérialisée par l'offre de matière et activable individuellement. | P0 |
| FR-ACD-017 | Un cours de classe référence une offre du même grade/section/année ; son coefficient effectif peut surcharger celui de l'offre et doit rester > 0. | P0 |
| FR-ACD-018 | La liste des cours d'une classe est figée dans les bulletins générés ; une modification ultérieure ne réécrit pas les bulletins antérieurs. | P0 |

### 7.5 Identités, rôles et permissions (`FR-IAM`)

| ID | Exigence | Prio |
|---|---|---|
| FR-IAM-001 | Un utilisateur peut être créé, invité, activé, désactivé et supprimé logiquement (archivé). | P0 |
| FR-IAM-002 | Un utilisateur peut appartenir à plusieurs tenants ; il choisit ou bascule de contexte sans mélange de données. | P0 |
| FR-IAM-003 | Un utilisateur peut porter plusieurs rôles dans un même tenant ; les permissions sont l'union des rôles. | P0 |
| FR-IAM-004 | Les rôles système (Promoteur, Directeur, Préfet, etc.) sont fournis et non modifiables dans leurs permissions. | P0 |
| FR-IAM-005 | L'école peut créer des rôles personnalisés composés de permissions de tenant. | P0 |
| FR-IAM-006 | Un créateur de rôle ne peut attribuer que des permissions qu'il possède lui-même (anti-escalade). | P0 |
| FR-IAM-007 | Un rôle secondaire-only ne peut être assigné dans une école sans secondaire ; les règles d'applicabilité sont vérifiées. | P0 |
| FR-IAM-008 | Un rôle personnalisé peut avoir une portée (niveaux, grades, sections, classes) limitant les données visibles. | P1 |
| FR-IAM-009 | L'assignation/retrait de rôle est auditée ; le retrait prend effet sans attendre l'expiration du token. | P0 |
| FR-IAM-010 | Un utilisateur ne peut jamais consulter les permissions ni les données d'un autre tenant. | P0 |
| FR-IAM-011 | Les comptes administrateurs de tenant peuvent réinitialiser un mot de passe, désactiver un compte et lister ses sessions. | P0 |
| FR-IAM-012 | Les rôles globaux SaaS sont totalement séparés des rôles de tenant et ne peuvent pas être créés par une école. | P0 |
| FR-IAM-013 | Un utilisateur peut consulter et révoquer ses propres sessions/appareils. | P0 |
| FR-IAM-014 | L'accès à une ressource est refusé si l'utilisateur n'a pas la permission ET le contexte requis (classe, matière, enfant, période). | P0 |
| FR-IAM-015 | Un utilisateur désactivé perd immédiatement l'accès ; son historique et son audit sont conservés. | P0 |

### 7.6 Employés, contrats et paie (`FR-HR`, `FR-PAY`)

| ID | Exigence | Prio |
|---|---|---|
| FR-HR-001 | L'école peut créer un employé sans compte utilisateur et l'utiliser en paie. | P0 |
| FR-HR-002 | Un employé peut être lié à zéro, un ou plusieurs comptes utilisateurs (avec validation d'unicité). | P0 |
| FR-HR-003 | Un employé possède un matricule unique par tenant, une fonction, une date d'embauche et un statut. | P0 |
| FR-HR-004 | L'école gère des contrats (type, date début/fin, salaire de base, devise, statut, document). | P0 |
| FR-HR-005 | Les contrats d'un employé ne peuvent pas se chevaucher en violation des règles configurées. | P0 |
| FR-HR-006 | Les changements de salaire sont historisés avec date d'effet et audit. | P0 |
| FR-HR-007 | L'école gère primes, retenues et avances, avec motif et pièce justificative optionnelle. | P0 |
| FR-HR-008 | Un cycle de paie est créé pour une période et un ensemble d'employés, avec statuts brouillon → validé → payé → clôturé. | P0 |
| FR-PAY-001 | Le calcul de paie produit des lignes détaillées (base, primes, retenues, avances, net) et un bulletin PDF. | P0 |
| FR-PAY-002 | Un cycle validé ne peut plus être modifié sans annulation motivée et auditée. | P0 |
| FR-PAY-003 | L'approbation d'un cycle exige `payroll.approve` ; un utilisateur ne peut approuver son propre cycle de paie. | P0 |
| FR-PAY-004 | Le paiement d'un cycle est enregistré avec date, devise, taux, référence et preuve ; aucun double paiement sur le même cycle. | P0 |
| FR-PAY-005 | Les cotisations et impôts sont des paramètres configurables ; aucune télé-déclaration automatique au MVP. | P1 |
| FR-PAY-006 | Les employés sans compte restent visibles dans tous les états de paie et exports. | P0 |
| FR-PAY-007 | Les changements de contrat/salaire sont visibles dans l'historique de paie. | P0 |
| FR-PAY-008 | La paie est multi-devise : contrat dans sa devise, paiement dans la devise réelle avec taux et équivalent. | P0 |
| FR-PAY-009 | Les états de paie sont exportables (CSV/XLSX/PDF) et filtrables par période, employé, fonction, statut. | P1 |
| FR-PAY-010 | Un employé peut avoir plusieurs rôles applicatifs, ou aucun ; la paie ne dépend pas de l'accès applicatif. | P0 |

### 7.7 Élèves, inscriptions et parents (`FR-STD`)

| ID | Exigence | Prio |
|---|---|---|
| FR-STD-001 | L'école peut créer un élève avec identité, date de naissance, genre, contacts, photo optionnelle et informations médicales sensibles. | P0 |
| FR-STD-002 | Un matricule unique est généré selon un modèle configurable ou saisi manuellement. | P0 |
| FR-STD-003 | Le système détecte les doublons probables (nom, prénom, date de naissance, tuteur) et avertit sans bloquer. | P1 |
| FR-STD-004 | Un élève peut être consulté, modifié, archivé et restauré ; la suppression définitive est interdite s'il existe des données académiques/financières. | P0 |
| FR-STD-005 | Un élève est inscrit dans une année scolaire avec un statut (brouillon, actif, transféré, retiré, terminé, archivé) et une classe. | P0 |
| FR-STD-006 | Un élève ne peut avoir qu'une inscription active par année et par école. | P0 |
| FR-STD-007 | Un changement de classe en cours d'année est historisé et ne détruit ni présences ni notes. | P0 |
| FR-STD-008 | Une réinscription crée une nouvelle inscription sans écraser l'historique. | P0 |
| FR-STD-009 | Les données médicales/allergies ne sont visibles qu'aux permissions dédiées et aux personnes habilitées. | P1 |
| FR-STD-010 | Un élève peut être lié à plusieurs parents/tuteurs, avec relation et contact principal. | P0 |
| FR-STD-011 | L'école peut lier un parent existant ou créer son compte, et vérifier le lien avant activation. | P0 |
| FR-STD-012 | Un parent ne voit que ses enfants liés et actifs dans le tenant courant. | P0 |
| FR-STD-013 | Les inscriptions, affectations, transferts et archivages sont audités. | P0 |
| FR-STD-014 | L'école peut importer des élèves depuis un fichier modèle, avec prévisualisation et rapport d'erreurs. | P1 |
| FR-STD-015 | L'élève peut consulter ses propres notes publiées, présences, emploi du temps et documents autorisés. | P1 |
| FR-STD-016 | Un élève transféré conserve son historique dans l'école d'origine ; un transfert vers un autre tenant crée une nouvelle entité locale. | P1 |

### 7.8 Enseignants et affectations (`FR-TCH`)

| ID | Exigence | Prio |
|---|---|---|
| FR-TCH-001 | L'école peut créer un profil enseignant lié à un employé et/ou à un utilisateur. | P0 |
| FR-TCH-002 | En maternelle/primaire, une classe a au plus un titulaire actif à une date donnée ; l'historique des remplacements est conservé. | P0 |
| FR-TCH-003 | Au secondaire, une affectation lie enseignant + matière + classe + année, avec heures/semaine, date début/fin et statut. | P0 |
| FR-TCH-004 | Un enseignant peut cumuler plusieurs affectations ; les chevauchements d'horaires sont détectés. | P0 |
| FR-TCH-005 | Un remplacement peut être créé sur une période sans supprimer l'affectation d'origine. | P0 |
| FR-TCH-006 | La charge hebdomadaire déclarée est visible et comparée au volume saisi dans l'emploi du temps. | P1 |
| FR-TCH-007 | Les affectations sont auditées et historisées par année scolaire. | P0 |
| FR-TCH-008 | Un enseignant ne peut saisir présences/notes que pour les classes/matières qui lui sont affectées et sur la période autorisée. | P0 |
| FR-TCH-009 | L'école peut consulter la liste des enseignants, leurs affectations et leur historique. | P0 |
| FR-TCH-010 | Un enseignant peut modifier son profil de contact sans modifier ses affectations. | P1 |

### 7.9 Présences (`FR-ATT`)

| ID | Exigence | Prio |
|---|---|---|
| FR-ATT-001 | Une session de présence est créée pour une classe, une date et un créneau (journée, demi-journée ou cours). | P0 |
| FR-ATT-002 | Chaque élève inscrit est marqué présent, absent, absent justifié ou en retard ; un motif peut être saisi. | P0 |
| FR-ATT-003 | Un élève ne peut avoir qu'un enregistrement par session. | P0 |
| FR-ATT-004 | Une session saisie peut être corrigée par un utilisateur autorisé, avec motif et audit. | P0 |
| FR-ATT-005 | Une justification d'absence peut être rattachée avec pièce jointe et statut (en attente, acceptée, refusée). | P1 |
| FR-ATT-006 | L'enseignant titulaire ou l'enseignant affecté peut prendre les présences de sa session ; le surveillant peut selon permissions. | P0 |
| FR-ATT-007 | Les parents reçoivent une notification d'absence/retard selon la configuration (P1 hors offline). | P1 |
| FR-ATT-008 | L'école peut consulter des statistiques par élève, classe, période et exporter. | P1 |
| FR-ATT-009 | La saisie hors ligne des présences est possible sur mobile, avec file d'attente et synchronisation. | P0 |
| FR-ATT-010 | Les présences d'une année clôturée ne sont plus modifiables sans réouverture motivée et auditée. | P1 |
| FR-ATT-011 | Une session peut être verrouillée après validation, indépendamment de la clôture de l'année. | P1 |

### 7.10 Examens, notes et bulletins (`FR-EXM`, `FR-NOT`, `FR-RCP`)

| ID | Exigence | Prio |
|---|---|---|
| FR-EXM-001 | L'école configure des types d'évaluation (interrogation, devoir, examen…) avec pondération et échelle. | P0 |
| FR-EXM-002 | Une évaluation est créée pour une matière, une classe/section, une période et une date, avec note maximale. | P0 |
| FR-EXM-003 | Une évaluation peut être publiée ou masquée aux parents/élèves selon son statut. | P1 |
| FR-NOT-001 | Une note est saisie pour un élève inscrit, une évaluation, avec valeur, statut et commentaire optionnel. | P0 |
| FR-NOT-002 | La valeur est validée contre la note maximale et l'échelle configurée ; aucune note hors bornes. | P0 |
| FR-NOT-003 | Un enseignant ne peut créer/modifier une note que pour une affectation correspondante et une période ouverte. | P0 |
| FR-NOT-004 | Toute modification de note après validation est auditée avec ancienne et nouvelle valeur, auteur, horodatage. | P0 |
| FR-NOT-005 | Les notes publiées sont en lecture seule ; une correction exige `grade.update` et une procédure motivée. | P0 |
| FR-NOT-006 | La saisie hors ligne des notes est possible, avec synchronisation et détection de conflit. | P0 |
| FR-NOT-007 | Les moyennes par matière et générale sont calculées selon les coefficients/poids configurés, quel que soit le nombre de matières. | P0 |
| FR-NOT-008 | La présence d'élèves non évalués est gérée selon une règle configurable (exclusion ou zéro). | P1 |
| FR-NOT-009 | Les parents/élèves ne voient que les notes publiées et autorisées. | P0 |
| FR-RCP-001 | L'école génère des bulletins par élève et par période, avec en-tête, notes, moyennes, absences et appréciation. | P0 |
| FR-RCP-002 | Un bulletin est généré en brouillon, vérifié, puis publié ; la publication est auditée et notifiée. | P0 |
| FR-RCP-003 | Un bulletin publié est immuable ; toute correction passe par un avenant tracé. | P0 |
| FR-RCP-004 | Le modèle de bulletin (logo, signature, champs) est configurable, avec un modèle standard au MVP ; les règles de calcul et d'arrondi actées (une décimale) ne sont pas modifiables par l'école. | P1 |
| FR-RCP-005 | Le rang (si activé) est calculé selon une règle explicite ; **en cas d'ex æquo, l'ordre alphabétique (nom, prénom, post-nom) départage**. | P0 |
| FR-RCP-006 | Les bulletins sont exportables en PDF par classe ou individuellement ; les gros volumes sont traités en tâche asynchrone. | P1 |
| FR-RCP-007 | Un élève ne peut consulter que son bulletin publié ; un parent que ceux de ses enfants liés. | P0 |
| FR-RCP-008 | La publication d'un bulletin verrouille les notes de la période pour les non-autorisés. | P0 |
| FR-RCP-009 | Les décisions de fin d'année (admis, ajourné, redouble) sont configurables et tracées. | P2 |
| FR-RCP-010 | Le modèle de bulletin de référence RDC est versionné et reproduit la structure `RDC-REF-V1` (en-tête, branches, travaux journaliers par période, examens, maxima, totaux, pourcentage, décision, place, conduite, signatures). | P0 |
| FR-RCP-011 | Les semestres et périodes du bulletin sont configurables ; le format de référence `RDC-REF-V1` supporte deux semestres de deux périodes chacun, avec examen par semestre. | P0 |
| FR-RCP-012 | Les maxima par branche, catégorie et période sont configurables (défaut 10/10/20/40 ; variantes 20/20/40/80), ainsi que l'examen de repêchage et le total général. | P0 |
| FR-RCP-013 | Le bulletin officiel peut être généré comme document numérique traçable et exporté pour impression sur support officiel ; la production du support sécurisé (cartonné) reste une opération externe à valider. | P1 |
| FR-RCP-014 | Le bulletin s'adapte automatiquement à la liste des cours actifs de la classe (y compris les cours optionnels propres à la classe) : le nombre de branches n'est pas codé en dur et peut varier d'une classe/section à l'autre. | P0 |
| FR-RCP-015 | Chaque cours porte un coefficient effectif configurable (> 0), surchargeable au niveau de la classe ; la moyenne générale pondérée est calculée à partir des totaux, maxima et coefficients effectifs. Le calcul est visible, reproductible et auditable. | P0 |
| FR-RCP-016 | Le modèle de bulletin gère un nombre variable de lignes, les totaux correspondants et, si nécessaire, la pagination, sans modification du template. Une branche sans notes est signalée selon la règle configurée. | P0 |
| FR-RCP-017 | Les coefficients effectifs et la formule de calcul utilisés sont figés dans le bulletin publié ; une modification ultérieure ne réécrit jamais un bulletin antérieur. | P0 |
| FR-RCP-018 | Les moyennes et pourcentages affichés sont arrondis à une décimale, sans arrondi intermédiaire ; les notes brutes conservent leur précision. | P0 |
| FR-RCP-019 | Le format de référence `RDC-REF-V1` est versionné et immuable dès qu'il est utilisé par un bulletin publié ; un spécimen officiel ultérieur crée une nouvelle version sans réécrire les bulletins antérieurs. | P0 |
| FR-RCP-020 | La synthèse annuelle utilise par défaut le pourcentage pondéré annuel (Σ points pondérés ÷ Σ maxima pondérés × 100) ; une autre règle autorisée peut être choisie, affichée et snapshotée. | P0 |
| FR-RCP-021 | Le repêchage est activable par schéma d'évaluation ; s'il est actif, note, total et pourcentage rectifiés sont affichés et snapshotés ; sinon, aucune colonne ni mention n'apparaît. | P0 |

### 7.11 Emploi du temps (`FR-TTB`)

| ID | Exigence | Prio |
|---|---|---|
| FR-TTB-001 | L'école crée des créneaux horaires réutilisables (jour, heure début/fin). | P0 |
| FR-TTB-002 | Une entrée d'emploi du temps lie classe, matière, enseignant, salle et créneau, sur une période de validité. | P0 |
| FR-TTB-003 | Le système bloque les conflits enseignant, classe et salle au moment de l'enregistrement. | P0 |
| FR-TTB-004 | Le système signale (sans bloquer par défaut) le dépassement du volume horaire d'une affectation. | P1 |
| FR-TTB-005 | Un emploi du temps peut être en brouillon ou publié ; la publication notifie les concernés. | P1 |
| FR-TTB-006 | Une substitution ponctuelle est possible sans modifier l'emploi du temps d'origine ; elle est historisée. | P1 |
| FR-TTB-007 | Les vues enseignant, classe, salle et parent/élève sont disponibles selon la permission et le lien. | P0 |
| FR-TTB-008 | Les conflits existants sont signalés lors de la modification d'une affectation ou d'un créneau. | P0 |

### 7.12 Bibliothèque (`FR-LIB`)

| ID | Exigence | Prio |
|---|---|---|
| FR-LIB-001 | L'école gère un catalogue d'ouvrages (titre, auteur, ISBN, cote, exemplaires). | P2 |
| FR-LIB-002 | Les prêts et retours sont liés à un élève/employé, avec date d'échéance et statut. | P2 |
| FR-LIB-003 | Les retards et pertes sont signalés ; les pénalités éventuelles sont configurées comme frais. | P2 |
| FR-LIB-004 | L'inventaire et les rapports de prêts sont exportables. | P2 |

### 7.13 Finances de l'école (`FR-FIN`)

| ID | Exigence | Prio |
|---|---|---|
| FR-FIN-001 | Le **comptable** configure des frais (inscription, scolarité, examen, autres) par année, niveau/grade/section et catégorie d'élève, ainsi que les modes de paiement autorisés (espèces, virement, mobile money, carte, autre). | P0 |
| FR-FIN-002 | Chaque frais a une devise (USD ou CDF), un montant, un échéancier et des règles d'applicabilité ; les modes de paiement et caisses sont activables par le comptable. | P0 |
| FR-FIN-003 | Le système génère des factures (individuelles ou en masse) avec numérotation unique séquentielle par tenant et période. | P0 |
| FR-FIN-004 | Les factures gèrent réductions, exonérations, bourses et échéances, avec motif et audit. | P1 |
| FR-FIN-005 | Le statut d'une facture est calculé : brouillon, émise, partiellement payée, payée, en retard, annulée. | P0 |
| FR-FIN-006 | Un paiement enregistre montant, devise, taux appliqué, date, méthode, référence, payeur et reçu. | P0 |
| FR-FIN-007 | Un paiement peut être affecté à une ou plusieurs factures, avec contrôle du solde. | P0 |
| FR-FIN-008 | Un trop-perçu crée un crédit utilisable ou remboursable, jamais une perte silencieuse. | P1 |
| FR-FIN-009 | Un remboursement exige une permission dédiée, un motif, une trace d'audit et un reçu. | P1 |
| FR-FIN-010 | Aucune facture ou paiement validé n'est supprimé ; l'annulation se fait par contre-écriture motivée et auditée. | P0 |
| FR-FIN-011 | La gestion bi-devise conserve le montant d'origine, la devise, le taux et l'équivalent dans la devise de référence. | P0 |
| FR-FIN-012 | Le taux utilisé est figé à la transaction ; aucun recalcul rétroactif des historiques. | P0 |
| FR-FIN-013 | Les rapports financiers présentent les montants en USD et en CDF, avec taux moyen et écarts. | P0 |
| FR-FIN-014 | L'école gère des dépenses (catégorie, bénéficiaire, montant, devise, date, pièce, statut). | P0 |
| FR-FIN-015 | Une dépense peut être soumise, approuvée, payée ou rejetée selon les permissions et un circuit configurable. | P1 |
| FR-FIN-016 | L'école consulte les impayés par élève, classe, niveau et période, et peut exporter. | P0 |
| FR-FIN-017 | Les paiements reçus en CDF contre des factures en USD conservent la conversion exacte et le reçu correspondant. | P0 |
| FR-FIN-018 | Les paiements hors ligne ne sont pas autorisés ; la saisie financière exige une connexion. | P0 |
| FR-FIN-019 | Les opérations financières utilisent une clé d'idempotence pour éviter les doublons. | P0 |
| FR-FIN-020 | L'école peut configurer des caisses/caissiers et clôturer une journée de caisse (P1). | P1 |
| FR-FIN-021 | Les reçus et factures sont exportables en PDF, avec logo et mentions configurées. | P1 |
| FR-FIN-022 | Les paiements partiels, avances et arriérés sont distingués dans les rapports. | P0 |
| FR-FIN-023 | Le comptable saisit et valide le taux USD/CDF avec source, date d'effet et auteur ; le taux est immuable dès qu'il est utilisé par une transaction. | P0 |
| FR-FIN-024 | Une correction de taux ne modifie jamais un taux historique : elle crée un nouveau taux pour les transactions suivantes. | P0 |

### 7.14 Notifications (`FR-NTF`)

| ID | Exigence | Prio |
|---|---|---|
| FR-NTF-001 | Le système envoie des notifications in-app et push (FCM/APNs) aux utilisateurs concernés. | P0 |
| FR-NTF-002 | L'e-mail transactionnel est disponible pour la vérification de compte, la réinitialisation et les alertes configurables. | P0 |
| FR-NTF-003 | Les notifications d'absence, publication de bulletin, paiement enregistré et échéance sont supportées. | P1 |
| FR-NTF-004 | Les modèles de notification sont configurables (FR) et journalisés. | P1 |
| FR-NTF-005 | Les notifications ne divulguent jamais de données d'un autre enfant/tenant ; le rendu est contrôlé par permission. | P0 |
| FR-NTF-006 | SMS et WhatsApp sont prévus comme canaux additionnels post-MVP, avec consentement et coûts maîtrisés. | P2 |
| FR-NTF-007 | L'utilisateur peut gérer ses préférences de notification, dans les limites des communications obligatoires. | P2 |

### 7.15 Documents (`FR-DOC`)

| ID | Exigence | Prio |
|---|---|---|
| FR-DOC-001 | L'école peut téléverser des documents rattachés à un élève, un employé, une classe ou un paiement. | P0 |
| FR-DOC-002 | Les fichiers sont limités en type et taille, analysés (malware), stockés hors du serveur applicatif et servis par URL signée. | P0 |
| FR-DOC-003 | L'accès à un document est contrôlé par permission et lien métier ; aucune URL publique permanente. | P0 |
| FR-DOC-004 | Les documents sensibles (santé, pièces d'identité, contrats) sont signalés et audités à l'accès. | P1 |
| FR-DOC-005 | Les documents générés (bulletins, reçus, bulletins de paie) sont archivés et retrouvables. | P1 |
| FR-DOC-006 | La suppression est logique et soumise à la politique de conservation ; l'audit subsiste. | P1 |

### 7.16 Rapports et tableaux de bord (`FR-RPT`)

| ID | Exigence | Prio |
|---|---|---|
| FR-RPT-001 | Chaque rôle autorisé dispose d'un tableau de bord adapté (direction, comptable, enseignant, parent). | P1 |
| FR-RPT-002 | Les rapports d'effectifs (par niveau/classe/section/genre) sont disponibles. | P0 |
| FR-RPT-003 | Les rapports de présences et absences par période sont disponibles. | P0 |
| FR-RPT-004 | Les rapports de résultats (moyennes, taux de réussite, distribution) sont disponibles. | P0 |
| FR-RPT-005 | Les rapports financiers (encaissements, impayés, dépenses, masse salariale) sont disponibles en USD et CDF. | P0 |
| FR-RPT-006 | Les exports CSV/XLSX/PDF respectent les permissions et la portée de l'utilisateur. | P0 |
| FR-RPT-007 | Les exports volumineux sont asynchrones, avec suivi d'état et notification. | P1 |
| FR-RPT-008 | Les indicateurs sont filtrés par année scolaire et tenant ; aucune agrégation inter-tenant n'est accessible à un tenant. | P0 |

### 7.17 Audit (`FR-AUD`)

| ID | Exigence | Prio |
|---|---|---|
| FR-AUD-001 | Toute action sensible produit une entrée d'audit : acteur, tenant, action, ressource, ressource_id, ancienne/nouvelle valeur, horodatage, IP, appareil. | P0 |
| FR-AUD-002 | Le journal est append-only : aucune modification/suppression via l'application. | P0 |
| FR-AUD-003 | Les actions de note, paiement, remboursement, salaire, rôle, permission, suppression/archivage, publication et configuration sensible sont obligatoirement auditées. | P0 |
| FR-AUD-004 | Un administrateur avec `audit.read` consulte le journal de son tenant avec filtres et pagination. | P0 |
| FR-AUD-005 | Les audits SaaS sont séparés et consultables par les rôles globaux autorisés. | P1 |
| FR-AUD-006 | Les entrées d'audit sont conservées selon la politique de rétention légale, supérieure à celle des données opérationnelles. | P1 |
| FR-AUD-007 | Un utilisateur ne peut ni modifier ni effacer ses propres traces d'audit. | P0 |

### 7.18 Authentification et sessions (`FR-AUTH`)

| ID | Exigence | Prio |
|---|---|---|
| FR-AUTH-001 | Connexion par adresse e-mail + mot de passe (décision PO : e-mail uniquement au MVP), avec limitation de tentatives. | P0 |
| FR-AUTH-002 | Access token court et refresh token rotatif ; détection de réutilisation et révocation de la famille de tokens. | P0 |
| FR-AUTH-003 | Déconnexion locale et révocation de toutes les sessions ; liste des appareils avec date, IP et agent. | P0 |
| FR-AUTH-004 | Réinitialisation du mot de passe par canal vérifié ; jetons à usage unique et expiration courte. | P0 |
| FR-AUTH-005 | Vérification d'e-mail à l'activation du compte ; changement de mot de passe avec re-authentification. | P0 |
| FR-AUTH-006 | MFA TOTP pour SUPER_ADMIN, SUPER_COMPTABLE et rôles sensibles (comptable, promoteur) au MVP. | P0 |
| FR-AUTH-007 | Biométrie mobile (Keystore/Keychain, Face ID/Touch ID) pour déverrouiller une session locale, sans remplacer le token serveur. | P1 |
| FR-AUTH-008 | Un utilisateur multi-tenant choisit un tenant actif ; le changement de contexte réémet les tokens ou un scope de tenant vérifié côté serveur. | P0 |
| FR-AUTH-009 | Les comptes désactivés, les tenants suspendus et les tokens révoqués sont refusés immédiatement. | P0 |
| FR-AUTH-010 | Aucun secret, mot de passe ou token n'est journalisé en clair. | P0 |

### 7.19 Offline et synchronisation (`FR-OFF`)

| ID | Exigence | Prio |
|---|---|---|
| FR-OFF-001 | Android/iOS mettent en cache les données autorisées nécessaires aux parcours offline (emploi du temps, listes de classe, notes, présences). | P0 |
| FR-OFF-002 | Les écritures offline critiques (présences, notes) sont conservées dans une file persistante avec état `PENDING`, `SYNCING`, `SYNCED`, `FAILED`. | P0 |
| FR-OFF-003 | Chaque opération offline porte une clé d'idempotence générée côté client. | P0 |
| FR-OFF-004 | La synchronisation réessaie avec backoff et signale les échecs irrécupérables à l'utilisateur. | P0 |
| FR-OFF-005 | Les conflits sont détectés par version/horodatage serveur ; la politique de résolution est explicite et l'utilisateur est informé. | P0 |
| FR-OFF-006 | Un utilisateur ne peut jamais consulter hors ligne des données d'un autre tenant ou d'un enfant non lié. | P0 |
| FR-OFF-007 | La déconnexion ou le changement de tenant purge le cache local des données métier selon la politique de sécurité. | P0 |
| FR-OFF-008 | Les paiements, la paie et les opérations financières ne sont pas disponibles hors ligne. | P0 |
| FR-OFF-009 | L'état de synchronisation est visible (badge, écran dédié), avec action « réessayer » et détail des erreurs. | P0 |
| FR-OFF-010 | Les données offline sont stockées chiffrées sur l'appareil lorsque la plateforme le permet. | P1 |

### 7.20 API et intégration (`FR-API`)

| ID | Exigence | Prio |
|---|---|---|
| FR-API-001 | Toutes les fonctionnalités web/mobile passent par la même API versionnée (`/api/v1`), documentée OpenAPI. | P0 |
| FR-API-002 | Les erreurs suivent un format stable (code, message, détails, request_id) sans fuite d'information sensible. | P0 |
| FR-API-003 | Les listes sont paginées, filtrables et triables ; les limites maximales sont imposées côté serveur. | P0 |
| FR-API-004 | Les mutations sensibles acceptent `Idempotency-Key` ; les conflits de version renvoient une erreur explicite. | P0 |
| FR-API-005 | Le tenant n'est jamais déduit d'un champ client non vérifié ; l'appartenance est contrôlée à chaque requête. | P0 |
| FR-API-006 | Le rate limiting protège l'authentification, les exports et les endpoints coûteux. | P0 |
| FR-API-007 | Les uploads passent par des URLs pré-signées et une validation serveur. | P0 |
| FR-API-008 | Les webhooks de paiement (post-MVP) sont signés, idempotents et rejouables sans double écriture. | P2 |

---

## 8. Règles métier

### 8.1 Tenant et cycle de vie

- **BR-TEN-01** — Toute donnée métier appartient à exactement un tenant.
- **BR-TEN-02** — Un utilisateur ne peut agir que dans un tenant où il possède une
  appartenance active ; l'appartenance est vérifiée côté serveur.
- **BR-TEN-03** — États du tenant : `pending`, `active`, `past_due`, `suspended`,
  `archived`. Transitions autorisées : pending→active ou refusé ; active→past_due→suspended ;
  suspended→active après régularisation ; active/suspended→archived après procédure.
- **BR-TEN-04** — Un tenant suspendu pour impayé passe par une période de grâce ;
  ensuite, l'accès métier est bloqué mais les données ne sont pas supprimées.
- **BR-TEN-05** — Un tenant archivé est en lecture seule pour l'éditeur et peut être
  exporté ; sa suppression définitive suit la politique de rétention.
- **BR-TEN-06** — L'acceptation d'un établissement ne donne aucun accès aux données
  d'un autre établissement.

### 8.2 Année scolaire et structure

- **BR-ACD-01** — Une année scolaire possède un libellé unique par école et une seule
  année peut être `active` à la fois ; les autres sont `planned` ou `closed`.
- **BR-ACD-02** — Les périodes d'une année ne se chevauchent pas et couvrent la période
  d'évaluation déclarée.
- **BR-ACD-03** — Un Grade appartient à un Cycle, qui appartient à un EducationLevel.
- **BR-ACD-04** — Une Section ne peut être proposée qu'au secondaire ; elle est
  configurée par l'école et peut être restreinte à certains grades.
- **BR-ACD-05** — Une classe est unique par (année, grade, section, parallèle).
  La parallèle est une chaîne libre non vide (A, B, C, D, Bis…), sans limite de nombre.
- **BR-ACD-06** — Une classe ne mélange jamais plusieurs grades.
- **BR-ACD-07** — Une classe contenant des inscriptions, notes, présences ou paiements
  ne peut être supprimée, seulement archivée.
- **BR-ACD-08** — Les matières et sections ne sont jamais codées en dur dans le code ;
  elles sont des données du tenant.
- **BR-ACD-09** — Toute structure utilisée dans une année clôturée reste consultable
  et immuable.

### 8.3 Élèves, inscriptions et parents

- **BR-STD-01** — Un élève appartient à un tenant ; il ne peut pas être partagé
  entre tenants.
- **BR-STD-02** — Un élève a au plus une inscription active par année et par école.
- **BR-STD-03** — Une inscription active doit référencer une classe active de l'année.
- **BR-STD-04** — Le matricule est unique dans le tenant ; sa modification est
  auditée et exceptionnelle.
- **BR-STD-05** — Un changement de classe conserve les données de la classe d'origine
  et crée un historique daté.
- **BR-STD-06** — Un élève avec des notes, paiements ou documents ne peut pas être
  supprimé définitivement ; il peut être archivé.
- **BR-STD-07** — Un parent ne voit que les enfants pour lesquels un lien actif et
  vérifié existe dans le tenant courant.
- **BR-STD-08** — Un parent peut avoir plusieurs enfants, y compris dans plusieurs
  tenants, mais chaque accès reste cloisonné par tenant.
- **BR-STD-09** — Les données médicales sont optionnelles, à accès restreint et ne
  sont pas incluses dans les exports génériques.
- **BR-STD-10** — Un élève archivé n'apparaît plus dans les listes actives ni dans
  les nouvelles évaluations, mais son historique reste consultable par les ayants droit.

### 8.4 Enseignants et affectations

- **BR-TCH-01** — En maternelle/primaire, une classe a au plus un titulaire actif à
  un instant donné ; un remplacement crée une nouvelle affectation datée.
- **BR-TCH-02** — Au secondaire, une affectation active est unique par
  (enseignant, matière, classe, année). Une co-intervention exige une évolution de
  modèle (hors MVP) et ne doit pas être improvisée.
- **BR-TCH-03** — Un enseignant ne peut saisir une note/présence que pour une classe
  et une matière affectées, sur une période valide.
- **BR-TCH-04** — Un remplacement n'efface pas l'affectation d'origine et prend fin
  à sa date de fin.
- **BR-TCH-05** — La charge hebdomadaire déclarée peut différer du planning, mais
  l'écart est signalé à la publication de l'emploi du temps.
- **BR-TCH-06** — Un enseignant ne peut pas valider administrativement ses propres
  notes comme s'il était chef de département ; la validation de publication appartient
  aux rôles autorisés.

### 8.5 Présences

- **BR-ATT-01** — Une session de présence appartient à une classe et à une date ;
  chaque élève actif de la classe doit avoir exactement un statut.
- **BR-ATT-02** — Statuts : `present`, `absent`, `absent_justified`, `late`.
- **BR-ATT-03** — Une absence devient justifiée après acceptation d'un justificatif ;
  le statut d'origine reste auditable.
- **BR-ATT-04** — Toute correction après validation exige un motif et produit un audit.
- **BR-ATT-05** — Un élève retiré/transféré n'apparaît plus dans les sessions
  futures ; son historique reste intact.
- **BR-ATT-06** — Une absence hors ligne est synchronisée avec l'horodatage client
  et l'horodatage serveur, tous deux conservés.
- **BR-ATT-07** — Un conflit de présence (deux saisies différentes pour le même élève
  et la même session) n'est jamais résolu silencieusement : la dernière version
  validée serveur gagne, le conflit est signalé et audité.

### 8.6 Notes, moyennes et bulletins

- **BR-NOT-01** — Une note est liée à une évaluation, une inscription, une matière
  et une période ; elle est unique par (évaluation, élève).
- **BR-NOT-02** — La note doit être comprise entre 0 et la note maximale de l'évaluation.
- **BR-NOT-03** — Une note ne peut être saisie que si la période est ouverte et que
  l'enseignant est affecté.
- **BR-NOT-04** — Après publication, la note est en lecture seule ; la correction
  exige une permission dédiée, un motif et un audit.
- **BR-NOT-05** — La moyenne d'une matière est calculée selon les poids/coefficients
  configurés ; la moyenne générale combine les matières selon leurs coefficients.
- **BR-NOT-06** — Les élèves absents à une évaluation sont traités selon une règle
  configurable ; aucune valeur implicite non configurée n'est appliquée.
- **BR-NOT-07** — Un bulletin publié est un instantané immuable ; les corrections
  produisent un avenant daté et audité.
- **BR-NOT-08** — Un parent/élève ne voit que les notes et bulletins publiés.
- **BR-NOT-09** — Le rang est optionnel ; en cas d'égalité, les élèves sont
  départagés par **ordre alphabétique** (nom, prénom, post-nom), collation française,
  insensible à la casse et aux accents. La règle appliquée est snapshotée dans le
  bulletin publié.
- **BR-NOT-10** — Les moyennes et pourcentages sont affichés avec **une décimale**,
  sans arrondi intermédiaire ; les notes brutes sont conservées. La même règle
  s'applique à l'UI, aux exports et aux bulletins.

### 8.7 Emploi du temps

- **BR-TTB-01** — Un créneau ne peut accueillir qu'une seule entrée pour une classe,
  une salle et un enseignant donnés.
- **BR-TTB-02** — Un enseignant ne peut pas être planifié dans deux classes/salles
  au même créneau.
- **BR-TTB-03** — Une salle ne peut pas être réservée deux fois au même créneau.
- **BR-TTB-04** — Une entrée doit référencer une affectation active pour la période.
- **BR-TTB-05** — Le dépassement du volume horaire est un avertissement configurable ;
  il devient bloquant si l'école l'exige.
- **BR-TTB-06** — Une substitution ne modifie pas l'entrée d'origine ; elle crée une
  substitution datée et notifiée.

### 8.8 Finances et devises

- **BR-FIN-01** — Toute facture, paiement, dépense et salaire porte une devise
  explicite et un montant en unité mineure entière.
- **BR-FIN-02** — La devise de référence de l'école sert aux rapports consolidés ;
  elle ne remplace jamais la devise d'origine d'une transaction.
- **BR-FIN-03** — Le taux de change appliqué est enregistré avec la transaction ;
  il n'est jamais recalculé rétroactivement.
- **BR-FIN-04** — Une facture ne peut être payée au-delà de son solde que via un
  crédit explicitement créé ; aucun surpaiement silencieux.
- **BR-FIN-05** — Un paiement validé n'est jamais supprimé ; il est annulé par
  contre-écriture avec motif, permission et audit.
- **BR-FIN-06** — Une facture annulée ne peut plus recevoir de paiement.
- **BR-FIN-07** — Le numéro de facture/reçu est séquentiel et unique par tenant et
  par exercice ; la séquence ne recule jamais.
- **BR-FIN-08** — Un paiement doit être rattaché à un payeur identifié (parent,
  élève, employé, autre) et, si possible, à une facture.
- **BR-FIN-09** — Les remboursements exigent `payment.refund`, un motif et une trace.
- **BR-FIN-10** — Les rapports bi-devise indiquent le taux utilisé ; une somme
  consolidée sans taux historique est interdite.
- **BR-FIN-11** — Une année scolaire clôturée rend ses écritures financières non
  modifiables sans réouverture exceptionnelle auditée.
- **BR-FIN-12** — Les paiements scolaires ne sont jamais saisis hors ligne.

### 8.9 Paie

- **BR-PAY-01** — Aucun employé rémunéré ne peut être absent de la paie ; un employé
  sans compte utilisateur reste éligible.
- **BR-PAY-02** — Un cycle de paie couvre une période définie et ne peut inclure un
  employé sans contrat actif sur cette période, sauf élément exceptionnel motivé.
- **BR-PAY-03** — Le calcul utilise le contrat, les primes, retenues et avances
  applicables à la période ; aucune donnée n'est modifiée rétroactivement sans audit.
- **BR-PAY-04** — Un cycle validé est immuable ; une correction passe par annulation
  motivée et création d'un nouveau cycle.
- **BR-PAY-05** — L'approbateur ne peut pas être le créateur ou bénéficiaire du cycle
  qu'il approuve (séparation des duties) ; en cas d'effectif insuffisant, une
  dérogation motivée et auditée est requise.
- **BR-PAY-06** — Un cycle payé ne peut pas être payé une seconde fois ; le paiement
  est idempotent.
- **BR-PAY-07** — Les bulletins de paie sont générés en PDF et conservés ; ils ne
  sont accessibles qu'à l'employé concerné et aux rôles de paie autorisés.
- **BR-PAY-08** — La devise du contrat et la devise du paiement peuvent différer ;
  le taux est enregistré et le bulletin affiche les deux montants.
- **BR-PAY-09** — Les cotisations/impôts sont paramétrés par l'école et validés avec
  un professionnel local ; le produit ne certifie pas leur conformité fiscale.

### 8.10 Rôles et permissions

- **BR-IAM-01** — Un rôle est un ensemble de permissions ; un utilisateur peut cumuler
  plusieurs rôles, et ses permissions sont l'union.
- **BR-IAM-02** — Les rôles système ne sont pas modifiables ; les rôles personnalisés
  sont créés au niveau du tenant.
- **BR-IAM-03** — Un créateur de rôle ne peut accorder que des permissions qu'il
  possède ; aucun rôle ne peut contenir une permission globale SaaS.
- **BR-IAM-04** — Un rôle secondaire-only n'est pas assignable dans un établissement
  sans secondaire.
- **BR-IAM-05** — Une permission n'est jamais suffisante à elle seule : le contexte
  (tenant, affectation, lien parent, période, ressource) est vérifié.
- **BR-IAM-06** — Le retrait d'un rôle invalide immédiatement les permissions dans
  les requêtes suivantes, sans attendre l'expiration des tokens.
- **BR-IAM-07** — Un utilisateur ne peut pas s'attribuer lui-même davantage de
  permissions, ni contourner la séparation des duties.
- **BR-IAM-08** — Un employé peut exister sans utilisateur ; un utilisateur peut
  exister sans employé (parent, élève).
- **BR-IAM-09** — Les rôles globaux (SUPER_ADMIN, SUPER_COMPTABLE) ne donnent pas
  automatiquement accès aux données métier des tenants.

### 8.11 Abonnement

- **BR-SBS-01** — Un tenant actif doit avoir un abonnement ou un essai valide.
- **BR-SBS-02** — Le passage en `past_due` puis `suspended` est piloté par les
  échéances et la politique de grâce ; il ne supprime aucune donnée.
- **BR-SBS-03** — Un changement de plan est historisé et ne modifie pas les factures
  déjà émises.
- **BR-SBS-04** — Le nombre d'élèves actifs servant au palier est calculé selon une
  règle définie (inscriptions actives de l'année active).
- **BR-SBS-05** — L'export des données reste possible pendant la période de grâce et
  après suspension, sur demande et selon procédure.

---

## 9. RBAC, rôles et permissions

### 9.1 Catalogue de permissions (base)

Les permissions sont des chaînes `domaine.action`. Le catalogue complet sera figé en
Phase 4 ; le PRD fixe les domaines et actions minimales.

| Domaine | Permissions |
|---|---|
| SaaS tenants | `saas.tenant.read`, `saas.tenant.approve`, `saas.tenant.suspend`, `saas.tenant.archive` |
| SaaS plans/abonnements | `saas.plan.manage`, `saas.subscription.read`, `saas.subscription.manage` |
| SaaS finances | `saas.billing.read`, `saas.billing.manage`, `saas.expense.manage`, `saas.report.export` |
| SaaS administration | `saas.admin.manage`, `saas.settings.manage`, `saas.stats.read`, `saas.support.access` |
| École | `tenant.settings.read`, `tenant.settings.update`, `tenant.subscription.read` |
| Structure | `academic.year.manage`, `academic.structure.manage`, `academic.class.read`, `academic.class.manage`, `academic.subject.manage`, `academic.timetable_slot.manage` |
| Utilisateurs | `user.read`, `user.create`, `user.update`, `user.disable`, `user.session.revoke` |
| Rôles | `role.read`, `role.create`, `role.update`, `role.assign`, `role.delete` |
| Employés | `employee.read`, `employee.create`, `employee.update`, `employee.archive` |
| Contrats | `contract.read`, `contract.create`, `contract.update` |
| Élèves | `student.read`, `student.create`, `student.update`, `student.archive`, `student.restore`, `student.medical.read` |
| Inscriptions | `enrollment.read`, `enrollment.create`, `enrollment.update`, `enrollment.transfer` |
| Parents | `parent.read`, `parent.link.manage` |
| Enseignants | `teacher.read`, `teacher.manage`, `assignment.manage` |
| Présences | `attendance.read`, `attendance.create`, `attendance.update`, `attendance.justify` |
| Examens | `exam.read`, `exam.create`, `exam.update`, `exam.publish` |
| Notes | `grade.read`, `grade.create`, `grade.update`, `grade.publish` |
| Bulletins | `reportcard.read`, `reportcard.generate`, `reportcard.publish`, `reportcard.template.manage` |
| Emploi du temps | `timetable.read`, `timetable.manage`, `timetable.publish` |
| Finances | `fee.read`, `fee.manage`, `invoice.read`, `invoice.create`, `invoice.update`, `invoice.void`, `payment.read`, `payment.create`, `payment.update`, `payment.refund`, `expense.read`, `expense.manage`, `exchange_rate.manage` |
| Paie | `payroll.read`, `payroll.create`, `payroll.approve`, `payroll.pay`, `salary.read`, `salary.manage`, `contract.read` |
| Bibliothèque | `library.read`, `library.manage`, `loan.create`, `loan.return` |
| Notifications | `notification.send`, `notification.template.manage` |
| Documents | `document.read`, `document.upload`, `document.delete` |
| Rapports | `report.read`, `report.export` |
| Audit | `audit.read` |

### 9.2 Rôles système — portée et principe

| Rôle | Portée | Accès principal | Restrictions |
|---|---|---|---|
| SUPER_ADMIN | Global SaaS | Tenants, plans, abonnements, paramètres, stats | Pas d'accès métier tenant sans procédure support auditée |
| SUPER_COMPTABLE | Global SaaS | Facturation, revenus, dépenses, rapports SaaS | Aucune administration de tenant |
| Promoteur | Tenant | Direction, abonnement, rapports | Écoles privées ; permissions financières selon configuration |
| Directeur | Tenant (fondamental) | Structure, élèves, personnel, vie scolaire | Rôle limité aux niveaux fondamentaux |
| Préfet des études | Tenant (secondaire) | Académique, notes, bulletins, emploi du temps | Secondaire uniquement |
| Directeur des études | Tenant (secondaire) | Organisation académique | Secondaire uniquement |
| Directeur des disciplines | Tenant (secondaire) | Discipline, présences | Secondaire uniquement |
| Surveillant | Tenant (secondaire) | Présences, incidents | Classes affectées |
| Comptable | Tenant | Finances, paie | Pas de modification académique |
| Bibliothécaire | Tenant | Bibliothèque | Pas d'accès finances |
| Enseignant | Tenant | Classes/matières affectées | Pas d'accès global aux élèves |
| Parent | Tenant | Ses enfants | Aucun autre enfant |
| Élève | Tenant | Lui-même | Notes publiées uniquement |
| Personnel | Tenant | Permissions du rôle personnalisé | Aucun accès implicite |

> La matrice détaillée rôle × permission sera produite en Phase 4 et devra rester
> alignée sur les règles d'applicabilité et de contexte. Les rôles système ne sont pas
> modifiables par les tenants.

### 9.3 Autorisation contextuelle — règles obligatoires

| Contexte | Règle |
|---|---|
| Tenant | L'appartenance active au tenant est vérifiée à chaque requête ; le tenant n'est jamais déduit d'un paramètre client non vérifié. |
| Enseignant | Peut lire/modifier une note si : membre du tenant, affectation active à la classe et à la matière, évaluation concernée, période ouverte, permission `grade.*`, note non verrouillée. |
| Enseignant | Peut saisir les présences si : affectation à la classe, session valide, permission `attendance.create`, et hors période clôturée. |
| Parent | Peut lire un élève si : lien actif parent-enfant, même tenant, permission de lecture, donnée publiée/autorisée. |
| Élève | Accès limité à sa propre inscription et aux données publiées. |
| Comptable | Accès aux finances du tenant uniquement ; aucune modification de note/élève au-delà des permissions accordées. |
| Approbation de paie | Permission `payroll.approve` + séparation des duties + cycle non auto-créé. |
| SUPER_ADMIN | Accès SaaS agrégé ; accès métier tenant uniquement via support access explicite, limité et audité. |
| Rôle personnalisé | Accès borné par ses permissions et sa portée (niveau/grade/section/classe) ; jamais au-delà du tenant. |

---

## 10. Multi-tenancy

| ID | Exigence | Prio |
|---|---|---|
| MT-01 | Chaque table métier possède une clé de tenant obligatoire et non nulle. | P0 |
| MT-02 | PostgreSQL RLS est activée sur les tables métier et la politique s'appuie sur le contexte de session serveur. | P0 |
| MT-03 | Le backend établit le contexte de tenant avant toute requête métier ; aucune requête ne s'exécute sans contexte. | P0 |
| MT-04 | Les clés étrangères inter-tenants sont interdites ; les contraintes composites incluent le tenant lorsque pertinent. | P0 |
| MT-05 | Les tests d'intégration incluent des tentatives d'accès inter-tenant (IDOR, changement d'ID, paramètre de tenant). | P0 |
| MT-06 | Les caches Redis sont préfixés par tenant et jamais réutilisés entre tenants. | P0 |
| MT-07 | Les jobs asynchrones (rapports, notifications, exports) portent un tenant et le vérifient. | P0 |
| MT-08 | Les fichiers S3 sont isolés par préfixe et par politique d'accès signée. | P0 |
| MT-09 | Les logs ne contiennent jamais de secrets ni de données d'un autre tenant ; le tenant est journalisé. | P0 |
| MT-10 | Un utilisateur multi-tenant ne voit jamais de données fusionnées non sollicitées ; le changement de contexte est explicite. | P0 |

---

## 11. Authentification et sécurité

- Access token courte durée ; refresh token rotatif, révocable, stocké de façon sûre
  (cookie httpOnly/Secure côté web, Keychain/Keystore côté mobile).
- Argon2id avec paramètres conformes à l'état de l'art ; mots de passe vérifiés côté
  serveur ; aucune politique de mot de passe affaiblie pour les rôles sensibles.
- Rate limiting par IP, identifiant et tenant sur login/reset/MFA.
- MFA TOTP obligatoire pour les rôles sensibles au MVP ; codes de secours.
- Détection de réutilisation de refresh token → révocation de la famille.
- Révocation immédiate des sessions d'un utilisateur désactivé.
- CORS restrictif, en-têtes de sécurité, CSP côté web, validation stricte des entrées,
  requêtes paramétrées, protection IDOR, uploads contrôlés.
- Secrets gérés hors dépôt ; rotation documentée.
- Journalisation structurée sans PII inutile ; corrélation par `request_id`.
- Sauvegardes chiffrées et restauration testée ; PITR PostgreSQL.
- Moindre privilège pour les comptes de base de données et d'infrastructure.
- Séparation des rôles SaaS et tenant ; support access tracé.

---

## 12. Exigences non fonctionnelles

| ID | Domaine | Exigence | Prio |
|---|---|---|---|
| NFR-001 | Performance | p95 < 300 ms pour les lectures courantes ; p95 < 800 ms pour les écritures courantes (hors exports/reports). | P0 |
| NFR-002 | Performance | Les listes sont paginées (max 100 éléments) et les exports volumineux sont asynchrones. | P0 |
| NFR-003 | Performance | Les écrans mobiles critiques (présences, notes) fonctionnent avec un cache local et un réseau lent. | P0 |
| NFR-004 | Disponibilité | 99,5 % au MVP, 99,9 % à terme ; maintenance planifiée annoncée. | P0 |
| NFR-005 | Résilience | RPO ≤ 15 min, RTO ≤ 4 h ; sauvegardes testées trimestriellement. | P0 |
| NFR-006 | Sécurité | OWASP Top 10, isolation tenant, MFA, audit, chiffrement en transit et au repos. | P0 |
| NFR-007 | Confidentialité | Minimisation, consentement parental, droit d'accès/correction, rétention conforme au droit congolais. | P0 |
| NFR-008 | Accessibilité web | WCAG 2.1 AA : navigation clavier, contraste, lecteurs d'écran, focus visible. | P0 |
| NFR-009 | Accessibilité mobile | TalkBack/VoiceOver, tailles de police système, zones tactiles ≥ 44 pt, contraste. | P0 |
| NFR-010 | UX | Squelettes de chargement, états vides, erreurs actionnables, offline explicite. | P0 |
| NFR-011 | Localisation | Français uniquement, formats `dd/MM/yyyy`, espaces insécables, devises USD/CDF. | P0 |
| NFR-012 | Compatibilité web | Deux dernières versions majeures de Chrome, Firefox, Safari, Edge ; responsive 360 px+. | P1 |
| NFR-013 | Compatibilité mobile | Android 8.0 (API 26) minimum, cible la plus récente ; iOS 16 minimum (Q30 résolu) ; appareils d'entrée de gamme inclus. | P0 |
| NFR-014 | Observabilité | Logs structurés, métriques, traces, alertes erreurs/latence/échecs de synchronisation. | P0 |
| NFR-015 | Maintenabilité | Monolithe modulaire, frontières explicites, migrations versionnées, tests automatisés. | P0 |
| NFR-016 | Portabilité | Pas de dépendance exclusive à un fournisseur cloud ; stockage S3-compatible. | P1 |
| NFR-017 | Scalabilité | Montée en charge horizontale de l'API ; base et index dimensionnés pour des dizaines de milliers d'élèves par tenant. | P1 |
| NFR-018 | Auditabilité | 100 % des actions sensibles tracées, requêtables et exportables. | P0 |
| NFR-019 | Qualité | Lint, type checking, tests unitaires/intégration/E2E exigés en CI avant fusion. | P0 |
| NFR-020 | Sauvegarde | Export complet des données d'un tenant sur demande, dans un format documenté. | P1 |

---

## 13. Contrats API (principes, non implémentation)

- REST JSON, préfixe `/api/v1`, documentation OpenAPI générée.
- Authentification `Authorization: Bearer <access_token>`.
- Contexte tenant explicitement vérifié ; rejet `403` si appartenance absente,
  `404` pour une ressource inexistante ou hors tenant (éviter la fuite d'existence).
- Erreur standard :
  `{ "code": "...", "message": "...", "details": [...], "request_id": "..." }`.
- Pagination : `page`, `page_size` (max 100), `total` quand raisonnable ; tri/filtre
  documentés et validés côté serveur.
- Mutations financières et synchronisations offline : en-tête `Idempotency-Key`.
- Concurrence : champ `version` et `If-Match` pour les mises à jour sensibles.
- Les dates sont transmises en ISO 8601 UTC ; l'affichage applique `Africa/Kinshasa`.
- Les montants sont transmis en unité mineure entière + code devise, jamais en flottant.
- Les fichiers passent par des URLs pré-signées, avec validation côté serveur.
- Les webhooks (post-MVP) sont signés, horodatés et rejouables idempotemment.

---

## 14. Spécificités RDC

| ID | Exigence | Prio |
|---|---|---|
| DRC-001 | Gestion native USD/CDF : frais, factures, paiements, salaires, dépenses et rapports. | P0 |
| DRC-002 | Taux de change saisi avec source, horodatage et auteur ; historique immuable. | P0 |
| DRC-003 | Modèles de structure RDC livrés : maternelle 1–3, primaire 1–6, secondaire 7e/8e C.O. et 1re–4e. | P0 |
| DRC-004 | Sections professionnelles configurables (Électronique, Construction, Électricité, Mécanique, etc.). | P0 |
| DRC-005 | Fuseau `Africa/Kinshasa`, téléphone `+243`, format de date français (`dd/MM/yyyy`), séparateurs de milliers conformes. | P0 |
| DRC-006 | Modes de paiement : espèces, virement, chèque, mobile money, carte, autre. | P0 |
| DRC-007 | Les fournisseurs mobile money et banques sont paramétrables ; aucune intégration directe exigée au MVP. | P0 |
| DRC-008 | Paie : cotisations et impôts paramétrables, validés par un expert local ; pas de télé-déclaration au MVP. | P1 |
| DRC-009 | Calendrier scolaire et périodes par défaut configurables, à valider avec les écoles pilotes ; aucune valeur imposée. | P0 |
| DRC-010 | Bulletins : format de référence RDC `RDC-REF-V1` versionné, avec en-tête officiel, branches, travaux journaliers par période, examens, maxima, totaux, pourcentage, décision, place, conduite et signatures. Un spécimen officiel ultérieur donne lieu à une nouvelle version de template. | P0 |
| DRC-011 | Examen d'État / Diplôme d'État : exports et champs prévus ; gestion complète à statuer (Q22). | P2 |
| DRC-012 | Protection des données : conformité au cadre congolais à valider avec un conseil juridique ; registre de traitement et consentement parental. | P0 |
| DRC-013 | Hébergement : AWS `af-south-1` (Afrique du Sud), multi-zone, portabilité et export garantis (Q6 résolu par délégation PO). | P0 |
| DRC-014 | Support utilisateur en français, adapté aux contraintes de connectivité (WhatsApp/e-mail). | P1 |
| DRC-015 | Le support sécurisé du bulletin (cartonné, codifié par niveau) est une contrainte opérationnelle et anti-falsification ; le logiciel ne produit pas le carton lui-même, mais doit produire les données et l'impression conformes. | P1 |
| DRC-016 | Le bulletin reflète le nombre réel de cours de la classe, **y compris les cours optionnels propres à la classe**, et le coefficient effectif de chaque cours ; aucune liste ni aucun nombre n'est codé en dur. | P0 |
| DRC-017 | En cas d'ex æquo de moyenne pondérée, l'ordre alphabétique (nom, prénom, post-nom) départage ; les pourcentages affichés sont arrondis à une décimale. | P0 |
| DRC-018 | **Décision PO (2026-10-17)** : en l'absence de spécimen officiel, le format de référence `RDC-REF-V1` est adopté par délégation. Il est versionné, non certifié, et remplacé par `RDC-REF-V2` si un spécimen officiel est fourni, sans réécriture des bulletins publiés. | P0 |

### 14.1 Bulletin de référence RDC — `RDC-REF-V1`

**Décision PO (2026-10-17)** : en l'absence de spécimen officiel, le Product Owner a
délégué le choix du format. `RDC-REF-V1` est adopté comme **référence interne
versionnée** ; il ne constitue pas une certification de l'autorité éducative. Un
spécimen officiel ultérieur donnera lieu à `RDC-REF-V2`, sans réécriture des
bulletins publiés. Le design détaillé et les maquettes figurent dans
[`docs/ux/report-card-design-proposal.md`](../ux/report-card-design-proposal.md).

Le format de référence retient :

- **Support** : A4 portrait, marges de 10–12 mm, impression noir et blanc, tableau
  à 8–9 pt ; variante A4 paysage disponible pour le tableau annuel.
- **En-tête** : République Démocratique du Congo, ministère compétent, identifiant
  de l'école, province éducationnelle, école et code, logo éventuel ; titre
  « Bulletin de l'élève », année scolaire, niveau, section et option.
- **Identité** : élève (nom, post-nom, prénom), sexe, date et lieu de naissance,
  matricule, numéro de permis, classe, section, option, effectif, titulaire,
  période et date d'édition.
- **Tableau par branche** : deux semestres empilés ; pour chaque semestre, travaux
  journaliers TJ1 et TJ2, examen, repêchage éventuel, total, pourcentage,
  coefficient, points pondérés et maximum pondéré.
- **Maxima** : par défaut 10/10/20/40 pour un semestre ; variantes 20/20/40/80 ou
  valeurs propres à une branche, configurables et snapshotées.
- **Branches et pondération** : le nombre de branches varie selon la classe, y
  compris les **cours optionnels propres à la classe**, identifiés `(O)` ; chaque
  cours porte un coefficient effectif configurable (> 0). Aucune liste ni aucun
  nombre n'est codé en dur. Les coefficients sont saisis par l'école ; le produit
  ne code aucune table nationale de coefficients.
- **Calculs** : pourcentage semestriel = Σ(total × coefficient) ÷
  Σ(max × coefficient) × 100 ; affichage à une décimale, sans arrondi
  intermédiaire. Synthèse annuelle par défaut : Σ points pondérés annuels ÷
  Σ maxima pondérés annuels × 100.
- **Repêchage** : activable par schéma d'évaluation ; s'il est actif, note, total et
  pourcentage rectifiés sont affichés et snapshotés ; sinon, aucune colonne vide.
- **Rang** : calculé sur le pourcentage pondéré décroissant ; ex æquo départagés par
  ordre alphabétique (nom, prénom, post-nom), collation française.
- **Décision** : libellés et seuils configurés dans `DecisionRule`, sans valeur
  codée en dur ; configuration obligatoire avant publication. Le format v1 affiche
  le libellé configuré, sans présumer d'une terminologie officielle.
- **Bas de bulletin** : maxima généraux, totaux, pourcentage, décision, place et
  effectif, application, conduite, absences et retards.
- **Signatures** : titulaire, préfet/directeur, sceau de l'établissement ; date ;
  signature des parents optionnelle.
- **Pagination** : en-tête et colonnes répétés ; lignes non coupées ; synthèse et
  signatures sur la dernière page.
- **Versionnement** : `RDC-REF-V1` est immuable dès qu'un bulletin publié l'utilise ;
  le bulletin conserve le code, la version et le checksum du template ainsi que son
  snapshot.
- **Support physique** : les bulletins cartonnés sécurisés et leur codification par
  niveau restent des opérations externes de l'école ou de l'autorité ; le produit
  fournit le PDF et les données conformes, et trace la publication.

> **Références de veille** (non normatives ; elles pourront nourrir une future
> version du format) :
> - Modèle de bulletin RDC publié : https://fr.scribd.com/document/815133296/BULLETIN-ORIGINAL-KIN
> - Rétablissement des bulletins 2025-2026 : https://lepotentiel.cd/2026/02/26/rdc-le-gouvernement-retablit-la-delivrance-reguliere-des-bulletins-scolaires-pour-lannee-2025-2026/
> - Bulletins cartonnés et codification par niveau : https://vraiethematique.net/actualite/education-des-bulletins-scolaires-cartonnes-generalises-aux-60-provinces-educationnelles/
> - Distribution des bulletins cartonnés : https://infos27.cd/2026/02/26/education-des-bulletins-cartonnes-enfin-distribues-aux-60-provinces-educationnelles/
>
> Le produit accepte une **version de template** pour absorber les évolutions
> officielles sans casser les bulletins déjà publiés.

---

## 15. Cas limites transverses

| ID | Cas | Comportement attendu |
|---|---|---|
| EC-01 | Deux élèves ont le même nom et la même date de naissance | Double détection avertit ; création autorisée avec matricules distincts |
| EC-02 | Un parent a des enfants dans deux tenants | Basculement de tenant explicite ; aucun mélange de listes |
| EC-03 | Un enseignant remplace un collègue en cours d'année | Nouvelle affectation datée ; l'ancienne reste consultable ; notes attribuables selon la période |
| EC-04 | Un élève change de classe en cours d'année | Historique de classe conservé ; notes/présences restent rattachées à la période d'origine |
| EC-05 | Une note est saisie deux fois hors ligne depuis deux appareils | Idempotence par évaluation/élève ; conflit signalé, dernière version serveur gagnante, audit |
| EC-06 | Une note est modifiée après publication | Refus sauf permission de correction + motif ; avenant de bulletin |
| EC-07 | Un paiement CDF règle une facture USD à un taux différent | Taux figé, équivalent calculé, reçu mentionne les deux montants |
| EC-08 | Un parent paie deux fois la même facture | Détection d'idempotence/clé ; second paiement refusé ou affecté à un crédit explicite |
| EC-09 | Un cycle de paie est payé deux fois | Refus serveur ; paiement unique par cycle |
| EC-10 | Un employé sans compte est inclus en paie | Autorisé ; bulletin consultable par les rôles de paie |
| EC-11 | Un tenant est suspendu | Connexions métier bloquées, données conservées, export possible selon politique |
| EC-12 | Un utilisateur perd un rôle pendant sa session | Permissions recalculées côté serveur ; accès refusé immédiatement |
| EC-13 | Un utilisateur tente d'accéder à un élève d'un autre tenant par ID | `404`/`403` selon la politique anti-fuite ; incident journalisé |
| EC-14 | Une classe est supprimée avec des élèves | Suppression refusée ; archivage proposé |
| EC-15 | Une année est clôturée puis une correction est demandée | Réouverture exceptionnelle avec permission spécifique, motif et audit |
| EC-16 | Le taux de change change après une transaction | Historique inchangé ; nouveau taux pour les nouvelles transactions |
| EC-17 | Un enseignant a deux affectations qui se chevauchent | Conflit bloqué dans l'emploi du temps ; affectation elle-même signalée |
| EC-18 | Un élève est archivé puis réinscrit | Nouvelle inscription ; historique conservé ; aucun doublon de matricule actif |
| EC-19 | Un upload de document est malveillant ou trop volumineux | Rejet, analyse antivirus, aucun stockage public |
| EC-20 | Une synchronisation mobile échoue définitivement | Statut `FAILED`, détail visible, action de réessai/resolution |
| EC-21 | L'horloge de l'appareil est incorrecte | Horodatage serveur prévaut ; l'horodatage client est conservé comme information |
| EC-22 | Une classe dépasse sa capacité | Avertissement ou blocage selon configuration |
| EC-23 | Un rôle personnalisé tente d'inclure une permission SaaS | Refus à la création et à l'assignation |
| EC-24 | Un SUPER_ADMIN tente d'accéder aux notes d'un tenant | Refus sans support access explicite, limité et audité |

---

## 16. Dépendances

### 16.1 Dépendances de phases

- Phase 3 (Model) : entités, cardinalités, contraintes, ERD détaillé, stratégie
  bi-devise et historique.
- Phase 4 (Architecture) : modules, API, RLS, auth, offline, stockage, CI/CD,
  ADR (dont devise/taux, temps, permissions, offline).
- Phase 5 (UX) : parcours, design system, états, accessibilité, UX native.
- Phase 6 (Epics) : découpage.
- Phase 7 (Stories) : backlog exécutable.

### 16.2 Dépendances externes

| Dépendance | Usage | Statut |
|---|---|---|
| Fournisseur e-mail transactionnel | Vérification, reset, notifications | À choisir |
| FCM / APNs | Push mobile | Standard |
| Stockage S3-compatible | Documents, PDF | À choisir |
| Fournisseur SMS/WhatsApp | Post-MVP | À évaluer |
| Mobile money / banques | Post-MVP | À évaluer |
| Conseil juridique congolais | Conformité données, paie, documents | À engager |
| Expert-comptable congolais | Règles de paie, taxes, devises | À engager |
| Écoles pilotes | Validation terrain | À recruter |

---

## 17. Critères de sortie du MVP

1. Un établissement peut être inscrit, validé, abonné et activé de bout en bout.
2. Un directeur configure une année, ses niveaux, sections et classes parallèles.
3. Les élèves, parents, enseignants et employés sont créés et liés correctement.
4. Les affectations (titulaire et matière/classe) sont opérationnelles.
5. Les présences et notes sont saisies en ligne et hors ligne, avec synchronisation.
6. Les bulletins de période sont générés, publiés et consultables par les parents.
7. Les frais, factures et paiements USD/CDF sont enregistrés, reçus et rapportés.
8. Les employés, contrats et cycles de paie simple sont gérés et payés une seule fois.
9. Les rapports essentiels sont disponibles et exportables selon permissions.
10. L'audit couvre 100 % des actions sensibles définies dans ce PRD.
11. Les tests d'accès inter-tenant échouent tous (aucune fuite).
12. Les parcours critiques sont accessibles et utilisables sur web, Android et iOS
    selon le séquencement validé, avec états offline/erreur/chargement.
13. La documentation (OpenAPI, runbook, sauvegarde/restauration) est à jour.

---

## 18. Questions ouvertes et décisions en attente

> **Périmètre verrouillé (Phase 11, 2026-10-18)** : les questions ci-dessous ne
> peuvent ni retirer ni ajouter une story P0. Q28 et Q29 restent des conditions
> de release avec échéances fermes (2027-01-31 et 2027-03-31).

| ID | Question | Recommandation | Bloquante |
|---|---|---|---|
| Q4 | Paiements au MVP | **Résolu (PO, 2026-10-17)** : encaissement enregistré en ligne par le comptable/caissier ; modes de paiement configurables ; intégration fournisseur post-MVP | Non (MVP possible) |
| Q5 | Paie au MVP | Cycles et paiements internes, pas de télé-déclaration | Non |
| Q6 | Hébergement/localisation des données | **Résolu par délégation PO (2026-10-17)** : AWS région `af-south-1` (Afrique du Sud), multi-zone, stockage S3, PostgreSQL et Redis managés ; sauvegardes chiffrées et portabilité garantie. Conformité finale à confirmer avant production (Q29) | Oui (architecture) |
| Q7 | Multi-établissements | Tenant = établissement ; multi-appartenance utilisateur | Non (déjà proposé) |
| Q8 | Modèle tarifaire | Paliers d'élèves + modules | Non (business) |
| Q19 | Source du taux USD/CDF | **Résolu (PO, 2026-10-17)** : taux **saisi et validé par le comptable**, avec source, horodatage et auteur conservés ; taux figé dès utilisation | Non |
| Q22 | Examen d'État / Diplôme d'État | Exports au MVP, gestion complète P2 | Non |
| Q23 | Identifiant de connexion | **Résolu (PO, 2026-10-17)** : e-mail + mot de passe au MVP ; le téléphone reste un champ de contact ; SMS post-MVP. Risque : parents sans e-mail — prévoir un accompagnement de création de compte | Non |
| Q24 | Valeurs par défaut du calendrier scolaire | Configurer par école, pas de valeur imposée | Non |
| Q25 | Échelles et seuils de notation par défaut | Échelle et seuils **configurables** ; aucun défaut imposé ; l'école configure avant la première évaluation. Non bloquant pour le modèle | Non |
| Q26 | Format exact des bulletins | **Résolu (PO, 2026-10-17)** : format de référence `RDC-REF-V1` adopté par délégation, versionné. Un spécimen officiel ultérieur donne lieu à `RDC-REF-V2` | Non |
| Q27 | Structure des frais et échéanciers | **Résolu (PO, 2026-10-17)** : le **comptable** configure les types de frais, montants, échéanciers, modes de paiement et caisses ; toute opération est enregistrée en ligne | Oui (Phase 3) |
| Q28 | Règles de paie/impôts RDC | Paramétrables ; validation par expert-comptable | Oui (module paie avancé) |
| Q29 | Politique de rétention des données | Définir avec conseil juridique | Oui (Phase 3/4) |
| Q30 | Versions minimales Android/iOS | **Résolu par délégation PO (2026-10-17)** : Android 8.0 (API 26) minimum, cible la plus récente ; iOS 16 minimum ; appareils d'entrée de gamme supportés | Oui (mobile) |
| Q31 | Support access SUPER_ADMIN | Autorisation explicite du tenant + durée limitée + audit | Non (P1) |
| Q32 | Canaux de notification du MVP | In-app + push + e-mail ; SMS plus tard | Non |
| Q33 | Import de données initiales | Modèle Excel documenté + prévisualisation | Non |
| Q34 | Valeurs exactes des coefficients et formule officielle de moyenne | **Résolu (PO, 2026-10-17)** : coefficients effectifs configurés par école/offre/classe (> 0), formule pondérée définie, ex æquo alphabétique, arrondi à une décimale, aucune table de coefficients codée en dur. Valeurs propres à chaque école, snapshotées | Non |

---

## 19. Traçabilité et prochaine étape

- Chaque exigence `FR-*`, règle `BR-*` et `NFR-*` sera reprise dans les Epics et
  Stories (Phases 6–7).
- Chaque Story devra citer les exigences couvertes et ses critères d'acceptation.
- Le document `docs/requirements/use-cases.md` détaille les parcours et scénarios.
- Le PRD v1.4 est validé par le Product Owner le 2026-10-18 dans le cadre de la
  Phase 11 (voir [validation Phase 11](../planning/validation-phase-11.md)).
- Q28 et Q29 restent des conditions de release, suivies avec des échéances
  fermes ; elles ne modifient pas le périmètre P0.

> **Phases 1 à 11 validées.** Le développement (Phase 12) démarre au sprint S1,
> le 2026-11-09. Aucun code de production n'est écrit avant cette date.
