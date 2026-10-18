# Backlog développeur — Phase 10

| Élément | Valeur |
|---|---|
| Statut | **Phase 11 validée (PO, 2026-10-18)** — backlog et périmètre verrouillés ; voir [validation Phase 11](validation-phase-11.md) |
| Version | 1.0 |
| Date | 2026-10-18 |
| Portée | Estimation, découpage et ordre des sprints des 140 stories P0 ; dépendances confirmées |
| Hors portée | Développement (Phases 12 à 17), estimation P1/P2, contrats API détaillés, affectation individuelle |
| Documents liés | [PRD](../requirements/prd.md), [Architecture](../architecture/architecture.md), [UX/UI](../ux/ux-design.md), [Epics](epics.md), [Stories](stories/README.md), [Story map](story-map.md), [MVP et release](mvp-release-plan.md), [Validation Phase 11](validation-phase-11.md) |

> **Règle BMAD** : aucun code de production n'est écrit pendant les phases BMAD.
> Ce backlog est un document de planification. Il ne contient ni migration, ni
> contrat technique détaillé, ni tâche d'implémentation.

---

## 1. Objet et entrées

Ce document est le livrable de la **Phase 10 — Backlog développeur**. Il
transforme le périmètre P0 validé en un plan de travail estimé, découpé et
ordonné, prêt pour la validation du Product Owner en Phase 11.

### 1.1 Entrées validées

| Entrée | Version | Usage dans ce backlog |
|---|---|---|
| [PRD](../requirements/prd.md) | 1.4 | Périmètre, exigences et critères de sortie du MVP |
| [Architecture](../architecture/architecture.md) | 0.2 | Contraintes de découpage et profils techniques |
| [UX/UI](../ux/ux-design.md) | 0.2 | Parcours, écrans et critères d'accessibilité |
| [Epics](epics.md) | 0.3 | Regroupement et priorités |
| [Stories](stories/README.md) | 0.4 | 140 stories P0 détaillées |
| [Story map](story-map.md) | 0.2 | Registre de dépendances, chaînes critiques, contrôles |
| [MVP et release](mvp-release-plan.md) | 1.0 | Vagues V0 à V5, portes G0 à G5, calendrier |

### 1.2 Périmètre estimé

| Élément | Valeur |
|---|---|
| Stories P0 estimées | **140** |
| Points estimés | **704** |
| Sprints | **S1 à S22** (S1–S21 de construction, S22 de réserve) |
| Stories L découpées | **8** en **32 tranches** |
| Stories P1/P2 | **32 indexées, hors backlog et hors capacité MVP** |

Le **registre de dépendances de la story map fait foi**. Le découpage des stories
`L` ajoute des dépendances internes de tranches ; il ne retire ni ne réordonne
aucun prérequis du registre.

### 1.3 Règles de gestion du backlog

- Aucune story P0 n'est retirée, reportée ou fusionnée sans contrôle de
  changement validé par le PO (règle `RP-10`).
- Les P1/P2 ne bloquent jamais le MVP et ne sont pas estimées ici.
- L'estimation finale d'un sprint est confirmée par l'équipe au sprint planning ;
  tout écart significatif est journalisé et arbitré par le PO.
- Une story `L` ne peut pas entrer en sprint : elle doit être découpée avant.
- La DoD globale des [stories](stories/README.md) s'applique à chaque story et à
  chacune de ses tranches.

---

## 2. Méthode d'estimation

### 2.1 Échelle de points

L'estimation est **relative**, exprimée en points de story. Elle ne se convertit
pas directement en jours calendaires et n'est pas comparable entre équipes.

| Taille | Points | Repère d'effort | Entrée en sprint |
|---|---:|---|---|
| XS | 1 | Quelques heures, très faible incertitude | Autorisée |
| S | 2 | 1 à 2 jours, faible incertitude | Autorisée |
| M | 5 | 3 à 5 jours, incertitude modérée | Autorisée |
| L | 13 | Plus de 5 jours, forte incertitude | **Interdite avant découpage** |

Le repère d'effort est celui de la Phase 7 : il couvre la conception, le
développement, les tests unitaires et d'intégration, la documentation et la
démonstration pour la voie concernée. Il **exclut** les revues croisées, les
campagnes QA de fin de vague, les tests de charge, de sécurité et d'intrusion, le
pilote et les activités d'exploitation : ces activités sont planifiées hors
stories et disposent de la réserve de capacité décrite au § 4.

### 2.2 Calibration

- Une story `M` (5 points) correspond à un travail de 3 à 5 jours pour la voie
  concernée, tests compris.
- Une story `L` (13 points) dépasse la capacité confortable d'un sprint pour une
  personne : elle est systématiquement découpée.
- La complexité d'intégration multi-tenant, d'audit et d'accessibilité est
  incluse dans les points, conformément aux règles transverses de la Phase 7.
- Les dépendances externes (Q28, fournisseur antivirus, spécimen de bulletin,
  Q29) ne sont pas estimées en points ; elles sont suivies comme risques.

### 2.3 Ré-estimation

Une ré-estimation est autorisée dans trois cas seulement :

1. avant le sprint planning, si le découpage révèle un travail omis ;
2. pendant le sprint, si un imprévu change la compréhension du besoin ;
3. après un sprint, si la vélocité observée impose un recalibrage global.

Toute ré-estimation est écrite, motivée et validée par le PO. Elle ne peut pas
réduire le périmètre P0 : un ajout de points exige soit un retrait équivalent
validé, soit la consommation de la réserve S22.

---

## 3. Découpage des stories L

### 3.1 Principe

Les 8 stories P0 de taille `L` sont découpées en 4 tranches chacune, notées
`.a` à `.d`. Les tranches :

- conservent la story parent comme identifiant de suivi et de démonstration ;
- somment **exactement à 13 points** par story, sans créer de périmètre ;
- héritent des dépendances de la story parent ;
- s'exécutent dans l'ordre alphabétique à l'intérieur du sprint indiqué ;
- ne sont déclarées terminées qu'avec la story parent, dans les mêmes conditions
  de DoD.

### 3.2 Découpage cible

| Story | Tranche | Contenu de la tranche | Pts | Sprint |
|---|---|---|---:|---|
| `US-19-04` | `.a` | Champs, sélecteurs, dates, montants, boutons et badges | 5 | S1 |
| `US-19-04` | `.b` | Tableaux : tri, filtres, pagination, sélection multiple, lecture seule | 5 | S1 |
| `US-19-04` | `.c` | Dialogues, toasts et états chargement, vide, erreur | 2 | S1 |
| `US-19-04` | `.d` | Validation clavier et lecteur d'écran, documentation des états | 1 | S1 |
| `US-04-01` | `.a` | `tenant_id` non nul et politiques RLS de base sur les tables métier | 5 | S2 |
| `US-04-01` | `.b` | Contexte tenant transactionnel, échec sans contexte, rôle sans `BYPASSRLS` | 5 | S2 |
| `US-04-01` | `.c` | Couverture des tables de jointure et des tables restantes | 2 | S2 |
| `US-04-01` | `.d` | Revue de couverture et preuve architecturale | 1 | S2 |
| `US-04-03` | `.a` | Harnais automatisé et matrice d'accès par identifiant | 5 | S2 |
| `US-04-03` | `.b` | Couverture path, payload, cache, stockage et jobs | 5 | S2 |
| `US-04-03` | `.c` | Assertions 403/404 sans données et blocage de la CI | 2 | S2 |
| `US-04-03` | `.d` | Rapport de couverture consultable | 1 | S2 |
| `US-18-02` | `.a` | Matrice actions sensibles → événements d'audit | 2 | S4 |
| `US-18-02` | `.b` | Instrumentation des actions sensibles disponibles en V0 | 5 | S4 |
| `US-18-02` | `.c` | Tests de matrice et garde-fou CI pour les actions futures | 5 | S4 |
| `US-18-02` | `.d` | Recette transverse et rapport de couverture | 1 | S4 |
| `US-11-03` | `.a` | Grille de saisie par classe et matière, bornes 0..maximum, permissions | 5 | S10 |
| `US-11-03` | `.b` | Modification dans la fenêtre autorisée et révision après verrouillage | 5 | S10 |
| `US-11-03` | `.c` | Audit systématique des saisies et modifications, états d'erreur | 2 | S10 |
| `US-11-03` | `.d` | Tests, performance de saisie et recette `UX-GRD-02` | 1 | S10 |
| `US-12-02` | `.a` | Contrôles préalables : période, `ClassSubject` actifs, élèves sans note | 5 | S12 |
| `US-12-02` | `.b` | Calcul sans arrondi intermédiaire et production du snapshot | 5 | S12 |
| `US-12-02` | `.c` | PDF A4 unitaire et génération par classe | 2 | S12 |
| `US-12-02` | `.d` | Recette de performance (≤ 5 min par classe) et contrôles | 1 | S12 |
| `US-14-03` | `.a` | Moteur de calcul base, rubriques et retenues, devise du contrat, sans flottant | 5 | S11 |
| `US-14-03` | `.b` | Figeage du taux, rejouabilité et journalisation | 5 | S11 |
| `US-14-03` | `.c` | Anomalies bloquantes et états d'erreur | 2 | S11 |
| `US-14-03` | `.d` | Tests de référence Q28 et recette du calcul | 1 | S11 |
| `US-14-05` | `.a` | Versement idempotent lié au bulletin | 5 | S13 |
| `US-14-05` | `.b` | Déclenchement en ligne, référence et preuve du versement, gestion d'échec | 5 | S13 |
| `US-14-05` | `.c` | Audit des versements et statuts, alertes | 2 | S13 |
| `US-14-05` | `.d` | Tests de non-double-paiement et recette | 1 | S13 |

### 3.3 Points de vigilance sur le découpage

- **`US-04-01` et `US-04-03`** sont dans le même sprint : l'ordre
  `.a` de `US-04-01` doit précéder le harnais de tests de `US-04-03`.
- **`US-18-02`** est transverse : la matrice et la garde-fou CI sont livrées en
  S4, mais la couverture est complétée par les stories sensibles de chaque vague.
  La preuve finale est vérifiée en G5.
- **`US-12-02`** dépend de `US-11-05` et de `US-07-02` ; la génération ne peut
  pas démarrer avant la stabilisation du calcul des résultats.
- **`US-14-03` et `US-14-05`** restent bloquées par Q28. Le découpage permet de
  préparer le moteur et les tests, mais pas de clôturer le calcul sans les règles
  de cotisations validées.
- Si une tranche révèle un travail omis, la story parent est ré-estimée selon la
  règle du § 2.3 ; le découpage ne peut pas devenir une porte d'ajout silencieux
  de périmètre.

---

## 4. Capacité et ordre des sprints

### 4.1 Hypothèses de capacité

| Hypothèse | Valeur |
|---|---|
| Équipe de référence | ~10 ETP (voir [MVP et release](mvp-release-plan.md) § 4.1) |
| Durée d'un sprint | 2 semaines |
| Capacité utile | 80 % |
| Plafond de charge en stories | **48 points par sprint** lorsque toutes les voies sont actives |
| Stories P1/P2 | Hors capacité |
| Réserves non stories | QA, revues, sécurité, charge, pilote, exploitation |

Le plafond de 48 points est atteint en S10–S13, où V3A (évaluation et bulletins)
et V3B (finances et paie) avancent en parallèle. Il ne peut pas être dépassé sans
retrait équivalent de périmètre ou décision explicite du PO.

La charge de stories est volontairement plus basse en V2, V4 et V5. Cette marge
finance les activités non estimées en stories : automatisation QA, préparation du
parc d'appareils, matrice de parité, préparation du pilote, tests de charge,
revue de sécurité, runbooks et hypercare. Elle ne constitue pas une invitation à
ajouter du périmètre P0.

### 4.2 Synthèse par vague

| Vague | Sprints | Stories | Points |
|---|---|---:|---:|
| V0 | S1–S4 | 32 | 174 |
| V1 | S5–S6 | 20 | 79 |
| V2 | S7–S9 | 19 | 80 |
| V3A | S10–S13 | 14 | 86 |
| V3B | S10–S13 | 18 | 106 |
| V4 | S14–S18 | 31 | 149 |
| V5 | S19–S22 | 6 | 30 |
| **Total** | **S1–S22** | **140** | **704** |

### 4.3 Synthèse par epic

| Epic | Stories | Points | Vagues |
|---|---:|---:|---|
| E-01 | 6 | 27 | V0 |
| E-02 | 8 | 31 | V0 |
| E-03 | 7 | 32 | V0 |
| E-04 | 5 | 41 | V0 |
| E-05 | 6 | 30 | V1, V3B |
| E-06 | 9 | 30 | V1 |
| E-07 | 6 | 27 | V2 |
| E-08 | 6 | 24 | V2 |
| E-09 | 3 | 12 | V2 |
| E-10 | 3 | 15 | V2 |
| E-11 | 6 | 38 | V3A |
| E-12 | 8 | 48 | V3A |
| E-13 | 10 | 50 | V3B |
| E-14 | 7 | 51 | V3B |
| E-15 | 4 | 17 | V1 |
| E-16 | 3 | 15 | V4 |
| E-17 | 5 | 25 | V4 |
| E-18 | 4 | 25 | V0, V2 |
| E-19 | 5 | 27 | V0, V1 |
| E-20 | 5 | 25 | V4 |
| E-21 | 9 | 42 | V4 |
| E-22 | 9 | 42 | V4 |
| E-25 | 6 | 30 | V5 |

### 4.4 Plan de sprints

| Sprint | Vague | Stories | Points | Objectif |
|---|---|---:|---:|---|
| S1 | V0 | 8 | 42 | Socle d'ingénierie reproductible, CI, environnements et composants web initiaux. |
| S2 | V0 | 5 | 41 | RLS, clés intra-tenant, suite d'isolation et socle d'authentification. |
| S3 | V0 | 11 | 46 | Sessions, MFA, audit, contexte tenant/année et autorisations initiales. |
| S4 | V0 | 8 | 45 | RBAC complet, anti-escalade, audit consultable. |
| S5 | V1 | 11 | 40 | Provisioning SaaS, structure académique et premiers documents. |
| S6 | V1 | 9 | 39 | Abonnements, support, classes/offres, URL signée, accessibilité. |
| S7 | V2 | 6 | 27 | Élèves/tuteurs, personnel/contrats, salles. |
| S8 | V2 | 7 | 26 | Inscriptions, dossier élève, affectations, emploi du temps, audit sensible. |
| S9 | V2 | 6 | 27 | Fin de collaboration, charge, publication EDT, appel et historique. |
| S10 | V3A/V3B | 8 | 48 | Barèmes/notes et socle finance/taux/rubriques de paie. |
| S11 | V3A/V3B | 8 | 48 | Résultats, modèle de bulletin, encaissement, calcul des salaires. |
| S12 | V3A/V3B | 8 | 48 | Génération/classement des bulletins, reçus/soldes/caisse, approbation paie. |
| S13 | V3A/V3B | 8 | 48 | Publication des bulletins, synthèse annuelle, paiement des salaires, facturation SaaS. |
| S14 | V4 | 6 | 30 | File offline, socles mobiles, notifications, tableaux de bord et exports. |
| S15 | V4 | 7 | 35 | Synchronisation présences/notes, authentification mobile, notifications métier, rapports. |
| S16 | V4 | 6 | 30 | Conflits/reprise, navigation mobile, push, rapports paie. |
| S17 | V4 | 6 | 30 | Saisie offline Android/iOS et consultation bulletins/famille. |
| S18 | V4 | 6 | 24 | Notifications mobiles, finances en lecture, vie scolaire. |
| S19 | V5 | 3 | 15 | Charge, sécurité, accessibilité et démarrage du pilote. |
| S20 | V5 | 2 | 10 | Restauration, alertes, pilote et dossier de go-live. |
| S21 | V5 | 1 | 5 | Clôture du pilote, corrections bloquantes et décision Go/No-Go. |
| S22 | Réserve | 0 | 0 | Réserve de stabilisation et préparation de la disponibilité générale. |

### 4.5 Lecture de la capacité

| Vague | Points par sprint | Lecture |
|---|---:|---|
| V0 | 43,5 | Socle proche du plafond ; aucune dette de sécurité reportable |
| V1 | 39,5 | Marge pour les fournisseurs externes et l'onboarding |
| V2 | 26,7 | Marge d'anticipation QA et données pilote |
| V3A/V3B | 48,0 | **Plafond atteint** ; arbitrage PO obligatoire pour tout ajout |
| V4 | 29,8 | Marge pour appareils, stores, parité et recette offline |
| V5 | 10,0 | Dominé par le durcissement, le pilote et le go-live |
| S22 | 0 | Réserve de corrections uniquement |

Le total de **704 points** sur les sprints S1–S21 représente une moyenne de
33,5 points par sprint. Les sprints les plus chargés restent S10 à S13
(48 points chacun) : ce sont les sprints à surveiller en priorité.

---

## 5. Backlog détaillé

#### S1 — Socle d'ingénierie reproductible, CI, environnements et composants web initiaux.

**Points : 42 · Stories : 8**

| Story | Titre | Taille | Pts | Dépend de | Profil |
|---|---|---|---:|---|---|
| EN-01-01 | Workspace et environnement local reproductible | M | 5 | — | Ops/BE |
| EN-01-02 | Pipeline CI de qualité | M | 5 | EN-01-01 | Ops/BE |
| EN-01-03 | Déploiement staging et exécution des migrations | M | 5 | EN-01-01, EN-01-02 | Ops/BE |
| EN-01-04 | Observabilité de base et health checks | M | 5 | EN-01-03 | Ops/BE |
| EN-01-05 | Secrets externalisés et images sécurisées | S | 2 | EN-01-02, EN-01-03 | Ops/BE |
| EN-01-06 | Sauvegarde et restauration initiales | M | 5 | EN-01-03 | Ops/BE |
| US-19-01 | Appliquer les tokens du design system | S | 2 | EN-01-01 | Web |
| US-19-04 | Composants de formulaire, tableau et états | L | 13 | US-19-01 | Web |

#### S2 — RLS, clés intra-tenant, suite d'isolation et socle d'authentification.

**Points : 41 · Stories : 5**

| Story | Titre | Taille | Pts | Dépend de | Profil |
|---|---|---|---:|---|---|
| US-04-01 | Appliquer RLS et le contexte tenant | L | 13 | EN-01-03 | BE/QA |
| US-04-02 | Garantir les clés et références intra-tenant | M | 5 | US-04-01 | BE/QA |
| US-04-03 | Exécuter la suite de tests d'isolation croisée | L | 13 | US-04-01, US-04-02 | BE/QA |
| US-02-01 | Créer un compte et une appartenance au tenant | M | 5 | EN-01-03, US-04-01, US-04-02 | BE/Web |
| US-02-02 | Se connecter par e-mail et mot de passe | M | 5 | US-02-01 | BE/Web |

#### S3 — Sessions, MFA, audit, contexte tenant/année et autorisations initiales.

**Points : 46 · Stories : 11**

| Story | Titre | Taille | Pts | Dépend de | Profil |
|---|---|---|---:|---|---|
| US-19-02 | Coque web et navigation par rôle | M | 5 | US-03-01, US-19-01 | Web |
| US-04-04 | Isoler les caches, stockages et jobs par tenant | M | 5 | EN-01-05, US-04-01 | BE/QA |
| US-04-05 | Appliquer les garde-fous réseau et sécurité | M | 5 | US-02-02, US-04-01 | BE/QA |
| US-18-01 | Enregistrer un audit append-only | M | 5 | US-04-01 | BE/Web |
| US-02-05 | Rafraîchir, révoquer et détecter la réutilisation | M | 5 | US-02-02 | BE/Web |
| US-02-04 | Choisir et basculer d'établissement | M | 5 | US-02-02, US-02-05 | BE/Web |
| US-02-06 | Lister et révoquer ses appareils | S | 2 | US-02-05 | BE/Web |
| US-02-07 | Réinitialiser un mot de passe oublié | S | 2 | EN-01-05, US-02-02 | BE/Web |
| US-02-08 | Configurer et utiliser le MFA TOTP | M | 5 | US-02-02 | BE/Web |
| US-03-01 | Fournir le catalogue de permissions et les rôles système | M | 5 | US-02-01 | BE/Web |
| US-02-03 | Vérifier l'e-mail et activer le compte | S | 2 | US-02-02 | BE/Web |

#### S4 — RBAC complet, anti-escalade, audit consultable.

**Points : 45 · Stories : 8**

| Story | Titre | Taille | Pts | Dépend de | Profil |
|---|---|---|---:|---|---|
| US-03-02 | Créer et modifier un rôle personnalisé | M | 5 | US-03-01 | BE/Web |
| US-03-03 | Limiter un rôle à une portée | M | 5 | US-03-02 | BE/Web |
| US-03-04 | Empêcher l'escalade de privilèges | M | 5 | US-03-01, US-03-02, US-03-03 | BE/Web |
| US-03-05 | Inviter, désactiver et archiver un utilisateur | M | 5 | US-02-01, US-03-01 | BE/Web |
| US-03-06 | Attribuer et retirer un rôle avec effet immédiat | M | 5 | US-03-02, US-03-03, US-03-05 | BE/Web |
| US-03-07 | Auditer et consulter les changements d'accès | S | 2 | US-03-06, US-18-01 | BE/Web |
| US-18-02 | Couvrir toutes les actions sensibles | L | 13 | US-18-01 | BE/Web |
| US-18-03 | Consulter, filtrer et exporter l'audit | M | 5 | US-03-07, US-18-01, US-19-02 | BE/Web |

#### S5 — Provisioning SaaS, structure académique et premiers documents.

**Points : 40 · Stories : 11**

| Story | Titre | Taille | Pts | Dépend de | Profil |
|---|---|---|---:|---|---|
| US-05-01 | Provisionner un tenant et son administrateur initial | M | 5 | US-02-01, US-03-01, US-04-01, US-04-02 | BE/Web |
| US-05-02 | Suspendre, réactiver et archiver un tenant | M | 5 | US-05-01, US-18-01 | BE/Web |
| US-05-03 | Définir les plans et modules souscrits | M | 5 | US-03-01, US-05-01 | BE/Web |
| US-06-01 | Renseigner l'identité de l'établissement | S | 2 | US-05-01 | BE/Web |
| US-06-02 | Gérer les campus et annexes | S | 2 | US-06-01 | BE/Web |
| US-06-03 | Définir les années scolaires et les périodes | M | 5 | US-06-01 | BE/Web |
| US-06-04 | Structurer niveaux, cycles et grades | M | 5 | US-06-01 | BE/Web |
| US-06-05 | Créer les sections | S | 2 | US-06-04 | BE/Web |
| US-06-07 | Définir les matières | S | 2 | US-06-01 | BE/Web |
| US-15-01 | Téléverser un document | M | 5 | US-02-02, US-04-04 | BE/Web/Ops |
| US-19-03 | Barre de contexte tenant, année et période | S | 2 | US-02-04, US-06-03, US-19-02 | Web |

#### S6 — Abonnements, support, classes/offres, URL signée, accessibilité.

**Points : 39 · Stories : 9**

| Story | Titre | Taille | Pts | Dépend de | Profil |
|---|---|---|---:|---|---|
| US-05-04 | Gérer les abonnements et leur échéance | M | 5 | US-05-03 | BE/Web |
| US-05-06 | Accorder un accès support tracé | M | 5 | US-03-06, US-05-01, US-18-01 | BE/Web |
| US-06-06 | Créer et gérer les classes | M | 5 | US-06-02, US-06-03, US-06-04, US-06-05 | BE/Web |
| US-06-08 | Définir les offres de matières par grade | M | 5 | US-06-04, US-06-07 | BE/Web |
| US-06-09 | Paramétrer les numérotations | S | 2 | US-06-03, US-06-06 | BE/Web |
| US-15-02 | Analyser et mettre en quarantaine les fichiers | M | 5 | EN-01-05, US-15-01 | BE/Web/Ops |
| US-15-03 | Consulter les documents autorisés | M | 5 | US-03-06, US-15-02 | BE/Web/Ops |
| US-15-04 | Télécharger via URL signée | S | 2 | US-04-04, US-15-02, US-15-03 | BE/Web/Ops |
| US-19-05 | Accessibilité et responsive de base | M | 5 | US-19-02, US-19-03, US-19-04 | Web |

#### S7 — Élèves/tuteurs, personnel/contrats, salles.

**Points : 27 · Stories : 6**

| Story | Titre | Taille | Pts | Dépend de | Profil |
|---|---|---|---:|---|---|
| US-07-01 | Créer un élève avec ses tuteurs | M | 5 | US-06-01 | BE/Web |
| US-07-03 | Gérer les tuteurs et leurs coordonnées | M | 5 | US-07-01 | BE/Web |
| US-07-02 | Inscrire un élève dans une classe | M | 5 | US-06-03, US-06-06, US-07-01 | BE/Web |
| US-08-01 | Créer un membre du personnel | M | 5 | US-06-01 | BE/Web |
| US-08-02 | Établir et suivre un contrat | M | 5 | US-08-01 | BE/Web |
| US-09-01 | Gérer les salles et leurs disponibilités | S | 2 | US-06-02 | BE/Web |

#### S8 — Inscriptions, dossier élève, affectations, emploi du temps, audit sensible.

**Points : 26 · Stories : 7**

| Story | Titre | Taille | Pts | Dépend de | Profil |
|---|---|---|---:|---|---|
| US-07-04 | Rechercher et consulter le dossier élève | M | 5 | US-03-06, US-07-01, US-07-02 | BE/Web |
| US-07-05 | Changer de classe, transférer ou clôturer une inscription | M | 5 | US-06-06, US-07-02 | BE/Web |
| US-07-06 | Corriger et archiver un élève sans perte d'historique | S | 2 | US-07-01, US-07-02, US-18-01 | BE/Web |
| US-08-03 | Affecter un titulaire à une classe | S | 2 | US-06-03, US-06-06, US-08-02 | BE/Web |
| US-08-04 | Affecter un enseignant à une matière et une classe | M | 5 | US-06-03, US-06-06, US-06-08, US-08-02 | BE/Web |
| US-09-02 | Créer l'emploi du temps d'une classe | M | 5 | US-06-03, US-06-06, US-08-04, US-09-01 | BE/Web |
| US-18-04 | Auditer l'accès aux données médicales et sensibles | S | 2 | US-07-04, US-15-03, US-18-01 | BE/Web |

#### S9 — Fin de collaboration, charge, publication EDT, appel et historique.

**Points : 27 · Stories : 6**

| Story | Titre | Taille | Pts | Dépend de | Profil |
|---|---|---|---:|---|---|
| US-08-05 | Suspendre ou terminer une collaboration | M | 5 | US-08-02, US-08-04 | BE/Web |
| US-08-06 | Consulter les affectations et la charge d'un enseignant | S | 2 | US-08-03, US-08-04 | BE/Web |
| US-09-03 | Détecter les conflits et publier l'emploi du temps | M | 5 | US-08-04, US-09-02 | BE/Web |
| US-10-01 | Faire l'appel d'une classe | M | 5 | US-06-03, US-06-06, US-07-02, US-08-04 | BE/Web |
| US-10-02 | Corriger et valider une feuille d'appel | M | 5 | US-10-01 | BE/Web |
| US-10-03 | Consulter l'historique d'assiduité | M | 5 | US-10-01, US-10-02 | BE/Web |

#### S10 — Barèmes/notes et socle finance/taux/rubriques de paie.

**Points : 48 · Stories : 8**

| Story | Titre | Taille | Pts | Dépend de | Profil |
|---|---|---|---:|---|---|
| US-11-01 | Configurer les catégories et le barème d'évaluation | M | 5 | US-06-03, US-06-06, US-06-08 | BE/Web |
| US-11-02 | Créer une évaluation | M | 5 | US-06-03, US-06-06, US-08-04, US-11-01 | BE/Web |
| US-11-03 | Saisir et modifier les notes | L | 13 | US-07-02, US-11-02 | BE/Web |
| US-13-01 | Configurer les frais, les modes de paiement et les caisses | M | 5 | US-03-01, US-06-03, US-06-04, US-06-06 | BE/Web |
| US-13-10 | Saisir, valider et figer le taux USD/CDF | M | 5 | US-03-01, US-06-01 | BE/Web |
| US-13-03 | Enregistrer les dépenses de l'école | M | 5 | US-03-01, US-06-03, US-13-10 | BE/Web |
| US-14-01 | Configurer les rubriques de paie | M | 5 | US-06-01, US-08-02 | BE/Web |
| US-14-02 | Préparer un cycle de paie | M | 5 | US-06-03, US-08-02, US-14-01 | BE/Web |

#### S11 — Résultats, modèle de bulletin, encaissement, calcul des salaires.

**Points : 48 · Stories : 8**

| Story | Titre | Taille | Pts | Dépend de | Profil |
|---|---|---|---:|---|---|
| US-11-04 | Verrouiller et réviser les notes | M | 5 | US-11-03 | BE/Web |
| US-11-05 | Calculer les résultats par matière | M | 5 | US-11-01, US-11-03, US-11-04 | BE/Web |
| US-11-06 | Consulter les résultats et statistiques de classe | M | 5 | US-07-02, US-11-05 | BE/Web |
| US-12-01 | Configurer le modèle de bulletin et ses règles | M | 5 | US-06-03, US-11-01, US-11-05 | BE/Web |
| US-13-02 | Facturer les frais d'un élève | M | 5 | US-06-09, US-07-02, US-13-01 | BE/Web |
| US-13-04 | Encaisser un paiement au guichet | M | 5 | US-06-09, US-13-01, US-13-02, US-13-10 | BE/Web |
| US-13-06 | Appliquer remises, exonérations et échéanciers | M | 5 | US-13-01, US-13-02 | BE/Web |
| US-14-03 | Calculer les salaires | L | 13 | US-13-10, US-14-02 | BE/Web |

#### S12 — Génération/classement des bulletins, reçus/soldes/caisse, approbation paie.

**Points : 48 · Stories : 8**

| Story | Titre | Taille | Pts | Dépend de | Profil |
|---|---|---|---:|---|---|
| US-12-02 | Générer les bulletins d'une période | L | 13 | US-07-02, US-11-05, US-12-01 | BE/Web |
| US-12-03 | Classer les élèves avec ex aequo alphabétique | M | 5 | US-11-05, US-12-02 | BE/Web |
| US-12-04 | Prévisualiser et contrôler les bulletins | M | 5 | US-12-02, US-12-03 | BE/Web |
| US-13-05 | Émettre et imprimer un reçu | M | 5 | US-06-09, US-13-04, US-15-01, US-15-02, US-15-04 | BE/Web |
| US-13-07 | Suivre les soldes et les échéances | M | 5 | US-13-02, US-13-04, US-13-06 | BE/Web |
| US-13-08 | Rembourser ou annuler un paiement | M | 5 | US-03-04, US-13-04, US-13-05 | BE/Web |
| US-13-09 | Clôturer la caisse journalière | M | 5 | US-13-01, US-13-04 | BE/Web |
| US-14-04 | Valider et approuver la paie | M | 5 | US-03-04, US-14-03 | BE/Web |

#### S13 — Publication des bulletins, synthèse annuelle, paiement des salaires, facturation SaaS.

**Points : 48 · Stories : 8**

| Story | Titre | Taille | Pts | Dépend de | Profil |
|---|---|---|---:|---|---|
| US-12-05 | Publier les bulletins | M | 5 | US-12-04, US-15-01, US-15-02 | BE/Web |
| US-12-06 | Consulter, télécharger et partager un bulletin | M | 5 | US-12-05, US-15-03, US-15-04 | BE/Web |
| US-12-07 | Corriger un bulletin publié par nouvelle version | M | 5 | US-12-05, US-18-01 | BE/Web |
| US-12-08 | Produire la synthèse annuelle pondérée et le rattrapage | M | 5 | US-11-05, US-12-03, US-12-05 | BE/Web |
| US-14-05 | Enregistrer le paiement des salaires | L | 13 | US-13-10, US-14-04 | BE/Web |
| US-14-06 | Générer et consulter les fiches de paie | M | 5 | US-14-04, US-15-01, US-15-02, US-15-04 | BE/Web |
| US-14-07 | Annuler et corriger un cycle clos | M | 5 | US-14-04, US-18-01 | BE/Web |
| US-05-05 | Facturer et encaisser un tenant | M | 5 | US-05-04, US-13-04, US-13-05 | BE/Web |

#### S14 — File offline, socles mobiles, notifications, tableaux de bord et exports.

**Points : 30 · Stories : 6**

| Story | Titre | Taille | Pts | Dépend de | Profil |
|---|---|---|---:|---|---|
| US-20-01 | Persister une file de mutations locale | M | 5 | US-02-05, US-10-02, US-11-04 | BE/Mobile |
| US-21-01 | Construire le socle Android natif | M | 5 | EN-01-02 | Android |
| US-22-01 | Construire le socle iOS natif | M | 5 | EN-01-02 | iOS |
| US-16-01 | Consulter sa boîte de notifications | M | 5 | US-02-02, US-19-02 | BE/Web/Mobile |
| US-17-01 | Tableau de bord de la direction | M | 5 | US-06-03, US-08-06, US-10-03, US-11-06, US-13-07 | BE/Web |
| US-17-04 | Exporter en PDF et CSV de façon sécurisée | M | 5 | US-03-06, US-15-01, US-15-02, US-15-03, US-15-04 | BE/Web |

#### S15 — Synchronisation présences/notes, authentification mobile, notifications métier, rapports.

**Points : 35 · Stories : 7**

| Story | Titre | Taille | Pts | Dépend de | Profil |
|---|---|---|---:|---|---|
| US-20-02 | Synchroniser les présences | M | 5 | US-10-01, US-10-02, US-20-01 | BE/Mobile |
| US-20-03 | Synchroniser les notes | M | 5 | US-11-03, US-11-04, US-20-01 | BE/Mobile |
| US-21-02 | Connecter l'utilisateur en sécurité | M | 5 | US-02-02, US-02-05, US-02-08, US-21-01 | Android |
| US-22-02 | Connecter l'utilisateur avec Keychain et biométrie | M | 5 | US-02-02, US-02-05, US-02-08, US-22-01 | iOS |
| US-16-02 | Envoyer les notifications des événements métier | M | 5 | US-16-01 | BE/Web/Mobile |
| US-17-02 | Produire les rapports financiers | M | 5 | US-13-07, US-13-09 | BE/Web |
| US-17-03 | Produire les rapports académiques et d'assiduité | M | 5 | US-10-03, US-11-06, US-12-05 | BE/Web |

#### S16 — Conflits/reprise, navigation mobile, push, rapports paie.

**Points : 30 · Stories : 6**

| Story | Titre | Taille | Pts | Dépend de | Profil |
|---|---|---|---:|---|---|
| US-20-04 | Résoudre les conflits de synchronisation | M | 5 | US-20-01, US-20-02, US-20-03 | BE/Mobile |
| US-20-05 | Reprendre les synchronisations interrompues | M | 5 | US-20-01, US-20-04 | BE/Mobile |
| US-21-03 | Naviguer par rôle et par tenant | M | 5 | US-03-06, US-05-03, US-21-01, US-21-02 | Android |
| US-22-03 | Naviguer par rôle et par tenant | M | 5 | US-03-06, US-05-03, US-22-01, US-22-02 | iOS |
| US-16-03 | Envoyer des push et gérer les préférences | M | 5 | US-02-06, US-16-01 | BE/Web/Mobile |
| US-17-05 | Produire les rapports de personnel et de paie | M | 5 | US-08-06, US-14-06 | BE/Web |

#### S17 — Saisie offline Android/iOS et consultation bulletins/famille.

**Points : 30 · Stories : 6**

| Story | Titre | Taille | Pts | Dépend de | Profil |
|---|---|---|---:|---|---|
| US-21-04 | Saisir les présences hors ligne | M | 5 | US-10-01, US-20-01, US-21-01, US-21-03 | Android |
| US-21-05 | Saisir les notes hors ligne | M | 5 | US-11-03, US-20-03, US-21-01, US-21-03 | Android |
| US-22-04 | Saisir les présences hors ligne | M | 5 | US-10-01, US-20-01, US-22-01, US-22-03 | iOS |
| US-22-05 | Saisir les notes hors ligne | M | 5 | US-11-03, US-20-03, US-22-01, US-22-03 | iOS |
| US-21-06 | Consulter bulletins et situation familiale | M | 5 | US-12-06, US-13-07, US-21-03 | Android |
| US-22-06 | Consulter bulletins et situation familiale | M | 5 | US-12-06, US-13-07, US-22-03 | iOS |

#### S18 — Notifications mobiles, finances en lecture, vie scolaire.

**Points : 24 · Stories : 6**

| Story | Titre | Taille | Pts | Dépend de | Profil |
|---|---|---|---:|---|---|
| US-21-07 | Recevoir les notifications FCM | S | 2 | US-16-03, US-21-02 | Android |
| US-21-08 | Consulter factures, reçus et soldes | M | 5 | US-13-05, US-13-07, US-15-04, US-21-03 | Android |
| US-21-09 | Consulter la vie scolaire de l'enfant | M | 5 | US-09-03, US-10-03, US-15-04, US-21-03 | Android |
| US-22-07 | Recevoir les notifications APNs | S | 2 | US-16-03, US-22-02 | iOS |
| US-22-08 | Consulter factures, reçus et soldes | M | 5 | US-13-05, US-13-07, US-15-04, US-22-03 | iOS |
| US-22-09 | Consulter la vie scolaire de l'enfant | M | 5 | US-09-03, US-10-03, US-15-04, US-22-03 | iOS |

#### S19 — Charge, sécurité, accessibilité et démarrage du pilote.

**Points : 15 · Stories : 3**

| Story | Titre | Taille | Pts | Dépend de | Profil |
|---|---|---|---:|---|---|
| US-25-01 | Prouver la performance sous charge | M | 5 | EN-01-03, US-02-02, US-04-03, US-10-01, US-11-03, US-12-02, US-13-04, US-14-03, US-21-01, US-22-01 | QA/Ops/Sec |
| US-25-02 | Durcir la sécurité avant production | M | 5 | EN-01-05, US-04-03, US-04-05, US-18-02, US-25-01 | QA/Ops/Sec |
| US-25-04 | Vérifier parité fonctionnelle et accessibilité | M | 5 | US-19-05, US-21-01, US-21-06, US-22-01, US-22-06 | QA/Ops/Sec |

#### S20 — Restauration, alertes, pilote et dossier de go-live.

**Points : 10 · Stories : 2**

| Story | Titre | Taille | Pts | Dépend de | Profil |
|---|---|---|---:|---|---|
| US-25-03 | Valider sauvegarde, restauration et reprise | M | 5 | EN-01-06, US-25-01 | QA/Ops/Sec |
| US-25-05 | Exploiter la production avec alertes | M | 5 | EN-01-04, US-25-01 | QA/Ops/Sec |

#### S21 — Clôture du pilote, corrections bloquantes et décision Go/No-Go.

**Points : 5 · Stories : 1**

| Story | Titre | Taille | Pts | Dépend de | Profil |
|---|---|---|---:|---|---|
| US-25-06 | Conduire la recette et le go-live | M | 5 | US-25-01, US-25-02, US-25-03, US-25-04, US-25-05 | QA/Ops/Sec |

#### S22 — Réserve de stabilisation et préparation de la disponibilité générale.

*Réserve : aucun nouveau périmètre. Absorption des retards, corrections et préparation de la GA.*

---

## 6. Dépendances et chaînes critiques

### 6.1 Points de convergence et sprint de référence

| Point de convergence | Story | Sprint | Conséquence |
|---|---|---|---|
| Entrée de toute donnée tenant | `US-04-01` / `US-04-02` | S2 | Aucune donnée métier avant RLS et clés intra-tenant |
| Premier tenant provisionné | `US-05-01` | S5 | Débloque la configuration de l'établissement |
| Classe opérationnelle | `US-06-06` | S6 | Débloque élèves, personnel, EDT, notes et frais |
| Inscription active | `US-07-02` | S7 | Débloque présences, notes, factures et bulletins |
| Résultats calculés | `US-11-05` | S11 | Débloque bulletins et rapports académiques |
| Bulletin publié | `US-12-05` | S13 | Débloque parents, mobile et synthèse annuelle |
| Encaissement | `US-13-04` | S11 | Débloque reçus, soldes, caisse et facturation SaaS |
| File offline | `US-20-01` | S14 | Débloque les synchronisations mobiles |
| Fermeture de release | `US-25-01` | S19 | Aucun go-live avant sa clôture |

### 6.2 Prérequis externes

| Prérequis | Échéance | Bloque | Réponse planifiée |
|---|---|---|---|
| Q28 — règles de paie et cotisations | 2027-01-31 | `US-14-03`, `US-14-05`, G3B | Cadrage avant S11 ; tests préparés avant décision |
| Fournisseur antivirus | Avant S5 | `US-15-02`, publication de PDF | Choix avant V1 |
| Spécimen officiel de bulletin | Avant S12 | `US-12-09` (P1) | `RDC-REF-V1` versionné |
| Fournisseur de paiement | Post-MVP | `US-13-14` (P1) | Encaissement manuel en ligne au MVP |
| Conformité d'hébergement Q29 | 2027-03-31 | `US-25-06`, production | Avis juridique avant V5 ; repli `af-south-1` |
| Parc iOS 16 / Android 26 | Avant S14 | `US-25-04` | Constitution du parc avant la vague mobile |

### 6.3 Contrôle de l'ordre des dépendances

Le registre de dépendances a été rejoué contre le plan de sprints :

| Contrôle | Résultat |
|---|---|
| Dépendances non satisfaites avant le sprint de la story | **0** |
| Dépendances situées dans le même sprint | **65**, toutes ordonnables dans le sprint |
| Stories `L` découpées pour ordonner leurs tranches | **8 / 8** |
| Story sans aucun prérequis | **1** (`EN-01-01`) |
| Dépendance vers une story P1/P2 | **0** |

Les 65 dépendances intra-sprint ne sont pas des violations : elles imposent un
ordre de réalisation à l'intérieur du sprint. Le sprint planning doit les
ordonner explicitement avant de démarrer et vérifier que le premier jalon de
chaque chaîne est livré en début de sprint.

---

## 7. Definition of Ready et Definition of Done

La [Definition of Ready et la Definition of Done](stories/README.md) de la Phase 7
restent applicables sans modification. Ce backlog ajoute les critères de
planification suivants.

### 7.1 Critères d'entrée supplémentaires

- [ ] La story est estimée et tient dans le sprint, ou ses tranches `L` sont
      planifiées.
- [ ] Ses dépendances sont terminées ou planifiées dans le même sprint avec un
      ordre explicite.
- [ ] Les données de test et les cas limites sont disponibles.
- [ ] Le profil technique requis (BE, Web, Mobile, QA, Ops) est mobilisé.
- [ ] Le PO a confirmé la priorité et le critère de démonstration.

### 7.2 Critères de sortie supplémentaires

- [ ] Toutes les tranches d'une story `L` sont terminées et démontrées ensemble.
- [ ] Les tests d'isolation, de permission et d'audit pertinents passent.
- [ ] Les états UX (chargement, vide, erreur, permission, offline, lecture seule)
      sont couverts lorsqu'ils s'appliquent.
- [ ] Aucun secret ni donnée personnelle inutile n'est journalisé.
- [ ] Les métriques, traces et `request_id` utiles sont en place.
- [ ] La démonstration de la story est acceptée par le PO.

---

## 8. Contrôles de cohérence

| Contrôle | Résultat |
|---|---|
| Stories P0 planifiées | **140 / 140** |
| Identifiants uniques | **140 / 140** |
| Points estimés | **704** |
| Répartition XS / S / M / L | **0 / 20 / 112 / 8** |
| Stories L découpées | **8 / 8** en **32 tranches** |
| Points des tranches `L` | **104 / 104** (8 × 13) |
| Sprint le plus chargé | **48 points** (S10, S11, S12, S13) |
| Dépendances non ordonnées | **0** |
| Dépendances inconnues | **0** |
| Cycles de dépendance | **0** (contrôle Phase 8) |
| Stories P0 dépendant d'une P1/P2 | **0** |
| Stories P1/P2 incluses dans le backlog | **0** (32 indexées hors périmètre) |
| Stories orphelines | **0** |

> **Note sur la répartition** : les tailles proviennent de la Phase 7 et sont
> converties en points (`S` = 2, `M` = 5, `L` = 13). Aucune story `XS` n'existe
> dans le périmètre P0 ; l'échelle reste définie pour les futurs découpages.

---

## 9. Risques et hypothèses d'estimation

| Risque / hypothèse | Impact | Réponse |
|---|---|---|
| Vélocité réelle inconnue avant S2 | Moyen | Recalibrage après les deux premiers sprints, sans réduire le périmètre P0 |
| Saturation S10–S13 à 48 points | Élevé | Aucun ajout P0 ; arbitrage PO ; utilisation de la marge de S14 si nécessaire |
| Q28 non tranchée au 2027-01-31 | Élevé | Bloque `US-14-03` et `US-14-05`, donc G3B et le MVP ; escalade PO dès S9 |
| Découpage des `L` révélant du travail omis | Moyen | Ré-estimation contrôlée (§ 2.3), jamais d'ajout silencieux |
| Parc d'appareils iOS/Android incomplet | Moyen | Constitution avant S14 ; sinon la recette mobile est bloquée à G4 |
| Indisponibilité du fournisseur antivirus | Moyen | Choix avant S5 ; mode quarantaine dès le socle |
| Activités non stories sous-estimées | Moyen | Réserves V2, V4 et V5 ; S22 mobilisée en priorité |
| Équipe de référence non stable | Élevé | Réviser la capacité et le calendrier avant S1 ; le calendrier est un scénario, pas un engagement |
| Pression pour intégrer des P1/P2 | Moyen | Refus par défaut ; contrôle de changement PO obligatoire |

**Hypothèses d'estimation**

- L'équipe de référence du plan de release est disponible à partir de S1.
- Les stories `L` sont découpées et estimées avant leur sprint.
- Les revues de code, l'automatisation QA et les campagnes de sécurité ne
  consomment pas les points de story ; ils disposent des réserves définies au
  § 4.
- Les dépendances externes sont levées aux échéances du § 6.2.
- Aucun code de production n'est écrit avant le démarrage de la Phase 12, au
  sprint S1, le 2026-11-09.

---

## 10. Validation Phase 11 et étapes suivantes

### 10.1 Critères de sortie de la Phase 10 (satisfaits)

1. Les 140 stories P0 sont estimées et réparties sur les sprints.
2. Les 8 stories `L` sont découpées en tranches estimées et ordonnées.
3. Chaque sprint est compatible avec le plafond de capacité de l'équipe.
4. Les dépendances sont confirmées ; aucune dépendance n'est planifiée avant son
   prérequis.
5. Les prérequis externes et leurs échéances sont documentés.
6. Les risques d'estimation et les hypothèses de capacité sont explicites.
7. Le Product Owner valide le backlog et le verrouille pour la Phase 11.

Ces sept critères ont été vérifiés et validés par le Product Owner le
2026-10-18. Le procès-verbal de validation est dans
[`validation-phase-11.md`](validation-phase-11.md).

### 10.2 Étape suivante

**Phase 11 — Validation PO validée le 2026-10-18.** Le périmètre MVP
(140 stories P0 / 704 points), le backlog, le découpage des stories `L` et le
calendrier de référence sont verrouillés. Le développement (Phase 12) démarre au
sprint **S1, le 2026-11-09**.

Aucun code de production n'est autorisé avant cette date. Toute évolution du
périmètre P0 passe par le contrôle de changement `RP-10` et un arbitrage de
capacité validé par le PO.
