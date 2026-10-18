# UX/UI — Phase 5

| Élément | Valeur |
|---|---|
| Statut | **Validée (Phase 11, PO, 2026-10-18)** — périmètre MVP verrouillé ; voir [validation Phase 11](../planning/validation-phase-11.md) |
| Version | 0.2 — Versions mobiles actées et parité utile |
| Date | 2026-10-17 |
| Portée | Parcours, architecture de l'information, écrans, wireframes, design system, états, accessibilité, UX native |
| Hors portée | Code de production, maquettes haute fidélité finales, tests utilisateurs réels (planifiés ci-dessous) |
| Documents liés | [Architecture](../architecture/architecture.md), [PRD](../requirements/prd.md), [Modèle de domaine](../model/domain-model.md), [Format de bulletin](../ux/report-card-design-proposal.md) |

> **Règle BMAD** : aucun code de production n'est écrit. Les wireframes et
> spécifications ci-dessous sont conceptuels. Le format `RDC-REF-V1` fait l'objet
> d'un document dédié et reste la référence pour les bulletins.

---

## 1. Objectifs UX

1. **Rendre le quotidien plus rapide que le papier** : présences, notes, encaissements
   et bulletins doivent demander moins d'efforts qu'aujourd'hui.
2. **Fonctionner dans le contexte réel** : réseau variable, appareils modestes,
   utilisation partagée, imprimantes, coupures d'électricité.
3. **Inspirer confiance** : montants, notes et décisions sont lisibles, traçables et
   jamais ambigus.
4. **Protéger les personnes** : données médicales, financières et familiales
   strictement cloisonnées, avec des parcours de consentement clairs.
5. **Être utilisable par tous** : français simple, accessibilité WCAG 2.1 AA,
   navigation au clavier et lecteurs d'écran, cibles tactiles confortables.
6. **Rester cohérent** entre web, Android et iOS sans imposer la même interface aux
   trois plateformes.

---

## 2. Principes UX

| ID | Principe | Traduction concrète |
|---|---|---|
| UX-01 | **Une action principale par écran** | Un bouton primaire évident ; les actions secondaires sont discrètes |
| UX-02 | **Le contexte est toujours visible** | Tenant, année scolaire, classe, période et rôle affichés en permanence |
| UX-03 | **Le hors-ligne est un état normal** | Bandeau explicite, saisies conservées, synchronisation visible |
| UX-04 | **Jamais de couleur seule** | Statuts avec icône + libellé ; graphiques avec valeurs et alternatives textuelles |
| UX-05 | **Les montants ne mentent jamais** | Devise, taux appliqué, date et équivalent toujours lisibles |
| UX-06 | **Saisie rapide pour les enseignants** | Présences en moins de deux minutes, notes au clavier, cibles larges |
| UX-07 | **Le serveur décide, l'interface explique** | Les refus de permission/conflit sont expliqués sans exposer de données |
| UX-08 | **Français clair et respectueux** | Vouvoiement, phrases courtes, vocabulaire du glossaire, pas de jargon technique |
| UX-09 | **Erreur actionnable** | Que s'est-il passé, pourquoi, que faire, avec un chemin de sortie |
| UX-10 | **Confiance financière** | Confirmation explicite, reçu immédiat, aucune double soumission |
| UX-11 | **Confidentialité par défaut** | Masquage des données sensibles, écran de confidentialité, support visible |
| UX-12 | **Cohérence sans uniformité** | Mêmes concepts et libellés ; composants natifs sur mobile |
| UX-13 | **Pas de surcharge** | Divulgation progressive, tableaux compacts, filtres mémorisés |
| UX-14 | **Feedback immédiat, prudence sur l'optimisme** | Optimisme uniquement pour les actions réversibles ; finance et publication attendent le serveur |
| UX-15 | **Testé avec les vrais utilisateurs** | Enseignants, comptables, parents et directions participent aux tests |

---

## 3. Contextes d'usage et contraintes

| Contrainte | Conséquence UX |
|---|---|
| Connectivité variable, coupures | Offline explicite pour présences et notes ; messages de synchronisation ; pas de perte de saisie |
| Appareils Android modestes | Interfaces légères, images compressées, pas d'animations coûteuses, cibles tactiles généreuses |
| Appareils partagés dans certaines écoles | Verrouillage rapide, déconnexion visible, écran de confidentialité, biométrie optionnelle |
| Parents parfois sans e-mail | Parcours d'activation accompagné par l'école ; numéro de téléphone comme contact, pas comme identifiant |
| Paiements souvent en espèces | Saisie manuelle rapide, reçu imprimable, double contrôle, taux USD/CDF visible |
| Impression des bulletins | Aperçu A4 fidèle, signatures, QR, noir et blanc, pagination |
| Français uniquement | Tous les contenus, messages et formats sont en français |
| Noms et prénoms RDC | Ordre « Nom, post-nom, prénom » dans les formulaires et documents, conformément au format de bulletin |
| Administration sur ordinateur | Écrans denses, tableaux, raccourcis clavier, exports |
| Terrain sur mobile | Navigation basse, saisie en une main, fonctionnement hors ligne |
| Données sensibles | Masquage par défaut, permissions dédiées, audit des accès, pas de contenu dans les notifications push |

---

## 4. Personas et besoins UX

| Persona | Objectif principal | Écrans clés | Contrainte UX majeure |
|---|---|---|---|
| Promoteur | Piloter la rentabilité et la qualité | Tableau de bord direction, finances, rapports | Peu de temps, vision consolidée |
| Préfet / Directeur des études | Organiser l'année et valider les résultats | Structure, emploi du temps, notes, bulletins | Complexité académique, périodes |
| Directeur (fondamental) | Administrer l'école et les classes | Classes, élèves, titulaires, présences | Polyvalence, mobile + web |
| Comptable | Encaisser juste et payer juste | Factures, paiements, dépenses, taux, paie | Zéro doublon, traçabilité |
| Enseignant titulaire | Tenir sa classe au quotidien | Ma journée, présences, notes | Rapidité, offline |
| Enseignant secondaire | Saisir par matière et période | Classes, évaluations, notes | Plusieurs classes, conflits |
| Parent | Suivre son enfant | Accueil, notes, absences, bulletins, frais | Un ou plusieurs enfants, peu de données mobiles |
| Élève | Consulter ses informations publiées | Emploi du temps, notes, documents | Accès restreint, supervision |
| Surveillant | Suivre absences et retards | Présences, justificatifs | Saisie terrain rapide |
| Bibliothécaire (P2) | Gérer les prêts | Catalogue, prêts | Hors MVP |
| Personnel / rôle personnalisé | Accéder à un périmètre précis | Navigation filtrée | Aucun accès implicite |
| SUPER_ADMIN / SUPER_COMPTABLE | Exploiter la plateforme | Back-office SaaS | Séparation stricte du métier tenant |

---

## 5. Architecture de l'information

### 5.1 Coque web

```text
┌──────────────────────────────────────────────────────────────────────────────┐
│ [Logo]  École Lumière ▾    Année 2026–2027 ▾    Rechercher…   [Synchro] [🔔] [Compte] │
├───────────────┬──────────────────────────────────────────────────────────────┤
│ Vue d'ensemble│  Fil d'Ariane / Contexte : Secondaire › 1re Électronique A   │
│ Élèves        │                                                              │
│ Scolarité     │  Contenu de l'écran                                          │
│ Enseignement  │                                                              │
│ Finances      │                                                              │
│ Personnel     │                                                              │
│ Rapports      │                                                              │
│ Documents     │                                                              │
│ Administration│                                                              │
│ Aide          │                                                              │
└───────────────┴──────────────────────────────────────────────────────────────┘
```

- Sections visibles uniquement selon permissions et modules souscrits.
- Barre de contexte persistante : tenant, année, classe/période lorsque pertinent.
- Recherche globale limitée au tenant et aux portées autorisées.
- Indicateur de synchronisation réservé aux écrans concernés ; en web, il devient
  « Dernière mise à jour » et un état hors ligne si nécessaire.
- Bandeau de support access en haut, rouge/ambre, impossible à ignorer.

### 5.2 Navigation par rôle — web

| Rôle | Sections principales |
|---|---|
| Direction / Promoteur | Vue d'ensemble, Élèves, Scolarité, Enseignement, Finances, Personnel, Rapports, Documents, Administration |
| Préfet / Directeur des études | Vue d'ensemble, Scolarité, Enseignement, Rapports, Documents |
| Comptable | Vue d'ensemble, Finances, Personnel › Paie, Rapports, Documents |
| Enseignant | Ma journée, Mes classes, Présences, Notes, Emploi du temps, Documents |
| Parent | Accueil, Mes enfants, Notes, Bulletins, Absences, Emploi du temps, Frais, Documents |
| Surveillant | Présences, Justificatifs, Rapports |
| SUPER_ADMIN | Demandes, Établissements, Plans, Abonnements, Facturation SaaS, Statistiques, Support, Audit |

### 5.3 Navigation mobile

Maximum cinq onglets, adaptés au rôle.

| Rôle | Onglets |
|---|---|
| Enseignant | Accueil · Classes · Présences · Notes · Plus |
| Parent | Accueil · Enfants · Paiements · Notifications · Profil |
| Élève (P1) | Accueil · Emploi du temps · Notes · Documents · Profil |
| Surveillant | Accueil · Présences · Justificatifs · Rapports · Profil |
| Direction (consultation) | Accueil · Élèves · Finances · Rapports · Plus |

- « Plus » regroupe profil, synchronisation, aide, déconnexion, changement de tenant.
- Changement d'enfant : sélecteur en tête de l'accueil parent, jamais un onglet
  différent par enfant.
- Le retour Android respecte la pile native ; iOS utilise les gestes et boutons de
  navigation standards.

### 5.4 Changement de tenant

- Accessible depuis le menu du compte.
- Écran de sélection avec nom de l'établissement, rôle et dernière année consultée.
- Bandeau de confirmation après bascule ; cache local purgé et rechargé.
- Aucun écran ne mélange deux tenants, même pendant le chargement.

---

## 6. Parcours clés

### 6.1 Onboarding d'un établissement

```mermaid
flowchart TD
  A[Demande publique] --> B[Accusé de réception]
  B --> C[Back-office SUPER_ADMIN]
  C -->|Refus motivé| D[E-mail de refus]
  C -->|Acceptation| E[Tenant pending]
  E --> F[Création du compte administrateur]
  F --> G[Choix du plan et facturation]
  G --> H[Activation]
  H --> I[Assistant de configuration]
  I --> J[Identité, année, structure]
  J --> K[Classes et cours]
  K --> L[Élèves, parents, personnel]
  L --> M[Frais et emploi du temps]
  M --> N[Première période ouverte]
```

**Assistant de configuration** : checklist persistante avec progression, possibilité
d'interrompre et reprendre, import facultatif, validation à chaque étape. L'école ne
peut pas ouvrir une période de saisie tant que les prérequis minimaux ne sont pas
remplis.

### 6.2 Journée d'un enseignant, avec ou sans réseau

```mermaid
flowchart LR
  A[Connexion] --> B[Ma journée]
  B --> C[Séance du jour]
  C --> D{Réseau ?}
  D -->|Oui| E[Prise de présences]
  D -->|Non| F[Bandeau hors ligne + présences locales]
  E --> G[Saisie des notes si période ouverte]
  F --> G
  G --> H[File de synchronisation]
  H --> I{Conflit ?}
  I -->|Non| J[Sync réussie]
  I -->|Oui| K[Écran de conflit avec valeur serveur]
  K --> L[Résolution par rôle autorisé]
```

### 6.3 Encaissement d'un paiement

```mermaid
flowchart TD
  A[Rechercher élève] --> B[Factures et soldes]
  B --> C[Sélectionner facture(s)]
  C --> D[Saisir montant et devise]
  D --> E[Taux validé affiché]
  E --> F[Contrôle du solde et de l'affectation]
  F --> G[Confirmer avec récapitulatif]
  G --> H[Enregistrement idempotent]
  H --> I[Reçu PDF + impression]
  I --> J[Audit et notification]
```

### 6.4 Génération et publication des bulletins

```mermaid
flowchart TD
  A[Choisir classe et période] --> B[Contrôler notes manquantes]
  B --> C[Générer les brouillons]
  C --> D[Prévisualiser RDC-REF-V1]
  D --> E{Corrections ?}
  E -->|Oui| F[Corriger notes/paramètres]
  F --> C
  E -->|Non| G[Publier]
  G --> H[Snapshot + PDF + audit]
  H --> I[Notification parents/élèves]
  I --> J[Consultation et impression]
```

### 6.5 Cycle de paie

```mermaid
flowchart LR
  A[Créer le cycle] --> B[Vérifier employés et contrats]
  B --> C[Calculer]
  C --> D[Vérification]
  D --> E[Approbation avec step-up]
  E --> F[Paiement unique]
  F --> G[Bulletins PDF et clôture]
```

- Un utilisateur ne peut ni créer et approuver seul, ni approuver son propre cycle.
- Le bouton d'approbation est distinct du bouton de calcul ; l'interface explique la
  séparation des tâches.

### 6.6 Activation d'un parent

```mermaid
flowchart TD
  A[Invitation envoyée par l'école] --> B[Création du mot de passe]
  B --> C[Vérification e-mail]
  C --> D[Liaison enfant proposée]
  D --> E[Validation par l'école]
  E --> F[Accès aux données de l'enfant]
  F --> G[Choix des notifications]
```

- Si le parent n'a pas d'e-mail, parcours assisté par l'école, avec vérification
  d'identité et journal d'audit.
- Aucun accès aux données d'un enfant avant validation du lien.

---

## 7. Inventaire des écrans

Légende : **W** web, **A** Android, **I** iOS ; priorité alignée sur le PRD.

### 7.1 Plateforme et authentification

| ID | Écran | Rôles | Plateformes | Prio |
|---|---|---|---|---|
| UX-PLT-01 | Demande d'inscription d'un établissement | Public | W | P0 |
| UX-PLT-02 | Confirmation et suivi de demande | Public | W | P0 |
| UX-PLT-03 | Back-office des demandes | SUPER_ADMIN | W | P0 |
| UX-PLT-04 | Fiche établissement et cycle de vie | SUPER_ADMIN | W | P0 |
| UX-PLT-05 | Plans, abonnements et modules | SUPER_ADMIN | W | P0 |
| UX-PLT-06 | Facturation SaaS (USD/CDF) | SUPER_COMPTABLE | W | P0 |
| UX-PLT-07 | Statistiques plateforme | SUPER_ADMIN | W | P1 |
| UX-PLT-08 | Accès support avec motif et durée | SUPER_ADMIN | W | P1 |
| UX-AUTH-01 | Connexion e-mail/mot de passe | Tous | W, A, I | P0 |
| UX-AUTH-02 | Choix du tenant | Multi-tenant | W, A, I | P0 |
| UX-AUTH-03 | Configuration MFA TOTP | Rôles sensibles | W, A, I | P0 |
| UX-AUTH-04 | Vérification MFA | Rôles sensibles | W, A, I | P0 |
| UX-AUTH-05 | Mot de passe oublié / réinitialisation | Tous | W, A, I | P0 |
| UX-AUTH-06 | Vérification d'e-mail | Tous | W, A, I | P0 |
| UX-AUTH-07 | Activation d'invitation | Nouveaux comptes | W, A, I | P0 |
| UX-AUTH-08 | Sessions et appareils | Tous | W, A, I | P0 |
| UX-AUTH-09 | Step-up pour action sensible | Rôles concernés | W, A, I | P0 |

### 7.2 Configuration de l'établissement

| ID | Écran | Rôles | Plateformes | Prio |
|---|---|---|---|---|
| UX-TNT-01 | Assistant de configuration | Direction | W | P0 |
| UX-TNT-02 | Identité de l'école et logo | Direction | W | P0 |
| UX-TNT-03 | Années scolaires et périodes | Direction | W | P0 |
| UX-TNT-04 | Niveaux, cycles, grades, sections | Direction | W | P0 |
| UX-TNT-05 | Classes et cours de classe (obligatoires/optionnels) | Direction | W | P0 |
| UX-TNT-06 | Matières et offres | Direction | W | P0 |
| UX-TNT-07 | Paramètres de notation, maxima et repêchage | Direction | W | P0 |
| UX-TNT-08 | Devise de référence et paramètres de taux | Direction / comptable | W | P0 |
| UX-TNT-09 | Types de frais, dépenses et contrats | Direction / comptable | W | P0 |
| UX-TNT-10 | Abonnement et factures SaaS | Direction | W | P0 |

### 7.3 Utilisateurs, rôles et personnel

| ID | Écran | Rôles | Plateformes | Prio |
|---|---|---|---|---|
| UX-IAM-01 | Liste des utilisateurs | Admin autorisé | W | P0 |
| UX-IAM-02 | Inviter / créer un utilisateur | Admin autorisé | W | P0 |
| UX-IAM-03 | Fiche utilisateur, rôles et sessions | Admin autorisé | W | P0 |
| UX-IAM-04 | Rôles système et personnalisés | Admin autorisé | W | P0 |
| UX-IAM-05 | Éditeur de rôle (permissions + portée) | Admin autorisé | W | P0/P1 |
| UX-IAM-06 | Attribution de rôle avec portée | Admin autorisé | W | P0 |
| UX-IAM-07 | Journal d'audit | `audit.read` | W | P0 |
| UX-HR-01 | Liste et fiche employés | RH / direction | W | P0 |
| UX-HR-02 | Contrats et historique salarial | RH / comptable | W | P0 |
| UX-HR-03 | Primes, retenues et avances | Comptable | W | P0 |
| UX-HR-04 | Cycles de paie | Comptable / approbateur | W | P0 |
| UX-HR-05 | Détail et calcul du cycle | Comptable | W | P0 |
| UX-HR-06 | Approbation et paiement du cycle | Approbateur / payeur | W | P0 |
| UX-HR-07 | Bulletins de paie | Rôles paie | W | P0 |
| UX-HR-08 | Historique et exports de paie | Comptable | W | P1 |

### 7.4 Élèves, familles et inscriptions

| ID | Écran | Rôles | Plateformes | Prio |
|---|---|---|---|---|
| UX-STD-01 | Liste des élèves | Admin / enseignants autorisés | W | P0 |
| UX-STD-02 | Fiche élève (identité, classe, tuteurs, documents) | Admin autorisé | W | P0 |
| UX-STD-03 | Création / modification d'élève | Admin autorisé | W | P0 |
| UX-STD-04 | Inscription et réinscription | Direction / secrétariat | W | P0 |
| UX-STD-05 | Changement de classe / transfert | Direction | W | P0 |
| UX-STD-06 | Liaison parents/tuteurs | Direction | W | P0 |
| UX-STD-07 | Détection de doublons | Direction | W | P1 |
| UX-STD-08 | Import d'élèves avec prévisualisation | Direction | W | P1 |
| UX-STD-09 | Données médicales sensibles | Permission dédiée | W | P1 |
| UX-STD-10 | Documents de l'élève | Admin autorisé | W | P0 |

### 7.5 Scolarité et emploi du temps

| ID | Écran | Rôles | Plateformes | Prio |
|---|---|---|---|---|
| UX-ACA-01 | Liste des classes | Direction / enseignants | W | P0 |
| UX-ACA-02 | Détail d'une classe et effectif | Direction / enseignants | W, A, I | P0 |
| UX-ACA-03 | Cours de la classe (dont optionnels) | Direction | W | P0 |
| UX-ACA-04 | Affectations enseignants | Direction | W | P0 |
| UX-TTB-01 | Emploi du temps classe / enseignant / salle | Tous autorisés | W, A, I | P0 |
| UX-TTB-02 | Éditeur d'emploi du temps avec conflits | Direction | W | P0 |
| UX-TTB-03 | Publication de l'emploi du temps | Direction | W | P1 |
| UX-TTB-04 | Substitution ponctuelle | Direction | W | P1 |

### 7.6 Présences

| ID | Écran | Rôles | Plateformes | Prio |
|---|---|---|---|---|
| UX-ATT-01 | Ma journée (enseignant) | Enseignant | A, I, W | P0 |
| UX-ATT-02 | Prise de présences | Enseignant / surveillant | A, I, W | P0 |
| UX-ATT-03 | Détail et correction de session | Rôles autorisés | W | P0 |
| UX-ATT-04 | Justificatifs d'absence | Surveillant / direction | W, A, I | P1 |
| UX-ATT-05 | Statistiques de présence | Direction | W | P1 |
| UX-ATT-06 | Historique d'un élève | Parent / direction | W, A, I | P0 |

### 7.7 Évaluations et notes

| ID | Écran | Rôles | Plateformes | Prio |
|---|---|---|---|---|
| UX-ASM-01 | Liste des évaluations | Enseignant / direction | W | P0 |
| UX-ASM-02 | Création / modification d'évaluation | Enseignant | W | P0 |
| UX-ASM-03 | Saisie de notes par évaluation | Enseignant | W, A, I | P0 |
| UX-ASM-04 | Saisie de notes par classe/matière | Enseignant | W | P0 |
| UX-ASM-05 | Détail et historique d'une note | Enseignant / direction | W | P0 |
| UX-ASM-06 | Résultats par matière et période | Direction / enseignant | W | P0 |
| UX-ASM-07 | Contrôle des notes manquantes | Direction | W | P0 |

### 7.8 Bulletins

| ID | Écran | Rôles | Plateformes | Prio |
|---|---|---|---|---|
| UX-RCP-01 | Liste des bulletins par classe/période | Direction | W | P0 |
| UX-RCP-02 | Génération et prévisualisation | Direction / préfet | W | P0 |
| UX-RCP-03 | Aperçu `RDC-REF-V1` (A4) | Direction / parents | W, A, I | P0 |
| UX-RCP-04 | Publication et notifications | Direction | W | P0 |
| UX-RCP-05 | Avenant et correction | Direction | W | P0 |
| UX-RCP-06 | Paramètres du modèle et version | Direction | W | P1 |
| UX-RCP-07 | Bulletin publié — vue parent/élève | Parent / élève | W, A, I | P0/P1 |

### 7.9 Finances

| ID | Écran | Rôles | Plateformes | Prio |
|---|---|---|---|---|
| UX-FIN-01 | Tableau de bord financier | Comptable / direction | W | P0 |
| UX-FIN-02 | Frais et échéanciers | Comptable | W | P0 |
| UX-FIN-03 | Liste des factures | Comptable | W | P0 |
| UX-FIN-04 | Détail d'une facture | Comptable / parent | W, A, I | P0 |
| UX-FIN-05 | Génération de factures en masse | Comptable | W | P0 |
| UX-FIN-06 | Enregistrement d'un paiement | Comptable | W | P0 |
| UX-FIN-07 | Reçu et impression | Comptable / parent | W, A, I | P0 |
| UX-FIN-08 | Dépenses et justificatifs | Comptable | W | P0 |
| UX-FIN-09 | Taux USD/CDF | Comptable | W | P0 |
| UX-FIN-10 | Impayés et relances | Direction / comptable | W | P0 |
| UX-FIN-11 | Crédits, remboursements et contre-écritures | Comptable | W | P1 |
| UX-FIN-12 | Caisse et clôture de journée | Comptable | W | P1 |

### 7.10 Notifications, documents, rapports

| ID | Écran | Rôles | Plateformes | Prio |
|---|---|---|---|---|
| UX-NTF-01 | Centre de notifications | Tous | W, A, I | P0 |
| UX-NTF-02 | Préférences de notification | Tous | W, A, I | P2 |
| UX-NTF-03 | Modèles de notification | Admin autorisé | W | P1 |
| UX-DOC-01 | Liste et recherche de documents | Tous autorisés | W, A, I | P0 |
| UX-DOC-02 | Téléversement et suivi d'analyse | Tous autorisés | W, A, I | P0 |
| UX-DOC-03 | Visualiseur sécurisé | Tous autorisés | W, A, I | P0 |
| UX-RPT-01 | Bibliothèque de rapports | Direction / comptable | W | P0 |
| UX-RPT-02 | Effectifs, présences, résultats | Direction | W | P0 |
| UX-RPT-03 | Rapports financiers bi-devise | Comptable / direction | W | P0 |
| UX-RPT-04 | Suivi des exports | Tous autorisés | W | P1 |

### 7.11 Expérience parent / élève

| ID | Écran | Rôles | Plateformes | Prio |
|---|---|---|---|---|
| UX-PAR-01 | Accueil parent et sélection d'enfant | Parent | W, A, I | P0 |
| UX-PAR-02 | Notes et bulletins de l'enfant | Parent | W, A, I | P0 |
| UX-PAR-03 | Absences et retards | Parent | W, A, I | P0 |
| UX-PAR-04 | Emploi du temps | Parent | W, A, I | P0 |
| UX-PAR-05 | Situation financière et reçus | Parent | W, A, I | P0 |
| UX-PAR-06 | Documents autorisés | Parent | W, A, I | P0 |
| UX-PAR-07 | Profil et consentements | Parent | W, A, I | P1 |
| UX-ELV-01 | Accueil élève | Élève | A, I, W | P1 |
| UX-ELV-02 | Notes publiées | Élève | A, I, W | P1 |
| UX-ELV-03 | Emploi du temps | Élève | A, I, W | P1 |

### 7.12 Synchronisation et états transverses

| ID | Écran | Rôles | Plateformes | Prio |
|---|---|---|---|---|
| UX-OFF-01 | Centre de synchronisation | Enseignant / surveillant | A, I | P0 |
| UX-OFF-02 | Conflit de note ou de présence | Enseignant autorisé | A, I | P0 |
| UX-OFF-03 | Bandeau hors ligne | Tous mobile | A, I | P0 |
| UX-ERR-01 | Pages 403/404/500 | Tous | W, A, I | P0 |
| UX-EMP-01 | États vides et premiers pas | Tous | W, A, I | P0 |

---

## 8. Wireframes des écrans critiques

### 8.1 Connexion et sélection du tenant

```text
┌──────────────────────────────────────────────────────────────────────────────┐
│                                                                              │
│   [Logo]  École Lumière                                                      │
│                                                                              │
│                    Bienvenue                                                  │
│                    Connectez-vous à votre espace.                            │
│                                                                              │
│                    Adresse e-mail                                            │
│                    [__________________________________________]               │
│                                                                              │
│                    Mot de passe                                              │
│                    [__________________________________________]  [Afficher]    │
│                                                                              │
│                    [ Se connecter ]                                          │
│                                                                              │
│                    Mot de passe oublié ?                                     │
│                                                                              │
│                    ─────────────────────────                                 │
│                    Accès parent : demandez votre invitation à l'école.       │
│                                                                              │
└──────────────────────────────────────────────────────────────────────────────┘

Après authentification, si plusieurs établissements :

┌──────────────────────────────────────────────────────────────────────────────┐
│  Choisissez votre établissement                                              │
│                                                                              │
│  ┌────────────────────────────────────────────────────────────────────────┐  │
│  │ École Lumière — Kinshasa                           Directeur     →     │  │
│  │ Dernière ouverture : 16/10/2026                                        │  │
│  └────────────────────────────────────────────────────────────────────────┘  │
│  ┌────────────────────────────────────────────────────────────────────────┐  │
│  │ Institut Saint-Joseph — Lubumbashi                 Enseignant    →     │  │
│  │ Dernière ouverture : 02/10/2026                                        │  │
│  └────────────────────────────────────────────────────────────────────────┘  │
│                                                                              │
│  [ Se déconnecter ]                                                          │
└──────────────────────────────────────────────────────────────────────────────┘
```

**Annotations**

- Le sous-domaine peut afficher le nom de l'école, mais le serveur vérifie
  l'appartenance.
- Les erreurs ne révèlent pas si l'e-mail existe.
- Après cinq échecs : message générique + délai progressif, sans exposer de détails.
- Le choix du tenant est explicite et conserve le dernier choix localement.

### 8.2 Tableau de bord direction

```text
┌──────────────────────────────────────────────────────────────────────────────┐
│ Vue d'ensemble        Année 2026–2027 ▾        [Exporter]      [🔔] [Compte] │
├──────────────────────────────────────────────────────────────────────────────┤
│ Bonjour, Madame Kabila                          Dernière mise à jour 08:42   │
│                                                                              │
│ ┌────────────┐ ┌────────────┐ ┌────────────┐ ┌────────────┐                 │
│ │ Effectif    │ │ Absences   │ │ Notes à    │ │ Impayés    │                 │
│ │ 842 élèves  │ │ 38 aujourd.│ │ valider 12 │ │ 4 250 USD  │                 │
│ │ +12 ce mois │ │ 4,5 %      │ │            │ │ 18 élèves  │                 │
│ └────────────┘ └────────────┘ └────────────┘ └────────────┘                 │
│                                                                              │
│ ┌─────────────── Priorités ───────────────┐ ┌──── Encaissements (7 j) ────┐ │
│ │ ! Bulletins 1re A à publier            │ │  ▁▂▄▆▅▇▆                    │ │
│ │ ! 3 enseignants sans affectation       │ │  Total : 12 480 USD          │ │
│ │ ! Taux CDF à valider avant 17:00       │ │  + 8,2 % vs semaine passée   │ │
│ │ ✓ 2 inscriptions à confirmer           │ │  [Voir le rapport]           │ │
│ └─────────────────────────────────────────┘ └──────────────────────────────┘ │
│                                                                              │
│ ┌──────── Présences par niveau ────────┐ ┌──── Dernières activités ──────┐  │
│ │ Secondaire     ██████████ 94,2 %     │ │ Paiement reçu — 250 USD       │  │
│ │ Primaire       ██████████ 96,1 %     │ │ Bulletin publié — 2e C        │  │
│ │ Maternelle     █████████░ 91,8 %     │ │ Note modifiée — Mathématiques │  │
│ └──────────────────────────────────────┘ └───────────────────────────────┘  │
└──────────────────────────────────────────────────────────────────────────────┘
```

**Annotations**

- Quatre indicateurs maximum en tête ; le reste est accessible par les rapports.
- Chaque carte indique la période et un lien vers le détail.
- Les alertes sont actionnables et ordonnées par urgence.
- Les graphiques ont une alternative tabulaire et des valeurs lisibles.

### 8.3 Prise de présences — mobile

```text
┌────────────────────────────────────────────┐
│ ← 1re Électronique A        Hors ligne ●   │
│   Vendredi 17/10/2026 · Mathématiques      │
│   08:00–09:40 · Salle 12                   │
├────────────────────────────────────────────┤
│ 28 élèves             Présents 26 · Abs. 2 │
│ [Tout présent]                             │
├────────────────────────────────────────────┤
│  MUKENDI KABEYA  Jean                      │
│  [Présent] [Absent] [Retard] [Justifié]    │
│                                            │
│  ILUNGA MUTOMBO  Marie                     │
│  [Présent] [Absent] [Retard] [Justifié]    │
│                                            │
│  KABONGO TSHIMANGA  Paul                   │
│  [Présent] [Absent] [Retard] [Justifié]    │
│  Motif (optionnel) [____________________]  │
├────────────────────────────────────────────┤
│  [ Enregistrer la séance ]                 │
│  2 modifications en attente de synchro     │
└────────────────────────────────────────────┘
```

**Annotations**

- La séance et l'état réseau sont visibles en permanence.
- Les actions sont de grandes cibles tactiles ; la sélection est immédiate.
- « Tout présent » est réversible avant enregistrement.
- L'enregistrement local est immédiat ; le statut de synchronisation est affiché.
- La correction d'une séance verrouillée est proposée avec motif et permission.
- Aucune donnée d'un autre enfant/tenant n'est accessible depuis la liste.

### 8.4 Saisie de notes — web

```text
┌──────────────────────────────────────────────────────────────────────────────┐
│ Notes › 1re Électronique A › Mathématiques › Examen 1 — Période 1          │
│ Note max 20 · Coefficient 4 · Période ouverte jusqu'au 24/10/2026           │
├──────────────────────────────────────────────────────────────────────────────┤
│ [Rechercher un élève…]                    Manquantes : 3   [Enregistrer]     │
├────┬────────────────────────────┬─────────┬──────────┬──────────────────────┤
│ #  │ Élève                      │ Note    │ Statut   │ Commentaire          │
├────┼────────────────────────────┼─────────┼──────────┼──────────────────────┤
│ 1  │ MUKENDI KABEYA Jean        │ [ 14,5 ]│ Brouillon│ [________________]   │
│ 2  │ ILUNGA MUTOMBO Marie       │ [ 17,0 ]│ Brouillon│ [________________]   │
│ 3  │ KABONGO TSHIMANGA Paul     │ [      ]│ Manquante│ [________________]   │
│ 4  │ NSIMBA LUKOKI Alice        │ [  9,75]│ Brouillon│ [________________]   │
├────┴────────────────────────────┴─────────┴──────────┴──────────────────────┤
│ 28 élèves · 25 saisies · 3 manquantes       [Enregistrer le brouillon]      │
└──────────────────────────────────────────────────────────────────────────────┘
```

**Annotations**

- Accepte la virgule et le point comme séparateur décimal, avec affichage français.
- Validation immédiate contre le maximum ; jamais de valeur hors bornes.
- Navigation clavier (Entrée = ligne suivante) et sauvegarde automatique du brouillon.
- Les notes publiées sont en lecture seule ; la correction ouvre un motif et un audit.
- Un indicateur de conflit apparaît si une note a été modifiée ailleurs.

### 8.5 Aperçu et publication d'un bulletin

```text
┌──────────────────────────────────────────────────────────────────────────────┐
│ Bulletins › 1re Électronique A › 1er semestre              [Précédent] [Suivant]│
├──────────────────────────────────────────────────────────────────────────────┤
│ Statut : Brouillon · RDC-REF-V1 · 28 élèves · 2 notes manquantes            │
│                                                                              │
│ ┌──────────────────────── Aperçu A4 ────────────────────────┐  ┌──────────┐ │
│ │  BULLETIN DE L'ÉLÈVE                                      │  │ Contrôles│ │
│ │  Nom, post-nom, prénom : MUKENDI KABEYA Jean              │  │ ✓ 26/28  │ │
│ │  Classe : 1re Électronique A    Matricule : 2026-0142     │  │ ! 2 notes│ │
│ │  ...                                                      │  │   manq.  │ │
│ │  Cours          Max  TJ1  TJ2  Exam  Rép.  Total  %  Coef │  │ ✓ Coeff. │ │
│ │  Mathématiques   40   ...                                 │  │ ✓ Taux   │ │
│ │  Français        40   ...                                 │  │          │ │
│ │  ...                                                      │  │ [Publier]│ │
│ │  Pourcentage général : 70,5 %                             │  │          │ │
│ └───────────────────────────────────────────────────────────┘  └──────────┘ │
│ [Télécharger le PDF] [Imprimer]                       [Publier les 26 prêts]│
└──────────────────────────────────────────────────────────────────────────────┘
```

**Annotations**

- L'aperçu est le PDF réel, pas une approximation HTML.
- Les contrôles bloquants sont explicites : notes manquantes, coefficients,
  schéma d'évaluation, période.
- La publication demande une confirmation avec le nombre de bulletins et les
  conséquences (verrouillage, notification).
- Un bulletin publié affiche « Publié le… » et ne peut être corrigé que par avenant.
- Le QR de vérification et la version du format sont visibles sur le document.

### 8.6 Enregistrement d'un paiement

```text
┌──────────────────────────────────────────────────────────────────────────────┐
│ Finances › Paiements › Nouveau                                              │
├──────────────────────────────────────────────────────────────────────────────┤
│ Élève : MUKENDI KABEYA Jean (2026-0142) — 1re Électronique A   [Changer]    │
│                                                                              │
│ Factures à régler                                                            │
│ ┌──────────────────────────────────────────────────────────────────────────┐ │
│ │ [✓] FAC-2026-00142  Scolarité T1   1 200,00 USD   Solde 600,00 USD      │ │
│ │ [ ] FAC-2026-00143  Frais examen     150,00 USD   Solde 150,00 USD      │ │
│ └──────────────────────────────────────────────────────────────────────────┘ │
│                                                                              │
│ Montant reçu                                                                 │
│ [ 600,00 ]  [ USD ▾ ]                                                       │
│ Taux appliqué : 2 850,00 CDF/USD (validé le 17/10/2026 à 08:15)             │
│ Équivalent    : 1 710 000,00 CDF                                            │
│                                                                              │
│ Méthode : [Espèces ▾]   Référence : [________________________]              │
│ Payeur : [Le tuteur ▾]                                                      │
│                                                                              │
│ Affectation : 600,00 USD sur FAC-2026-00142 · Reste 0,00 USD                │
│                                                                              │
│ [Annuler]                                        [Confirmer le paiement]     │
└──────────────────────────────────────────────────────────────────────────────┘
```

**Annotations**

- Le taux est visible, en lecture seule, avec sa date de validation.
- Le récapitulatif montre la devise d'origine et l'équivalent.
- Un clic double est impossible : le bouton passe en « Enregistrement… ».
- Le reçu s'affiche immédiatement avec numéro, montants et moyen de paiement.
- Aucune fonctionnalité hors ligne ; un bandeau l'indique si le réseau tombe.

### 8.7 Approbation d'un cycle de paie

```text
┌──────────────────────────────────────────────────────────────────────────────┐
│ Paie › Cycle octobre 2026                                      [Retour]      │
├──────────────────────────────────────────────────────────────────────────────┤
│ Statut : Vérifié · 42 employés · Total net 18 450,00 USD                    │
│ Créé par : J. Mbuyi · Vérifié par : A. Kalala                               │
│                                                                              │
│ Contrôles                                                                    │
│ ✓ Contrats valides                     ✓ Aucun chevauchement                │
│ ✓ Avances justifiées                   ✓ Taux USD/CDF figé                  │
│ ! 2 employés sans contrat actif        ! 1 avance sans pièce               │
│                                                                              │
│ [Voir le détail des lignes] [Exporter]                                      │
│                                                                              │
│ ┌──────────────────────────────────────────────────────────────────────────┐ │
│ │ Approbation                                                              │ │
│ │ Vous ne pouvez pas approuver un cycle que vous avez créé.               │ │
│ │ [Approuver le cycle] (step-up requis)                                    │ │
│ └──────────────────────────────────────────────────────────────────────────┘ │
└──────────────────────────────────────────────────────────────────────────────┘
```

**Annotations**

- La séparation des tâches est expliquée avant le bouton, pas seulement en erreur.
- Les anomalies sont listées avec un lien vers la ligne concernée.
- L'approbation exige une réauthentification/MFA et produit un audit.
- Le paiement est une étape distincte, avec confirmation du montant et du compte.

### 8.8 Accueil parent — mobile

```text
┌────────────────────────────────────────────┐
│ Bonjour, Madame Ilunga          [🔔] [☰]   │
│ Enfant : MUKENDI KABEYA Jean ▾             │
├────────────────────────────────────────────┤
│ ┌────────────────────────────────────────┐ │
│ │ Dernier bulletin — 1er semestre        │ │
│ │ 70,5 % · 3e sur 28                     │ │
│ │ [Consulter]                            │ │
│ └────────────────────────────────────────┘ │
│                                            │
│ Absences ce mois : 2 · Retards : 1         │
│ [Voir le détail]                           │
│                                            │
│ Prochain cours                              │
│ Mathématiques · 08:00 · Salle 12           │
│ [Emploi du temps]                          │
│                                            │
│ Situation financière                        │
│ Solde dû : 600,00 USD                      │
│ [Voir les factures]                        │
│                                            │
│ Dernières notifications                    │
│ • Bulletin publié — hier                   │
│ • Absence justifiée acceptée — 15/10       │
├────────────────────────────────────────────┤
│ Accueil   Enfants   Paiements   Notifs   Profil │
└────────────────────────────────────────────┘
```

**Annotations**

- Changement d'enfant explicite ; le contenu se recharge entièrement.
- Seules les données publiées ou autorisées apparaissent.
- Un bandeau hors ligne indique les dernières données mises en cache.
- Les actions de paiement restent en ligne ; le parent peut consulter les reçus.
- Aucune notification push ne contient le détail des notes ou absences.

### 8.9 Centre de synchronisation et conflit

```text
┌────────────────────────────────────────────┐
│ Synchronisation                         ⟳  │
├────────────────────────────────────────────┤
│ État : En ligne · Dernière sync 08:41      │
│                                            │
│ En attente (3)                             │
│ • Présences — 1re A — 17/10   [Réessayer] │
│ • Notes — Mathématiques — 2   [Détails]   │
│ • Justificatif — photo         [Détails]  │
│                                            │
│ Conflits (1)                               │
│ ┌────────────────────────────────────────┐ │
│ │ Note — MUKENDI Jean · Examen 1         │ │
│ │ Votre valeur : 14,5                    │ │
│ │ Valeur serveur : 15,0                  │ │
│ │ Modifiée par : M. Kalala · 08:35       │ │
│ │ [Voir] [Accepter le serveur]           │ │
│ └────────────────────────────────────────┘ │
│                                            │
│ [Tout synchroniser]                        │
└────────────────────────────────────────────┘
```

**Annotations**

- Un conflit n'est jamais résolu silencieusement : la valeur serveur est montrée.
- L'action « Accepter le serveur » est disponible au rôle autorisé ; sinon, demande
  d'intervention.
- Les erreurs irrécupérables expliquent la cause et l'action possible.
- Les pièces jointes suivent le même état ; une photo de justificatif peut être
  reprise.

---

## 9. Design system

### 9.1 Direction visuelle

Une identité **sobre, fiable et lisible**, adaptée à une administration scolaire :
fond clair, teal profond, accents dorés discrets, beaucoup d'espace, tableaux nets.
Pas de dégradés lumineux, pas d'illustrations envahissantes, pas de surcharge
décorative. Le produit doit inspirer la rigueur d'un document officiel tout en restant
chaleureux pour les parents.

### 9.2 Couleurs

| Token | Valeur | Usage |
|---|---|---|
| `color.brand.700` | `#0F5C6E` | Actions primaires, liens, en-têtes |
| `color.brand.600` | `#146E83` | Survol, accents |
| `color.brand.50` | `#E6F2F4` | Fonds sélectionnés, badges neutres |
| `color.accent.500` | `#F2B705` | Accent, focus, éléments d'attention (jamais texte sur blanc) |
| `color.neutral.950` | `#16212B` | Texte principal |
| `color.neutral.700` | `#3D4A55` | Texte secondaire |
| `color.neutral.500` | `#6B7785` | Texte désactivé, métadonnées |
| `color.neutral.200` | `#D8DEE4` | Bordures |
| `color.neutral.100` | `#EEF1F4` | Fonds de tableau, séparateurs |
| `color.neutral.50` | `#F7F8FA` | Fond de page |
| `color.surface` | `#FFFFFF` | Cartes, formulaires |
| `color.success.600` | `#1E7A4B` | Présent, validé, payé |
| `color.warning.600` | `#A15C00` | Retard, avertissement, en attente |
| `color.danger.600` | `#B42318` | Absent, erreur, action destructive |
| `color.info.600` | `#175CD3` | Information, justifié, lien |
| `color.focus` | `#0F5C6E` | Anneau de focus 3 px, offset 2 px |

Règles :

- Contrastes texte/fond ≥ 4,5:1 ; composants ≥ 3:1.
- Les statuts combinent **icône + libellé + couleur**.
- Les graphiques utilisent une palette distinguable en niveaux de gris et des
  motifs ; chaque série a une légende et une table accessible.
- Le bulletin imprimé reste noir et blanc, conformément à `RDC-REF-V1`.
- Mode sombre : hors MVP ; à étudier après validation terrain.

### 9.3 Typographie

| Token | Taille / interligne | Usage |
|---|---|---|
| `text.caption` | 12 px / 16 px | Métadonnées, aides |
| `text.small` | 14 px / 20 px | Tableaux denses, libellés secondaires |
| `text.body` | 16 px / 24 px | Corps, formulaires |
| `text.body-lg` | 18 px / 28 px | Intro, écrans mobiles |
| `text.title` | 20 px / 28 px | Titres de section |
| `text.heading` | 24 px / 32 px | Titres de page |
| `text.display` | 32 px / 40 px | Chiffres clés, accueil |
| `text.mono` | 14 px / 20 px | Matricules, références, codes |

- Police UI : pile système (`-apple-system`, `Segoe UI`, `Roboto`, `Arial`) pour la
  performance et le rendu natif ; une police de marque pourra être auto-hébergée et
  sous-ensemble plus tard.
- Chiffres tabulaires pour les montants, notes, effectifs et tableaux.
- Le PDF de bulletin conserve ses tailles et polices définies dans `RDC-REF-V1`
  (Arial/Times, 8–9 pt).
- Aucun texte essentiel en dessous de 12 px.

### 9.4 Espacement, rayon et profondeur

| Token | Valeur | Usage |
|---|---|---|
| `space.1` | 4 px | Séparateurs internes |
| `space.2` | 8 px | Icône/texte, badges |
| `space.3` | 12 px | Champs, cellules |
| `space.4` | 16 px | Padding standard |
| `space.6` | 24 px | Cartes, sections |
| `space.8` | 32 px | Blocs majeurs |
| `space.12` | 48 px | Espacement de page |
| `radius.sm` | 6 px | Champs, badges |
| `radius.md` | 8 px | Boutons, cartes |
| `radius.lg` | 12 px | Modales, panneaux |
| `elevation.1` | Ombre légère | Cartes au survol |
| `elevation.2` | Ombre moyenne | Menus, modales |

### 9.5 Grille et responsive

- Web : contenu max 1440 px, zone de lecture 1200 px, grille 12 colonnes, gouttière
  24 px.
- Points de rupture : 360, 768, 1024, 1280, 1440 px.
- Mobile : marges 16 px, contenu pleine largeur, tableaux transformés en cartes ou
  en listes de champs.
- Densité : confortable par défaut ; option compacte pour les tableaux
  d'administration.
- Cibles tactiles ≥ 44 × 44 pt ; zones critiques plus grandes.

### 9.6 Composants

| Composant | Web | Android | iOS |
|---|---|---|---|
| Bouton | Primaire, secondaire, tertiaire, destructif, chargement | Material 3 | SwiftUI |
| Champ | Label au-dessus, aide, erreur, compteur | TextField | TextField |
| Sélecteur | Combobox avec recherche | ExposedDropdownMenu | Picker |
| Date | Sélecteur `dd/MM/yyyy` | DatePicker | DatePicker |
| Montant | Saisie + devise + équivalent | Champ dédié | Champ dédié |
| Tableau | Tri, filtres, colonnes, pagination, export | Liste de cartes | Liste de cartes |
| Badge statut | Icône + libellé | Chip | Label |
| Alerte | Bandeau persistant | Banner | Banner |
| Dialogue | Confirmation, action destructive | AlertDialog | Alert |
| Toast | Succès rapide, erreur persistante | Snackbar | Toast |
| Étapes | Assistant de configuration | Stepper | Stepper |
| Onglets | Navigation de section | NavigationBar | TabView |
| Recherche | Globale, locale, debounce | SearchBar | Searchable |
| Graphique | Barres, lignes, valeurs accessibles | Canvas/Compose | Swift Charts |
| Téléversement | Glisser-déposer + progression | Sélecteur + progression | Sélecteur + progression |
| PDF | Visionneuse intégrée + téléchargement | Visionneuse | QuickLook |

- Les composants web s'appuient sur shadcn/ui et Tailwind, avec des tokens partagés.
- Les composants mobiles utilisent les primitives natives ; pas de reproduction
  pixel-perfect du web.
- Chaque composant documente ses états : normal, survol, focus, actif, désactivé,
  chargement, erreur, vide, lecture seule.

### 9.7 Iconographie et imagerie

- Icônes linéaires simples, 20/24 px, trait 1,5–2 px.
- Pas d'icône seule pour une action critique : toujours un libellé ou une infobulle
  accessible.
- Photos d'élèves optionnelles, recadrées, avec consentement et accès restreint.
- Illustrations d'états vides discrètes, sans personnages stéréotypés.

### 9.8 Mouvement

- Transitions 150–250 ms, ease-out.
- Aucune animation pendant la saisie de notes ou de présences.
- Respect de `prefers-reduced-motion`.
- Les PDF et exports n'utilisent pas d'animation de progression factice ; afficher
  un état réel.

---

## 10. Patterns d'interaction

### 10.1 Listes et tableaux

- Filtres persistants pendant la session, réinitialisables.
- Tri par colonne, pagination serveur, sélection multiple avec compteur.
- Actions de ligne dans un menu, jamais uniquement au survol.
- Export respectant les filtres et les permissions.
- Sur mobile, chaque ligne devient une carte avec les champs essentiels.
- Les totaux sont annoncés comme « totaux de la page » s'ils ne couvrent pas tout.

### 10.2 Formulaires

- Une colonne sur mobile ; deux colonnes maximum sur web.
- Validation au blur et à la soumission ; erreurs associées au champ et résumé en
  tête.
- Les données saisies ne sont jamais perdues en cas d'erreur.
- Brouillon explicite pour les évaluations, bulletins, factures et cycles.
- Actions dangereuses séparées ; confirmation par saisie du mot « PAYER » ou du nom
  de l'entité pour les opérations irréversibles.
- Montants : saisie au clavier numérique, séparateur décimal local, devise explicite,
  aperçu de l'équivalent.

### 10.3 Actions et confirmations

| Action | Pattern |
|---|---|
| Enregistrer un brouillon | Toast + état « Brouillon enregistré à… » |
| Publier un bulletin | Dialogue avec nombre, période, conséquences |
| Encaisser | Récapitulatif + confirmation + reçu |
| Approuver une paie | Step-up + confirmation + motif si exception |
| Annuler une facture | Motif obligatoire + contre-écriture |
| Supprimer/archiver | Confirmation + explication de l'archivage |
| Révoquer une session | Confirmation simple |
| Accès support | Motif + durée + bandeau permanent |

### 10.4 Recherche

- Recherche globale limitée au tenant et aux permissions.
- Recherche locale dans les listes avec debounce.
- Résultats groupés par type (élève, classe, facture, document).
- Aucun résultat inter-tenant, même en cas d'identifiant exact.

### 10.5 Notifications

- In-app : centre de notifications avec lu/non lu, filtres et lien direct.
- Push : contenu minimal, sans notes, montants détaillés ni données médicales.
- E-mail : transactionnel, français, lien sécurisé à durée limitée.
- Les notifications obligatoires ne peuvent pas être désactivées ; les autres oui.
- Une notification d'absence ne révèle pas le motif médical.

### 10.6 Données financières

- Toujours afficher la devise.
- Afficher le taux appliqué et sa date sur les documents et récapitulatifs.
- Ne jamais présenter un montant converti sans indiquer qu'il s'agit d'un équivalent.
- Les rapports offrent un sélecteur USD/CDF/devise de référence, avec libellé clair.
- Les états « payé », « partiellement payé », « en retard » sont calculés côté serveur
  et affichés avec leur date de référence.

### 10.7 Vie privée

- Les données médicales sont masquées par défaut ; un bouton « Afficher » exige la
  permission et produit un audit.
- Les documents sensibles affichent un cadenas et un avertissement.
- L'écran d'aperçu des applications (app switcher) masque le contenu sensible.
- Le mode support est signalé par un bandeau et un cadre visuel ; aucune écriture
  silencieuse.
- Les consentements sont expliqués en langage simple, avec version, date et retrait.

---

## 11. États transverses

| État | Web | Mobile |
|---|---|---|
| Chargement | Squelettes de la structure, pas de spinner plein écran | Squelettes + pull-to-refresh |
| Vide | Message explicite + action principale | Message + bouton |
| Erreur réseau | Bandeau + réessai + données en cache | Bandeau + file locale |
| Erreur serveur | Message générique + `request_id` copiable | Idem + support |
| Permission refusée | Écran 403 expliquant le rôle requis | Écran 403 |
| Ressource absente | 404 sans révéler l'existence inter-tenant | 404 |
| Hors ligne | Bandeau persistant + dernière mise à jour | Bandeau + badge de synchronisation |
| Synchronisation | Indicateur discret, jamais bloquant | Badge + centre dédié |
| Lecture seule | Bandeau + champs désactivés expliqués | Bandeau |
| Session expirée | Dialogue de reconnexion, saisie préservée si possible | Reconnexion + retour au même écran |
| Abonnement suspendu | Écran dédié + contacts | Idem |

**Règle** : aucun écran ne doit être un cul-de-sac. Chaque état propose une action
ou un retour.

---

## 12. Contenus et microcopie

### 12.1 Ton

- Vouvoiement, phrases courtes, verbes d'action.
- Pas de jargon technique (« payload », « token », « timeout »).
- Pas de blâme (« Vous avez fait une erreur ») ; décrire le problème.
- Les conséquences sont explicites avant l'action.

### 12.2 Modèles de messages

| Situation | Message |
|---|---|
| Champ requis | « Indiquez le nom de l'élève. » |
| Date invalide | « La date de fin doit être postérieure à la date de début. » |
| Note hors barème | « La note doit être comprise entre 0 et 20. » |
| Période fermée | « Cette période est clôturée. Demandez une réouverture à la direction. » |
| Permission | « Votre rôle ne permet pas de publier les bulletins. Contactez la direction. » |
| Hors ligne | « Vous êtes hors ligne. Vos saisies sont conservées et seront synchronisées. » |
| Conflit | « Cette note a été modifiée sur un autre appareil. La valeur enregistrée sur le serveur est affichée. » |
| Paiement réussi | « Paiement enregistré. Reçu n° REC-2026-00871 disponible. » |
| Paiement en double | « Ce paiement a déjà été enregistré. Aucun second débit n'a été créé. » |
| Bulletin publié | « 26 bulletins publiés. Les parents concernés ont été notifiés. » |
| Suppression bloquée | « Cette classe contient des élèves. Archivez-la plutôt que de la supprimer. » |
| Erreur inattendue | « L'action n'a pas pu aboutir. Réessayez. Si le problème persiste, communiquez la référence X. » |

### 12.3 Formats

| Donnée | Format |
|---|---|
| Date courte | `17/10/2026` |
| Date longue | `17 octobre 2026` |
| Heure | `08:42` (fuseau `Africa/Kinshasa`) |
| Montant | `1 200,00 USD`, `1 710 000,00 CDF` |
| Pourcentage | `70,5 %` (une décimale) |
| Note | `14,5 / 20` |
| Téléphone | Format congolais lisible, saisie tolérante |
| Nom | `Nom, post-nom, prénom` dans les documents ; champs séparés dans les formulaires |

- Les espaces insécables sont utilisées dans les montants et unités.
- Aucune abréviation ambiguë pour les devises ; toujours `USD` et `CDF`.
- L'interface est entièrement en français ; aucun texte codé en dur dans une autre
  langue.

---

## 13. Accessibilité

### 13.1 Web — WCAG 2.1 AA

- Structure de page avec titres hiérarchisés, repères et lien d'évitement.
- Navigation clavier complète ; focus visible ; ordre logique.
- Contrastes vérifiés ; informations jamais portées par la couleur seule.
- Formulaires avec labels persistants, messages d'erreur liés, `aria-describedby`.
- Tableaux avec en-têtes, résumés et navigation accessible.
- Graphiques avec description textuelle et tableau de données équivalent.
- Modales avec focus piégé, fermeture au clavier, restitution du focus.
- Aucun mouvement automatique non désactivable ; respect de la réduction de mouvement.
- Zoom 200 % sans perte de contenu ; responsive 360 px.
- PDF : titre, langue, ordre de lecture ; le contenu essentiel est aussi disponible
  en HTML.

### 13.2 Mobile — TalkBack / VoiceOver

- Libellés d'accessibilité pour les icônes et actions.
- Ordre de lecture logique ; annonces des changements de statut de synchronisation.
- Tailles de police système prises en charge jusqu'à 200 % sans troncature critique.
- Zones tactiles ≥ 44 pt ; alternatives aux gestes.
- Contraste et mode de contraste élevé lorsque disponible.
- Pas d'information critique uniquement dans une notification push.

### 13.3 Tests

- Audit automatisé (axe/Playwright) en CI.
- Test manuel clavier + lecteur d'écran (NVDA/VoiceOver/TalkBack).
- Test avec utilisateurs à faible littératie numérique.
- Vérification des contrastes des états et des documents PDF.

---

## 14. Déclinaisons mobiles

### 14.1 Android — Kotlin/Compose

- Navigation basse, `NavigationBar`, retour système standard.
- Material 3 adapté aux tokens de marque ; typographie système.
- Écrans de saisie pensés pour une main : actions en bas, champs larges.
- Mode hors ligne visible : bandeau, badge, centre de synchronisation.
- WorkManager pour les reprises ; notification de synchronisation discrète.
- FCM : contenu minimal, ouverture vers l'écran concerné après authentification.
- Biométrie via `BiometricPrompt`, Keystore pour les tokens.
- Écran de confidentialité dans le sélecteur d'applications.
- Tests sur appareils d'entrée de gamme et Android 8.0 (API 26) minimum (Q30 acté).

### 14.2 iOS — SwiftUI

- `TabView` adapté au rôle ; navigation standards, `NavigationStack`.
- Dynamic Type et VoiceOver ; cibles ≥ 44 pt.
- SwiftData + Keychain ; protection des fichiers.
- BackgroundTasks pour la synchronisation ; APNs.
- Face ID/Touch ID pour déverrouiller la session locale.
- QuickLook pour les PDF ; partage contrôlé.
- Écran de confidentialité lors du passage en arrière-plan.
- Tests sur iPhone récents et modèles d'entrée de gamme iOS 16 minimum (Q30 acté).

### 14.3 Différences assumées

| Sujet | Web | Mobile |
|---|---|---|
| Densité | Tableaux compacts, multi-colonnes | Cartes, une action à la fois |
| Navigation | Sidebar + barre de contexte | Onglets bas + pile |
| Saisie | Clavier, raccourcis | Tactile, gros boutons, offline |
| Notifications | Centre in-app | Push + centre in-app |
| PDF | Aperçu intégré, impression | Visionneuse, partage |
| Finance | Écrans complets | Consultation et reçus uniquement au MVP |

---

## 15. UX des parcours sensibles

### 15.1 Finance et paie

- Séparation visuelle entre consultation et action.
- Récapitulatifs avant validation : montant, devise, taux, bénéficiaire, référence.
- Le bouton de confirmation est désactivé pendant le traitement.
- Double soumission impossible ; en cas de doute, afficher le statut plutôt que
  proposer de recommencer.
- Aucune saisie financière hors ligne ; le mode hors ligne désactive explicitement
  les écrans concernés avec une explication.
- Les documents approuvés/payés sont en lecture seule, avec accès aux avenants et à
  l'audit.

### 15.2 Sécurité et sessions

- MFA : QR code + clé manuelle + codes de secours téléchargeables une seule fois.
- Step-up : dialogue court, sans quitter le contexte, avec explication de l'action.
- Sessions : liste des appareils avec date, IP approximative, navigateur ; révocation
  immédiate.
- Changement de mot de passe : re-authentification, indicateur de force, règles
  claires.
- Support access : bandeau persistant, cadre visuel distinct, bouton « Quitter le
  mode support ».
- Écran de verrouillage après inactivité configurable pour les rôles sensibles.

### 15.3 Données personnelles

- Consentement parental présenté en langage clair, avec version et date.
- Droit d'accès/correction : formulaire de demande, suivi, réponse, audit.
- Les exports de données personnelles sont protégés et expirent.
- Les données médicales sont masquées et leur consultation est auditée.
- Aucune donnée d'un enfant n'apparaît dans la liste d'un autre enfant.

---

## 16. Prototypage et tests utilisateurs

### 16.1 Livrables de conception

1. Wireframes basse fidélité validés (ce document).
2. Maquettes haute fidélité des parcours P0 sur web et mobile.
3. Prototype cliquable pour les tests.
4. Design system versionné : tokens, composants, états, iconographie.
5. Guide de contenu français.
6. Spécifications d'accessibilité et de responsive.
7. Bibliothèque de composants alignée sur shadcn/ui, Compose et SwiftUI.

### 16.2 Plan de tests

| Vague | Participants | Parcours testés |
|---|---|---|
| 1 — Structure | 5–6 enseignants et surveillants | Présences, notes, offline, synchronisation |
| 2 — Administration | 4–5 directions et secrétariats | Configuration, élèves, classes, bulletins |
| 3 — Finance | 3–4 comptables | Factures, paiements, taux, paie |
| 4 — Parents | 5–6 parents | Activation, notes, absences, frais |
| 5 — Accessibilité | 2–3 utilisateurs avec lecteur d'écran | Navigation, formulaires, tableaux |

**Méthode** : tâches réalistes, observation, mesure du temps et des erreurs, entretien
court. Aucun test avec des données réelles d'élèves.

### 16.3 Critères de succès des tests

- Présences : ≤ 2 minutes pour une classe de 30 élèves.
- Notes : ≤ 3 minutes pour 30 notes d'une évaluation.
- Paiement : ≤ 90 secondes avec reçu.
- Bulletin : génération et publication comprises sans assistance.
- Parent : trouve le dernier bulletin et les absences en ≤ 1 minute.
- Aucun participant ne confond USD et CDF ni deux enfants.
- Taux de réussite des tâches critiques ≥ 90 % après la deuxième itération.

---

## 17. Métriques UX

| Métrique | Cible indicative |
|---|---|
| Temps de prise de présences | ≤ 2 min / classe de 30 |
| Temps de saisie d'une évaluation | ≤ 3 min / 30 notes |
| Taux de succès de synchronisation | ≥ 99 % des mutations, hors conflits |
| Taux de conflits non résolus | < 0,5 % |
| Temps d'enregistrement d'un paiement | ≤ 90 s |
| Temps de génération/publication d'un bulletin | ≤ 5 min / classe |
| Taux d'erreur de saisie de montant | < 1 % |
| Adoption mobile des enseignants | ≥ 70 % des saisies de présences |
| Score SUS | ≥ 75 après pilote |
| Tickets support par 100 utilisateurs | Tendance décroissante |

Les événements de mesure ne contiennent aucune donnée personnelle sensible.

---

## 18. Handoff design → développement

- Chaque écran porte un ID (`UX-…`), un rôle, une priorité, ses états et ses
  permissions.
- Les maquettes indiquent les points de rupture, les tailles, les espacements et les
  comportements.
- Les tokens sont la source unique ; aucun code couleur en dur dans les composants.
- Les composants sont documentés avec leurs variantes et leur équivalent natif.
- Les contenus français sont dans le document de référence ; pas de texte inventé
  dans le code.
- Les critères d'acceptation UX sont repris dans les stories (Phase 7).
- Une revue design/dev a lieu avant chaque épic et après chaque implémentation.

---

## 19. Questions ouvertes UX

> **Validé (Phase 11, 2026-10-18)** : les questions ci-dessous restent ouvertes
> mais non bloquantes et ne modifient pas le périmètre P0. Elles sont rattachées
> à la story ou à la release concernée.

| ID | Question | Impact | Recommandation |
|---|---|---|---|
| UXQ-01 | Identité de marque (logo, nom commercial) | Maquettes finales | Utiliser l'identité proposée comme base, remplacer le logo ensuite |
| UXQ-02 | Mode sombre | Confort, batterie | Hors MVP ; évaluer après pilote |
| UXQ-03 | Personnalisation visuelle par tenant | Image de l'école | Logo et nom uniquement au MVP ; couleurs plus tard |
| UXQ-04 | Portail élève au MVP | Scope | P1 ; prioriser parent et enseignants |
| UXQ-05 | Parents sans e-mail | Adoption | Parcours assisté par l'école ; SMS post-MVP |
| UXQ-06 | Écrans de conflit offline | Confiance | Valider les libellés et la résolution avec les enseignants |
| UXQ-07 | Densité des tableaux | Productivité | Mode confortable par défaut, compact activable |
| UXQ-08 | Formulaires d'import | Onboarding | Prévisualisation + rapport d'erreurs ; P1 |
| UXQ-09 | Bulletins : aperçu mobile | Parents | PDF paginé avec zoom ; téléchargement si besoin |
| UXQ-10 | Textes de consentement | Conformité | Validation juridique avant production |
| UXQ-11 | Langue des documents officiels | Conformité | Français uniquement ; formats RDC |
| UXQ-12 | Notifications push détaillées | Vie privée | Contenu minimal uniquement |

---

## 20. Traçabilité et critères de sortie

### 20.1 Traçabilité

| Exigence | Sections UX |
|---|---|
| NFR-008 Accessibilité web | § 13.1 |
| NFR-009 Accessibilité mobile | § 13.2, § 14 |
| NFR-010 États UX | § 11 |
| NFR-011 Localisation | § 12.3 |
| NFR-012 Compatibilité web | § 9.5 |
| NFR-013 Compatibilité mobile | § 14 |
| FR-AUTH | § 7.1, § 8.1, § 15.2 |
| FR-IAM | § 7.3, § 8.2 |
| FR-STD | § 7.4, § 8.8 |
| FR-ATT | § 7.6, § 8.3 |
| FR-NOT / FR-RCP | § 7.7, § 7.8, § 8.4, § 8.5 |
| FR-FIN | § 7.9, § 8.6, § 10.6, § 15.1 |
| FR-PAY | § 7.3, § 8.7, § 15.1 |
| FR-OFF | § 8.3, § 8.9, § 11 |
| FR-RPT | § 7.10, § 10.1 |
| FR-AUD | § 7.3, § 15.1 |

### 20.2 Critères de sortie de la Phase 5

1. Architecture de l'information et navigation par rôle validées.
2. Parcours critiques P0 couverts, y compris offline et conflits.
3. Inventaire des écrans et priorités validé.
4. Wireframes des écrans critiques validés.
5. Design system, tokens, composants et états documentés.
6. Accessibilité WCAG 2.1 AA et adaptations mobiles spécifiées.
7. UX finance, paie, sécurité et confidentialité validées.
8. Plan de tests utilisateurs approuvé.
9. Questions UX bloquantes identifiées ; aucune ne bloque la Phase 6.
10. Product Owner valide explicitement cette phase.

### 20.3 Étape suivante

L'UX/UI est validée par le Product Owner le 2026-10-18 dans le cadre de la
Phase 11 (voir [validation Phase 11](../planning/validation-phase-11.md)). Les
epics, stories, story map, plan de release et backlog sont validés ; le
périmètre MVP est verrouillé. Les questions UX ouvertes restent suivies sans
modifier le périmètre.

> **Statut BMAD** : Phases 1 à 11 validées. Le développement (Phase 12) démarre
> au sprint S1, le 2026-11-09. Aucun code de production n'est écrit avant cette
> date.
