# Epics — Phase 6

| Élément | Valeur |
|---|---|
| Statut | **Phase 6 validée (PO)** ; Phase 11 validée (PO, 2026-10-18) — périmètre verrouillé |
| Version | 0.3 — Statut de validation et renvoi vers la Phase 9 |
| Date | 2026-10-17 |
| Portée | Découpage en grands ensembles livrables, dépendances, priorités, critères d'acceptation |
| Hors portée | Stories détaillées (Phase 7), story map (Phase 8), plan de release (Phase 9) |
| Documents liés | [PRD](../requirements/prd.md), [Cas d'utilisation](../requirements/use-cases.md), [Architecture](../architecture/architecture.md), [UX/UI](../ux/ux-design.md), [MVP et release](mvp-release-plan.md) |

> **Règle BMAD** : aucun code de production n'est écrit. Les epics ci-dessous
> décrivent des résultats attendus, pas des tâches techniques détaillées. Chaque
> epic a été décomposé en stories en Phase 7 ; le séquencement de livraison est
> défini en Phase 9.

---

## 1. Objectif de la phase

Transformer le périmètre validé (PRD, modèle, architecture, UX) en **grands
ensembles cohérents**, chacun apportant une valeur identifiable à un ou plusieurs
acteurs, et posant les dépendances nécessaires à un MVP livrable par étapes.

Chaque epic doit pouvoir être :

- planifié et estimé ;
- démontré de bout en bout ;
- testé indépendamment ;
- relié à des exigences PRD et à des écrans UX ;
- livré sans casser l'isolation multi-tenant, la sécurité ou l'audit.

---

## 2. Principes de découpage

| ID | Principe |
|---|---|
| EP-01 | **Valeur observable** : chaque epic produit un résultat utilisable, même si incomplet fonctionnellement |
| EP-02 | **Frontières alignées sur l'architecture** : un epic ne franchit pas les limites d'un module sans nécessité |
| EP-03 | **Socle avant domaine** : identité, rôles, isolation, design system et environnements précèdent les métiers |
| EP-04 | **Isolation incluse, jamais différée** : chaque epic livre ses tests inter-tenant et son audit |
| EP-05 | **Paiements et paie en ligne uniquement** : aucune story offline dans ces epics |
| EP-06 | **Offline limité aux présences et notes** : le socle de synchronisation est isolé |
| EP-07 | **Mobile après les API métier** : les applications consomment un contrat stable |
| EP-08 | **P1/P2 séparés du MVP** : un epic post-MVP est identifié comme tel, pas caché dans un epic P0 |
| EP-09 | **Pas de dépendance circulaire** : les enablers sont livrés avant leurs consommateurs |
| EP-10 | **Critères d'acceptation vérifiables** : chaque epic définit un résultat démontrable |

---

## 3. Vue d'ensemble

| ID | Epic | Priorité | Type | Vague indicative | Dépend de |
|---|---|---|---|---|---|
| E-01 | Socle technique, environnements et CI/CD | P0 | Habilitante | 0 | — |
| E-02 | Identité, sessions et multi-tenant | P0 | Domaine | 0 | E-01, E-19 |
| E-03 | Rôles, permissions et administration des accès | P0 | Domaine | 0 | E-02 |
| E-04 | Isolation multi-tenant et sécurité transverse | P0 | Habilitante | 0 | E-01, E-02, E-03 |
| E-05 | Plateforme SaaS et back-office | P0 | Domaine | 1 | E-04 |
| E-06 | Configuration de l'établissement et structure académique | P0 | Domaine | 1 | E-05 |
| E-07 | Élèves, familles et inscriptions | P0 | Domaine | 2 | E-06 |
| E-08 | Personnel, contrats et affectations | P0 | Domaine | 2 | E-06 |
| E-09 | Emploi du temps et salles | P0 | Domaine | 2 | E-06, E-08 |
| E-10 | Présences | P0 | Domaine | 2 | E-07, E-09 |
| E-11 | Évaluations, notes et résultats | P0 | Domaine | 2 | E-06, E-07, E-08 |
| E-12 | Bulletins `RDC-REF-V1` | P0 | Domaine | 2 | E-11 |
| E-13 | Finances : frais, factures, paiements et dépenses | P0 | Domaine | 2 | E-06, E-07, E-15 |
| E-14 | Paie et contrats | P0 | Domaine | 2 | E-08, E-13, E-15 |
| E-15 | Documents et pièces jointes | P0 | Transverse | 1 | E-01, E-02, E-03, E-04 |
| E-16 | Notifications | P0 | Transverse | 2 | E-10, E-12, E-13 |
| E-17 | Tableaux de bord, rapports et exports | P0/P1 | Transverse | 2 | E-07, E-10, E-11, E-12, E-13, E-14 |
| E-18 | Audit, confidentialité et conformité | P0/P1 | Transverse | 1–2 | E-02, E-03, domaines |
| E-19 | Expérience web transverse et design system | P0 | Habilitante | 0 | E-01 |
| E-20 | Synchronisation offline | P0 | Transverse | 3 | E-10, E-11 |
| E-21 | Application Android | P0 | Plateforme | 3 | E-20, API métier |
| E-22 | Application iOS | P0 | Plateforme | 3 | E-20, API métier |
| E-23 | Import et migration initiale | P1 | Domaine | 4 | E-07, E-08 |
| E-24 | Bibliothèque | P2 | Domaine | 5 | E-07, E-08 |
| E-25 | Durcissement, performance et préparation production | P0 | Habilitante | Continue | Tous |

---

## 4. Carte des dépendances

```mermaid
flowchart TD
  E01[E-01 Socle technique]
  E19[E-19 Expérience web]
  E02[E-02 Identité]
  E03[E-03 Rôles]
  E04[E-04 Isolation]
  E05[E-05 SaaS]
  E15[E-15 Documents]
  E06[E-06 Configuration]
  E07[E-07 Élèves]
  E08[E-08 Personnel]
  E09[E-09 Emploi du temps]
  E10[E-10 Présences]
  E11[E-11 Notes]
  E12[E-12 Bulletins]
  E13[E-13 Finances]
  E14[E-14 Paie]
  E16[E-16 Notifications]
  E17[E-17 Rapports]
  E18[E-18 Audit]
  E20[E-20 Synchronisation]
  E21[E-21 Android]
  E22[E-22 iOS]
  E23[E-23 Import]
  E24[E-24 Bibliothèque]
  E25[E-25 Durcissement]

  E01 --> E19
  E01 --> E02
  E19 --> E02
  E02 --> E03
  E03 --> E04
  E04 --> E05
  E04 --> E15
  E05 --> E06
  E06 --> E07
  E06 --> E08
  E08 --> E09
  E07 --> E10
  E09 --> E10
  E07 --> E11
  E08 --> E11
  E11 --> E12
  E07 --> E13
  E15 --> E13
  E08 --> E14
  E13 --> E14
  E15 --> E14
  E10 --> E16
  E12 --> E16
  E13 --> E16
  E07 --> E17
  E10 --> E17
  E11 --> E17
  E12 --> E17
  E13 --> E17
  E14 --> E17
  E02 --> E18
  E03 --> E18
  E10 --> E20
  E11 --> E20
  E20 --> E21
  E20 --> E22
  E07 --> E23
  E08 --> E23
  E07 --> E24
  E08 --> E24
  E01 --> E25
  E04 --> E25
  E21 --> E25
  E22 --> E25
```

### 4.1 Vagues indicatives

| Vague | Contenu | Résultat attendu |
|---|---|---|
| **0 — Socle** | E-01, E-19, E-02, E-03, E-04 | Un utilisateur peut se connecter, choisir un tenant, recevoir un rôle et agir dans un périmètre isolé |
| **1 — SaaS et configuration** | E-05, E-06, E-15, E-18 | Une école est créée, abonnée, configurée et peut stocker ses premiers documents |
| **2 — Opérations scolaires** | E-07, E-08, E-09, E-10, E-11, E-12, E-13, E-14, E-16, E-17 | L'école gère élèves, personnel, emploi du temps, présences, notes, bulletins, finances et paie |
| **3 — Mobile et offline** | E-20, E-21, E-22 | Enseignants et parents utilisent Android/iOS, dont la saisie hors ligne |
| **4 — Post-MVP P1** | E-23, tranches P1 | Imports, justificatifs, crédits, exports avancés, support access, etc. |
| **5 — Post-MVP P2** | E-24, SMS/WhatsApp, etc. | Bibliothèque et extensions |

> Ce séquencement est **indicatif**. Le plan de release détaillé est produit en
> Phase 9 dans [`mvp-release-plan.md`](mvp-release-plan.md) ; il fait foi pour
> les vagues, les portes et le calendrier.

---

## 5. Détail des epics

### E-01 — Socle technique, environnements et CI/CD

**Objectif** : disposer d'un socle reproductible, sécurisé et observable pour livrer
les modules métier sans dette d'exploitation.

- **Priorité** : P0 — habilitante
- **Dépend de** : —
- **Périmètre**
  - Workspace backend, application web et environnements locaux (PostgreSQL, Redis,
    stockage S3-compatible).
  - Pipeline CI : formatage, lint, tests, build, scan de dépendances, OpenAPI.
  - Déploiement staging automatisé, migrations versionnées, rollback.
  - Health checks, logs structurés, `request_id`, traces, métriques de base.
  - Gestion externalisée des secrets, images Docker non-root.
  - Procédure de sauvegarde/restauration initiale.
- **Hors périmètre** : logique métier, écrans métier, infrastructure de production
  finale.
- **Critères d'acceptation**
  - [ ] Une PR est bloquée si formatage, lint, tests ou build échouent.
  - [ ] Un environnement staging est déployable de façon reproductible.
  - [ ] Les migrations sont exécutées par un job dédié avant l'application.
  - [ ] `/health/live` et `/health/ready` reflètent l'état réel des dépendances.
  - [ ] Logs, traces et métriques de base sont consultables.
  - [ ] Aucun secret n'est présent dans le dépôt.
  - [ ] Une restauration de sauvegarde est documentée et testée en staging.
- **Histoires candidates** : initialiser le workspace ; pipeline CI ; images Docker ;
  health/logs/traces ; migrations ; secrets ; sauvegarde/restauration.

---

### E-02 — Identité, sessions et multi-tenant

**Objectif** : permettre à un utilisateur de se connecter, de choisir son
établissement et d'obtenir une session sécurisée, révocable et strictement liée à un
tenant.

- **Priorité** : P0
- **Dépend de** : E-01, E-19
- **Périmètre**
  - `User`, `TenantMembership`, comptes multi-tenant.
  - Connexion e-mail/mot de passe (Argon2id), vérification d'e-mail, réinitialisation.
  - Sélection et bascule explicite de tenant.
  - Access token court, refresh token rotatif, détection de réutilisation.
  - Déconnexion, liste et révocation des sessions/appareils.
  - MFA TOTP pour rôles sensibles, codes de secours, step-up.
  - Refus immédiat des comptes désactivés, tenants suspendus et tokens révoqués.
- **Hors périmètre** : rôles et permissions détaillés (E-03), OAuth/social, SMS.
- **Critères d'acceptation**
  - [ ] Un utilisateur mono-tenant entre directement dans son établissement.
  - [ ] Un utilisateur multi-tenant choisit explicitement et ne voit jamais deux
        tenants mélangés.
  - [ ] La rotation des refresh tokens et la détection de réutilisation fonctionnent.
  - [ ] Une session révoquée est refusée sans attendre l'expiration du token.
  - [ ] Les rôles sensibles peuvent activer et vérifier le MFA TOTP.
  - [ ] Les messages ne permettent pas d'énumérer les comptes.
  - [ ] Les événements d'authentification sont audités.
- **Histoires candidates** : compte et appartenance ; connexion ; sélection de tenant ;
  refresh/révocation ; MFA ; réinitialisation ; sessions/appareils ; step-up.

---

### E-03 — Rôles, permissions et administration des accès

**Objectif** : donner à chaque acteur exactement les accès nécessaires, sans
escalade et sans dépendance au client.

- **Priorité** : P0
- **Dépend de** : E-02
- **Périmètre**
  - Catalogue de permissions aligné sur le PRD.
  - Rôles système non modifiables et rôles personnalisés.
  - Attribution de rôles avec portée (école, campus, niveau, grade, section, classe).
  - Invitation, création, désactivation et archivage d'utilisateurs.
  - Anti-escalade : on ne peut attribuer que ce que l'on possède.
  - Prise d'effet immédiate des changements de rôle.
  - Audit des attributions, retraits et modifications de rôle.
- **Hors périmètre** : rôles globaux SaaS (E-05), règles métier détaillées des modules.
- **Critères d'acceptation**
  - [ ] Les rôles système sont fournis et leurs permissions ne sont pas modifiables.
  - [ ] Un rôle personnalisé ne peut contenir ni permission SaaS ni permission
        supérieure à celle de son créateur.
  - [ ] Les listes et actions sont filtrées par portée côté serveur.
  - [ ] Le retrait d'un rôle est effectif immédiatement.
  - [ ] Un utilisateur désactivé perd l'accès et son historique est conservé.
  - [ ] Toute attribution/retrait est audité avec acteur, cible et portée.
- **Histoires candidates** : catalogue ; rôles système ; éditeur de rôle ; portées ;
  invitation ; désactivation ; anti-escalade ; audit des accès.

---

### E-04 — Isolation multi-tenant et sécurité transverse

**Objectif** : garantir structurellement qu'aucune donnée d'un tenant ne peut être
lue ou modifiée par un autre, et poser les garde-fous de sécurité communs.

- **Priorité** : P0 — habilitante
- **Dépend de** : E-01, E-02, E-03
- **Note de séquencement** : les politiques RLS et le contexte tenant sont posés dès
  la première table métier de E-02/E-03 ; cet epic garantit la couverture complète,
  les tests croisés et les garde-fous avant E-05.
- **Périmètre**
  - RLS activée et forcée sur les tables métier, contexte transactionnel.
  - Clés composites et contraintes inter-tenant.
  - Wrapper d'accès aux données et interdiction du pool brut.
  - Préfixes tenant pour cache, stockage et jobs.
  - Rate limiting, en-têtes de sécurité, limites de requête, timeouts.
  - Suite de tests d'isolation croisée bloquante en CI.
  - Politique anti-fuite : `404` pour une ressource hors tenant.
- **Hors périmètre** : audit fonctionnel (E-18), upload antivirus (E-15).
- **Critères d'acceptation**
  - [ ] Toutes les tables métier ont `tenant_id` et une politique RLS.
  - [ ] Une requête sans contexte tenant échoue, elle ne retourne pas de lignes.
  - [ ] Aucune clé étrangère ne peut référencer une ligne d'un autre tenant.
  - [ ] Les tests inter-tenant couvrent chaque module exposé et bloquent la CI.
  - [ ] Le cache, le stockage et les jobs ne peuvent pas mélanger deux tenants.
  - [ ] Les endpoints sensibles sont limités en débit et en taille.
- **Histoires candidates** : politiques RLS ; wrapper tenant ; clés composites ; tests
  croisés ; préfixes cache/stockage ; rate limiting ; en-têtes sécurité.

---

### E-05 — Plateforme SaaS et back-office

**Objectif** : permettre à l'éditeur d'accepter, activer, abonner et superviser les
établissements sans accéder implicitement à leurs données métier.

- **Priorité** : P0
- **Dépend de** : E-04
- **Périmètre**
  - Demande publique d'inscription, suivi et décision avec motif.
  - Création du tenant `pending`, activation, suspension, réactivation, archivage.
  - Compte administrateur initial.
  - Plans, périodes d'abonnement, modules inclus.
  - Factures SaaS en USD, réglables en CDF au taux du jour, reçus.
  - Tableau de bord SaaS et statistiques agrégées (P1).
  - Accès support explicite, limité, audité (P1).
  - Séparation des rôles SUPER_ADMIN / SUPER_COMPTABLE.
- **Hors périmètre** : facturation des écoles (E-13), gestion des élèves (E-07).
- **Critères d'acceptation**
  - [ ] Une demande peut être refusée avec motif ou acceptée avec création de tenant.
  - [ ] Un tenant suspendu bloque les connexions métier sans supprimer ses données.
  - [ ] Un plan et une période d'abonnement sont historisés.
  - [ ] Une facture SaaS est numérotée, payable en USD/CDF et reçue.
  - [ ] Un SUPER_ADMIN ne voit aucune donnée métier sans support access tracé.
  - [ ] Les statistiques sont agrégées et ne permettent pas d'identifier un élève.
- **Histoires candidates** : demande publique ; back-office demandes ; cycle de vie
  tenant ; plans/abonnements ; facturation SaaS ; stats ; support access.

---

### E-06 — Configuration de l'établissement et structure académique

**Objectif** : rendre une école opérationnelle pour une année scolaire, avec sa
structure, ses classes et ses cours obligatoires/optionnels.

- **Priorité** : P0
- **Dépend de** : E-05
- **Périmètre**
  - Identité de l'école, logo, contacts, devise de référence.
  - Années scolaires et périodes non chevauchantes.
  - Niveaux, cycles, grades, sections et classes parallèles.
  - Matières, offres par grade/section/année, cours de classe.
  - Cours obligatoires et **optionnels propres à la classe**.
  - Coefficient effectif par cours de classe (> 0).
  - Paramètres de notation, maxima, repêchage, décision et conduite.
  - Salles et créneaux (socle pour E-09).
  - Règles d'unicité, d'archivage et de verrouillage.
  - Assistant de configuration et checklist.
- **Hors périmètre** : affectations enseignantes (E-08), emploi du temps (E-09).
- **Critères d'acceptation**
  - [ ] Une année active et ses périodes peuvent être configurées.
  - [ ] Une classe ne peut exister deux fois pour le même grade/section/parallèle.
  - [ ] Une classe possède une liste de cours adaptée, dont des cours optionnels.
  - [ ] Le coefficient effectif est configurable et validé.
  - [ ] Une structure utilisée ne peut pas être supprimée ; elle est archivée.
  - [ ] La configuration sensible est auditée avec ancienne et nouvelle valeur.
  - [ ] L'assistant empêche l'ouverture d'une période si les prérequis manquent.
- **Histoires candidates** : identité école ; années/périodes ; niveaux/cycles/grades/
  sections ; classes ; matières/offres ; cours de classe optionnels ; notation ;
  salles/créneaux ; checklist.

---

### E-07 — Élèves, familles et inscriptions

**Objectif** : constituer le registre fiable des élèves, de leurs tuteurs et de leur
parcours dans l'établissement.

- **Priorité** : P0
- **Dépend de** : E-06
- **Périmètre**
  - Fiche élève, identité, contacts, photo optionnelle, données médicales sensibles.
  - Matricule configurable ou manuel, unicité active.
  - Tuteurs multiples, relations, contact principal, liaison vérifiée.
  - Inscription annuelle, réinscription, changement de classe, transfert.
  - Statuts d'inscription et historique.
  - Détection de doublons (P1).
  - Documents liés (E-15).
- **Hors périmètre** : notes et présences (E-10/E-11), import massif (E-23).
- **Critères d'acceptation**
  - [ ] Un élève peut être créé et inscrit dans une classe de l'année active.
  - [ ] Une seule inscription active par élève et par année/école.
  - [ ] Un changement de classe conserve l'historique des présences et notes.
  - [ ] Un parent ne voit que ses enfants liés et validés.
  - [ ] Les données médicales ne sont visibles qu'avec la permission dédiée.
  - [ ] L'archivage est possible ; la suppression définitive est bloquée si des
        données existent.
  - [ ] Les opérations sensibles sont auditées.
- **Histoires candidates** : fiche élève ; matricule ; tuteurs ; inscription ;
  réinscription ; changement de classe ; transfert ; doublons ; données médicales.

---

### E-08 — Personnel, contrats et affectations

**Objectif** : gérer les employés, les enseignants et leurs affectations de manière
historisée, y compris les remplacements.

- **Priorité** : P0
- **Dépend de** : E-06
- **Périmètre**
  - Employé sans compte utilisateur, fonction, matricule, statut.
  - Profil enseignant lié ou non à un compte.
  - Contrats, dates, salaire de base, devise, statut, document.
  - Historique des changements de salaire.
  - Affectations par matière/classe/année avec dates et heures.
  - Titulaires (fondamental), enseignants (secondaire), remplacements.
  - Détection des chevauchements et comparaison volume horaire/emploi du temps.
  - Audit et historique par année.
- **Hors périmètre** : paie (E-14), emploi du temps (E-09).
- **Critères d'acceptation**
  - [ ] Un employé peut exister sans compte applicatif.
  - [ ] Un enseignant peut cumuler plusieurs affectations sans doublon.
  - [ ] Les contrats ne se chevauchent pas en violation des règles.
  - [ ] Une substitution crée un historique sans supprimer l'affectation d'origine.
  - [ ] Un enseignant ne peut saisir que pour ses affectations actives.
  - [ ] Les changements de salaire et d'affectation sont audités.
- **Histoires candidates** : employés ; profils enseignants ; contrats ; historique
  salarial ; affectations ; titulaires ; remplacements ; détection de conflits.

---

### E-09 — Emploi du temps et salles

**Objectif** : produire un emploi du temps fiable, sans conflits, consultable par les
enseignants, les classes et les parents.

- **Priorité** : P0
- **Dépend de** : E-06, E-08
- **Périmètre**
  - Salles configurables (nom, capacité, type).
  - Créneaux réutilisables par école/niveau.
  - Entrées liant classe, matière, enseignant, salle et période de validité.
  - Détection des conflits enseignant, classe et salle.
  - Vues classe, enseignant, salle, parent/élève.
  - Publication et événement de notification (P1).
  - Substitution ponctuelle (P1).
- **Hors périmètre** : optimisation automatique d'emploi du temps.
- **Critères d'acceptation**
  - [ ] Un conflit enseignant, classe ou salle est bloqué à l'enregistrement.
  - [ ] Un emploi du temps publié est consultable par les rôles autorisés.
  - [ ] Les vues parent/élève ne montrent que la classe de l'enfant.
  - [ ] Une substitution ne modifie pas l'emploi du temps d'origine.
  - [ ] Les modifications sont auditées.
- **Histoires candidates** : salles ; créneaux ; éditeur ; conflits ; vues ;
  publication ; substitution.

---

### E-10 — Présences

**Objectif** : permettre une prise de présences rapide et fiable, corrigeable avec
traçabilité, et exploitable par la vie scolaire.

- **Priorité** : P0
- **Dépend de** : E-07, E-09
- **Périmètre**
  - Sessions par classe, date et créneau.
  - Statuts présent, absent, absent justifié, retard ; motif.
  - Un enregistrement par élève et par session.
  - Droits de l'enseignant affecté et du surveillant.
  - Correction motivée et auditée ; verrouillage de session.
  - Justificatifs d'absence avec pièce jointe (P1).
  - Émission d'événements d'absence, dont la livraison est assurée par E-16 (P1).
  - Statistiques par élève/classe/période (P1).
  - Règles de clôture d'année.
- **Hors périmètre** : saisie offline mobile (E-20/E-21/E-22).
- **Critères d'acceptation**
  - [ ] Une session peut être créée et complétée pour toute la classe.
  - [ ] Un élève ne peut avoir qu'un enregistrement par session.
  - [ ] Un enseignant non affecté ne peut pas saisir la session.
  - [ ] Une correction exige un motif, une permission et produit un audit.
  - [ ] Une session verrouillée ou une année clôturée bloque la modification.
  - [ ] Les statistiques respectent la portée et le tenant.
- **Histoires candidates** : session ; feuille de présence ; correction ; verrouillage ;
  justificatifs ; événements d'absence ; statistiques.

---

### E-11 — Évaluations, notes et résultats

**Objectif** : saisir des notes justes, calculer des résultats pondérés et publier
des notes contrôlées.

- **Priorité** : P0
- **Dépend de** : E-06, E-07, E-08
- **Périmètre**
  - Types d'évaluation, catégories, schémas et maxima.
  - Évaluations par matière/classe/période avec note maximale.
  - Saisie et validation des notes, commentaires.
  - Calcul des moyennes par matière et générale selon coefficients/poids.
  - Gestion des élèves non évalués selon la règle configurée (P1).
  - Publication/masquage des notes.
  - Corrections après validation avec motif et audit.
  - Résultats et notes manquantes.
- **Hors périmètre** : bulletins (E-12), saisie offline (E-20).
- **Critères d'acceptation**
  - [ ] Une note hors barème est refusée.
  - [ ] Un enseignant ne peut saisir que pour son affectation et une période ouverte.
  - [ ] Les notes publiées sont en lecture seule.
  - [ ] Toute correction est auditée avec ancienne/nouvelle valeur.
  - [ ] Les moyennes sont pondérées et calculées sans arrondi intermédiaire.
  - [ ] Les parents/élèves ne voient que les notes publiées.
- **Histoires candidates** : schéma d'évaluation ; évaluations ; saisie notes ;
  validation ; résultats ; corrections ; publication.

---

### E-12 — Bulletins `RDC-REF-V1`

**Objectif** : produire et publier des bulletins conformes au format de référence,
adaptatifs, immuables après publication et compris par les familles.

- **Priorité** : P0
- **Dépend de** : E-11
- **Périmètre**
  - Modèle versionné `RDC-REF-V1`, en-tête, signatures, QR.
  - Génération à partir des cours actifs, y compris optionnels.
  - Maxima, coefficients effectifs, TJ, examens, repêchage, totaux.
  - Pourcentage semestriel et annuel pondéré, une décimale.
  - Rang et ex æquo alphabétique.
  - Brouillon, prévisualisation A4, publication et événement de notification.
  - Snapshot complet ; immuabilité ; avenants.
  - Accès parent/élève aux bulletins publiés.
  - Paramètres de modèle (P1).
- **Hors périmètre** : gestion de l'Examen d'État (P2).
- **Critères d'acceptation**
  - [ ] Le bulletin s'adapte au nombre de cours et aux cours optionnels.
  - [ ] Les coefficients, maxima et formules utilisés sont visibles et snapshotés.
  - [ ] Les pourcentages affichés sont arrondis à une décimale.
  - [ ] Les ex æquo sont départagés alphabétiquement.
  - [ ] Un bulletin publié ne peut pas être modifié ; seul un avenant est possible.
  - [ ] Le PDF A4 est fidèle, paginé et vérifiable par QR.
  - [ ] Seuls les parents liés et les élèves concernés voient le bulletin publié.
  - [ ] La publication est auditée et émet un événement de notification.
- **Histoires candidates** : template ; génération ; contrôles ; aperçu PDF ;
  classement ; publication ; avenant ; accès parent ; paramètres.

---

### E-13 — Finances : frais, factures, paiements et dépenses

**Objectif** : sécuriser les recettes de l'école, la facturation, les encaissements
bi-devise et les dépenses, sans perte ni double comptage.

- **Priorité** : P0
- **Dépend de** : E-06, E-07, E-15
- **Périmètre**
  - Types de frais, règles d'applicabilité, échéanciers.
  - Factures individuelles et en masse, numérotation par tenant.
  - Réductions, exonérations, bourses (P1).
  - Paiements, affectation à une ou plusieurs factures, contrôle des soldes.
  - USD/CDF, taux saisi/validé, snapshot et équivalent.
  - Reçus PDF et impression.
  - Trop-perçu, crédit, remboursement (P1).
  - Dépenses, justificatifs et circuit d'approbation (P0/P1).
  - Impayés, relances et rapports financiers (E-17).
  - Caisse et clôture (P1).
- **Hors périmètre** : paie (E-14), paiements en ligne automatisés (P2).
- **Critères d'acceptation**
  - [ ] Une facture émise est numérotée, immuable et annulable par contre-écriture.
  - [ ] Un paiement est idempotent et ne peut pas dépasser le solde affecté.
  - [ ] Le taux appliqué et l'équivalent sont figés et visibles.
  - [ ] Aucune opération financière n'est disponible hors ligne.
  - [ ] Un reçu est généré et retrouvable.
  - [ ] Les permissions financières et la séparation des tâches sont vérifiées côté
        serveur.
  - [ ] Toute opération sensible est auditée.
- **Histoires candidates** : frais ; factures ; génération en masse ; paiement ;
  affectation ; taux ; reçu ; dépenses ; impayés ; crédits/remboursements.

---

### E-14 — Paie et contrats

**Objectif** : calculer, approuver et payer les salaires une seule fois, avec
séparation des responsabilités et documents traçables.

- **Priorité** : P0
- **Dépend de** : E-08, E-13, E-15
- **Périmètre**
  - Salaire de base, primes, retenues, avances et pièces.
  - Cycles de paie brouillon → vérifié → approuvé → payé → clôturé.
  - Calcul détaillé par employé, y compris sans compte applicatif.
  - Approbation avec `payroll.approve`, anti-auto-approbation et step-up.
  - Paiement unique, multi-devise, taux et équivalent.
  - Bulletins de paie PDF, historique et exports (P1).
  - Cotisations/impôts paramétrables (P1), sans télé-déclaration.
- **Hors périmètre** : paie légale automatisée complète (Q28).
- **Critères d'acceptation**
  - [ ] Un cycle validé est immuable ; une annulation est motivée et auditée.
  - [ ] Un créateur ne peut pas approuver son propre cycle.
  - [ ] Un cycle ne peut être payé deux fois.
  - [ ] Les employés sans compte apparaissent dans tous les états.
  - [ ] Les bulletins PDF sont stockés et accessibles selon permission.
  - [ ] Les montants, taux et devises sont cohérents avec E-13.
- **Histoires candidates** : composants salariaux ; avances ; cycle ; calcul ;
  vérification ; approbation ; paiement ; bulletins ; exports.

---

### E-15 — Documents et pièces jointes

**Objectif** : stocker et servir des documents de façon privée, contrôlée et
traçable.

- **Priorité** : P0
- **Dépend de** : E-01, E-02, E-03, E-04
- **Périmètre**
  - Upload par URL pré-signée, limites de type et de taille.
  - Antivirus et quarantaine, suppression des métadonnées.
  - Métadonnées, liens élève/employé/classe/paiement.
  - Téléchargement par URL signée courte.
  - Documents sensibles, permissions dédiées et audit d'accès.
  - Documents générés (bulletins, reçus, paies) archivés.
  - Suppression logique et politique de conservation.
- **Hors périmètre** : GED avancée, OCR, signature électronique.
- **Critères d'acceptation**
  - [ ] Aucun fichier n'est accessible publiquement.
  - [ ] Un type ou une taille non autorisés sont rejetés avant stockage.
  - [ ] Un fichier infecté est mis en quarantaine et jamais servi.
  - [ ] L'accès exige permission et lien métier valides.
  - [ ] Un document sensible produit un audit à la consultation.
  - [ ] Les documents générés sont retrouvables et liés à leur source.
- **Histoires candidates** : upload ; finalisation ; analyse ; métadonnées ; liens ;
  téléchargement ; documents sensibles ; archivage.

---

### E-16 — Notifications

**Objectif** : informer les bons acteurs au bon moment sans divulguer de données
sensibles et sans dépendre d'un canal unique.

- **Priorité** : P0 (in-app/e-mail), P1 (push détaillé, templates)
- **Dépend de** : E-02, E-10, E-12, E-13
- **Périmètre**
  - Notifications in-app, e-mail transactionnel, push FCM/APNs.
  - Événements : absence, publication de bulletin, paiement enregistré, échéance.
  - Centre de notifications, lu/non lu, liens directs.
  - Templates français journalisés (P1).
  - Préférences (P2), communications obligatoires non désactivables.
  - Contenu push minimal, sans notes, montants détaillés ni données médicales.
  - Isolation tenant/enfant et journal d'envoi.
- **Hors périmètre** : SMS/WhatsApp (P2), messagerie interne (P2).
- **Critères d'acceptation**
  - [ ] Une notification d'absence ne part que vers les tuteurs liés.
  - [ ] Aucun contenu ne mélange deux enfants ou deux tenants.
  - [ ] Les échecs sont réessayés et visibles dans les logs.
  - [ ] Les notifications obligatoires ne peuvent pas être désactivées.
  - [ ] Le centre in-app reste accessible même si e-mail/push échouent.
- **Histoires candidates** : centre in-app ; e-mail ; push ; événements absence/
  bulletin/paiement/échéance ; templates ; préférences ; journal.

---

### E-17 — Tableaux de bord, rapports et exports

**Objectif** : donner aux directions et aux comptables une vision fiable et
exportable de l'activité, sans agrégation inter-tenant.

- **Priorité** : P0 (rapports essentiels), P1 (tableaux de bord avancés)
- **Dépend de** : E-07, E-10, E-11, E-12, E-13, E-14
- **Périmètre**
  - Tableau de bord adapté au rôle (P1).
  - Effectifs par niveau/classe/section/genre.
  - Présences et absences par période.
  - Résultats, moyennes, taux de réussite, distribution.
  - Finances : encaissements, impayés, dépenses, masse salariale, USD/CDF.
  - Filtres par année, période, classe, portée.
  - Exports CSV/XLSX/PDF respectant permissions et filtres.
  - Exports volumineux asynchrones avec suivi (P1).
- **Hors périmètre** : analytique avancée, BI (P3).
- **Critères d'acceptation**
  - [ ] Chaque rapport est filtré par tenant et portée.
  - [ ] Aucun rapport ne permet de déduire des données d'un autre tenant.
  - [ ] Les montants affichent la devise et le taux pertinents.
  - [ ] Un export reproduit exactement les filtres affichés.
  - [ ] Un export volumineux ne bloque pas l'interface.
  - [ ] Les graphiques ont une alternative textuelle.
- **Histoires candidates** : rapports effectifs ; présences ; résultats ; finances ;
  exports ; exports asynchrones ; tableaux de bord.

---

### E-18 — Audit, confidentialité et conformité

**Objectif** : garantir que les actions sensibles sont traçables, que les données
personnelles sont protégées et que les droits des personnes sont respectés.

- **Priorité** : P0 (audit), P1 (consentements et droits)
- **Dépend de** : E-02, E-03, domaines
- **Note de séquencement** : le cœur d'écriture d'audit est posé avec le socle
  E-02/E-03/E-04 ; cet epic finalise la couverture de tous les domaines, l'UI,
  l'export et les obligations de confidentialité.
- **Périmètre**
  - Journal append-only, consultation filtrable, export.
  - Couverture 100 % des actions sensibles définies par le PRD.
  - Audit SaaS séparé.
  - Conservation et rétention configurables.
  - Consentement parental historisé (P1).
  - Demandes d'accès/correction (P1).
  - Masquage et accès audité aux données médicales.
  - Impact PRD : permissions `consent.manage` et `privacy.request.manage` à valider.
- **Hors périmètre** : certification légale, DPO externe.
- **Critères d'acceptation**
  - [ ] Chaque action sensible produit une entrée complète et immuable.
  - [ ] Un utilisateur ne peut ni modifier ni supprimer ses traces.
  - [ ] L'audit est consultable par tenant et par rôle autorisé.
  - [ ] Les exports d'audit respectent la rétention et les permissions.
  - [ ] Les consentements et demandes sont historisés, avec preuve et date.
  - [ ] Les textes de consentement sont validés juridiquement avant production.
- **Histoires candidates** : journal ; couverture des actions ; UI audit ; export ;
  retention ; consentements ; demandes d'accès/correction ; masquage médical.

---

### E-19 — Expérience web transverse et design system

**Objectif** : offrir une expérience web cohérente, accessible et rapide, servant
tous les modules.

- **Priorité** : P0
- **Dépend de** : E-01
- **Périmètre**
  - Coque web, navigation par rôle, barre de contexte tenant/année.
  - Design system : tokens, couleurs, typographie, espacements, composants.
  - États chargement/vide/erreur/permission/hors ligne/lecture seule.
  - Responsive 360 px+, densité confortable/compacte.
  - Accessibilité WCAG 2.1 AA, clavier, lecteurs d'écran.
  - Aide contextuelle et messages français.
  - Le socle (tokens, coque, composants, états) précède E-02 ; l'intégration
    complète de la navigation par rôle est finalisée avec E-03. Les écrans de
    profil, sessions et notifications sont livrés respectivement par E-02 et E-16.
- **Hors périmètre** : mode sombre (post-MVP), personnalisation de couleurs tenant.
- **Critères d'acceptation**
  - [ ] La navigation ne montre que les sections autorisées.
  - [ ] Le contexte tenant/année/classe est toujours identifiable.
  - [ ] Les composants ont tous leurs états documentés.
  - [ ] Le parcours clavier et lecteur d'écran est utilisable.
  - [ ] L'interface reste utilisable à 360 px et avec zoom 200 %.
  - [ ] Aucune couleur ou taille n'est codée en dur hors tokens.
- **Histoires candidates** : coque ; navigation ; tokens ; composants de base ;
  formulaires ; tableaux ; états ; accessibilité ; aide contextuelle.

---

### E-20 — Synchronisation offline

**Objectif** : permettre aux enseignants de saisir présences et notes sans réseau,
avec idempotence, conflits explicites et sécurité locale.

- **Priorité** : P0
- **Dépend de** : E-10, E-11
- **Périmètre**
  - Contrat de synchronisation push/pull, lots bornés.
  - File locale persistante avec états `PENDING`, `SYNCING`, `SYNCED`, `FAILED`.
  - Clé d'idempotence et `client_mutation_id`.
  - Détection de conflit par version serveur.
  - Politique de résolution par domaine et écran de conflit.
  - Purge à la déconnexion/changement de tenant/révocation.
  - Observabilité des échecs et conflits.
  - Périmètre strict : présences et notes ; jamais finance/paie.
- **Hors périmètre** : offline administratif complet (P3), offline finance/paie.
- **Critères d'acceptation**
  - [ ] Une mutation rejouée ne crée pas de doublon.
  - [ ] Un lot retourne un statut par mutation, jamais un succès ambigu.
  - [ ] Un conflit affiche la valeur serveur et exige une résolution autorisée.
  - [ ] Le cache local est purgé au changement de tenant et à la déconnexion.
  - [ ] Aucune donnée d'un autre enfant/tenant n'est accessible hors ligne.
  - [ ] Les opérations financières sont explicitement indisponibles hors ligne.
- **Histoires candidates** : file locale ; push/pull ; idempotence ; conflits ;
  centre de synchronisation ; purge ; observabilité ; tests de chaos.

---

### E-21 — Application Android

**Objectif** : fournir aux enseignants, surveillants, parents et à la direction une
application Android native fiable, y compris en réseau faible.

- **Priorité** : P0
- **Dépend de** : E-20, API métier, E-16
- **Périmètre**
  - Coque native Compose/Material 3, navigation par rôle.
  - Connexion, choix du tenant, MFA, biométrie.
  - Enseignant : ma journée, présences, notes, synchronisation.
  - Surveillant : appel et consultation des classes autorisées.
  - Parent : enfants, notes publiées, bulletins, absences, emploi du temps, frais/
        reçus/soldes, documents, notifications.
  - Écran de conflit et centre de synchronisation.
  - Keystore, écran de confidentialité, purge locale.
  - FCM, accessibilité TalkBack, Android 8.0 (API 26) minimum acté, cible récente.
  - P1 : encaissement au guichet en ligne et pilotage de direction mobile.
- **Hors périmètre** : paie, configuration système et provisioning ; toute opération
  financière hors ligne.
- **Critères d'acceptation**
  - [ ] Les parcours critiques fonctionnent en ligne et hors ligne selon le périmètre.
  - [ ] Un parent ne voit que ses enfants liés.
  - [ ] Les tokens sont stockés dans le Keystore, jamais en clair.
  - [ ] Les notifications push ne divulguent pas de données sensibles.
  - [ ] L'application respecte les tailles de police et TalkBack.
  - [ ] Le changement de tenant purge les données locales.
- **Histoires candidates** : coque ; auth ; ma journée ; présences offline ; notes
  offline ; parent ; vie scolaire ; sync ; notifications ; sécurité ; accessibilité ;
  encaissement en ligne (P1) ; pilotage direction (P1).

---

### E-22 — Application iOS

**Objectif** : fournir la même valeur sur iOS, avec les conventions natives et la
même sécurité.
- **Priorité** : P0
- **Dépend de** : E-20, API métier, E-16
- **Périmètre**
  - SwiftUI, navigation native, Dynamic Type, VoiceOver.
  - Connexion, tenant, MFA, Face ID/Touch ID.
  - Enseignant : journée, présences, notes, synchronisation.
  - Surveillant : appel et consultation des classes autorisées.
  - Parent : enfants, notes, bulletins, absences, emploi du temps, frais/reçus/
        soldes, documents, notifications.
  - Keychain, protection des fichiers, écran de confidentialité.
  - APNs, BackgroundTasks, iOS 16 minimum acté, cible récente.
  - P1 : encaissement au guichet en ligne et pilotage de direction mobile.
- **Hors périmètre** : paie, configuration système et provisioning ; toute opération
  financière hors ligne.
- **Critères d'acceptation**
  - [ ] Les parcours critiques fonctionnent en ligne et hors ligne selon le périmètre.
  - [ ] Les tokens sont stockés dans le Keychain.
  - [ ] Le contenu sensible est masqué dans le sélecteur d'applications.
  - [ ] Les notifications ne divulguent pas de données sensibles.
  - [ ] VoiceOver et Dynamic Type sont pris en charge.
  - [ ] Le changement de tenant purge les données locales.
- **Histoires candidates** : coque ; auth ; journée ; présences offline ; notes
  offline ; parent ; vie scolaire ; sync ; notifications ; sécurité ; accessibilité ;
  encaissement en ligne (P1) ; pilotage direction (P1).

---

### E-23 — Import et migration initiale

**Objectif** : faciliter la mise en service d'une école disposant déjà de fichiers
Excel/CSV, sans import silencieusement partiel.

- **Priorité** : P1
- **Dépend de** : E-07, E-08
- **Périmètre**
  - Modèles Excel/CSV documentés pour élèves, parents, personnel et classes.
  - Prévisualisation, validation ligne par ligne, rapport d'erreurs.
  - Import idempotent, tenant-scoped, avec journal.
  - Gestion des doublons et des dépendances (classe, tuteur).
  - Aucune écriture partielle non signalée.
- **Hors périmètre** : migration automatique depuis un autre logiciel sans fichier
  standard.
- **Critères d'acceptation**
  - [ ] Un fichier invalide est rejeté avec un rapport exploitable.
  - [ ] Une prévisualisation montre exactement ce qui sera créé/modifié.
  - [ ] Un import interrompu ne laisse pas un état incohérent non signalé.
  - [ ] Les imports sont audités et limités aux permissions.
- **Histoires candidates** : modèle ; upload ; prévisualisation ; validation ;
  import ; rapport ; audit.

---

### E-24 — Bibliothèque

**Objectif** : gérer le catalogue et les prêts, en post-MVP.

- **Priorité** : P2
- **Dépend de** : E-07, E-08
- **Périmètre**
  - Catalogue, exemplaires, prêts, retours, échéances, retards.
  - Usagers élèves/employés, pénalités configurables comme frais.
  - Inventaire et exports.
- **Hors périmètre** : réservation en ligne avancée, RFID.
- **Critères d'acceptation**
  - [ ] Un prêt est lié à un usager et un exemplaire disponibles.
  - [ ] Un retour libère l'exemplaire et met à jour l'historique.
  - [ ] Les retards sont signalés et exportables.
  - [ ] Les accès respectent permissions et tenant.
- **Histoires candidates** : catalogue ; exemplaires ; prêt ; retour ; retards ;
  inventaire ; exports.

---

### E-25 — Durcissement, performance et préparation production

**Objectif** : démontrer que le produit respecte ses engagements de sécurité,
d'isolation, de performance et de résilience avant la mise en production.

- **Priorité** : P0 — continue et finale
- **Dépend de** : tous les epics
- **Périmètre**
  - Revue OWASP Top 10, tests d'authentification, uploads, rate limiting.
  - Suite inter-tenant complète et tests de non-régression.
  - Tests de charge : présences, notes, paiements, bulletins.
  - Vérification p95 lectures/écritures, pagination, exports.
  - Sauvegarde/restauration, PITR, RPO/RTO.
  - Runbooks incident, supervision, alertes.
  - Audit d'accessibilité web et mobile.
  - Export complet d'un tenant.
  - Préparation des releases mobile et web.
- **Hors périmètre** : certification externe, audit de conformité formel.
- **Critères d'acceptation**
  - [ ] Tous les tests inter-tenant passent ; aucune fuite connue.
  - [ ] Les budgets de performance sont mesurés et respectés ou documentés.
  - [ ] Une restauration réelle est réussie dans le délai RTO.
  - [ ] Les alertes et runbooks couvrent les incidents critiques.
  - [ ] L'audit d'accessibilité ne révèle aucun bloquant WCAG AA.
  - [ ] La checklist de mise en production est complète et approuvée.
- **Histoires candidates** : tests sécurité ; charge ; sauvegarde/restauration ;
  runbooks ; observabilité ; accessibilité ; export tenant ; checklist release.

---

## 6. Règles transverses applicables à chaque epic

Chaque epic doit démontrer, dans ses critères d'acceptation :

| Règle | Vérification |
|---|---|
| Isolation tenant | Tests croisés, RLS, aucune donnée inter-tenant |
| Permissions | Contrôle serveur, portée, anti-escalade |
| Audit | Actions sensibles tracées, immuables |
| Idempotence | Mutations sensibles et jobs rejouables |
| Français | Libellés, messages, formats |
| Accessibilité | Web WCAG 2.1 AA, mobile TalkBack/VoiceOver |
| États UX | Chargement, vide, erreur, permission, offline si pertinent |
| Observabilité | Logs, métriques, traces, `request_id` |
| Secrets | Aucun secret dans le code ou les logs |
| Performance | Pagination, bornes, index, pas de N+1 |
| Documentation | OpenAPI, décisions, runbook si pertinent |

---

## 7. Traçabilité PRD → epics

| Domaine PRD | Epics |
|---|---|
| FR-SAAS | E-05, E-18 |
| FR-SBS | E-05, E-13 |
| FR-TNT | E-06 |
| FR-ACD | E-06, E-09 |
| FR-IAM | E-02, E-03, E-18 |
| FR-HR | E-08, E-14 |
| FR-PAY | E-14 |
| FR-STD | E-07, E-23 |
| FR-TCH | E-08, E-09 |
| FR-ATT | E-10, E-20, E-21, E-22 |
| FR-EXM / FR-NOT | E-11, E-20, E-21, E-22 |
| FR-RCP | E-12 |
| FR-TTB | E-09 |
| FR-LIB | E-24 |
| FR-FIN | E-13, E-17 |
| FR-NTF | E-16 |
| FR-DOC | E-15 |
| FR-RPT | E-17 |
| FR-AUD | E-18 |
| FR-AUTH | E-02, E-03, E-18 |
| FR-OFF | E-20, E-21, E-22 |
| FR-API | E-01, E-04, tous |
| NFR-001..003 | E-01, E-17, E-25 |
| NFR-004..005 | E-01, E-25 |
| NFR-006..007 | E-04, E-15, E-18, E-25 |
| NFR-008..010 | E-19, E-21, E-22 |
| NFR-011..013 | E-19, E-21, E-22 |
| NFR-014..016 | E-01, E-25 |
| NFR-017..020 | E-01, E-17, E-25 |

---

## 8. Risques et points ouverts

### 8.1 Risques

| ID | Risque | Impact | Mitigation |
|---|---|---|---|
| ER-01 | E-12 dépend fortement de E-11 et du format officiel | Retard bulletins | Prototype de rendu et validation PO dès que les notes sont stables |
| ER-02 | E-13/E-14 financièrement critiques | Erreurs coûteuses | Idempotence, séparation des tâches, tests de propriétés, revue comptable |
| ER-03 | Offline E-20 complexe | Conflits, perte de confiance | Périmètre limité, tests de chaos, UX de conflit validée |
| ER-04 | E-21/E-22 retardent la parité | Adoption mobile | API stable, lots verticalisés, tests sur appareils réels |
| ER-05 | Règles de paie RDC non validées (Q28) | Calculs incorrects | Paramétrage, expert-comptable, aucune règle codée en dur |
| ER-06 | Permissions confidentialité absentes du PRD (QA-11) | Blocage conformité | Mise à jour PRD avant E-18 P1 |
| ER-07 | Hébergement/localisation (Q6) | Production | **Résolu (PO)** : AWS `af-south-1` ; conformité juridique avant production |
| ER-08 | Version minimale mobile (Q30) | Couverture appareils | **Résolu (PO)** : Android API 26+, iOS 16 ; vérifier le parc en recette |
| ER-09 | Périmètre P1 qui déborde dans le MVP | Retard | Critères de priorité stricts, Phase 9 |
| ER-10 | Imports réels sales | Onboarding difficile | Prévisualisation, rapports, itérations avec écoles pilotes |

### 8.2 Points ouverts

| ID | Sujet | Impact | Recommandation |
|---|---|---|---|
| EO-01 | Tableaux de bord : P0 simple ou P1 complet | Scope | Tableau de bord minimal P0, indicateurs avancés P1 |
| EO-02 | Portail élève au MVP | Scope | P1, après parents et enseignants |
| EO-03 | Import élèves P1 | Onboarding | Garder P1 ; parcours manuel au MVP |
| EO-04 | Permissions consentement/droits | Conformité | Valider l'ajout au PRD (QA-11) |
| EO-05 | Fournisseur e-mail/push | Notifications | Choisir avant E-16 |
| EO-06 | Moteur PDF | Bulletins | Spike avant E-12 |
| EO-07 | Règles de paie et frais RDC | Finances/paie | Expertise comptable avant E-13/E-14 |
| EO-08 | Bibliothèque P2 | Scope | Confirmer le report |
| EO-09 | Mode sombre et personnalisation | Design | Post-MVP |
| EO-10 | Tests utilisateurs réels | Validation | Planifier avant développement des écrans critiques |

---

## 9. Critères de sortie de la Phase 6

1. Tous les domaines P0 du PRD sont couverts par au moins un epic.
2. Chaque epic a un objectif, un périmètre, des dépendances et des critères
   d'acceptation vérifiables.
3. Les dépendances sont acycliques et les enablers sont identifiés.
4. Les epics P0/P1/P2 sont distingués.
5. Les règles transverses (isolation, audit, permissions, accessibilité, offline)
   sont intégrées à chaque epic concerné.
6. Les risques et points ouverts sont documentés ; aucun ne bloque la Phase 7.
7. Le Product Owner valide explicitement la liste et le découpage des epics.

### 9.1 Étape suivante

Les epics ont été décomposés en stories détaillées (Phase 7), cartographiés avec
leurs dépendances (Phase 8), séquencés dans le plan de release (Phase 9) et
estimés puis validés dans le backlog développeur (Phases 10 et 11). Aucun
développement ne commence avant validation des phases et du backlog concernés.

> **Statut BMAD** : Phases 1 à 11 validées ; périmètre MVP verrouillé par le
> [procès-verbal Phase 11](validation-phase-11.md). Le développement (Phase 12)
> démarre au sprint S1, le 2026-11-09. Aucun code de production n'est écrit avant
> cette date.
