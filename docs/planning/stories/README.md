# Stories — Phase 7

| Élément | Valeur |
|---|---|
| Statut | **Phases 7 à 11 validées (PO, 2026-10-18)** — périmètre MVP verrouillé ; voir [validation Phase 11](../validation-phase-11.md) |
| Version | 0.4 |
| Date | 2026-10-17 |
| Portée | Stories détaillées du périmètre P0 ; index des stories P1/P2 |
| Hors portée | Backlog développeur estimé (Phase 10) |
| Documents liés | [MVP et release](../mvp-release-plan.md), [Story map](../story-map.md), [Epics](../epics.md), [PRD](../../requirements/prd.md), [UX/UI](../../ux/ux-design.md), [Architecture](../../architecture/architecture.md) |

> **Règle BMAD** : aucun code de production n'est écrit. Les stories décrivent des
> comportements attendus et des critères d'acceptation vérifiables. Elles ne
> contiennent ni implémentation détaillée, ni migration, ni code.

---

## 1. Organisation

| Fichier | Contenu |
|---|---|
| [`README.md`](README.md) | Conventions, Definition of Ready/Done, règles transverses |
| [`01-foundation.md`](01-foundation.md) | Socle, web transverse, identité, rôles, isolation, audit |
| [`02-academic.md`](02-academic.md) | SaaS, configuration, élèves, personnel, emploi du temps, présences, notes, bulletins, documents |
| [`03-finance.md`](03-finance.md) | Finances, paie, notifications, rapports |
| [`04-mobile.md`](04-mobile.md) | Synchronisation, Android, iOS |
| [`05-post-mvp.md`](05-post-mvp.md) | Imports P1, bibliothèque P2, durcissement et préparation production |

Les stories P0 sont détaillées. Les stories P1/P2 sont listées avec leur intention,
leurs dépendances et un renvoi vers la vague concernée ; elles seront détaillées
avant leur entrée en développement.

---

## 2. Conventions

### 2.1 Identifiants

- `US-{epic}-{numéro}` : story utilisateur.
- `EN-{epic}-{numéro}` : story habilitante (technique/infrastructure).
- Les identifiants ne sont jamais réutilisés.

### 2.2 Priorités

| Priorité | Sens |
|---|---|
| P0 | Nécessaire au MVP |
| P1 | Important, post-MVP immédiat |
| P2 | Extension ultérieure |

### 2.3 Tailles indicatives

| Taille | Sens |
|---|---|
| XS | Quelques heures, très faible incertitude |
| S | 1–2 jours, faible incertitude |
| M | 3–5 jours, incertitude modérée |
| L | > 5 jours, **à découper avant le sprint** |

Les tailles sont provisoires ; l'estimation en points sera faite en Phase 10 avec
l'équipe.

### 2.4 Format d'une story

Chaque story contient :

- identifiant, titre, epic, priorité et taille ;
- rôle, besoin et valeur ;
- critères d'acceptation vérifiables ;
- dépendances ;
- références PRD/UX ;
- impacts transverses (tenant, permissions, audit, offline, accessibilité) lorsque
  pertinents.

---

## 3. Definition of Ready (DoR)

Une story n'entre en développement que si :

- [ ] Le rôle, le besoin et la valeur sont explicites.
- [ ] Les critères d'acceptation sont testables et non ambigus.
- [ ] L'écran ou le parcours UX est disponible et validé.
- [ ] Les dépendances sont identifiées et levées ou planifiées.
- [ ] Les règles métier sont référencées et non inventées.
- [ ] L'impact tenant, permission, audit, offline et accessibilité est identifié.
- [ ] La story tient dans un sprint ou est découpée.
- [ ] Les données de test et scénarios limites sont identifiés.
- [ ] Le Product Owner a priorisé la story.

---

## 4. Definition of Done (DoD) globale

Une story est terminée lorsque :

- [ ] Les critères d'acceptation sont démontrés.
- [ ] Les tests unitaires et d'intégration pertinents passent.
- [ ] Les tests d'isolation multi-tenant passent.
- [ ] Les permissions et portées sont vérifiées côté serveur.
- [ ] Les actions sensibles produisent un audit.
- [ ] Les états UX (chargement, vide, erreur, permission, offline, lecture seule)
      sont couverts lorsqu'ils s'appliquent.
- [ ] L'accessibilité est vérifiée (clavier, lecteur d'écran, contraste).
- [ ] Les textes sont en français et respectent les formats (dates, montants).
- [ ] Les logs, métriques et traces utiles sont en place.
- [ ] Aucun secret ni donnée personnelle inutile n'est journalisé.
- [ ] OpenAPI et documentation sont mis à jour.
- [ ] La migration est compatible et testée si applicable.
- [ ] Le Product Owner accepte la démonstration.

---

## 5. Règles transverses d'acceptation

Chaque story concernée doit satisfaire :

| Règle | Attendu |
|---|---|
| Isolation | Aucun accès inter-tenant possible, même par identifiant direct |
| Tenant | Le tenant vient de la session vérifiée, jamais d'un champ client |
| Permission | Contrôle serveur de la permission **et** de la portée |
| Audit | Acteur, tenant, action, ressource, avant/après, horodatage, `request_id` |
| Idempotence | Mutations sensibles et synchronisations rejouables |
| Offline | Uniquement présences et notes ; finance/paie toujours en ligne |
| Accessibilité | WCAG 2.1 AA web ; TalkBack/VoiceOver mobile |
| Français | Libellés, messages, formats `dd/MM/yyyy`, montants USD/CDF |
| Données sensibles | Masquage, permission dédiée, audit à l'accès |
| Performance | Listes paginées, requêtes bornées, pas de N+1 |
| Observabilité | `request_id`, logs structurés, erreurs traçables |

---

## 6. Périmètre détaillé

| Epic | Stories détaillées P0 | Stories P1/P2 indexées |
|---|---|---|
| E-01 | 6 | — |
| E-19 | 5 | — |
| E-02 | 8 | — |
| E-03 | 7 | — |
| E-04 | 5 | — |
| E-18 | 4 | 1 |
| E-05 | 6 | 2 |
| E-06 | 9 | — |
| E-07 | 6 | 1 |
| E-08 | 6 | — |
| E-09 | 3 | 2 |
| E-10 | 3 | 2 |
| E-11 | 6 | 1 |
| E-12 | 8 | 1 |
| E-15 | 4 | — |
| E-13 | 10 | 4 |
| E-14 | 7 | 2 |
| E-16 | 3 | 2 |
| E-17 | 5 | 2 |
| E-20 | 5 | — |
| E-21 | 9 | 2 |
| E-22 | 9 | 2 |
| E-23 | — | 4 |
| E-24 | — | 4 |
| E-25 | 6 | — |
| **Total** | **140** | **32** |

> Les stories P1/P2 indexées sont détaillées lorsqu’elles sont prêtes :
> `05-post-mvp.md` pour les imports, et `04-mobile.md` pour les P1 mobiles. Les
> autres seront enrichies avant leur sprint. Le total n’inclut pas les découpages
> futurs de stories `L`.

---

## 7. Traçabilité et validation

- Chaque story référence son epic et, lorsque applicable, les exigences `FR-…`,
  les règles `BR-…` et les écrans `UX-…`.
- La story map, les chaînes critiques et le **registre de dépendances** sont
  produits en Phase 8 dans [`story-map.md`](../story-map.md). Le registre fait foi
  pour l’ordre de réalisation ; il complète les stories sans les réécrire.
- Le plan de release et la définition du MVP sont produits en Phase 9 dans
  [`mvp-release-plan.md`](../mvp-release-plan.md).
- L'estimation, le découpage des stories `L` et l'ordre des sprints sont produits
  en Phase 10 et validés en Phase 11 dans
  [`developer-backlog.md`](../developer-backlog.md).
- Le Product Owner a validé la carte et les dépendances le 2026-10-17, puis le
  backlog et le périmètre MVP le 2026-10-18.

> **Statut BMAD** : Phases 7 à 11 validées ; périmètre MVP verrouillé par le
> [procès-verbal Phase 11](../validation-phase-11.md). Le développement
> (Phase 12) démarre au sprint S1, le 2026-11-09. Aucun code de production n'est
> écrit avant cette date.
