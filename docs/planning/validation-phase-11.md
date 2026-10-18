# Validation du Product Owner — Phase 11

| Élément | Valeur |
|---|---|
| Statut | **Phase 11 validée (PO, 2026-10-18) — périmètre MVP verrouillé** |
| Version | 1.0 |
| Date | 2026-10-18 |
| Portée | Validation de la chaîne documentaire Phases 1 à 10, verrouillage du périmètre MVP, du backlog et du calendrier ; autorisation de la Phase 12 |
| Hors portée | Exécution du développement (Phases 12 à 17), résolution de Q28/Q29, contrats techniques détaillés |
| Documents liés | [Product brief](../business/product-brief.md), [PRD](../requirements/prd.md), [Cas d'usage](../requirements/use-cases.md), [Modèle de domaine](../model/domain-model.md), [Architecture](../architecture/architecture.md), [UX/UI](../ux/ux-design.md), [Epics](epics.md), [Stories](stories/README.md), [Story map](story-map.md), [MVP et release](mvp-release-plan.md), [Backlog développeur](developer-backlog.md) |

> **Règle BMAD** : ce procès-verbal clôt la Phase 11 et constitue la preuve
> écrite de validation exigée par le [plan de release](mvp-release-plan.md) § 6.3.
> Aucun code de production n'est écrit pendant les phases BMAD. La Phase 12 est
> autorisée à partir du démarrage planifié du sprint S1, le **2026-11-09**.

---

## 1. Objet de la validation

La Phase 11 est la porte de validation du Product Owner. Elle clôt la phase de
planification BMAD en :

1. validant la chaîne documentaire des Phases 1 à 10 ;
2. verrouillant le périmètre du MVP et le backlog développeur ;
3. confirmant le calendrier de référence et ses portes G0 à G5 ;
4. autorisant le démarrage de la Phase 12 ;
5. inscrivant les dépendances externes et les points ouverts comme conditions de
   release suivies, sans modification du périmètre P0.

### 1.1 Décision du Product Owner

| Décision | Valeur |
|---|---|
| Verrouillage du périmètre et du calendrier | **Validé et verrouillé** |
| Périmètre documentaire | **Toute la chaîne des Phases 1 à 10 validée** |
| Démarrage de la Phase 12 | **Autorisé à compter du 2026-11-09 (S1)** |
| Modification ultérieure du périmètre P0 | **Contrôle de changement `RP-10` obligatoire** |

La validation intervient de façon anticipée par rapport à la fenêtre de référence
du [plan de release](mvp-release-plan.md) § 4.2 (2026-11-02 → 2026-11-06). Le
démarrage de la Phase 12 reste fixé au **2026-11-09**.

---

## 2. Documents validés

| Document | Phase | Version | Statut après validation |
|---|---|---:|---|
| [Product brief](../business/product-brief.md) | 1 | 0.7 | **Validé (Phase 11)** |
| [PRD](../requirements/prd.md) | 2 | 1.4 | **Validé (Phase 11)** |
| [Cas d'usage](../requirements/use-cases.md) | 2 | 1.4 | **Validé (Phase 11)** |
| [Modèle de domaine](../model/domain-model.md) | 3 | 1.4 | **Validé (Phase 11)** |
| [Architecture](../architecture/architecture.md) | 4 | 0.2 | **Validée (Phase 11)** |
| [UX/UI](../ux/ux-design.md) | 5 | 0.2 | **Validée (Phase 11)** |
| [Epics](epics.md) | 6 | 0.3 | **Validé (Phase 11)** |
| [Stories](stories/README.md) | 7 | 0.4 | **Validé (Phase 11)** |
| [Story map](story-map.md) | 8 | 0.2 | **Validé (Phase 11)** |
| [MVP et plan de release](mvp-release-plan.md) | 9 | 1.0 | **Validé (Phase 11)** |
| [Backlog développeur](developer-backlog.md) | 10 | 1.0 | **Validé (Phase 11)** |

La validation porte sur les versions ci-dessus. Toute modification ultérieure
d'un de ces documents doit préserver le périmètre verrouillé ou passer par le
contrôle de changement `RP-10`.

---

## 3. Périmètre MVP verrouillé

| Élément | Valeur verrouillée |
|---|---|
| Périmètre MVP | **140 stories P0** |
| Estimation | **704 points** répartis sur S1–S22 |
| Canaux de disponibilité générale | **Web, Android et iOS** |
| Parité mobile | **Parité utile par rôle**, vérifiée avant le go-live |
| Devises | **USD et CDF**, taux saisi et validé par le comptable |
| Langue | **Français uniquement** |
| Hors MVP | **32 stories P1/P2 indexées**, exclues du backlog et de la capacité |
| Code de production | **Aucun avant le 2026-11-09** |

### 3.1 Règles de verrouillage

- Aucune story P0 n'est retirée, reportée, fusionnée ou remplacée sans contrôle de
  changement validé par le PO.
- Les P1/P2 ne bloquent jamais le MVP et ne peuvent pas être introduites dans un
  sprint P0 sans retrait équivalent ou consommation de la réserve S22.
- Les exigences d'isolation, de sécurité, d'audit, de sauvegarde et de
  performance restent des **critères de sortie**, pas des tâches reportables.
- Une fuite inter-tenant ou une paie non idempotente bloque le go-live.
- Le calendrier peut être repoussé si un jalon majeur glisse ; les critères de
  qualité ne sont pas réduits.

### 3.2 Backlog et séquencement validés

| Élément | Valeur validée |
|---|---|
| Sprints de construction | **S1 à S21** ; **S22** en réserve |
| Stories `L` | **8 découpées en 32 tranches**, 13 points par story parent |
| Plafond de capacité | **48 points par sprint** |
| Sprints saturés | **S10, S11, S12, S13** (48 points chacun) |
| Dépendances non ordonnées | **0** |
| Dépendances intra-sprint | **65**, à ordonner au sprint planning |
| Dépendances inconnues ou P1/P2 | **0** |

Le [backlog développeur](developer-backlog.md) et son registre de dépendances
font foi pour l'ordre de réalisation.

---

## 4. Calendrier verrouillé

| Jalon | Date | Contenu |
|---|---|---|
| Début S1 / Phase 12 | **2026-11-09** | Démarrage du développement |
| V0 terminée / G0 | 2027-01-01 | Socle et accès |
| V1 terminée / G1 | 2027-01-29 | Établissement et SaaS |
| V2 terminée / G2 | 2027-03-12 | Scolarité |
| V3A / V3B terminées / G3A-G3B | 2027-05-07 | Évaluation, bulletins, finances et paie |
| V4 terminée / G4 — feature freeze | 2027-07-16 | Mobilité, offline, notifications, rapports |
| Pilote | 2027-07-19 → 2027-08-27 | 2 à 3 établissements, données réelles |
| Revue Go / No-Go / G5 | 2027-08-27 | Décision de go-live |
| Disponibilité générale `1.0.0` | **2027-09-06** | Rentrée 2027-2028 |
| Release `1.1.0` | 2027-12-17 | Onboarding de masse et encaissement étendu |
| Release `1.2.0` | 2028-04-14 | Pilotage et conformité avancés |
| Release `2.0.0` | 2028-09 | Extensions P2 |

Le calendrier est verrouillé comme **scénario de référence de pilotage**. Il ne
constitue pas un engagement contractuel : tout glissement majeur fait l'objet
d'un arbitrage PO selon la règle `RP-05`.

---

## 5. Conditions de release

Ces conditions ne bloquent pas le démarrage de la Phase 12. Elles doivent être
levées aux échéances indiquées, sous peine de bloquer la porte ou la release
concernée.

| Condition | Échéance | Bloque | Responsable |
|---|---|---|---|
| Q28 — règles de paie et cotisations validées | **2027-01-31** | `US-14-03`, `US-14-05`, G3B, MVP | PO + expert-comptable |
| Q29 — politique de rétention et conformité | **2027-03-31** | Go-live, pas le développement | PO + conseil juridique |
| Fournisseur e-mail transactionnel | Avant G0 | Vérification, réinitialisation, notifications | Responsable technique |
| Fournisseur antivirus | Avant S5 | Uploads, `US-15-02`, publication de PDF | Responsable technique + Ops |
| Moteur PDF | Avant S12 | Génération de bulletins | Responsable technique |
| Parc iOS 16 / Android 26 | Avant S14 | Recette mobile, `US-25-04`, G4 | QA |
| Équipe de référence ~10 ETP | Avant S1 | Capacité et calendrier | PO |
| Spécimen officiel de bulletin | Avant S12 | `US-12-09` (P1) uniquement ; `RDC-REF-V1` reste la référence | PO |
| Fournisseur de paiement en ligne | Post-MVP | `US-13-14` (P1) uniquement | PO |

**Règle d'escalade** : toute condition non levée à son échéance est inscrite au
registre des risques, escaladée au PO à la revue hebdomadaire et traitée avant
la porte suivante. Une condition non levée ne peut pas justifier un retrait
silencieux de périmètre.

---

## 6. Points ouverts non bloquants

Les points suivants restent ouverts. Ils ne modifient pas le périmètre P0 et
doivent être tranchés avant la story concernée, sans sortir du MVP verrouillé.

| Point | Décision ou orientation | À trancher avant |
|---|---|---|
| Q25 — échelles et seuils de notation | Configurables par école ; aucun défaut imposé | `US-11-01` |
| Q33 — format d'import initial | Modèle Excel documenté + prévisualisation, P1 | Post-MVP |
| QA-02 — moteur PDF | Spike comparatif, rendu déterministe | `US-12-02` |
| QA-03 — sous-domaines tenant | Sous-domaines par défaut ; domaine personnalisé P2 | Déploiement |
| QA-04 — fournisseur e-mail et push | Fournisseur transactionnel avec journal de rebond | Avant G0 (e-mail), avant V4 (push) |
| QA-11 — permissions consentement/confidentialité | Ajouter `consent.manage` et `privacy.request.manage` au catalogue | Story de confidentialité concernée |
| DM-Q05 — modèle `Person` partagé | Identité unique par tenant, profils multiples | E-07 / E-08 |
| DM-Q06 — enseignant employé | `employee_id` obligatoire si rémunéré, optionnel sinon | E-14 |
| DM-Q13 — e-mail familial partagé | Un e-mail = un compte ; le compte familial gère les enfants liés | `US-02-01` |
| UXQ-01 — identité de marque | Identité proposée comme base, logo remplaçable | Maquettes finales |
| UXQ-04 — portail élève | **Hors MVP (P1)** | Release `1.1.0` |
| UXQ-06 — libellés de conflit offline | À valider avec les enseignants | V4 |
| UXQ-10 — textes de consentement | Validation juridique | Avant production |

---

## 7. Gouvernance confirmée

Les règles de gouvernance du [plan de release](mvp-release-plan.md) § 12 sont
confirmées :

- le PO valide les portes G0 à G5 et les changements de périmètre ;
- la sécurité et l'exploitation disposent d'un **droit de veto** sur un go-live
  non conforme ;
- un défaut bloquant ne peut être fermé sans preuve de correction et de
  non-régression ;
- les données du pilote sont traitées comme des données de production ;
- toute décision de report ou de dérogation est écrite et archivée ;
- le rythme des revues (sprint, portes, risque, sécurité, pilotage) est
  maintenu.

---

## 8. Liste de contrôle de validation

- [x] Les 140 stories P0 sont estimées et planifiées.
- [x] Les 8 stories `L` sont découpées en 32 tranches de 13 points au total.
- [x] Aucun sprint ne dépasse le plafond de 48 points.
- [x] Les dépendances sont confirmées et aucune n'est planifiée avant son
      prérequis.
- [x] Le registre de dépendances de la story map fait foi.
- [x] Les 32 stories P1/P2 sont exclues du backlog et de la capacité MVP.
- [x] Le calendrier de référence, les portes G0 à G5 et le pilote sont
      confirmés.
- [x] Les conditions externes Q28 et Q29 ont des échéances et des responsables.
- [x] Les points ouverts non bloquants sont identifiés et rattachés à une
      story ou à une release.
- [x] La gouvernance, le contrôle de changement `RP-10` et le droit de veto
      sécurité/exploitation sont confirmés.
- [x] La chaîne documentaire des Phases 1 à 10 est validée dans ses versions
      courantes.
- [x] La Phase 12 est autorisée à compter du 2026-11-09.

---

## 9. Décision et signature

**Phase 11 validée par le Product Owner le 2026-10-18.**

Le Product Owner a décidé de **valider et verrouiller** le périmètre MVP, le
backlog développeur et le calendrier de référence, et de valider l'ensemble de
la chaîne documentaire des Phases 1 à 10.

**Conséquences** :

1. Le périmètre P0 est figé ; toute évolution passe par `RP-10`.
2. La Phase 12 démarre au sprint S1 le **2026-11-09**.
3. Le prochain jalon de décision est la **porte G0**, à la fin de V0
   (2027-01-01).
4. Les conditions de release Q28 et Q29 sont suivies à chaque revue ; leur
   retard éventuel est escaladé au PO.
5. Aucun développement hors périmètre validé n'est autorisé.

> **Preuve de clôture BMAD** : ce document est la validation écrite du Product
> Owner exigée par le plan de release. Il clôt la phase de planification et
> autorise la Phase 12.
