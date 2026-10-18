# Stories — Imports P1, bibliothèque P2 et durcissement P0

> Stories P0 détaillées ; extensions P1/P2 indexées, avec détail dans le fichier du
> domaine concerné. Convention et DoD : [`README.md`](README.md).

---

## E-23 — Imports de données (P1)

### US-23-01 — Fournir un cadre d'import sécurisé

- **Epic** : E-23 · **Priorité** : P1 · **Taille** : L → à découper
- **En tant qu'** administrateur, **je veux** importer un fichier structuré, **afin
  de** reprendre des données existantes.
- **Critères d'acceptation**
  - [ ] Un modèle de fichier est fourni par type d'import.
  - [ ] Le fichier est validé (type réel, taille, colonnes, encodage).
  - [ ] Un aperçu indique lignes valides, rejetées et doublons.
  - [ ] Rien n'est écrit avant confirmation explicite.
  - [ ] L'import est borné au tenant, idempotent et audité.
- **Dépend de** : E-15 (stockage sécurisé).
- **Références** : FR-STD-014, FR-API-007.

### US-23-02 — Importer la structure académique

- **Epic** : E-23 · **Priorité** : P1 · **Taille** : M
- **En tant qu'** administrateur, **je veux** importer niveaux, classes et matières,
  **afin de** configurer rapidement une année.
- **Critères d'acceptation**
  - [ ] Les références entre lignes sont vérifiées.
  - [ ] Les doublons et conflits sont signalés.
  - [ ] Un rapport d'import est téléchargeable.
  - [ ] L'import ne modifie pas les années clôturées.
- **Références** : FR-ACD-001..FR-ACD-018.

### US-23-03 — Importer le personnel et les affectations

- **Epic** : E-23 · **Priorité** : P1 · **Taille** : M
- **En tant que** direction, **je veux** importer les membres du personnel, **afin
  de** gagner du temps.
- **Critères d'acceptation**
  - [ ] Les comptes ne sont pas créés automatiquement sans validation.
  - [ ] Les contrats et affectations invalides sont rejetés.
  - [ ] Les données salariales ne peuvent pas être importées sans permission dédiée.
  - [ ] L'import est audité.
- **Références** : FR-HR-001..FR-HR-007, FR-TCH-003.

### US-23-04 — Importer des notes historiques

- **Epic** : E-23 · **Priorité** : P1 · **Taille** : L → à découper
- **En tant que** direction, **je veux** reprendre des résultats antérieurs, **afin
  de** conserver l'historique.
- **Critères d'acceptation**
  - [ ] L'import cible une année, une classe et une évaluation identifiées.
  - [ ] Les bornes et élèves inconnus sont rejetés ligne à ligne.
  - [ ] Les notes importées ne peuvent pas écraser des notes publiées.
  - [ ] L'origine de l'import est traçable.
- **Références** : FR-NOT-001..FR-NOT-005.

---

## E-24 — Bibliothèque (P2)

### US-24-01 — Cataloguer les ouvrages

- **Epic** : E-24 · **Priorité** : P2 · **Taille** : M
- **Besoin** : enregistrer ouvrages, exemplaires, codes et état, avec recherche et
  import éventuel.
- **Références** : FR-LIB-001.

### US-24-02 — Gérer les prêts et retours

- **Epic** : E-24 · **Priorité** : P2 · **Taille** : M
- **Besoin** : prêter à un élève ou membre du personnel, suivre les retards, conserver
  l'historique et appliquer les permissions du tenant.
- **Références** : FR-LIB-002, FR-LIB-003.

### US-24-03 — Réservations et rappels

- **Epic** : E-24 · **Priorité** : P2 · **Taille** : M
- **Besoin** : réserver un ouvrage indisponible et notifier sa disponibilité via E-16.
- **Références** : FR-LIB-002, FR-NTF-001.

### US-24-04 — Inventaire et rapports de bibliothèque

- **Epic** : E-24 · **Priorité** : P2 · **Taille** : M
- **Besoin** : inventaire, ouvrages perdus/abîmés et rapports d'usage protégés.
- **Références** : FR-LIB-003, FR-LIB-004.

---

## E-25 — Durcissement, performance et préparation production

### US-25-01 — Prouver la performance sous charge

- **Epic** : E-25 · **Priorité** : P0 · **Taille** : M
- **En tant que** plateforme, **je veux** valider les objectifs de performance, **afin
  de** garantir une expérience acceptable.
- **Critères d'acceptation**
  - [ ] Les scénarios couvrent connexion, listes, saisie de notes, génération de
    bulletins et paiements.
  - [ ] Les cibles p95 (< 300 ms lecture, < 800 ms écriture) sont mesurées.
  - [ ] La charge est testée avec plusieurs tenants simultanés.
  - [ ] Les goulots d'étranglement sont documentés et corrigés ou acceptés.
  - [ ] Les listes sont paginées et limitées à 100 éléments.
- **Références** : NFR-001, NFR-002, NFR-003 ; architecture § 15.

### US-25-02 — Durcir la sécurité avant production

- **Epic** : E-25 · **Priorité** : P0 · **Taille** : M
- **En tant que** responsable sécurité, **je veux** un audit adversarial, **afin de**
  réduire les risques avant ouverture.
- **Critères d'acceptation**
  - [ ] Un test d'intrusion est réalisé sur staging.
  - [ ] Les constats critiques et élevés sont corrigés ou acceptés formellement.
  - [ ] Les contrôles OWASP Top 10 sont revus et documentés.
  - [ ] Les secrets, en-têtes, uploads et endpoints sensibles sont vérifiés.
  - [ ] Une revue de la matrice de permissions est réalisée.
- **Références** : NFR-006 ; architecture § 13.

### US-25-03 — Valider sauvegarde, restauration et reprise

- **Epic** : E-25 · **Priorité** : P0 · **Taille** : M
- **En tant que** plateforme, **je veux** prouver la reprise, **afin de** tenir le RPO
  et le RTO.
- **Critères d'acceptation**
  - [ ] Une restauration complète est exécutée sur un environnement isolé.
  - [ ] Les données restaurées sont cohérentes et isolées par tenant.
  - [ ] Le RPO ≤ 15 min et le RTO ≤ 4 h sont mesurés.
  - [ ] La procédure et les responsables sont documentés.
  - [ ] Un exercice de reprise est planifié et tracé.
- **Références** : NFR-005 ; architecture § 16.6.

### US-25-04 — Vérifier parité fonctionnelle et accessibilité

- **Epic** : E-25 · **Priorité** : P0 · **Taille** : M
- **En tant que** Product Owner, **je veux** vérifier la parité et l'accessibilité,
  **afin de** respecter le périmètre MVP.
- **Critères d'acceptation**
  - [ ] Une matrice de parité **utile** web/Android/iOS est renseignée et vérifiée.
  - [ ] Les écrans critiques sont audités WCAG 2.1 AA, TalkBack et VoiceOver.
  - [ ] Les parcours essentiels sont testés sur appareils réels et petits écrans.
  - [ ] Les écarts sont corrigés ou acceptés formellement.
  - [ ] La matrice est archivée avec la recette.
- **Références** : NFR-008, NFR-009, NFR-013 ; PRD § 4.

### US-25-05 — Exploiter la production avec alertes

- **Epic** : E-25 · **Priorité** : P0 · **Taille** : M
- **En tant qu'** équipe d'exploitation, **je veux** des alertes actionnables, **afin
  de** détecter les incidents.
- **Critères d'acceptation**
  - [ ] Les alertes couvrent disponibilité, erreurs, latence, base, files et
    sauvegardes.
  - [ ] Chaque alerte possède un seuil, un propriétaire et une procédure.
  - [ ] Les tableaux de bord excluent les données personnelles.
  - [ ] Une astreinte et un canal d'incident sont définis.
  - [ ] Les incidents sont post-mortem si nécessaire.
- **Références** : NFR-014, NFR-004 ; architecture § 14.

### US-25-06 — Conduire la recette et le go-live

- **Epic** : E-25 · **Priorité** : P0 · **Taille** : M
- **En tant que** Product Owner, **je veux** une recette pilote et une décision de
  lancement, **afin de** réduire le risque de mise en production.
- **Critères d'acceptation**
  - [ ] Un établissement pilote exécute les parcours critiques avec des données
    réalistes.
  - [ ] Les critères de sortie du MVP sont vérifiés (fonctionnel, sécurité,
    performance, sauvegarde, support).
  - [ ] Les incidents bloquants sont corrigés et re-testés.
  - [ ] Le plan de retour arrière et de communication est validé.
  - [ ] La décision de go-live est formellement approuvée.
- **Références** : PRD § 17 ; architecture § 17.

---

## Index consolidé P1/P2

| ID | Epic | Priorité | Intention | Dépend de |
|---|---|---|---|---|
| US-18-05 | E-18 | P1 | Consentements et demandes de droits | QA-11, textes juridiques |
| US-05-07 | E-05 | P1 | Inscription libre-service d'un tenant | Q27 |
| US-05-08 | E-05 | P1 | Tableau de bord SaaS | E-05, E-17 |
| US-07-07 | E-07 | P1 | Import élèves et tuteurs | E-23, E-07 |
| US-09-04 | E-09 | P1 | Substitutions | E-09, E-08 |
| US-09-05 | E-09 | P1 | Export/impression emploi du temps | E-09 |
| US-10-04 | E-10 | P1 | Justificatifs d'absence | E-10 |
| US-10-05 | E-10 | P1 | Rapports d'assiduité | E-10, E-17 |
| US-11-07 | E-11 | P1 | Import de notes | E-23, E-11 |
| US-12-09 | E-12 | P1 | Évolution du format officiel | Spécimen validé |
| US-13-11 | E-13 | P1 | Relances d'impayés | E-13, E-16 |
| US-13-12 | E-13 | P1 | Export comptable | E-13, E-17 |
| US-13-13 | E-13 | P2 | Centres de coût | E-13 |
| US-13-14 | E-13 | P1 | Paiement en ligne via fournisseur | Post-MVP, FR-API-008 |
| US-14-08 | E-14 | P1 | Export paie vers comptabilité | E-14, E-17 |
| US-14-09 | E-14 | P1 | Déclarations sociales/fiscales | Q28 |
| US-16-04 | E-16 | P1 | SMS | Fournisseur SMS |
| US-16-05 | E-16 | P1 | Campagnes et segmentation | E-16, consentements |
| US-17-06 | E-17 | P1 | Tableau de bord personnel/famille | E-17 |
| US-17-07 | E-17 | P2 | Rapports personnalisés | E-17 |
| US-21-10 | E-21 | P1 | Encaissement au guichet en ligne (Android) | E-13, E-20 |
| US-21-11 | E-21 | P1 | Pilotage direction mobile (Android) | E-03, E-17 |
| US-22-10 | E-22 | P1 | Encaissement au guichet en ligne (iOS) | E-13, E-20 |
| US-22-11 | E-22 | P1 | Pilotage direction mobile (iOS) | E-03, E-17 |
| US-23-01 | E-23 | P1 | Cadre d'import sécurisé | E-15 |
| US-23-02 | E-23 | P1 | Import structure académique | E-23 |
| US-23-03 | E-23 | P1 | Import personnel et affectations | E-23 |
| US-23-04 | E-23 | P1 | Import notes historiques | E-23 |
| US-24-01 | E-24 | P2 | Catalogue des ouvrages | E-24 |
| US-24-02 | E-24 | P2 | Prêts et retours | E-24 |
| US-24-03 | E-24 | P2 | Réservations et rappels | E-24, E-16 |
| US-24-04 | E-24 | P2 | Inventaire et rapports | E-24 |

> Les stories P1/P2 non détaillées seront enrichies (critères d'acceptation
> complets, UX et dépendances) avant leur entrée en développement, après validation
> du PO et inscription au plan de release. Les P1 mobiles (`US-21-10/11`,
> `US-22-10/11`) sont déjà détaillées dans `04-mobile.md`.
