# Story Map et dépendances — Phase 8

| Élément | Valeur |
|---|---|
| Statut | **Phase 8 validée (PO, 2026-10-17)** ; Phase 11 validée (PO, 2026-10-18) — registre de dépendances verrouillé |
| Version | 0.2 |
| Date | 2026-10-17 |
| Portée | Carte des parcours, dépendances des 172 stories, chaînes critiques, contrôles de cohérence |
| Hors portée | Découpage du MVP et plan de release (Phase 9), estimation et backlog développeur (Phase 10) |
| Documents liés | [Stories](stories/README.md), [MVP et release](mvp-release-plan.md), [Epics](epics.md), [PRD](../requirements/prd.md), [Architecture](../architecture/architecture.md) |

> **Règle BMAD** : aucun code de production n’est écrit. Cette carte décrit
> l’ordre logique de réalisation et les prérequis, pas un planning de sprint.
>
> **Entrée validée** : Phase 7 validée par le Product Owner le 2026-10-17
> (**140 P0**, **32 P1/P2**). Les décisions de périmètre restent celles du PRD
> v1.4 et du Product Brief v0.7.

---

## 1. Méthode

La story map est construite sur un **backbone de parcours** ; chaque story est
positionnée sur une étape et dans une bande de priorité :

- **P0** : cœur du MVP, chaîne critique.
- **P1** : extension post-MVP immédiate.
- **P2** : extension ultérieure.

La **carte** montre ce que vit l’utilisateur. Le **registre de dépendances** montre
ce qui doit être livré avant chaque story. Une dépendance est un **prérequis de
réalisation**, pas un enchaînement d’écrans :

- une dépendance de **socle** (environnement, isolation, identité) bloque toute
  story qui écrit des données du tenant ;
- une dépendance **métier** impose une donnée ou une règle préalable ;
- une dépendance **de contrat** exige un endpoint ou un format stable ;
- une dépendance **externe** (fournisseur, spécimen, texte fiscal) reste un risque
  de calendrier et est signalée.

**Convention d’écriture** : `US-XX-01..08` désigne toutes les stories de la plage.
Le registre (§ 6) reste la référence story par story pour les phases 9 et 10.

---

## 2. Backbone et carte P0

| # | Étape du parcours | Valeur attendue | Stories P0 |
|---|---|---|---|
| 1 | **Socle et livraison** | Environnement reproductible, CI, staging, observabilité, secrets, sauvegarde | `EN-01-01..06` |
| 2 | **Expérience web commune** | Design system, coque, contexte tenant/année, composants, accessibilité | `US-19-01..05` |
| 3 | **Confiance et accès** | Comptes, session, rôles, portées, isolation, audit | `US-02-01..08` · `US-03-01..07` · `US-04-01..05` · `US-18-01..04` |
| 4 | **Plateforme SaaS** | Provisioning, cycle de vie, plans, abonnements, facturation éditeur, support tracé | `US-05-01..06` |
| 5 | **Établissement** | Identité, campus, années, niveaux, sections, classes, matières, offres, numérotation | `US-06-01..09` |
| 6 | **Élèves et familles** | Dossier élève, tuteurs, inscription, consultation, mobilité, correction | `US-07-01..06` |
| 7 | **Personnel** | Dossiers, contrats, titulariat, affectations, fin de collaboration, charge | `US-08-01..06` |
| 8 | **Emplois du temps** | Salles, créneaux, conflits, publication | `US-09-01..03` |
| 9 | **Vie scolaire** | Appel, validation, historique d’assiduité | `US-10-01..03` |
| 10 | **Évaluation** | Barèmes, évaluations, notes, verrouillage, résultats, statistiques | `US-11-01..06` |
| 11 | **Bulletins** | Modèle RDC-REF-V1, génération, classement, contrôle, publication, consultation, correction, synthèse annuelle | `US-12-01..08` |
| 12 | **Documents** | Téléversement, antivirus, consultation, URL signée | `US-15-01..04` |
| 13 | **Finances** | Frais/modes/caisses, factures, dépenses, encaissement, reçus, remises, soldes, remboursements, caisse, taux | `US-13-01..10` |
| 14 | **Paie** | Rubriques, cycle, calcul, approbation, paiement, fiches, correction | `US-14-01..07` |
| 15 | **Notifications** | Boîte in-app, événements métier, push et préférences | `US-16-01..03` |
| 16 | **Pilotage et rapports** | Tableaux de bord, rapports financiers, académiques, exports, personnel/paie | `US-17-01..05` |
| 17 | **Synchronisation** | File locale, présences, notes, conflits, reprise | `US-20-01..05` |
| 18 | **Android** | Socle, auth, navigation, présences/notes offline, bulletins, vie scolaire, FCM, finances en lecture | `US-21-01..09` |
| 19 | **iOS** | Même valeur, conventions natives SwiftUI/Keychain/APNs | `US-22-01..09` |
| 20 | **Durcissement et go-live** | Charge, sécurité, reprise, parité/accessibilité, alertes, recette pilote | `US-25-01..06` |

> La carte P0 contient **140 stories**. Les 23 stories mobiles P0 supposent un
> contrat API stable ; elles ne bloquent pas les parcours web.

---

## 3. Carte des extensions P1/P2

| Étape | P1 | P2 |
|---|---|---|
| Accès et conformité | `US-18-05` | — |
| Plateforme SaaS | `US-05-07` · `US-05-08` | — |
| Élèves | `US-07-07` | — |
| Emplois du temps | `US-09-04` · `US-09-05` | — |
| Vie scolaire | `US-10-04` · `US-10-05` | — |
| Évaluation | `US-11-07` | — |
| Bulletins | `US-12-09` | — |
| Finances | `US-13-11` · `US-13-12` · `US-13-14` | `US-13-13` |
| Paie | `US-14-08` · `US-14-09` | — |
| Notifications | `US-16-04` · `US-16-05` | — |
| Rapports | `US-17-06` | `US-17-07` |
| Android | `US-21-10` · `US-21-11` | — |
| iOS | `US-22-10` · `US-22-11` | — |
| Imports | `US-23-01..04` | — |
| Bibliothèque | — | `US-24-01..04` |

**Total** : 26 P1 + 6 P2 = **32 stories indexées**, hors chaîne critique du MVP.
Les P1 mobiles `US-21-10/11` et `US-22-10/11` restent intégralement en ligne.

---

## 4. Dépendances structurantes entre epics

```mermaid
flowchart TD
  E01["E-01 Socle"] --> E04["E-04 Isolation"]
  E01 --> E19["E-19 Web transverse"]
  E04 --> E02["E-02 Identité"]
  E02 --> E03["E-03 Permissions"]
  E04 --> E05["E-05 SaaS"]
  E03 --> E05
  E05 --> E06["E-06 Établissement"]
  E06 --> E07["E-07 Élèves"]
  E06 --> E08["E-08 Personnel"]
  E06 --> E09["E-09 Emplois du temps"]
  E07 --> E10["E-10 Vie scolaire"]
  E08 --> E10
  E09 --> E10
  E07 --> E11["E-11 Évaluation"]
  E08 --> E11
  E04 --> E15["E-15 Documents"]
  E15 --> E12["E-12 Bulletins"]
  E11 --> E12
  E06 --> E13["E-13 Finances"]
  E07 --> E13
  E08 --> E14["E-14 Paie"]
  E13 --> E14
  E10 --> E16["E-16 Notifications"]
  E11 --> E16
  E12 --> E16
  E13 --> E16
  E10 --> E17["E-17 Rapports"]
  E12 --> E17
  E13 --> E17
  E14 --> E17
  E02 --> E20["E-20 Offline"]
  E10 --> E20
  E11 --> E20
  E20 --> E21["E-21 Android"]
  E20 --> E22["E-22 iOS"]
  E12 --> E21
  E12 --> E22
  E15 --> E21
  E15 --> E22
  E15 --> E23["E-23 Imports"]
  E17 --> E21
  E17 --> E22
  E21 --> E25["E-25 Go-live"]
  E22 --> E25
  E17 --> E25
  E18["E-18 Audit"] -.-> E25
  E19 -.-> E21
  E19 -.-> E22
  E24["E-24 Bibliothèque"]
```

**Lecture** : le graphe est simplifié au niveau des epics. Deux exceptions de
séquencement sont portées par les stories :

- `US-05-05` (facturation éditeur) dépend de `US-13-04/05` : le moteur
  d’encaissement E-13 est réutilisé par E-05.
- `US-04-05` (garde-fous réseau) dépend de `US-02-02` : il se termine après la
  connexion, même si l’isolation de base (`US-04-01/02`) précède l’identité.

---

## 5. Chaînes critiques

### 5.1 Fondation → établissement exploitable

`EN-01-01` → `EN-01-02` → `EN-01-03` → `US-04-01` → `US-04-02` → `US-02-01`
→ `US-02-02` → `US-03-01` → `US-05-01` → `US-06-01` → `US-06-03` / `US-06-04`
→ `US-06-06`.

**Point de rupture** : aucune donnée de tenant ne doit être écrite avant
l’isolation (`US-04-01/02`) et le contexte serveur. C’est la première porte de
sortie du socle.

### 5.2 Élève → présence → pilotage

`US-06-06` → `US-07-01` → `US-07-02` → `US-08-02` → `US-08-04` → `US-09-02`
→ `US-09-03` → `US-10-01` → `US-10-02` → `US-10-03` → `US-17-01`.

### 5.3 Élève → note → bulletin publié

`US-07-02` → `US-08-04` → `US-11-01` → `US-11-02` → `US-11-03` → `US-11-04`
→ `US-11-05` → `US-12-01` → `US-12-02` → `US-12-03` → `US-12-04` →
`US-15-01` → `US-15-02` → `US-12-05` → `US-15-03` → `US-15-04` → `US-12-06`
→ `US-12-08`.

**Dépendances fortes** : coefficients et barèmes avant calcul ; verrouillage avant
résultat ; document PDF stocké et scanné avant publication ; classement
alphabétique avant génération ; aucun recalcul rétroactif d’un bulletin publié.

### 5.4 Finance

`US-06-06` → `US-07-02` → `US-13-01` → `US-13-10` → `US-13-02` → `US-13-04`
→ `US-13-05` → `US-13-07` → `US-13-09` → `US-17-02`.

**Points de rupture** : taux figé avant tout encaissement en devise différente ;
moyen et caisse actifs avant saisie ; reçu serveur avant clôture ; aucune
opération financière dans la file offline.

### 5.5 Paie

`US-08-02` → `US-14-01` → `US-14-02` → `US-14-03` → `US-14-04` → `US-14-05`
→ `US-14-06` → `US-14-07` → `US-17-05`.

**Blocage externe** : les règles de cotisations et de déclarations (Q28) doivent
être cadrées avant `US-14-03/05/09`. La paie reste toujours en ligne.

### 5.6 Mobile et offline

`US-02-05` → `US-10-02` / `US-11-04` → `US-20-01` → `US-20-02` / `US-20-03`
→ `US-20-04` → `US-20-05` → `US-21-01` / `US-22-01` → `US-21-02` / `US-22-02`
→ `US-21-03` / `US-22-03` → `US-21-04/05` / `US-22-04/05` →
`US-21-06..09` / `US-22-06..09`.

**Point de rupture** : la file offline n’est ouverte qu’aux présences et aux notes.
Les écrans financiers mobiles sont en lecture ou en ligne uniquement.

### 5.7 Mise en production

Tous les parcours P0 → `US-25-01` → `US-25-02` / `US-25-03` / `US-25-05`
→ `US-25-04` → `US-25-06`.

`US-25-06` (go-live) ne peut pas être planifié avant la performance, la sécurité,
la reprise et la recette pilote.

---

## 6. Registre de dépendances P0

> **Source de vérité** : ce registre précise les prérequis story par story. Les
> stories elles-mêmes décrivent le comportement ; en cas d’écart, le registre est
> corrigé avant la Phase 9.

#### E-01 — Socle d’ingénierie

| Story | Intention | Prio | Prérequis | Note |
|---|---|---|---|---|
| `EN-01-01` | Workspace et environnement local reproductible | P0 | — | — |
| `EN-01-02` | Pipeline CI de qualité | P0 | `EN-01-01` | — |
| `EN-01-03` | Déploiement staging et exécution des migrations | P0 | `EN-01-01`, `EN-01-02` | — |
| `EN-01-04` | Observabilité de base et health checks | P0 | `EN-01-03` | — |
| `EN-01-05` | Secrets externalisés et images sécurisées | P0 | `EN-01-02`, `EN-01-03` | — |
| `EN-01-06` | Sauvegarde et restauration initiales | P0 | `EN-01-03` | — |

#### E-19 — Expérience web transverse

| Story | Intention | Prio | Prérequis | Note |
|---|---|---|---|---|
| `US-19-01` | Appliquer les tokens du design system | P0 | `EN-01-01` | — |
| `US-19-02` | Coque web et navigation par rôle | P0 | `US-03-01`, `US-19-01` | — |
| `US-19-03` | Barre de contexte tenant, année et période | P0 | `US-02-04`, `US-06-03`, `US-19-02` | — |
| `US-19-04` | Composants de formulaire, tableau et états | P0 | `US-19-01` | — |
| `US-19-05` | Accessibilité et responsive de base | P0 | `US-19-02`, `US-19-03`, `US-19-04` | — |

#### E-02 — Identité et session

| Story | Intention | Prio | Prérequis | Note |
|---|---|---|---|---|
| `US-02-01` | Créer un compte et une appartenance au tenant | P0 | `EN-01-03`, `US-04-01`, `US-04-02` | — |
| `US-02-02` | Se connecter par e-mail et mot de passe | P0 | `US-02-01` | — |
| `US-02-03` | Vérifier l'e-mail et activer le compte | P0 | `US-02-02` | — |
| `US-02-04` | Choisir et basculer d'établissement | P0 | `US-02-02`, `US-02-05` | — |
| `US-02-05` | Rafraîchir, révoquer et détecter la réutilisation | P0 | `US-02-02` | — |
| `US-02-06` | Lister et révoquer ses appareils | P0 | `US-02-05` | — |
| `US-02-07` | Réinitialiser un mot de passe oublié | P0 | `EN-01-05`, `US-02-02` | — |
| `US-02-08` | Configurer et utiliser le MFA TOTP | P0 | `US-02-02` | — |

#### E-03 — Rôles et permissions

| Story | Intention | Prio | Prérequis | Note |
|---|---|---|---|---|
| `US-03-01` | Fournir le catalogue de permissions et les rôles système | P0 | `US-02-01` | — |
| `US-03-02` | Créer et modifier un rôle personnalisé | P0 | `US-03-01` | — |
| `US-03-03` | Limiter un rôle à une portée | P0 | `US-03-02` | — |
| `US-03-04` | Empêcher l'escalade de privilèges | P0 | `US-03-01`, `US-03-02`, `US-03-03` | — |
| `US-03-05` | Inviter, désactiver et archiver un utilisateur | P0 | `US-02-01`, `US-03-01` | — |
| `US-03-06` | Attribuer et retirer un rôle avec effet immédiat | P0 | `US-03-02`, `US-03-03`, `US-03-05` | — |
| `US-03-07` | Auditer et consulter les changements d'accès | P0 | `US-03-06`, `US-18-01` | — |

#### E-04 — Isolation multi-tenant

| Story | Intention | Prio | Prérequis | Note |
|---|---|---|---|---|
| `US-04-01` | Appliquer RLS et le contexte tenant | P0 | `EN-01-03` | — |
| `US-04-02` | Garantir les clés et références intra-tenant | P0 | `US-04-01` | — |
| `US-04-03` | Exécuter la suite de tests d'isolation croisée | P0 | `US-04-01`, `US-04-02` | — |
| `US-04-04` | Isoler les caches, stockages et jobs par tenant | P0 | `EN-01-05`, `US-04-01` | — |
| `US-04-05` | Appliquer les garde-fous réseau et sécurité | P0 | `US-02-02`, `US-04-01` | — |

#### E-18 — Audit append-only

| Story | Intention | Prio | Prérequis | Note |
|---|---|---|---|---|
| `US-18-01` | Enregistrer un audit append-only | P0 | `US-04-01` | — |
| `US-18-02` | Couvrir toutes les actions sensibles | P0 | `US-18-01` | Transverse : couverture complétée au fil des actions sensibles |
| `US-18-03` | Consulter, filtrer et exporter l'audit | P0 | `US-03-07`, `US-18-01`, `US-19-02` | — |
| `US-18-04` | Auditer l'accès aux données médicales et sensibles | P0 | `US-07-04`, `US-15-03`, `US-18-01` | — |

#### E-05 — Plateforme SaaS

| Story | Intention | Prio | Prérequis | Note |
|---|---|---|---|---|
| `US-05-01` | Provisionner un tenant et son administrateur initial | P0 | `US-02-01`, `US-03-01`, `US-04-01`, `US-04-02` | — |
| `US-05-02` | Suspendre, réactiver et archiver un tenant | P0 | `US-05-01`, `US-18-01` | — |
| `US-05-03` | Définir les plans et modules souscrits | P0 | `US-03-01`, `US-05-01` | — |
| `US-05-04` | Gérer les abonnements et leur échéance | P0 | `US-05-03` | — |
| `US-05-05` | Facturer et encaisser un tenant | P0 | `US-05-04`, `US-13-04`, `US-13-05` | Adossé au moteur de paiement E-13 |
| `US-05-06` | Accorder un accès support tracé | P0 | `US-03-06`, `US-05-01`, `US-18-01` | — |

#### E-06 — Établissement et structure académique

| Story | Intention | Prio | Prérequis | Note |
|---|---|---|---|---|
| `US-06-01` | Renseigner l'identité de l'établissement | P0 | `US-05-01` | — |
| `US-06-02` | Gérer les campus et annexes | P0 | `US-06-01` | — |
| `US-06-03` | Définir les années scolaires et les périodes | P0 | `US-06-01` | — |
| `US-06-04` | Structurer niveaux, cycles et grades | P0 | `US-06-01` | — |
| `US-06-05` | Créer les sections | P0 | `US-06-04` | — |
| `US-06-06` | Créer et gérer les classes | P0 | `US-06-02`, `US-06-03`, `US-06-04`, `US-06-05` | — |
| `US-06-07` | Définir les matières | P0 | `US-06-01` | — |
| `US-06-08` | Définir les offres de matières par grade | P0 | `US-06-04`, `US-06-07` | — |
| `US-06-09` | Paramétrer les numérotations | P0 | `US-06-03`, `US-06-06` | — |

#### E-07 — Élèves et tuteurs

| Story | Intention | Prio | Prérequis | Note |
|---|---|---|---|---|
| `US-07-01` | Créer un élève avec ses tuteurs | P0 | `US-06-01` | — |
| `US-07-02` | Inscrire un élève dans une classe | P0 | `US-06-03`, `US-06-06`, `US-07-01` | — |
| `US-07-03` | Gérer les tuteurs et leurs coordonnées | P0 | `US-07-01` | — |
| `US-07-04` | Rechercher et consulter le dossier élève | P0 | `US-03-06`, `US-07-01`, `US-07-02` | — |
| `US-07-05` | Changer de classe, transférer ou clôturer une inscription | P0 | `US-06-06`, `US-07-02` | — |
| `US-07-06` | Corriger et archiver un élève sans perte d'historique | P0 | `US-07-01`, `US-07-02`, `US-18-01` | — |

#### E-08 — Personnel et affectations

| Story | Intention | Prio | Prérequis | Note |
|---|---|---|---|---|
| `US-08-01` | Créer un membre du personnel | P0 | `US-06-01` | — |
| `US-08-02` | Établir et suivre un contrat | P0 | `US-08-01` | — |
| `US-08-03` | Affecter un titulaire à une classe | P0 | `US-06-03`, `US-06-06`, `US-08-02` | — |
| `US-08-04` | Affecter un enseignant à une matière et une classe | P0 | `US-06-03`, `US-06-06`, `US-06-08`, `US-08-02` | — |
| `US-08-05` | Suspendre ou terminer une collaboration | P0 | `US-08-02`, `US-08-04` | — |
| `US-08-06` | Consulter les affectations et la charge d'un enseignant | P0 | `US-08-03`, `US-08-04` | — |

#### E-09 — Emplois du temps

| Story | Intention | Prio | Prérequis | Note |
|---|---|---|---|---|
| `US-09-01` | Gérer les salles et leurs disponibilités | P0 | `US-06-02` | — |
| `US-09-02` | Créer l'emploi du temps d'une classe | P0 | `US-06-03`, `US-06-06`, `US-08-04`, `US-09-01` | — |
| `US-09-03` | Détecter les conflits et publier l'emploi du temps | P0 | `US-08-04`, `US-09-02` | — |

#### E-10 — Vie scolaire

| Story | Intention | Prio | Prérequis | Note |
|---|---|---|---|---|
| `US-10-01` | Faire l'appel d'une classe | P0 | `US-06-03`, `US-06-06`, `US-07-02`, `US-08-04` | — |
| `US-10-02` | Corriger et valider une feuille d'appel | P0 | `US-10-01` | — |
| `US-10-03` | Consulter l'historique d'assiduité | P0 | `US-10-01`, `US-10-02` | — |

#### E-11 — Évaluation

| Story | Intention | Prio | Prérequis | Note |
|---|---|---|---|---|
| `US-11-01` | Configurer les catégories et le barème d'évaluation | P0 | `US-06-03`, `US-06-06`, `US-06-08` | — |
| `US-11-02` | Créer une évaluation | P0 | `US-06-03`, `US-06-06`, `US-08-04`, `US-11-01` | — |
| `US-11-03` | Saisir et modifier les notes | P0 | `US-07-02`, `US-11-02` | — |
| `US-11-04` | Verrouiller et réviser les notes | P0 | `US-11-03` | — |
| `US-11-05` | Calculer les résultats par matière | P0 | `US-11-01`, `US-11-03`, `US-11-04` | — |
| `US-11-06` | Consulter les résultats et statistiques de classe | P0 | `US-07-02`, `US-11-05` | — |

#### E-12 — Bulletins

| Story | Intention | Prio | Prérequis | Note |
|---|---|---|---|---|
| `US-12-01` | Configurer le modèle de bulletin et ses règles | P0 | `US-06-03`, `US-11-01`, `US-11-05` | — |
| `US-12-02` | Générer les bulletins d'une période | P0 | `US-07-02`, `US-11-05`, `US-12-01` | — |
| `US-12-03` | Classer les élèves avec ex aequo alphabétique | P0 | `US-11-05`, `US-12-02` | — |
| `US-12-04` | Prévisualiser et contrôler les bulletins | P0 | `US-12-02`, `US-12-03` | — |
| `US-12-05` | Publier les bulletins | P0 | `US-12-04`, `US-15-01`, `US-15-02` | — |
| `US-12-06` | Consulter, télécharger et partager un bulletin | P0 | `US-12-05`, `US-15-03`, `US-15-04` | — |
| `US-12-07` | Corriger un bulletin publié par nouvelle version | P0 | `US-12-05`, `US-18-01` | — |
| `US-12-08` | Produire la synthèse annuelle pondérée et le rattrapage | P0 | `US-11-05`, `US-12-03`, `US-12-05` | — |

#### E-15 — Documents sécurisés

| Story | Intention | Prio | Prérequis | Note |
|---|---|---|---|---|
| `US-15-01` | Téléverser un document | P0 | `US-02-02`, `US-04-04` | — |
| `US-15-02` | Analyser et mettre en quarantaine les fichiers | P0 | `EN-01-05`, `US-15-01` | — |
| `US-15-03` | Consulter les documents autorisés | P0 | `US-03-06`, `US-15-02` | — |
| `US-15-04` | Télécharger via URL signée | P0 | `US-04-04`, `US-15-02`, `US-15-03` | — |

#### E-13 — Finances

| Story | Intention | Prio | Prérequis | Note |
|---|---|---|---|---|
| `US-13-01` | Configurer les frais, les modes de paiement et les caisses | P0 | `US-03-01`, `US-06-03`, `US-06-04`, `US-06-06` | — |
| `US-13-02` | Facturer les frais d'un élève | P0 | `US-06-09`, `US-07-02`, `US-13-01` | — |
| `US-13-03` | Enregistrer les dépenses de l'école | P0 | `US-03-01`, `US-06-03`, `US-13-10` | — |
| `US-13-04` | Encaisser un paiement au guichet | P0 | `US-06-09`, `US-13-01`, `US-13-02`, `US-13-10` | — |
| `US-13-05` | Émettre et imprimer un reçu | P0 | `US-06-09`, `US-13-04`, `US-15-01`, `US-15-02`, `US-15-04` | — |
| `US-13-06` | Appliquer remises, exonérations et échéanciers | P0 | `US-13-01`, `US-13-02` | — |
| `US-13-07` | Suivre les soldes et les échéances | P0 | `US-13-02`, `US-13-04`, `US-13-06` | — |
| `US-13-08` | Rembourser ou annuler un paiement | P0 | `US-03-04`, `US-13-04`, `US-13-05` | — |
| `US-13-09` | Clôturer la caisse journalière | P0 | `US-13-01`, `US-13-04` | — |
| `US-13-10` | Saisir, valider et figer le taux USD/CDF | P0 | `US-03-01`, `US-06-01` | — |

#### E-14 — Paie

| Story | Intention | Prio | Prérequis | Note |
|---|---|---|---|---|
| `US-14-01` | Configurer les rubriques de paie | P0 | `US-06-01`, `US-08-02` | — |
| `US-14-02` | Préparer un cycle de paie | P0 | `US-06-03`, `US-08-02`, `US-14-01` | — |
| `US-14-03` | Calculer les salaires | P0 | `US-13-10`, `US-14-02` | — |
| `US-14-04` | Valider et approuver la paie | P0 | `US-03-04`, `US-14-03` | — |
| `US-14-05` | Enregistrer le paiement des salaires | P0 | `US-13-10`, `US-14-04` | Règles bancaires et pièces de paiement (Q28) |
| `US-14-06` | Générer et consulter les fiches de paie | P0 | `US-14-04`, `US-15-01`, `US-15-02`, `US-15-04` | — |
| `US-14-07` | Annuler et corriger un cycle clos | P0 | `US-14-04`, `US-18-01` | — |

#### E-16 — Notifications

| Story | Intention | Prio | Prérequis | Note |
|---|---|---|---|---|
| `US-16-01` | Consulter sa boîte de notifications | P0 | `US-02-02`, `US-19-02` | — |
| `US-16-02` | Envoyer les notifications des événements métier | P0 | `US-16-01` | Événements émis par E-10, E-11, E-12 et E-13 |
| `US-16-03` | Envoyer des push et gérer les préférences | P0 | `US-02-06`, `US-16-01` | — |

#### E-17 — Pilotage et rapports

| Story | Intention | Prio | Prérequis | Note |
|---|---|---|---|---|
| `US-17-01` | Tableau de bord de la direction | P0 | `US-06-03`, `US-08-06`, `US-10-03`, `US-11-06`, `US-13-07` | — |
| `US-17-02` | Produire les rapports financiers | P0 | `US-13-07`, `US-13-09` | — |
| `US-17-03` | Produire les rapports académiques et d'assiduité | P0 | `US-10-03`, `US-11-06`, `US-12-05` | — |
| `US-17-04` | Exporter en PDF et CSV de façon sécurisée | P0 | `US-03-06`, `US-15-01`, `US-15-02`, `US-15-03`, `US-15-04` | — |
| `US-17-05` | Produire les rapports de personnel et de paie | P0 | `US-08-06`, `US-14-06` | — |

#### E-20 — Synchronisation offline

| Story | Intention | Prio | Prérequis | Note |
|---|---|---|---|---|
| `US-20-01` | Persister une file de mutations locale | P0 | `US-02-05`, `US-10-02`, `US-11-04` | File limitée aux présences et notes ; jamais finance/paie |
| `US-20-02` | Synchroniser les présences | P0 | `US-10-01`, `US-10-02`, `US-20-01` | — |
| `US-20-03` | Synchroniser les notes | P0 | `US-11-03`, `US-11-04`, `US-20-01` | — |
| `US-20-04` | Résoudre les conflits de synchronisation | P0 | `US-20-01`, `US-20-02`, `US-20-03` | — |
| `US-20-05` | Reprendre les synchronisations interrompues | P0 | `US-20-01`, `US-20-04` | — |

#### E-21 — Application Android

| Story | Intention | Prio | Prérequis | Note |
|---|---|---|---|---|
| `US-21-01` | Construire le socle Android natif | P0 | `EN-01-02` | — |
| `US-21-02` | Connecter l'utilisateur en sécurité | P0 | `US-02-02`, `US-02-05`, `US-02-08`, `US-21-01` | — |
| `US-21-03` | Naviguer par rôle et par tenant | P0 | `US-03-06`, `US-05-03`, `US-21-01`, `US-21-02` | — |
| `US-21-04` | Saisir les présences hors ligne | P0 | `US-10-01`, `US-20-01`, `US-21-01`, `US-21-03` | — |
| `US-21-05` | Saisir les notes hors ligne | P0 | `US-11-03`, `US-20-03`, `US-21-01`, `US-21-03` | — |
| `US-21-06` | Consulter bulletins et situation familiale | P0 | `US-12-06`, `US-13-07`, `US-21-03` | — |
| `US-21-07` | Recevoir les notifications FCM | P0 | `US-16-03`, `US-21-02` | — |
| `US-21-08` | Consulter factures, reçus et soldes | P0 | `US-13-05`, `US-13-07`, `US-15-04`, `US-21-03` | — |
| `US-21-09` | Consulter la vie scolaire de l'enfant | P0 | `US-09-03`, `US-10-03`, `US-15-04`, `US-21-03` | — |

#### E-22 — Application iOS

| Story | Intention | Prio | Prérequis | Note |
|---|---|---|---|---|
| `US-22-01` | Construire le socle iOS natif | P0 | `EN-01-02` | — |
| `US-22-02` | Connecter l'utilisateur avec Keychain et biométrie | P0 | `US-02-02`, `US-02-05`, `US-02-08`, `US-22-01` | — |
| `US-22-03` | Naviguer par rôle et par tenant | P0 | `US-03-06`, `US-05-03`, `US-22-01`, `US-22-02` | — |
| `US-22-04` | Saisir les présences hors ligne | P0 | `US-10-01`, `US-20-01`, `US-22-01`, `US-22-03` | — |
| `US-22-05` | Saisir les notes hors ligne | P0 | `US-11-03`, `US-20-03`, `US-22-01`, `US-22-03` | — |
| `US-22-06` | Consulter bulletins et situation familiale | P0 | `US-12-06`, `US-13-07`, `US-22-03` | — |
| `US-22-07` | Recevoir les notifications APNs | P0 | `US-16-03`, `US-22-02` | — |
| `US-22-08` | Consulter factures, reçus et soldes | P0 | `US-13-05`, `US-13-07`, `US-15-04`, `US-22-03` | — |
| `US-22-09` | Consulter la vie scolaire de l'enfant | P0 | `US-09-03`, `US-10-03`, `US-15-04`, `US-22-03` | — |

#### E-25 — Durcissement et go-live

| Story | Intention | Prio | Prérequis | Note |
|---|---|---|---|---|
| `US-25-01` | Prouver la performance sous charge | P0 | `EN-01-03`, `US-02-02`, `US-04-03`, `US-10-01`, `US-11-03`, `US-12-02`, `US-13-04`, `US-14-03`, `US-21-01`, `US-22-01` | Ensemble des parcours P0 ; ancrages listés |
| `US-25-02` | Durcir la sécurité avant production | P0 | `EN-01-05`, `US-04-03`, `US-04-05`, `US-18-02`, `US-25-01` | — |
| `US-25-03` | Valider sauvegarde, restauration et reprise | P0 | `EN-01-06`, `US-25-01` | — |
| `US-25-04` | Vérifier parité fonctionnelle et accessibilité | P0 | `US-19-05`, `US-21-01`, `US-21-06`, `US-22-01`, `US-22-06` | — |
| `US-25-05` | Exploiter la production avec alertes | P0 | `EN-01-04`, `US-25-01` | — |
| `US-25-06` | Conduire la recette et le go-live | P0 | `US-25-01`, `US-25-02`, `US-25-03`, `US-25-04`, `US-25-05` | — |

---

## 7. Registre des extensions P1/P2

#### E-18 — Audit append-only

| Story | Intention | Prio | Prérequis | Note |
|---|---|---|---|---|
| `US-18-05` | Consentements et demandes d'accès/correction — P1 | P1 | `US-03-04`, `US-18-01` | Textes juridiques et validation des permissions |

#### E-05 — Plateforme SaaS

| Story | Intention | Prio | Prérequis | Note |
|---|---|---|---|---|
| `US-05-07` | Inscriptions en libre-service — P1 | P1 | `US-05-01`, `US-05-04` | — |
| `US-05-08` | Tableau de bord de la plateforme — P1 | P1 | `US-05-04`, `US-17-01` | — |

#### E-07 — Élèves et tuteurs

| Story | Intention | Prio | Prérequis | Note |
|---|---|---|---|---|
| `US-07-07` | Importer les élèves et tuteurs — P1 | P1 | `US-07-01`, `US-07-02`, `US-23-01` | — |

#### E-09 — Emplois du temps

| Story | Intention | Prio | Prérequis | Note |
|---|---|---|---|---|
| `US-09-04` | Gérer les substitutions — P1 | P1 | `US-08-04`, `US-09-03` | — |
| `US-09-05` | Exporter et imprimer l'emploi du temps — P1 | P1 | `US-09-03` | — |

#### E-10 — Vie scolaire

| Story | Intention | Prio | Prérequis | Note |
|---|---|---|---|---|
| `US-10-04` | Justifier et traiter une absence — P1 | P1 | `US-10-02` | — |
| `US-10-05` | Produire les rapports d'assiduité — P1 | P1 | `US-10-03`, `US-17-03` | — |

#### E-11 — Évaluation

| Story | Intention | Prio | Prérequis | Note |
|---|---|---|---|---|
| `US-11-07` | Importer des notes — P1 | P1 | `US-11-03`, `US-23-01` | — |

#### E-12 — Bulletins

| Story | Intention | Prio | Prérequis | Note |
|---|---|---|---|---|
| `US-12-09` | Faire évoluer le format officiel — P1 | P1 | `US-12-01` | Spécimen officiel ou décision de nouvelle version |

#### E-13 — Finances

| Story | Intention | Prio | Prérequis | Note |
|---|---|---|---|---|
| `US-13-11` | Relancer les impayés — P1 | P1 | `US-13-07`, `US-16-02` | — |
| `US-13-12` | Exporter la comptabilité — P1 | P1 | `US-13-02`, `US-13-04`, `US-13-05`, `US-17-04` | — |
| `US-13-13` | Gérer plusieurs centres de coût — P2 | P2 | `US-13-01`, `US-13-03` | — |
| `US-13-14` | Payer une facture en ligne via un fournisseur — P1 | P1 | `US-13-04`, `US-13-05` | Fournisseur de paiement et FR-API-008 (post-MVP) |

#### E-14 — Paie

| Story | Intention | Prio | Prérequis | Note |
|---|---|---|---|---|
| `US-14-08` | Exporter la paie vers la comptabilité — P1 | P1 | `US-14-06`, `US-17-04` | — |
| `US-14-09` | Déclarations sociales et fiscales — P1 | P1 | `US-14-06` | Cadrage social et fiscal RDC (Q28) |

#### E-16 — Notifications

| Story | Intention | Prio | Prérequis | Note |
|---|---|---|---|---|
| `US-16-04` | Envoyer des SMS — P1 | P1 | `US-16-03` | Fournisseur SMS et budget |
| `US-16-05` | Campagnes et segmentation — P1 | P1 | `US-16-03`, `US-18-05` | — |

#### E-17 — Pilotage et rapports

| Story | Intention | Prio | Prérequis | Note |
|---|---|---|---|---|
| `US-17-06` | Tableau de bord personnel et familial — P1 | P1 | `US-10-03`, `US-12-06`, `US-13-07` | — |
| `US-17-07` | Rapports personnalisés — P2 | P2 | `US-17-01`, `US-17-02`, `US-17-03`, `US-17-05` | — |

#### E-21 — Application Android

| Story | Intention | Prio | Prérequis | Note |
|---|---|---|---|---|
| `US-21-10` | Encaisser en ligne au guichet (P1) | P1 | `US-13-04`, `US-13-05`, `US-20-01`, `US-21-02`, `US-21-03` | En ligne uniquement, jamais offline |
| `US-21-11` | Piloter la direction depuis mobile (P1) | P1 | `US-03-06`, `US-17-01`, `US-21-02`, `US-21-03` | — |

#### E-22 — Application iOS

| Story | Intention | Prio | Prérequis | Note |
|---|---|---|---|---|
| `US-22-10` | Encaisser en ligne au guichet (P1) | P1 | `US-13-04`, `US-13-05`, `US-20-01`, `US-22-02`, `US-22-03` | En ligne uniquement, jamais offline |
| `US-22-11` | Piloter la direction depuis mobile (P1) | P1 | `US-03-06`, `US-17-01`, `US-22-02`, `US-22-03` | — |

#### E-23 — Imports

| Story | Intention | Prio | Prérequis | Note |
|---|---|---|---|---|
| `US-23-01` | Fournir un cadre d'import sécurisé | P1 | `US-15-01`, `US-15-02`, `US-15-03`, `US-15-04` | — |
| `US-23-02` | Importer la structure académique | P1 | `US-06-04`, `US-06-05`, `US-06-06`, `US-06-07`, `US-06-08`, `US-23-01` | — |
| `US-23-03` | Importer le personnel et les affectations | P1 | `US-08-02`, `US-23-01` | — |
| `US-23-04` | Importer des notes historiques | P1 | `US-11-03`, `US-23-01` | — |

#### E-24 — Bibliothèque

| Story | Intention | Prio | Prérequis | Note |
|---|---|---|---|---|
| `US-24-01` | Cataloguer les ouvrages | P2 | `US-06-01` | — |
| `US-24-02` | Gérer les prêts et retours | P2 | `US-07-01`, `US-08-01`, `US-24-01` | — |
| `US-24-03` | Réservations et rappels | P2 | `US-16-02`, `US-24-02` | — |
| `US-24-04` | Inventaire et rapports de bibliothèque | P2 | `US-17-04`, `US-24-02` | — |

---

## 8. Lecture pour le séquencement (Phase 9)

### 8.1 Voies parallèles après le socle

| Voie | Point de départ | Peut avancer en parallèle de |
|---|---|---|
| A — Structure et élèves | `US-05-01` → `US-06-*` → `US-07-*` | B, C, D |
| B — Identité et permissions | `US-02-*` → `US-03-*` → `US-18-*` | A, C |
| C — Plateforme SaaS | `US-05-01..06` | A, B, D |
| D — Expérience web | `US-19-*` | A, B, C |
| E — Évaluation et bulletins | après `US-07/08/11` | F, G |
| F — Finances et paie | après `US-06/07/08` et `US-13-10` | E, G |
| G — Mobile | après API stable, `US-10/11` et `US-20-01` | E, F, H |
| H — Notifications et rapports | après `US-10/11/12/13` | E, F, G |
| I — Durcissement | après les parcours P0 | — |

### 8.2 Points de convergence

1. **`US-04-01` / `US-04-02`** : porte d’entrée de toute donnée tenant.
2. **`US-05-01`** : premier tenant provisionné, débloque toute la configuration.
3. **`US-06-06`** : classe opérationnelle, débloque élèves, personnel, EDT, notes et frais.
4. **`US-07-02`** : inscription active, débloque présences, notes, factures, bulletins.
5. **`US-11-05`** : résultats calculés, débloque bulletins et rapports académiques.
6. **`US-12-05`** : bulletin publié, débloque consultation parent, mobile et synthèse annuelle.
7. **`US-13-04`** : encaissement, débloque reçus, soldes, caisse et facturation SaaS.
8. **`US-20-01`** : file offline, débloque les synchronisations mobiles.
9. **`US-25-01`** : début de la fermeture de release ; aucun go-live avant.

### 8.3 Risques de dépendance

| Risque | Impact | Réponse |
|---|---|---|
| Q28 (règles de paie) | Bloque calcul, paiement et déclarations | Cadrer avant `US-14-03` ; le reste de la paie peut être préparé |
| Fournisseur de paiement | Bloque `US-13-14` uniquement | Maintenir l’encaissement manuel en ligne au MVP |
| Spécimen officiel de bulletin | Bloque `US-12-09` | `RDC-REF-V1` versionné ; aucune réécriture des bulletins publiés |
| Conformité hébergement (Q29) | Bloque la production, pas le développement | Avis juridique avant `US-25-06` ; repli `af-south-1` prévu |
| Antivirus indisponible | Bloque `US-15-02` et la publication de PDF | Prévoir un fournisseur et un mode de quarantaine dès le socle |
| Appareils iOS 16 / Android 26 absents de la recette | Bloque `US-25-04` | Constituer le parc de test avant la vague mobile |

---

## 9. Contrôles de cohérence

| Contrôle | Résultat |
|---|---|
| Stories cartographiées | **172 / 172** |
| P0 / P1 / P2 | **140 / 26 / 6** |
| Stories orphelines | **0** |
| Dépendances inconnues | **0** |
| Cycles de dépendance | **0** |
| Story P0 dépendant d’une P1/P2 | **0** |
| Chemins depuis `EN-01-01` vers chaque P0 | **140 / 140** |
| Stories financières hors ligne | **0** |
| Stories métier P0 sans chaîne vers `US-04-01/02` | **0** (hors `EN-01-*`, `US-19-01/04`, `US-21-01`, `US-22-01`, sans données tenant) |

**Réserve** : les stories `L` seront découpées avant sprint. Le découpage ajoutera
des dépendances internes mais ne pourra pas retirer les prérequis du registre.

---

## 10. Validation

**Phase 8 validée par le Product Owner le 2026-10-17.**

Le Product Owner a validé :

1. le **backbone** et la position des stories ;
2. l’ordre des **chaînes critiques** ;
3. les **dépendances externes** (Q28, fournisseur de paiement, spécimen, Q29) ;
4. le principe selon lequel les P1/P2 ne bloquent jamais le MVP.

Les **Phases 9 à 11** sont validées : le plan de release, le backlog développeur
et le procès-verbal de validation sont disponibles respectivement dans
[`mvp-release-plan.md`](mvp-release-plan.md),
[`developer-backlog.md`](developer-backlog.md) et
[`validation-phase-11.md`](validation-phase-11.md). Le registre de dépendances
ci-dessus fait foi pour l'ordre de réalisation. Aucun code de production n'est
autorisé avant le démarrage de la Phase 12, le 2026-11-09.
