# PRODUCT BRIEF — SaaS de gestion d'établissements scolaires

| Champ | Valeur |
|---|---|
| Document | Product Brief (BMAD — Phase 1 : Business) |
| Version | 0.7 — Décisions PO : frais/paiements, hébergement, parité mobile utile et versions minimales |
| Date | 2026-10-17 |
| Statut | **Validé (Phase 11, PO, 2026-10-18)** — périmètre MVP verrouillé ; voir [validation Phase 11](../planning/validation-phase-11.md) |
| Propriétaire | Product Owner |
| Auteur | Équipe produit (BMAD) |
| Documents suivants | `docs/requirements/prd.md`, `docs/requirements/use-cases.md` |

> **Règle de phase.** Ce document ne contient aucun code de production. Les diagrammes
> Mermaid, tableaux et exemples sont conceptuels. Toute hypothèse est explicitement
> étiquetée **[HYPOTHÈSE]** ; toute proposition est étiquetée **[PROPOSITION]**.
> Les informations métier non confirmées sont regroupées en fin de document dans
> « Questions ouvertes » et ne doivent pas être inventées en Phase 2.

> **Décisions Product Owner — 2026-10-17 (validées).**
>
> 1. **Pays cible : République Démocratique du Congo (RDC).**
> 2. **Devises : dollar américain (USD) et franc congolais (CDF).**
> 3. **Langue : français uniquement** (architecture d'internationalisation prête,
>    mais aucune autre langue livrée).
> 4. **Mobile : parité fonctionnelle utile** avec le web — toutes les
>    fonctionnalités utiles au rôle de l'utilisateur doivent être disponibles sur
>    Android et iOS. Les tâches administratives lourdes (imports de masse,
>    configuration système, gestion de la paie) restent web-first. Le séquencement
>    de livraison est régi par le Release Plan (Phase 9).
> 5. **Authentification : e-mail + mot de passe au MVP** ; le téléphone reste un
>    champ de contact. La connexion par téléphone/SMS est hors MVP.
> 6. **Taux USD/CDF : saisi et validé par le comptable** ; source, horodatage et
>    auteur conservés, taux figé dès utilisation.
> 7. **Bulletins : format officiel de la RDC** ; en l'absence de spécimen officiel,
>    le **format de référence `RDC-REF-V1`** est adopté par délégation du Product
>    Owner. Il est versionné ; un spécimen officiel ultérieur donne lieu à une
>    nouvelle version, sans réécrire les bulletins publiés.
> 8. **Bulletins adaptatifs aux cours** : le bulletin s'adapte au **nombre de cours**
>    réellement suivis par la classe et à la **pondération (coefficient)** de chaque
>    cours, **cours optionnels compris** ; aucune liste de cours ni aucun nombre n'est
>    codé en dur. Les ex æquo sont départagés par **ordre alphabétique** et les
>    moyennes/pourcentages sont **arrondis à une décimale**, sans arrondi intermédiaire.
> 9. **Frais et paiements configurables par le comptable** : le comptable configure
>    les types de frais, montants, échéanciers, modes de paiement, caisses/caissiers
>    et le taux USD/CDF. Toute opération financière reste enregistrée en ligne ; aucun
>    paiement ni paiement de salaire n'est saisi hors ligne.
> 10. **Hébergement** : AWS région Afrique du Sud (`af-south-1`, Le Cap) comme région
>     principale, avec déploiement multi-zone et sauvegardes chiffrées. La localisation
>     hors RDC est tranchée par le Product Owner ; la portabilité et l'export complet
>     des données restent garantis. La conformité juridique définitive sera confirmée
>     avant la mise en production (Q29).
> 11. **Mobile** : toutes les fonctionnalités utiles par rôle, limitées par les
>     permissions, sur Android et iOS. Les paiements restent en ligne ; la paie,
>     les imports de masse et la configuration système sont web-first. Versions
>     minimales retenues : **Android 8.0 (API 26)** et **iOS 16**, avec support des
>     appareils d'entrée de gamme et des connexions faibles. Le séquencement des
>     écrans reste défini par le Release Plan (Phase 9).

---

## 1. Résumé exécutif

Le produit est un **SaaS multi-tenant de gestion scolaire** destiné aux établissements
privés et publics de la **République Démocratique du Congo**, couvrant la maternelle,
le primaire et le secondaire. Il réunit dans une même plateforme l'administration
académique, la vie scolaire, la relation parents, la gestion du personnel et la
comptabilité de l'établissement, avec un back-office SaaS pour l'éditeur (validation
des établissements, abonnements, facturation, supervision).

Trois applications natives distinctes sont prévues — Web (Next.js), Android (Kotlin /
Compose) et iOS (Swift / SwiftUI) — sur un backend Rust unique en **monolithe modulaire**.
La cible fonctionnelle validée est la **parité utile** entre les trois clients :
toutes les tâches utiles au rôle sont accessibles sur mobile, dans les limites des
permissions, y compris la consultation et les actions courantes ; les charges
administratives lourdes restent web-first. La gestion financière est
**bi-devise (USD et CDF)**, avec taux de change historisé et traçabilité comptable.
L'isolation multi-tenant est un invariant non négociable, garanti par plusieurs couches
(contexte de tenant, autorisation, contraintes base de données, Row-Level Security).

Le MVP vise à remplacer les fichiers Excel, les registres papier et les échanges
WhatsApp dispersés par un système unique, fiable et exploitable quotidiennement par
les écoles : structure académique configurable, élèves, enseignants, classes,
affectations, présences, notes, parents, frais scolaires, paiements, employés, salaires
et rapports essentiels.

**Positionnement proposé :** le logiciel de gestion scolaire *configurable* pour les
systèmes éducatifs à structures multiples (maternelle / primaire / secondaire,
sections professionnelles, classes parallèles), utilisable sur le terrain même lorsque
la connexion est instable.

---

## 2. Vision

### 2.1 Énoncé de vision

> Donner à chaque établissement scolaire — quelle que soit sa taille, sa structure
> (maternelle, primaire, secondaire) et son organisation — un système unique, simple
> et sécurisé pour gérer ses élèves, ses enseignants, sa vie scolaire et ses finances,
> accessible sur le web et sur mobile, y compris en situation de connectivité limitée.

### 2.2 Vision à 3 ans **[PROPOSITION — à valider]**

1. **Année 1** — MVP web stabilisé, 10 à 30 établissements pilotes, boucle
   d'apprentissage produit fondée sur l'usage réel.
2. **Année 2** — applications Android et iOS complètes, module finance et paie
   mature, premiers groupes scolaires multi-établissements.
3. **Année 3** — référence régionale sur la gestion scolaire configurable,
   marketplace de modules et d'intégrations (paiements, SMS/WhatsApp, banques,
   comptabilité externe).

### 2.3 Principes directeurs du produit

| Principe | Signification concrète |
|---|---|
| **Configurable, jamais codé en dur** | Niveaux, sections, périodes, barèmes, grilles horaires, rôles et devises sont des données par établissement. |
| **Tenant-first** | Toute donnée métier appartient à un établissement et à une année scolaire. Aucune requête ne franchit cette frontière. |
| **Séparer les concepts** | Utilisateur ≠ employé ≠ rôle ≠ personne. Un gardien peut être payé sans jamais se connecter. |
| **Vérifier côté serveur** | Le frontend est une commodité ; toute permission et toute règle métier sont revalidées par le backend. |
| **Offline utile, pas offline total** | On garantit d'abord la consultation et la saisie critique (présences, notes) hors ligne, pas l'administration complète. |
| **Diagnostic avant automatisation** | Chaque action sensible laisse une trace d'audit exploitable en cas de contestation. |
| **UX avant exhaustivité** | Une fonctionnalité incompréhensible n'existe pas, même si elle est techniquement présente. |

---

## 3. Problème

### 3.1 Problème central

La gestion administrative, pédagogique et financière d'un établissement scolaire est
fragmentée entre des fichiers Excel, des registres papier, des échanges WhatsApp et
des outils non intégrés. Cette fragmentation produit des erreurs, des pertes de temps,
des contestations de notes et de paiements, une faible visibilité pour les parents et
une incapacité à produire des rapports fiables.

### 3.2 Problèmes par domaine

| Domaine | Problème observé (à confirmer par recherche terrain) | Impact |
|---|---|---|
| Élèves & inscriptions | Listes dispersées par année, doublons, réinscriptions manuelles | Erreurs d'effectifs, perte d'historique |
| Structure académique | Niveaux et classes gérés en texte libre, sections non standardisées | Impossibilité de consolider les statistiques |
| Enseignants & affectations | Répartition des cours et des titulaires gérée dans des tableaux locaux | Conflits d'emploi du temps, charges inégales |
| Présences | Registres papier, remontée tardive aux parents | Absentéisme non détecté, contestations |
| Notes & bulletins | Calculs manuels, formats de bulletins variables, versions concurrentes | Erreurs de moyenne, retards de publication, litiges |
| Parents | Information par téléphone ou WhatsApp, à la demande | Insatisfaction, déplacements inutiles |
| Finances scolaires | Frais et paiements suivis dans des cahiers ou Excel | Impayés invisibles, caisses non réconciliées, fuites |
| Personnel & paie | Contrats et salaires hors système, primes et avances informelles | Aucune traçabilité, risque juridique et social |
| Direction | Aucune vue consolidée en temps réel | Décisions tardives ou non fondées |
| Éditeur SaaS | Onboarding et abonnements gérés manuellement | Faible passage à l'échelle, revenus mal suivis |

### 3.3 Causes racines

1. **Hétérogénéité des structures scolaires** : l'organisation réelle (sections,
   options, classes parallèles, cycles) résiste aux logiciels rigides vendus sur étagère.
2. **Contraintes du terrain** : connectivité instable, coupures d'électricité,
   smartphones majoritairement Android, équipes peu formées aux outils numériques.
3. **Absence d'outil intégré** : chaque service (direction, comptabilité, surveillance,
   bibliothèque) travaille avec son propre silo.
4. **Absence de gouvernance des données** : aucun historique fiable des modifications
   sensibles (notes, paiements, salaires).

---

## 4. Solution

### 4.1 Description de la solution

Une plateforme SaaS unique, découpée en trois clients natifs et une API centrale :

- **Web** — poste de travail principal de la direction, du secrétariat, de la
  comptabilité et du back-office SaaS. Productivité et volumes de données élevés.
- **Android** — usage terrain des enseignants, surveillants et parents, avec cache
  local, file d'attente d'actions et synchronisation différée.
- **iOS** — même promesse, mais avec conventions de navigation Apple (TabView,
  NavigationStack, feuilles modales, dynamique de liste native) et intégration
  Face ID / Touch ID.
- **Parité mobile validée** — Android et iOS exposent, à terme, l'ensemble des
  fonctions utiles au rôle, les tâches administratives lourdes restant web-first.
  des fonctionnalités autorisées au rôle de l'utilisateur, avec une expérience
  adaptée aux conventions de chaque plateforme (pas de réplique du web).
- **Backend Rust** — monolithe modulaire exposant une API HTTP/JSON, authentification
  JWT + refresh tokens, RBAC granulaire, autorisation contextuelle, isolation
  multi-tenant, audit log, documents via stockage S3-compatible, gestion bi-devise.

### 4.2 Piliers fonctionnels

1. **Socle SaaS** — tenants, abonnements, plans, facturation de l'éditeur, back-office.
2. **Configuration de l'école** — établissements, campus, années scolaires, structure
   académique (cycles, grades, sections, classes parallèles), périodes d'évaluation.
3. **Identités & accès** — utilisateurs, employés, rôles système et personnalisés,
   permissions granulaires, autorisation contextuelle, sessions, MFA.
4. **Vie académique** — élèves, parents, enseignants, matières, affectations,
   emplois du temps, présences, examens, notes, bulletins.
5. **Finances de l'école** — frais, factures, paiements, dépenses, contrats, salaires,
   avances, primes, retenues, paie.
6. **Support & exploitation** — notifications, documents, bibliothèque, rapports,
   audit, supervision, sauvegardes.

### 4.3 Ce que le produit n'est pas (anti-objectifs)

- Ce n'est **pas** un logiciel de comptabilité générale (plan comptable complet,
  bilan, liasse fiscale) : le MVP couvre la **trésorerie scolaire et la paie**, avec
  export vers un outil comptable externe **[PROPOSITION]**.
- Ce n'est **pas** une plateforme d'apprentissage en ligne complète (LMS) :
  pas de cours vidéo, pas de devoirs interactifs corrigés automatiquement au MVP.
- Ce n'est **pas** un système d'information national ni un remplacement des
  ministères : il produit des exports et rapports conformes aux besoins locaux.
- Ce n'est **pas** un outil de recrutement ni un SIRH complet.
- Ce n'est **pas** un réseau social scolaire.

---

## 5. Proposition de valeur

### 5.1 Par segment

| Segment | Promesse de valeur |
|---|---|
| **Éditeur / SaaS** | Une plateforme multi-tenant activable en quelques jours, facturable par abonnement, supervisée et auditable. |
| **Promoteur** (écoles privées) | Vision consolidée de l'exploitation, maîtrise des impayés et de la masse salariale, image professionnelle. |
| **Direction** | Tableau de bord fiable, réduction des tâches manuelles, preuve en cas de contestation. |
| **Comptable** | Paiements traçables, factures, salaires, exports ; aucun travailleur rémunéré hors système. |
| **Enseignant** | Saisie des présences et notes simple, y compris hors ligne ; moins de ressaisie et de calculs. |
| **Parent** | Accès mobile aux résultats, présences, emploi du temps et situation financière de ses enfants. |
| **Élève** | Consultation de son emploi du temps, de ses résultats et de ses documents. |

### 5.2 Différenciateurs

1. **Structure académique réellement configurable** : cycles, grades, sections
   professionnelles, classes parallèles illimitées, périodes d'évaluation.
2. **Séparation stricte utilisateur / employé / rôle** : adaptée aux réalités
   administratives des établissements (personnel rémunéré sans compte).
3. **Multi-tenant vérifié par conception**, pas par convention : tests explicites
   d'accès inter-tenant.
4. **Offline utile** sur mobile pour les usages terrain prioritaires.
5. **Applications natives distinctes** : expérience Android et iOS de qualité,
   pas un habillage web.
6. **Traçabilité complète** : audit log des actions sensibles, y compris notes,
   paiements et salaires.
7. **Gestion bi-devise native USD/CDF** : fidèle aux pratiques congolaises
   (frais libellés en USD, règlements fréquents en CDF), avec taux historisé et
   rapports consolidés sans perte d'information.
8. **Parité fonctionnelle web / Android / iOS** avec expériences natives distinctes.

---

## 6. Personas & stakeholders

### 6.1 Personas principaux

#### P1 — Promoteur (écoles privées) — décideur économique

- **Contexte** : possède un ou plusieurs établissements, décide de l'achat.
- **Besoins** : rentabilité, image, contrôle, réduction des fuites financières.
- **Frustrations** : manque de visibilité consolidée, dépendance à des personnes clés.
- **Critères d'adoption** : prix, confiance, essai pilote, support local.
- **Accès produit** : tableau de bord de direction, finances, rapports ; pas forcément
  la saisie quotidienne.

#### P2 — Préfet des études / Directeur des études (secondaire)

- **Contexte** : responsable de la pédagogie et de l'organisation au secondaire.
- **Besoins** : emplois du temps, affectations, suivi des notes, validation des
  bulletins, discipline.
- **Frustrations** : conflits d'horaires, retards de saisie, formats de bulletins
  hétérogènes.
- **Accès produit** : web principalement, consultation mobile.

#### P3 — Directeur (maternelle / primaire)

- **Contexte** : dirige une école fondamentale ; enseignant titulaire par classe.
- **Besoins** : classes, titulaires, présences, notes, bulletins, parents.
- **Accès produit** : web et mobile ; autonomie d'administration.

#### P4 — Comptable d'établissement

- **Contexte** : gère frais, encaissements, dépenses, salaires, paie.
- **Besoins** : exactitude, reconciliation, historique, exports, contrôle des impayés.
- **Frustrations** : caisses non tracées, avances informelles, doubles paiements.
- **Accès produit** : web uniquement au MVP.

#### P5 — Enseignant titulaire (maternelle / primaire)

- **Contexte** : responsable d'une classe ; saisit présences et évaluations.
- **Besoins** : simplicité, rapidité, mode hors ligne.
- **Accès produit** : Android/iOS prioritaires ; web secondaire.

#### P6 — Enseignant du secondaire

- **Contexte** : plusieurs classes et matières ; notes par évaluation.
- **Besoins** : saisie par classe/matière, période ouverte, calcul automatique.
- **Accès produit** : mobile pour saisir, web pour consulter.

#### P7 — Parent

- **Contexte** : un ou plusieurs enfants dans un ou plusieurs établissements.
- **Besoins** : notes, présences, absences, retards, emploi du temps, devoirs,
  frais et paiements, notifications.
- **Contraintes** : accès limité à ses propres enfants ; smartphone Android
  majoritaire **[HYPOTHÈSE]** ; connectivité variable.
- **Accès produit** : mobile prioritaire, web de consultation.

#### P8 — Élève

- **Contexte** : consulte ses informations ; peut être mineur.
- **Besoins** : emploi du temps, résultats publiés, documents autorisés.
- **Accès produit** : mobile, accès restreint et supervisé.

#### P9 — Surveillant / Directeur des disciplines (secondaire)

- **Contexte** : discipline, absences, retards, incidents.
- **Besoins** : saisie rapide, alertes, rapports de discipline.
- **Accès produit** : mobile terrain + web.

#### P10 — Bibliothécaire

- **Contexte** : prêts, retours, inventaire.
- **Besoins** : catalogue simple, prêts liés aux élèves/employés.
- **Accès produit** : web.
- **Priorité MVP** : hors MVP **[PROPOSITION]**.

#### P11 — Personnel administratif / rôles personnalisés

- **Contexte** : secrétaire, informaticien, gardien, chauffeur, infirmier, psychologue,
  agent d'entretien.
- **Besoins** : accès ciblé via permissions composables ; parfois aucun accès applicatif.
- **Accès produit** : variable ; l'employé existe même sans compte.

#### P12 — SUPER_ADMIN / SUPER_COMPTABLE (équipe éditeur)

- **Contexte** : exploite le SaaS.
- **Besoins** : validation des établissements, abonnements, plans, facturation globale,
  statistiques, supervision, support.
- **Accès produit** : back-office SaaS web ; jamais d'accès implicite aux données
  métier des tenants sans procédure tracée **[PROPOSITION]**.

### 6.2 Stakeholders (parties prenantes)

| Partie prenante | Intérêt | Influence | Attentes clés |
|---|---|---|---|
| Product Owner / éditeur | Succès commercial | Décisionnaire | Périmètre, prix, délais |
| Directions d'établissements | Opérations fiables | Élevée | Adoption, formation, support |
| Enseignants | Charge de travail réduite | Moyenne à élevée | Simplicité, rapidité |
| Parents | Transparence | Moyenne | Information fiable, accès mobile |
| Élèves | Information | Faible | Consultation simple |
| Comptables | Traçabilité | Moyenne | Exactitude, exports |
| Prestataires de paiement | Intégration | Moyenne | Conformité, volume |
| Autorités scolaires | Conformité | Variable | Exports, référentiels |
| Hébergeur / fournisseurs cloud | Disponibilité | Faible | SLA, coûts |
| Auditeurs / autorités de protection des données | Conformité | Variable | Rétention, consentement, traçabilité |

---

## 7. Marché & concurrence

> **Avertissement méthodologique.** Le pays cible (RDC) et les devises sont désormais
> actés, mais aucune donnée chiffrée de marché n'est affirmée ici. Les éléments
> ci-dessous sont des **hypothèses à valider** par des entretiens et une étude
> documentaire. Inventer un TAM/SAM/SOM serait contraire à la règle du projet.

### 7.1 Segments adressables **[HYPOTHÈSE]**

1. Établissements privés de taille moyenne, en croissance, déjà informatisés
   partiellement (Excel) mais non intégrés.
2. Réseaux ou groupes d'écoles partageant une administration centrale.
3. Écoles publiques cherchant un outil opérationnel complémentaire aux systèmes
   nationaux.

### 7.2 Paysage concurrentiel **[HYPOTHÈSE — à documenter]**

| Catégorie | Forces | Faiblesses exploitables |
|---|---|---|
| Logiciels scolaires locaux installés (on-premise) | Connaissance du terrain | Coût de maintenance, accès limité, pas de mobile natif |
| ERP génériques | Couverture large | Complexité, non adaptés au scolaire, coût |
| Outils Excel / Google Sheets | Gratuité, flexibilité | Erreurs, absence de contrôle, pas de multi-tenant |
| Plateformes internationales | UX moderne | Structures locales mal couvertes, prix, support |

### 7.3 Contexte RDC — implications produit

| Élément | Constat / décision | Implication |
|---|---|---|
| Système éducatif | Maternelle (3 ans), primaire (6 ans), secondaire (7e/8e C.O. + 1re à 4e) **[structure confirmée par le brief]** | Modèle EducationLevel / Cycle / Grade configurable |
| Examen national | Examen d'État / Diplôme d'État en fin de secondaire **[HYPOTHÈSE à confirmer]** | Prévoir examens, résultats et exports ; hors MVP sauf validation |
| Devises | USD et CDF, taux de change volatil | Montants stockés en unité mineure + devise ; taux historisé par transaction ; rapports dans les deux devises |
| Pratiques de paiement | Espèces dominantes ; virement, mobile money et cartes en croissance **[HYPOTHÈSE]** | Paiement manuel au MVP ; abstraction fournisseur dès l'architecture |
| Connectivité / énergie | Réseau et électricité irréguliers selon les zones **[HYPOTHÈSE]** | Offline mobile, reprise auto, web léger, files d'attente idempotentes |
| Langue | Français, langue officielle et d'enseignement | Interface FR uniquement ; conventions locales (dates, nombres, devises) |
| Fiscalité & social | Cotisations sociales et impôt professionnel à valider avec un expert-comptable congolais | Paie interne traçable au MVP ; déclarations automatiques hors périmètre |
| Données personnelles | Cadre juridique à valider (Code du numérique et textes d'application) | Registre de traitement, minimisation, consentement parental, rétention, accès tracé |

### 7.4 Recherche à mener

- 10 à 15 entretiens : promoteurs, directeurs, comptables, enseignants, parents.
- Inventaire des pratiques réelles : inscriptions, bulletins, paie, encaissements,
  usage de l'USD et du CDF au quotidien.
- Cartographie des concurrents présents en RDC.
- Vérification des contraintes légales : protection des données, conservation,
  obligations sociales et fiscales, validité des documents numériques.
- Analyse de la capacité à payer et des modes de règlement des abonnements
  (USD, CDF, mobile money, virement).

---

## 8. Objectifs

### 8.1 Objectifs produit

| ID | Objectif | Indicateur | Cible proposée **[PROPOSITION]** |
|---|---|---|---|
| O1 | Réduire le temps administratif de la direction | Temps moyen de traitement d'une inscription, d'un bulletin | −50 % par rapport au processus actuel |
| O2 | Rendre les notes et présences fiables | Taux d'erreurs corrigées après publication | < 1 % des notes |
| O3 | Donner de la visibilité aux parents | % de parents actifs mensuels sur l'application | ≥ 40 % des parents éligibles |
| O4 | Sécuriser les encaissements | Taux de paiements rattachés à une facture/élève | ≥ 99 % |
| O5 | Traçabilité | % d'actions sensibles auditées | 100 % |
| O6 | Adoption terrain | % d'enseignants saisissant présences/notes dans l'outil | ≥ 80 % des enseignants actifs |

### 8.2 Objectifs business

| ID | Objectif | Indicateur | Cible proposée |
|---|---|---|---|
| B1 | Valider le product-market fit | Nombre d'établissements pilotes actifs 6 mois | 10 à 20 |
| B2 | Rétention | Taux de renouvellement annuel des abonnements | ≥ 90 % |
| B3 | Revenu récurrent | MRR | À fixer après étude de prix |
| B4 | Efficacité d'onboarding | Délai inscription → première classe opérationnelle | ≤ 7 jours |
| B5 | Satisfaction | NPS directions / enseignants | ≥ 40 |

### 8.3 Objectifs techniques (non fonctionnels, synthèse)

- Isolation multi-tenant garantie et testée.
- Temps de réponse API p95 < 300 ms sur les endpoints courants (hors exports/rapports).
- Disponibilité cible 99,5 % au MVP, 99,9 % ensuite **[PROPOSITION]**.
- Aucune donnée sensible en clair hors stockage chiffré (mots de passe Argon2id,
  secrets, documents).
- Fonctionnement mobile dégradé acceptable : consultation et saisie en file d'attente
  hors ligne.

---

## 9. Fonctionnalités principales

### 9.1 Socle SaaS (éditeur)

- Inscription et validation d'un établissement (Super Admin).
- Activation, suspension, refus motivé.
- Plans et abonnements, périodes, renouvellement, historique.
- Facturation SaaS, paiements, revenus, dépenses, rapports financiers (Super Comptable).
- Paramètres globaux, comptes administrateurs SaaS, statistiques globales.
- Supervision : santé technique, files de synchronisation, incidents.
- Support et procédure d'accès tracée aux données d'un tenant.

### 9.2 Configuration de l'établissement

- Établissement, campus éventuels, coordonnées, devise, langues, paramètres visuels.
- Années scolaires (dates, statut), périodes (trimestres/semestres configurable).
- Structure éducative : EducationLevel → Cycle → Grade (+ Section au secondaire).
- Classes, classes parallèles configurables (A, B, C, … sans limite), capacités.
- Barèmes de notation, échelles, règles de calcul et de publication configurables.
- Modèles de bulletins et de documents.

### 9.3 Identités & accès

- Utilisateurs, sessions, appareils, refresh token rotatif, révocation.
- Vérification e-mail, récupération et changement de mot de passe, MFA.
- Biométrie mobile (Keystore / Keychain, Face ID / Touch ID).
- Rôles système prédéfinis et rôles personnalisés composés de permissions.
- Permissions granulaires (`student.read`, `grade.publish`, `payroll.approve`…).
- Autorisation contextuelle (tenant, rattachement, ressource, période, action).
- Personnel : employés, contrats, comptes optionnels, multi-rôles.

### 9.4 Vie académique

- Élèves : création, modification, consultation, archivage, transfert.
- Inscriptions et réinscriptions par année scolaire ; affectation à une classe.
- Parents / tuteurs et liens avec plusieurs enfants.
- Enseignants : titulaires (maternelle/primaire), affectations matière/classe
  (secondaire), remplacements, historiques.
- Matières, volumes horaires hebdomadaires.
- Emplois du temps avec détection des conflits enseignant / classe / salle et
  dépassement de volume.
- Présences : présents, absents, retards, justifications, synthèses.
- Examens, évaluations, notes, verrouillage par période, publication.
- Bulletins, moyennes pondérées par les coefficients, rangs (si configuré),
  génération et publication.
- **Nombre de cours variable** : le bulletin s'adapte automatiquement aux branches
  réellement enseignées dans la classe/section, sans liste fixe.
- Bibliothèque (post-MVP).
- Documents (autorisations, certificats, pièces jointes).

### 9.5 Finances de l'établissement

- Frais scolaires et échéanciers par niveau/section/classe/année.
- Factures, réductions, exonérations, rappels.
- **Gestion bi-devise USD/CDF** : devise de référence de l'établissement, saisie
  des montants, conversion au taux du jour, taux historisé, rapports dans les deux
  devises, écarts de change identifiés.
- Paiements (espèces, virement, carte, mobile money selon intégrations),
  reçus, remboursements, paiements partiels et multi-devises.
- Dépenses et catégories de dépenses.
- Employés rémunérés, contrats, salaires de base, primes, retenues, avances.
- Paie : cycles, calcul, validation, paiement, historique, bulletins de paie.
- Rapports financiers essentiels : encaissements, impayés, dépenses, masse salariale.

### 9.6 Support & exploitation

- Notifications in-app, push, e-mail ; SMS/WhatsApp en option **[PROPOSITION]**.
- Tableaux de bord et rapports (effectifs, présences, résultats, finances).
- Audit log append-only des actions sensibles.
- Sauvegardes, restauration, monitoring, journalisation structurée.
- Import de données initiales (élèves, employés, classes) **[PROPOSITION]**.

---

## 10. MVP

### 10.1 Définition du MVP

Le MVP est la plus petite version **réellement exploitable au quotidien** par un
établissement pilote pendant une année scolaire. La cible validée est la **parité
fonctionnelle** entre le web, Android et iOS ; le séquencement de mise à disposition
(mobile-first sur certains parcours, web-first sur les tâches administratives lourdes)
est défini en Phase 9 sans réduire la cible fonctionnelle. Il doit couvrir le cycle
administratif complet : créer l'école, configurer l'année et les classes, inscrire
les élèves, affecter les enseignants, saisir présences et notes, communiquer aux
parents, encaisser les frais et payer le personnel.

### 10.2 Périmètre MVP — inclus (P0)

| Domaine | Périmètre inclus |
|---|---|
| Onboarding SaaS | Inscription établissement, validation/refus par Super Admin, activation, suspension, abonnement de base, paramètres globaux minimaux |
| Auth & sécurité | Login/logout, access + refresh token, rotation, révocation, sessions, récupération mot de passe, changement mot de passe, vérification e-mail, RBAC, isolation multi-tenant, audit log des actions sensibles |
| Utilisateurs & rôles | Utilisateurs, rôles système, rôles personnalisés, permissions, affectation multi-rôles, employés sans compte |
| Configuration | Établissement, année scolaire, cycles, grades, sections du secondaire, classes parallèles, salles, matières, périodes, **cours obligatoires et optionnels propres à chaque classe** |
| Élèves & parents | Création/modification/consultation/archivage, inscription annuelle, affectation classe, liens parents-enfants, accès parent restreint |
| Enseignants | Titulaires maternelle/primaire, affectations secondaire, remplacements de base, historique |
| Vie scolaire | Présences/absences/retards, saisie et consultation |
| Évaluation | Examens/évaluations, notes, verrouillage de période, consultation parents/élèves, **moyennes pondérées et bulletins adaptés au nombre de cours (dont optionnels) et à leurs coefficients**, classement avec ex æquo alphabétique, arrondi à une décimale |
| Finances | Frais, factures, paiements, reçus, suivi des impayés, dépenses de base, **gestion USD/CDF avec taux historisé** |
| Personnel & paie | Employés, contrats, salaires de base, avances, primes/retenues, cycle de paie simple, paiements |
| Rapports | Effectifs, présences, résultats, encaissements/impayés, masse salariale — exports essentiels |
| Web | Application web complète du MVP, responsive, accessible |
| Android | Parité fonctionnelle avec le web pour les fonctionnalités autorisées au rôle : administration, académique, finance, paie, rapports ; offline sur les parcours critiques |
| iOS | Idem Android, avec navigation et composants conformes aux conventions Apple ; offline sur les parcours critiques |
| Exploitation | Journalisation, monitoring de base, sauvegardes, documentation |

### 10.3 Hors MVP (P1 → P3)

- Emplois du temps avancés avec optimisation automatique (P1 pour la saisie et la
  détection de conflits ; l'optimisation est P3).
- Bulletins entièrement configurables et publication avancée (P1 ; un modèle standard
  est inclus au MVP).
- Bibliothèque complète (P2).
- MFA obligatoire pour tous les rôles, gestion avancée des appareils (P1/P2 ; TOTP
  pour les rôles sensibles dès le MVP **[PROPOSITION]**).
- Intégrations mobile money / carte / banque automatisées (P1/P2 ; saisie manuelle
  des paiements au MVP).
- SMS/WhatsApp payants (P2).
- Offline complet de l'administration (P3) — la parité fonctionnelle mobile est la
  cible, mais l'ensemble des écrans n'est pas garanti hors ligne.
- Analytique avancée et prédictions (P3).
- Groupe multi-établissements consolidé (P2/P3 ; un utilisateur peut appartenir à
  plusieurs tenants dès le MVP).
- Marketplace / API publique (P3).
- Portail élève avancé, messagerie interne, devoirs (P2).

### 10.4 Justification du périmètre

- **Ce qui entre au MVP** est ce qui empêche l'école de fonctionner sans le produit :
  structure, élèves, enseignants, présences, notes, parents, finance, paie.
- **Ce qui sort** est soit coûteux et non bloquant (bibliothèque, SMS, analytics),
  soit dépendant d'intégrations externes non validées (paiements électroniques),
  soit risqué pour la qualité (offline total).
- **La parité mobile utile est une cible produit validée** : les tâches du terrain
  et les consultations sont disponibles sur Android/iOS, tandis que les charges
  administratives à fort volume (imports, configuration système, paie) restent plus
  efficaces sur grand écran. Le Release Plan séquencera les parcours sans jamais
  considérer le mobile comme un simple lecteur du web.
- **La double devise USD/CDF entre dans le MVP** : elle est indissociable des pratiques
  d'encaissement congolaises et ne peut pas être repoussée sans rendre la comptabilité
  inexploitable.
- **L'audit et l'isolation multi-tenant ne sont jamais optionnels**, même au MVP :
  ce sont des fondations de confiance.

---

## 11. Fonctionnalités post-MVP (vue d'ensemble)

| Horizon | Contenu indicatif |
|---|---|
| Release 2 — School Operations | Emploi du temps complet, bulletins avancés, notifications multicanal, documents, import/export massif, tableaux de bord direction |
| Release 3 — Finance | Mobile money/carte, facturation avancée, échéanciers, relances, dépenses complètes, paie avancée, exports comptables |
| Release 4 — Advanced Academics | Examens nationaux, grilles de compétences, historiques scolaires, bibliothèque, vie scolaire avancée (discipline, incidents) |
| Release 5 — Mobile Offline | Offline étendu, synchronisation avancée, résolution de conflits, biométrie complète, notifications push riches |
| Release 6 — Advanced Analytics | Rapports consolidés multi-années, comparaisons, prédiction d'abandon/décrochage, exports décisionnels |
| Futur | Marketplace, API publique, intégrations bancaires, groupes multi-établissements, IA d'assistance administrative |

> La priorisation définitive sera établie en Phase 9 (MVP + Release Plan), après les
> Epics et Stories.

---

## 12. Risques

### 12.1 Risques produit & marché

| ID | Risque | Probabilité | Impact | Mitigation proposée |
|---|---|---|---|---|
| R1 | Besoins métier réels différents des hypothèses | Moyenne | Élevé | Entretiens terrain avant Phase 2, pilote, boucle de feedback |
| R2 | Faible capacité à payer / sensibilité au prix | Moyenne | Élevé | Étude de disposition à payer, plans modulables, facturation à l'usage |
| R3 | Adoption terrain faible (enseignants, parents) | Moyenne | Élevé | UX simple, formation, champions internes, support local |
| R4 | Dépendance à un petit nombre de pilotes | Moyenne | Moyen | Diversification, objectifs d'acquisition contrôlés |
| R5 | Concurrence d'outils généralistes ou gratuits | Moyenne | Moyen | Spécialisation structure scolaire + service local |
| R6 | Sur-périmètre (scope creep) | Élevée | Élevé | MVP gelé, backlog priorisé, validation par phase |
| R7 | Migration des données existantes trop coûteuse | Élevée | Moyen | Imports standardisés, assistance d'onboarding, modèles Excel |

### 12.2 Risques techniques

| ID | Risque | Probabilité | Impact | Mitigation proposée |
|---|---|---|---|---|
| R8 | Fuite inter-tenant | Faible/moyenne | Critique | Défense en profondeur, tests d'accès croisés, RLS, revue sécurité |
| R9 | Complexité de l'offline et des conflits | Élevée | Élevé | Périmètre offline limité, règles de résolution explicites, file d'attente idempotente |
| R10 | Complexité native double Android/iOS | Élevée | Moyen | Deux équipes ou séquencement, standards de code, composants partagés conceptuellement |
| R11 | Performance des rapports et exports | Moyenne | Moyen | Index, jobs asynchrones, pagination, cache, pré-agrégations |
| R12 | Paiements locaux non intégrables | Moyenne | Moyen | Paiement manuel au MVP, abstraction fournisseur, intégrations progressives |
| R13 | Coût d'infrastructure sous-estimé | Moyenne | Moyen | Dimensionnement, monitoring des coûts, cache Redis, CDN |
| R14 | Dérive de sécurité (OWASP) | Moyenne | Élevé | Revue sécurité, tests, rate limiting, validation, secrets, CI |
| R15 | Corruption ou perte de données | Faible | Critique | Sauvegardes testées, PITR, réplication, procédures de restauration |

### 12.3 Risques métier & conformité

| ID | Risque | Probabilité | Impact | Mitigation proposée |
|---|---|---|---|---|
| R16 | Non-conformité des bulletins/documents officiels | Moyenne | Élevé | Modèles configurables, validation avec écoles, exports homologués |
| R17 | Erreurs de paie ou de calcul | Moyenne | Élevé | Règles explicites, validation en double, audit, période de brouillon |
| R18 | Litige sur une note ou un paiement | Moyenne | Moyen | Audit log, verrouillage, historique, reçus |
| R19 | Protection des données des mineurs | Moyenne | Élevé | Minimisation, contrôle parental, rétention, accès tracé, hébergement adapté |
| R20 | Obligations sociales/fiscales variables selon le pays | Moyenne | Élevé | Configuration, exports, validation juridique locale avant extension |
| R21 | Dépendance à un fournisseur cloud unique | Faible | Moyen | Architecture portable, stockage S3-compatible, sauvegardes exportables |
| R22 | Erreurs liées au taux USD/CDF et aux arrondis | Élevée | Élevé | Montants en unité mineure, taux historisé par transaction, tests de conversion, rapports bi-devise, validation comptable |
| R23 | Intégrations de paiement locales fragmentées (mobile money, banques) | Moyenne | Moyen | Paiement manuel fiable au MVP, abstraction fournisseur, intégrations une par une |
| R24 | Conformité données personnelles et validité des documents numériques en RDC | Moyenne | Élevé | Validation juridique locale, minimisation, consentement parental, rétention, accès audité |
| R25 | Coût et maintenance de la parité fonctionnelle sur trois clients | Élevée | Élevé | Contrat OpenAPI partagé, composants de domaine réutilisés conceptuellement, priorisation par Release, QA par plateforme |
| R26 | Une partie des parents ne dispose pas d'adresse e-mail utilisable | Élevée | Moyen | Accompagnement de création de compte ; e-mail familial accepté (un compte par adresse) ; connexion par téléphone/SMS en évolution ; support de l'école |

---

## 13. Contraintes

### 13.1 Contraintes techniques imposées

- Backend **Rust**, Axum, Tokio, SQLx, PostgreSQL, Redis, JWT + refresh tokens,
  Argon2id, Serde, utoipa, tracing, Tower, stockage S3-compatible, Docker,
  GitHub Actions.
- **Monolithe modulaire**, pas de microservices au départ ; frontières de modules
  permettant une extraction ultérieure.
- Web : **Next.js / React / TypeScript / App Router / Tailwind / shadcn/ui /
  TanStack Query / React Hook Form / Zod**.
- Android : **Kotlin / Jetpack Compose / Material 3 / Coroutines / Flow / Room /
  WorkManager / FCM / Keystore**.
- iOS : **Swift / SwiftUI / Swift Concurrency / SwiftData / Background Tasks / APNs /
  Keychain / Face ID-Touch ID**.
- **Interdiction de Flutter et React Native** ; applications natives séparées.
- Multi-tenant strict ; permissions vérifiées côté backend ; OWASP.

### 13.2 Contraintes organisationnelles **[À CONFIRMER]**

- Taille de l'équipe et compétences disponibles (Rust, Kotlin, Swift, Next.js).
- Budget et calendrier non communiqués à ce stade.
- Besoin d'un Product Owner disponible pour les arbitrages métier.
- Besoin d'accès à des écoles pilotes et à des utilisateurs réels pour les tests.

### 13.3 Contraintes métier & légales

- **Pays cible : République Démocratique du Congo (décision PO).**
- **Devises : USD et CDF (décision PO).** Les montants doivent préserver la devise
  d'origine ; la conversion s'appuie sur un taux historisé et une devise de référence
  configurable par établissement.
- **Langue : français uniquement (décision PO)**, avec préparation technique de
  l'internationalisation (textes externalisés, formats de date/nombre).
- **Parité fonctionnelle mobile complète (décision PO)** : chaque fonctionnalité
  autorisée doit être accessible sur Android et iOS, avec UX native distincte.
- Calendrier scolaire, périodes d'évaluation, barèmes et formats de bulletins :
  configurables ; valeurs par défaut à valider avec des établissements congolais.
- Protection des données personnelles, consentement parental, conservation des
  documents : cadre juridique congolais à valider (Code du numérique et textes
  d'application).
- Obligations de paie (cotisations sociales, impôt professionnel) : à valider avec
  un expert-comptable congolais avant le module avancé ; le MVP produit des états
  de paie internes traçables sans télé-déclaration.

### 13.4 Contraintes opérationnelles

- Connectivité instable et coupures d'électricité : le web doit rester utilisable
  sur des connexions modestes ; le mobile doit tolérer l'absence de réseau.
- Équipes peu formées : interface en français simple, aide contextuelle, import
  de données.
- Support en langue locale et fuseau horaire adapté.

---

## 14. Hypothèses

### 14.1 Hypothèses produit

| ID | Hypothèse | Statut | Impact si fausse |
|---|---|---|---|
| H1 | Les établissements utilisent majoritairement Excel, papier ou WhatsApp | À valider | Refonte de la proposition de valeur |
| H2 | Un établissement = un tenant, avec campus optionnels | Proposée | Modèle multi-tenant à revoir |
| H3 | Un promoteur peut posséder plusieurs établissements et souhaite un compte multi-tenant | À valider | Gestion des appartenances multiples |
| H4 | La structure académique varie fortement d'un établissement à l'autre | À valider | Décision de configurer vs standardiser |
| H5 | Les enseignants acceptent de saisir présences et notes sur mobile | À valider | Priorité offline et UX terrain |
| H6 | Les parents disposent de smartphones Android majoritairement | À valider | Priorité iOS, SMS, portail web |
| H7 | Le web est le poste principal pour la direction et la comptabilité | Proposée | Investissement mobile plus précoce |
| H8 | Le paiement manuel (espèces/virement) suffit au MVP | **Validé (PO, 2026-10-17)** : encaissement enregistré en ligne par le comptable/caissier ; intégration fournisseur post-MVP | Intégration paiement requise dès le MVP |
| H9 | La paie peut être calculée dans l'outil sans déclaration sociale automatisée au MVP | À valider | Périmètre paie réduit |
| H10 | Le français suffit au MVP | **Validée (PO, 2026-10-17)** | Aucune autre langue livrée ; internationalisation technique préparée |
| H11 | Le prix peut être basé sur le nombre d'élèves actifs + modules | À valider | Modèle tarifaire à revoir |
| H12 | Les écoles acceptent un hébergement cloud hors de leur pays | **Décision technique PO (2026-10-17)** : AWS `af-south-1` ; acceptation commerciale à confirmer avec les établissements pilotes | Hébergement local requis |
| H13 | Une devise de référence par établissement, avec règlements acceptés en USD et CDF, couvre les pratiques réelles | À valider | Modèle multi-devise plus complexe (une devise par transaction) |
| H14 | L'Examen d'État / Diplôme d'État doit être géré dans le produit à moyen terme | À valider | Périmètre académique avancé à ajuster |

### 14.2 Hypothèses techniques

| ID | Hypothèse | Impact |
|---|---|---|
| T1 | PostgreSQL avec RLS est disponible et exploitable en production | Isolation renforcée |
| T2 | Redis peut être utilisé pour sessions/rate limiting/cache sans devenir critique | Résilience |
| T3 | Le stockage S3-compatible est acceptable pour les documents | Coûts, conformité |
| T4 | Les applications natives peuvent partager un même contrat OpenAPI | Cohérence API |
| T5 | L'offline mobile peut être limité à un sous-ensemble d'écrans | Faisabilité |
| T6 | Un monolithe modulaire suffit aux volumes du MVP | Scalabilité |

---

## 15. Business model potentiel

### 15.1 Options

| Option | Description | Avantages | Inconvénients |
|---|---|---|---|
| **A. Abonnement par paliers d'élèves** | Starter / Pro / Enterprise selon effectif + modules | Prévisible, scalable, simple à comprendre | Nécessite une mesure fiable des élèves actifs |
| **B. Abonnement par module** | Base + Académique + Finance + Paie + Mobile | Répond aux budgets serrés | Complexité de vente, sous-utilisation |
| **C. Commission sur paiements** | Pourcentage sur encaissements | Alignement avec la valeur | Dépend des intégrations, sensible, peut être perçu comme une taxe |
| **D. Licence perpétuelle + maintenance** | Installation / hébergement dédié | Rassure certaines écoles | Contraire au modèle SaaS, support lourd |
| **E. Freemium** | Version gratuite limitée | Acquisition | Coût de support et de stockage, cannibalisation |
| **F. Frais d'implémentation** | Forfait onboarding, migration, formation | Finance le lancement | Barrière à l'entrée si trop élevé |

### 15.2 Recommandation **[PROPOSITION]**

1. **Modèle principal A** : abonnement annuel par paliers d'élèves actifs, avec
   modules optionnels (Finance+, Paie+, Bibliothèque, SMS).
2. **Frais d'implémentation** forfaitaires (import de données, configuration,
   formation) pour les établissements au-delà d'un seuil d'effectif.
3. **Essai pilote** de 30 à 60 jours ou tarif pilote, avec accompagnement.
4. **Facturation annuelle** (remise) et mensuelle (surcoût), libellée en **USD**
   avec possibilité de règlement en **CDF** au taux du jour ; abonnement SaaS facturé
   par l'éditeur, indépendamment des frais scolaires encaissés par l'école.
5. **Paiements** : encaissement hors plateforme au MVP ; intégrations mobile money /
   carte en Release 3, sans commission propre sur les frais scolaires des parents
   **[PROPOSITION — à valider]**.
6. **Paliers indicatifs** (à chiffrer après étude de prix) : par exemple
   Jusqu'à 200 élèves / 201–600 / 601–1 500 / +1 500, avec des modules activables.

### 15.3 Hypothèses de coûts

- Infrastructure cloud (API, PostgreSQL, Redis, stockage, CDN, monitoring).
- Support et onboarding (coût humain dominant).
- Développement et maintenance de trois plateformes natives.
- Conformité, sauvegardes, sécurité, audits.
- Marketing et acquisition locale.

### 15.4 Modèle de revenus cible **[PROPOSITION]**

Revenus récurrents (abonnements + modules) > 80 % ; services d'onboarding < 20 %
après la phase de lancement. Aucun revenu ne doit dépendre d'une commission sur des
transactions non encore intégrées.

---

## 16. User journeys principaux

### 16.1 Parcours d'onboarding d'un établissement

```mermaid
flowchart LR
    A[Demande d'inscription en ligne] --> B[Vérification des informations]
    B --> C{Décision Super Admin}
    C -->|Refus| D[Notification motivée]
    C -->|Acceptation| E[Création du tenant]
    E --> F[Choix du plan et de la période]
    F --> G[Paiement / facture d'abonnement]
    G --> H[Activation du tenant]
    H --> I[Configuration école et année]
    I --> J[Import élèves et personnel]
    J --> K[Création classes et affectations]
    K --> L[Mise en service]
```

### 16.2 Parcours direction — mise en route d'une année scolaire

1. Créer l'année scolaire et ses périodes.
2. Vérifier cycles, grades, sections et classes parallèles.
3. Inscrire/réinscrire les élèves et les affecter aux classes.
4. Affecter les titulaires (fondamental) ou les enseignants par matière (secondaire).
5. Définir les frais et échéanciers.
6. Vérifier les emplois du temps et les volumes horaires.
7. Ouvrir les périodes de saisie.
8. Suivre présences, notes et encaissements via le tableau de bord.

### 16.3 Parcours enseignant — une journée

1. Se connecter (biométrie ou mot de passe).
2. Consulter l'emploi du temps du jour.
3. Saisir les présences de la classe (en ligne ou hors ligne).
4. Saisir les notes d'une évaluation si la période est ouverte.
5. Consulter l'état de synchronisation ; les actions en échec sont signalées.

### 16.4 Parcours comptable — encaissement et paie

1. Consulter les factures et échéances impayées.
2. Enregistrer un paiement (espèce, virement, mobile money manuel).
3. Générer un reçu et rattacher le paiement à l'élève/facture.
4. Suivre les dépenses et catégories.
5. Préparer le cycle de paie : vérifier employés, contrats, salaires, primes, avances,
   retenues.
6. Valider et payer ; archiver les états ; consulter l'historique.

### 16.5 Parcours parent

1. Recevoir les identifiants ou le lien d'activation.
2. Se connecter et lier ses enfants (validation par l'école).
3. Consulter notes, présences, emploi du temps et situation financière.
4. Recevoir les notifications de publication de bulletin ou d'absence.
5. Payer ou consulter les reçus (selon le canal disponible).

### 16.6 Parcours Super Admin SaaS

1. Consulter les demandes d'inscription.
2. Vérifier et accepter/refuser avec motif.
3. Activer, suspendre, réactiver un établissement.
4. Gérer plans, abonnements et paramètres globaux.
5. Superviser l'usage, les incidents et les statistiques.
6. Transmettre au Super Comptable les éléments de facturation.

---

## 17. Questions ouvertes & décisions à arbitrer

### 17.1 Bloquantes pour la Phase 2 (Analysis)

| ID | Question | Options | Recommandation |
|---|---|---|---|
| Q1 | **Pays/marché cible initial** | RDC | **Résolu (PO, 2026-10-17)** — RDC |
| Q2 | **Langues au MVP** | Français uniquement | **Résolu (PO, 2026-10-17)** — FR seul, i18n préparée |
| Q3 | **Périmètre mobile du MVP** | Parité fonctionnelle complète | **Résolu (PO, 2026-10-17)** — toutes les fonctionnalités sur Android et iOS, séquencement en Phase 9 |
| Q4 | **Paiements au MVP** | Manuel uniquement / mobile money / carte | Manuel + abstraction fournisseur ; intégration mobile money en Release 3 |
| Q5 | **Paie au MVP** | États de paie et paiements internes / déclarations sociales automatisées | États internes, exports ; pas de télé-déclaration |
| Q6 | **Hébergement et localisation des données** | Cloud régional / cloud international / local | À trancher selon conformité et latence |
| Q7 | **Multi-établissements** | Un tenant = une école / groupe = tenant | Un tenant = une école ; un utilisateur peut avoir plusieurs appartenances |
| Q8 | **Modèle tarifaire** | Paliers élèves / modules / mixte | Mixte (paliers + modules), facturation USD avec règlement CDF possible |

### 17.2 Importantes mais non bloquantes

| ID | Question | Recommandation |
|---|---|---|
| Q9 | Bibliothèque dans le MVP ? | Non — Release 4 |
| Q10 | SMS/WhatsApp payants ? | Non au MVP — notifications push/e-mail d'abord |
| Q11 | MFA au MVP ? | TOTP pour rôles sensibles (admin, comptable) ; biométrie mobile |
| Q12 | Format et génération des bulletins | **Résolu (PO, 2026-10-17)** : format de référence `RDC-REF-V1` versionné, adopté par délégation en l'absence de spécimen officiel ; évolution ultérieure par nouvelle version |
| Q13 | Gestion des campus multiples | Champ campus + rattachement ; pas de consolidation avancée au MVP |
| Q14 | Politique de conservation des données | À définir avec le juridique congolais |
| Q15 | Reprise de données historiques | Import élèves/personnel ; historique notes/finances en Release 2/3 |
| Q16 | Support et SLA | Support e-mail + WhatsApp au lancement ; SLA progressifs |
| Q17 | Marque et design system | À définir en Phase 5 |
| Q18 | Budget, calendrier, taille d'équipe | À communiquer pour planifier les Releases |
| Q19 | Source et gouvernance du taux USD/CDF | **Résolu (PO)** : saisi et validé par le comptable, source/date/auteur conservés, taux figé dès utilisation |
| Q20 | Fournisseurs mobile money prioritaires | M-Pesa, Orange Money, Airtel Money, Afrimoney — priorisation selon les écoles pilotes |
| Q21 | Règlement de l'abonnement SaaS | Virement bancaire, mobile money, espèces ; à définir avec le Super Comptable |
| Q22 | Examen d'État / Diplôme d'État | Gestion dans le produit ou simple export ; à confirmer avec les écoles |
| Q23 | Identifiant de connexion | **Résolu (PO)** : e-mail + mot de passe au MVP ; téléphone conservé comme contact ; SMS post-MVP |
| Q24 | Pondération des cours et nombre de branches du bulletin | **Résolu (PO, 2026-10-17)** : bulletin adaptatif au coefficient effectif et au nombre réel de cours, **cours optionnels compris** ; aucune liste ni aucun nombre codé en dur. Ex æquo par **ordre alphabétique** ; arrondi à **une décimale** ; coefficients saisis par l'école, formule pondérée semestrielle et annuelle définie, aucune table nationale codée en dur. Format `RDC-REF-V1` versionné |

---

## 18. Recommandations & prochaine étape

### 18.1 Recommandations

1. **Poursuivre la validation terrain en RDC** : 10 à 15 entretiens et une revue
   des contraintes légales (protection des données, paie, bulletins, monnaie).
   Le pays est acté, les pratiques précises restent à confirmer.
2. **Geler le MVP** autour du cycle administratif complet décrit en section 10,
   avec parité mobile cible, audit et gestion bi-devise dès le départ.
3. **Traiter l'isolation multi-tenant comme un critère de sortie de phase** :
   la Phase 4 devra démontrer les couches de défense et la Phase 12 devra inclure
   des tests d'accès inter-tenant explicites.
4. **Mettre en œuvre la gouvernance validée du taux USD/CDF** : taux saisi et validé
   par le comptable, source/date/auteur conservés, taux figé dès utilisation,
   conversions historisées par transaction. Les arrondis et la périodicité de mise à
   jour seront précisés dans les règles de gestion et testés en Phase 13.
5. **Utiliser un vocabulaire métier stable** (tenant, établissement, année scolaire,
   cycle, grade, section, classe parallèle, affectation, employé, utilisateur, rôle)
   et le consigner dans un glossaire en Phase 2.
6. **Ne pas promettre la conformité fiscale/sociale** avant validation juridique
   locale ; le MVP doit produire des états traçables, pas des déclarations automatiques.

### 18.2 Livrables de la Phase 1

| Livrable | Statut |
|---|---|
| `docs/business/product-brief.md` | **Révisé v0.2 — décisions PO intégrées** |
| Décisions Q1–Q3 | **Résolues** : RDC, USD/CDF, français, parité mobile |
| Décisions Q4–Q8 | **Confirmées (Phase 11, 2026-10-18)** et intégrées au périmètre verrouillé |
| Recherche terrain (entretiens, concurrence, légal) | **À planifier** |
| `docs/requirements/prd.md` | **Produit en Phase 2** |
| `docs/requirements/use-cases.md` | **Produit en Phase 2** |

### 18.3 Validation

**Validé par le Product Owner le 2026-10-18 dans le cadre de la Phase 11** (voir
[validation Phase 11](../planning/validation-phase-11.md)). Le Product Owner a
confirmé :

1. la prise en compte des décisions Q1–Q3 dans l'ensemble du document ;
2. les recommandations Q4–Q8, intégrées au périmètre verrouillé (paiement en
   ligne manuel au MVP, paie interne, hébergement AWS `af-south-1`,
   tenant = établissement, tarification mixte) ;
3. le MVP élargi à la parité mobile utile et à la double devise USD/CDF ;
4. la chaîne documentaire des Phases 1 à 10 et le démarrage de la Phase 12 au
   sprint S1, le 2026-11-09.

> **Phases 1 à 11 validées.** Le développement démarre le 2026-11-09. Les
> conditions de release Q28 et Q29 restent suivies avec des échéances fermes.
