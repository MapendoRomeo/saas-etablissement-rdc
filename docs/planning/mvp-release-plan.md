# MVP et plan de release — Phase 9

| Élément | Valeur |
|---|---|
| Statut | **Phase 9 validée (PO, 2026-10-17)** ; Phase 11 validée (PO, 2026-10-18) — périmètre et calendrier verrouillés |
| Version | 1.0 |
| Date | 2026-10-17 |
| Portée | Définition du MVP, périmètre, vagues de réalisation, jalons, pilote, go-live, releases post-MVP |
| Hors portée | Estimation détaillée et backlog développeur (Phase 10), exécution des tests, revues et déploiement (Phases 12 à 17) |
| Documents liés | [PRD](../requirements/prd.md), [Cas d'utilisation](../requirements/use-cases.md), [Architecture](../architecture/architecture.md), [UX/UI](../ux/ux-design.md), [Epics](epics.md), [Stories](stories/README.md), [Story map](story-map.md), [Backlog développeur](developer-backlog.md), [Validation Phase 11](validation-phase-11.md) |

> **Règle BMAD** : aucun code de production n'est écrit pendant les phases BMAD.
> Ce document décrit un périmètre, un séquencement et des critères de décision. Il
> ne contient ni migration, ni contrat technique détaillé, ni tâche
> d'implémentation.
>
> **Entrées validées** : PRD v1.4, architecture v0.2, UX/UI v0.2, epics v0.3,
> 140 stories P0 validées (Phase 7) et story map / registre de dépendances validés
> (Phase 8, PO, 2026-10-17).

---

## 1. Décisions structurantes

| ID | Décision | Conséquence |
|---|---|---|
| RP-01 | Le MVP correspond aux **140 stories P0** et à la plateforme SaaS complète décrite dans le PRD | Aucune story P0 n'est reportée après le go-live |
| RP-02 | Le MVP est livré sur **web, Android et iOS** à la date de disponibilité générale ; le web précède le mobile dans le temps de construction | La parité **utile** est vérifiée avant le go-live |
| RP-03 | Les vagues V0 à V5 sont des **incréments internes**, pas des versions commerciales intermédiaires | Une seule version commerciale MVP : `1.0.0` |
| RP-04 | Un **pilote contrôlé** précède le go-live sur 2 à 3 établissements, avec des données réelles et un support renforcé | Le go-live exige un rapport de pilote favorable |
| RP-05 | La cible de disponibilité générale est la **rentrée scolaire 2027-2028** ; aucun go-live au milieu d'une période scolaire sans décision explicite du PO | Si un jalon majeur glisse, la date est repoussée, pas les critères de qualité |
| RP-06 | Les imports de masse restent **P1** ; le pilote et les premiers tenants sont limités à un volume maîtrisé et à un onboarding assisté | L'industrialisation de l'onboarding arrive en release `1.1.0` |
| RP-07 | Les P1/P2 ne bloquent jamais le MVP ; ils sont regroupés en releases `1.1.0`, `1.2.0` et `2.0.0` | Aucune dilatation silencieuse du périmètre |
| RP-08 | Paiements et paie restent **intégralement en ligne** ; l'offline est limité aux présences et aux notes | Aucune file offline financière |
| RP-09 | Les exigences d'isolation, de sécurité, d'audit, de sauvegarde et de performance sont des **critères de sortie**, pas des tâches reportables | Une fuite inter-tenant ou une paie non idempotente bloque le go-live |
| RP-10 | Toute évolution du périmètre P0 passe par un **contrôle de changement** et un arbitrage de capacité validé par le PO | Pas de scope creep pendant la construction |

---

## 2. Définition et périmètre du MVP

### 2.1 Définition du MVP

Le MVP est la première version **exploitable en production pour une année
scolaire complète** par un établissement congolais, sur web et mobile natif,
en français, avec une isolation multi-tenant démontrée, une comptabilité de
caisse et une paie internes fiables, des bulletins conformes à `RDC-REF-V1` et des
parcours mobiles utiles par rôle.

Un MVP est atteint lorsque les trois dimensions suivantes sont réunies :

1. **Produit** : les 140 stories P0 satisfont leur Definition of Done et leurs
   critères d'acceptation.
2. **Exploitation** : supports, runbooks, alertes, sauvegardes, formation,
   documentation et organisation d'astreinte sont prêts.
3. **Preuve** : le pilote, la revue de sécurité, les tests de charge, la
   restauration et les tests d'isolation ont produit des résultats acceptés.

**Contraintes non négociables**

- applications natives **Kotlin/Compose** et **SwiftUI/SwiftData** ; Flutter et
  React Native restent interdits ;
- isolation multi-tenant stricte, permissions vérifiées côté serveur et audit des
  actions sensibles ;
- paiements et paie **toujours en ligne** ; offline limité aux présences et aux
  notes ;
- français uniquement, USD et CDF, stockage UTC et affichage
  `Africa/Kinshasa` ;
- hébergement AWS `af-south-1`, secrets externalisés et uploads sécurisés ;
- web Next.js, backend Rust/Axum et PostgreSQL conformément à l'architecture
  validée.

### 2.2 Périmètre inclus

| Vague | Périmètre | Stories P0 |
|---|---|---|
| V0 | Socle technique, CI/CD, environnements, observabilité, sauvegardes, design system web, identité, rôles, isolation, audit | **32** |
| V1 | Plateforme SaaS, établissement, structure académique, documents sécurisés, coque et accessibilité web | **20** |
| V2 | Élèves et familles, personnel, contrats, affectations, emplois du temps, présences, audit sensible | **19** |
| V3 | Évaluations, notes, bulletins, finances et paie | **32** |
| V4 | Synchronisation offline, Android, iOS, notifications, pilotage et rapports | **31** |
| V5 | Performance, sécurité, reprise, accessibilité, recette pilote et go-live | **6** |
| **Total** | | **140** |

Le détail story par story et les dépendances sont dans
[`story-map.md`](story-map.md), qui fait foi pour l'ordre de réalisation.

### 2.3 Hors MVP

Sont explicitement hors du MVP :

- les 26 stories P1 et les 6 stories P2 indexées, dont les imports de masse, la
  bibliothèque, les SMS/WhatsApp, les campagnes, les déclarations sociales et
  fiscales, l'export comptable et les rapports personnalisés ;
- l'intégration automatisée à un fournisseur de paiement ou de mobile money ;
- la télé-déclaration fiscale et sociale ;
- l'ouverture d'un établissement sans l'accord de la plateforme (`US-05-07`) et le
  tableau de bord éditeur avancé. La **demande** d'inscription, elle, est dans la
  première version (`FR-SAAS-001` à `FR-SAAS-003`, P0) : une école la dépose seule, la
  plateforme l'accepte, la met en attente ou la refuse (décision « Une école demande
  elle-même son inscription », `docs/architecture/decisions-refonte.md`) ;
- la gestion complète de l'Examen d'État (les exports restent disponibles) ;
- la consolidation de groupes d'établissements, l'API publique, la marketplace et
  l'analytique avancée ;
- le mode sombre, le multilinguisme et les canaux SMS/WhatsApp ;
- toute opération financière ou de paie hors ligne.

### 2.4 Limites d'exploitation assumées au MVP

| Limite | Décision | Risque maîtrisé par |
|---|---|---|
| Imports de masse non disponibles | Onboarding manuel assisté et volume pilote maîtrisé (≤ 400 élèves par établissement) | Modèles de saisie, contrôle de cohérence, équipe d'onboarding, release `1.1.0` |
| Paiement fournisseur non intégré | Encaissement au guichet, en ligne, par le comptable ou le caissier | Reçu serveur, clôture de caisse, rapprochement, release `1.1.0` |
| Paie interne simple | Calcul, validation, paiement et fiches, sans télé-déclaration | Paramétrage des rubriques, expert-comptable, Q28 |
| Bulletin `RDC-REF-V1` | Format interne versionné, évolutif sans réécriture des bulletins publiés | Modèle versionné, `US-12-09` en P1 |
| SMS absent | Notifications in-app, push et e-mail | Préférences, repli e-mail, release `1.2.0` |
| Mobile sans paie ni configuration | Le web reste la référence pour l'administration lourde | Matrice de parité utile, formation |

---

## 3. Stratégie de release

### 3.1 Un seul train MVP, des vagues internes

Le MVP suit un **train unique**. Chaque vague produit une démonstration de bout en
bout et une porte de sortie, mais aucune vague n'est vendue comme une version
autonome. La première version commerciale est `1.0.0`.

```text
V0 Socle ──► V1 Établissement ──► V2 Scolarité ──┬──► V3A Évaluation / bulletins ──┐
                                                └──► V3B Finances / paie ──────────┤
                                                                                   ▼
                                              V4 Mobile / notifications / pilotage
                                                                                   │
                                                                                   ▼
                                              V5 Durcissement / pilote / go-live
```

### 3.2 Règles de décision

1. **Qualité avant date** : une porte de sortie non satisfaite ne se contourne pas
   par un report de test.
2. **Pas de vague sautée** : une vague ne démarre que si les dépendances de la
   précédente sont levées ; les voies parallèles autorisées sont celles de la
   story map.
3. **Pas de P1 dans un sprint P0** : un P1 peut être préparé, jamais développé au
   détriment d'un P0.
4. **Feature freeze** : à partir de la fin de V4, seuls les correctifs de défauts
   bloquants, de sécurité, de données ou de performance sont admis.
5. **Décision de go-live** : elle est formelle, écrite et prise par le PO après
   avis du responsable technique, de la sécurité et de l'exploitation.
6. **Fenêtre scolaire** : la mise à disposition générale visée est la rentrée
   2027-2028. Un report éventuel est arbitré par le PO entre janvier 2028 (début
   de semestre) et la rentrée 2028, jamais par une mise en production implicite.

---

## 4. Capacité et calendrier de référence

### 4.1 Équipe de référence

Le scénario suppose une équipe produit stable :

| Rôle | ETP | Responsabilité principale |
|---|---:|---|
| Product Owner | 1 | Arbitrage, validation, pilote, go-live |
| Responsable technique / architecte | 1 | Architecture, revues, cohérence des contrats |
| Backend Rust | 2 | API, domaines, offline, sécurité |
| Web Next.js | 2 | BFF, interfaces, accessibilité |
| Android Kotlin | 1 | App native, offline, FCM |
| iOS Swift | 1 | App native, offline, APNs |
| QA / automatisation | 1,5 | Stratégie de test, régression, appareils |
| DevOps / SRE | 0,5 | AWS, CI/CD, observabilité, reprise |
| Sécurité | 0,5 | Menaces, revue, test d'intrusion |
| UX/UI | 0,5 | Design system, recette UX, accessibilité |
| **Total** | **~10** | |

**Hypothèses** : sprints de deux semaines, capacité utile de 80 %, stories `L`
découpées avant le sprint, P1/P2 hors capacité MVP, support de niveau 1 assuré par
l'équipe d'onboarding. Ces hypothèses ont été confirmées en Phase 10 et validées
en Phase 11 ; elles sont recalibrées après S2 sans modification du périmètre.
Le calendrier ci-dessous est un **scénario de référence**, pas un engagement
contractuel.

### 4.2 Calendrier de référence

| Jalon | Date cible | Contenu |
|---|---|---|
| Phase 10 — backlog développeur | 2026-10-19 → 2026-10-30 | **Réalisée le 2026-10-18** : estimation, découpage, ordre de sprint |
| Phase 11 — validation PO | 2026-11-02 → 2026-11-06 | **Validée le 2026-10-18** : backlog verrouillé, périmètre et calendrier confirmés |
| Début de développement | 2026-11-09 | S1 |
| V0 terminée | 2027-01-01 | Socle et accès |
| V1 terminée | 2027-01-29 | Établissement et SaaS |
| V2 terminée | 2027-03-12 | Scolarité |
| V3A / V3B terminées | 2027-05-07 | Évaluation/bulletins et finances/paie |
| V4 terminée — feature freeze | 2027-07-16 | Mobile, offline, notifications, rapports |
| Pilote | 2027-07-19 → 2027-08-27 | 6 semaines, 2 à 3 établissements |
| Revue de go-live | 2027-08-27 | Décision Go / No-Go |
| Disponibilité générale `1.0.0` | 2027-09-06 | Rentrée 2027-2028 |
| Release `1.1.0` | 2027-12-17 | Onboarding de masse et encaissement étendu |
| Release `1.2.0` | 2028-04-14 | Pilotage et conformité avancés |
| Release `2.0.0` | 2028-09 | Extensions P2 |

### 4.3 Lecture des sprints

| Vague | Sprints | Durée | Voies parallèles |
|---|---|---:|---|
| V0 | S1 → S4 | 8 semaines | Socle, identité, isolation, audit, web transverse |
| V1 | S5 → S6 | 4 semaines | SaaS, établissement, documents |
| V2 | S7 → S9 | 6 semaines | Élèves, personnel, emplois du temps, présences |
| V3A | S10 → S13 | 8 semaines | Évaluation et bulletins |
| V3B | S10 → S13 | 8 semaines | Finances et paie, en parallèle de V3A |
| V4 | S14 → S18 | 10 semaines | Offline, Android, iOS, notifications, rapports |
| V5 | S19 → S21 + S22 de réserve | 6 à 8 semaines | Durcissement, pilote, go-live |

**Préparation anticipée** : les équipes mobiles peuvent préparer les socles
Android et iOS et les contrats de navigation dès S10, sans marquer les stories
mobiles comme terminées. Les écrans hors ligne ne démarrent qu'après la
stabilisation de `US-10-02`, `US-11-04` et `US-20-01`.

---

## 5. Vagues de réalisation

### V0 — Socle et accès

**Objectif** : rendre l'équipe capable de livrer de façon reproductible et de
prouver la sécurité de base avant toute donnée métier.

**Périmètre P0** : `EN-01-01..06`, `US-19-01`, `US-19-02`, `US-19-04`,
`US-02-01..08`, `US-03-01..07`, `US-04-01..05`, `US-18-01..03` — **32 stories**.

**Entrée** : Phase 11 validée ; environnements cloud, comptes et fournisseur
e-mail disponibles.

**Livrables démontrables**

- environnement local reproductible, CI, staging, migrations et observabilité ;
- secrets externalisés, images non root, scan de dépendances ;
- connexion e-mail/mot de passe, vérification, réinitialisation, MFA TOTP ;
- rôles système et personnalisés, portées, anti-escalade ;
- RLS, clés et références intra-tenant, caches/stocks/jobs préfixés ;
- audit append-only et actions sensibles livrées dans V0 ;
- coque web, navigation par rôle, composants de formulaire, tableau et états.

**Porte G0 — Socle**

- [ ] Création, connexion et révocation d'un utilisateur démontrées.
- [ ] Un accès inter-tenant par identifiant direct échoue systématiquement.
- [ ] Les tests d'isolation croisée passent à 100 %.
- [ ] Les permissions sont vérifiées côté serveur, y compris la portée.
- [ ] Les actions sensibles livrées en V0 produisent un audit exploitable.
- [ ] Un déploiement staging et une restauration initiale sont démontrés.
- [ ] Aucun secret n'est présent dans le dépôt, les logs ou une image.

**Points de rupture** : aucune donnée de tenant ne peut être écrite avant
`US-04-01` et `US-04-02`. La sécurité et le socle d'audit ne sont pas reportés en
fin de projet. `US-18-02` est transverse : sa couverture est complétée à chaque
vague et vérifiée en G5.

---

### V1 — Plateforme, établissement et documents

**Objectif** : rendre un établissement provisionné, configurable et documenté.

**Périmètre P0** : `US-05-01..04`, `US-05-06`, `US-06-01..09`,
`US-15-01..04`, `US-19-03`, `US-19-05` — **20 stories**.

**Entrée** : G0 satisfaite.

**Livrables démontrables**

- provisioning d'un tenant, administrateur initial, suspension/archivage ;
- plans, modules, abonnements et support tracé ;
- identité de l'établissement, campus, années, périodes, niveaux, cycles,
  grades, sections, classes, matières, offres et numérotations ;
- téléversement, analyse antivirus, quarantaine, consultation et URL signée ;
- barre de contexte tenant/année/période, accessibilité et responsive de base.

**Porte G1 — Établissement**

- [ ] Un tenant est provisionné, abonné et activé de bout en bout.
- [ ] Un directeur configure une année, des classes et des matières.
- [ ] Un document est rejeté ou mis en quarantaine s'il est infecté ou trop
      volumineux ; aucun stockage public n'existe.
- [ ] Les plans, modules et abonnements conditionnent correctement l'accès et
      les échéances.
- [ ] Les accès support sont limités, tracés et révocables.
- [ ] La navigation tient compte du tenant, de l'année et de la période.
- [ ] L'accessibilité et le responsive de base ne présentent aucun bloquant sur
      les composants transverses.

**Dépendances externes** : fournisseur antivirus choisi avant V1, fournisseur
e-mail avant G0. `US-05-05` (facturation éditeur) est livrée en V3B, après le
moteur d'encaissement.

---

### V2 — Scolarité

**Objectif** : peupler une année scolaire réelle et démarrer le suivi quotidien.

**Périmètre P0** : `US-07-01..06`, `US-08-01..06`, `US-09-01..03`,
`US-10-01..03`, `US-18-04` — **19 stories**.

**Entrée** : G1 satisfaite ; structure académique et classes disponibles.

**Livrables démontrables**

- dossier élève, tuteurs, inscription, recherche, transfert, correction et
  archivage sans perte d'historique ;
- membres du personnel, contrats, titulariat, affectations matière/classe,
  charge et fin de collaboration ;
- salles, emploi du temps, détection de conflits et publication ;
- appel, correction/validation et historique d'assiduité ;
- audit des accès aux données médicales et sensibles.

**Porte G2 — Scolarité**

- [ ] Un élève est créé, inscrit, transféré et consulté avec ses tuteurs.
- [ ] Les contrats et affectations empêchent les chevauchements configurés.
- [ ] Un emploi du temps en conflit est refusé ; un emploi du temps valide est
      publié.
- [ ] L'appel est saisi, validé et historisé, avec audit et isolation.
- [ ] Les données d'un tenant pilote peuvent être saisies et contrôlées avec un
      volume maîtrisé.
- [ ] Aucune donnée inter-tenant n'apparaît dans les listes ou recherches.
- [ ] L'accès aux données médicales et sensibles est filtré par permission et
      audité, y compris en cas de refus.

**Point de convergence** : `US-06-06` (classe opérationnelle) et `US-07-02`
(inscription active) débloquent l'évaluation et la finance.

---

### V3A — Évaluation et bulletins

**Objectif** : produire des résultats et des bulletins conformes aux règles RDC.

**Périmètre P0** : `US-11-01..06`, `US-12-01..08` — **14 stories**.

**Entrée** : G2 satisfaite ; classes, élèves, enseignants et affectations prêts.

**Livrables démontrables**

- catégories et barèmes, évaluations, saisie, verrouillage et révision des notes ;
- calcul des résultats par matière sans arrondi intermédiaire ;
- modèle `RDC-REF-V1`, génération, classement avec ex æquo alphabétique,
  prévisualisation et contrôle ;
- publication immuable, consultation/téléchargement/partage, correction par
  nouvelle version ;
- synthèse annuelle pondérée et rattrapage.

**Porte G3A — Académique**

- [ ] Un jeu de notes complet produit des résultats par matière exacts.
- [ ] Les cours optionnels, coefficients effectifs et maxima sont pris en compte.
- [ ] L'affichage est arrondi à une décimale, sans arrondi intermédiaire.
- [ ] Les ex æquo sont ordonnés alphabétiquement.
- [ ] Un bulletin est généré, contrôlé, publié et consulté par un parent.
- [ ] Un bulletin publié ne peut être modifié que par une nouvelle version
      tracée.
- [ ] La génération d'une classe respecte la cible UX de 5 minutes.
- [ ] Le PDF est généré côté serveur et versionné.

**Point de rupture** : la publication (`US-12-05`) est un point de convergence
pour les parents, le mobile et les notifications. Aucune correction ne réécrit un
bulletin déjà publié.

---

### V3B — Finances et paie

**Objectif** : encaisser, suivre la trésorerie et payer les salaires sans
opération hors ligne.

**Périmètre P0** : `US-13-01..10`, `US-14-01..07`, `US-05-05` — **18 stories**.

**Entrée** : G1 et G2 satisfaites ; élèves inscrits, personnel sous contrat,
documents et moteur de reçus disponibles ; Q28 cadrée avant `US-14-03`.

**Livrables démontrables**

- frais, modes de paiement et caisses configurables par le comptable ;
- factures, dépenses, encaissement, reçu, remises, exonérations, échéanciers,
  soldes, remboursements/annulations et clôture de caisse ;
- taux USD/CDF saisi, validé, historisé et figé au moment de l'opération ;
- rubriques de paie, cycle, calcul, validation, paiement, fiches et correction
  d'un cycle clos ;
- facturation éditeur adossée au même moteur d'encaissement, sans duplication de
  logique.

**Porte G3B — Finance et paie**

- [ ] Un comptable configure un frais, un mode de paiement et une caisse, puis
      encaisse un paiement en ligne.
- [ ] Un reçu est émis et imprimé ; un paiement ne peut être payé deux fois.
- [ ] Un paiement dans une autre devise fige le taux applicable et ne le
      recalcule jamais rétroactivement.
- [ ] Une journée de caisse est clôturée avec un écart explicable et audité.
- [ ] Un cycle de paie est calculé, approuvé, payé une seule fois et livré en
      fiches ; une correction passe par une contre-écriture.
- [ ] Aucune opération financière ou de paie n'est possible hors ligne.
- [ ] Les permissions de caisse, de validation et de paiement sont séparées.
- [ ] La facture d'abonnement éditeur est encaissée par le moteur commun, avec
      une piste d'audit et sans double écriture.
- [ ] Q28 est résolue et les règles de cotisations sont paramétrées et testées.

**Blocage externe** : Q28 doit être tranchée au plus tard le **2027-01-31**.
Un retard bloque `US-14-03` et `US-14-05`, donc la porte G3B et, par conséquent,
le MVP. La paie ne peut pas être retirée silencieusement du périmètre.

---

### V4 — Mobilité, notifications et pilotage

**Objectif** : apporter les parcours mobiles utiles, la synchronisation offline
maîtrisée, les notifications et les rapports.

**Périmètre P0** : `US-20-01..05`, `US-21-01..09`, `US-22-01..09`,
`US-16-01..03`, `US-17-01..05` — **31 stories**.

**Entrée** : G2 et G3 satisfaites ; contrats API stables et rétrocompatibles ;
parc d'appareils et comptes FCM/APNs disponibles.

**Livrables démontrables**

- file locale, synchronisation des présences et des notes, résolution de
  conflits et reprise après interruption ;
- Android natif : socle, authentification, navigation, présences/notes offline,
  bulletins, vie scolaire, notifications FCM, factures/reçus/soldes en lecture ;
- iOS natif : mêmes parcours avec Keychain, biométrie, SwiftData et APNs ;
- boîte de notifications, notifications d'événements métier, push et
  préférences ;
- tableau de bord direction, rapports financiers, académiques, assiduité,
  exports PDF/CSV sécurisés, rapports personnel/paie.

**Porte G4 — Mobilité et pilotage**

- [ ] Un enseignant saisit présences et notes en mode avion, puis synchronise
      sans perte.
- [ ] Un conflit de synchronisation est signalé, arbitré côté serveur et
      traçable.
- [ ] Une synchronisation interrompue reprend sans doublon.
- [ ] Aucune mutation financière ou de paie n'entre dans la file offline.
- [ ] Les applications Android et iOS affichent les données du bon tenant et du
      bon enfant.
- [ ] Un parent consulte bulletins, absences, emploi du temps, documents,
      factures, reçus et soldes.
- [ ] FCM et APNs fonctionnent sur appareils réels ; les préférences sont
      respectées.
- [ ] Les rapports et exports respectent les permissions et les URLs signées.
- [ ] La matrice de parité utile est renseignée ; WCAG AA, TalkBack et VoiceOver
      ne présentent aucun bloquant.
- [ ] Le taux de synchronisation atteint ≥ 99 % hors conflits et les conflits non
      résolus restent < 0,5 % en recette.
- [ ] Les builds Android et iOS sont prêts pour la soumission aux stores.

**Point de rupture** : `US-20-01` ouvre la file offline ; elle n'accepte que
présences et notes. Les écrans financiers mobiles sont en ligne ou en lecture.

---

### V5 — Durcissement, pilote et go-live

**Objectif** : prouver que le produit peut être exploité et décider du lancement.

**Périmètre P0** : `US-25-01..06` — **6 stories**, plus la clôture des défauts et
des documents d'exploitation.

**Entrée** : G4 satisfaite ; feature freeze ; campagnes de tests, revues de code,
revue de sécurité et revue de performance terminées ou en cours de clôture.

**Activités**

- tests de charge multi-tenant et vérification des budgets p95 ;
- test d'intrusion, revue OWASP Top 10, permissions, uploads et rate limiting ;
- restauration complète, PITR, mesure du RPO/RTO et exercice de reprise ;
- audit d'accessibilité et de parité utile ;
- alertes, astreinte, runbooks, post-mortems ;
- export complet d'un tenant ;
- recette pilote et décision de go-live.

**Porte G5 — Go/No-Go**

- [ ] Les critères de sortie du MVP du PRD § 17 sont tous démontrés.
- [ ] Aucun défaut bloquant ou majeur non accepté ne subsiste sur les parcours
      critiques.
- [ ] Aucune fuite inter-tenant connue ; les tests croisés passent à 100 %.
- [ ] Les constats critiques et élevés du test d'intrusion sont corrigés ou
      formellement acceptés avec mesure compensatoire.
- [ ] Les budgets de performance sont respectés ou documentés et acceptés.
- [ ] Une restauration réelle respecte RPO ≤ 15 min et RTO ≤ 4 h.
- [ ] L'audit WCAG 2.1 AA, TalkBack et VoiceOver ne présente aucun bloquant.
- [ ] Les applications sont approuvées ou en déploiement progressif sur les
      stores.
- [ ] La conformité d'hébergement (Q29) est documentée.
- [ ] Le rapport de pilote est favorable et signé.
- [ ] Le plan de retour arrière, la communication et l'organisation de support
      sont validés.
- [ ] La décision de go-live est approuvée par le PO, avec avis favorable de la
      sécurité et de l'exploitation.

**Règle d'arrêt** : si une porte G5 est rouge, le go-live est reporté. Le PO peut
réduire la date de lancement, jamais les critères d'isolation, de sécurité, de
paie, de sauvegarde ou de conformité.

---

## 6. Portes, qualité et correspondance BMAD

### 6.1 Synthèse des portes

| Porte | Après | Question de décision | Preuves minimales |
|---|---|---|---|
| G0 | V0 | Le socle est-il sûr et livrable ? | CI, staging, isolation, audit, restauration |
| G1 | V1 | Un établissement est-il configurable ? | Tenant provisionné, structure, documents |
| G2 | V2 | Une année scolaire est-elle peuplée et suivie ? | Élèves, personnel, EDT, appel |
| G3A | V3A | Les résultats et bulletins sont-ils conformes ? | Calculs, publication, versionnement |
| G3B | V3B | L'argent et la paie sont-ils fiables ? | Encaissement, caisse, taux, paie unique |
| G4 | V4 | Le mobile et le pilotage sont-ils utiles et sûrs ? | Offline, parité, notifications, rapports |
| G5 | V5 | Le MVP peut-il être exploité en production ? | PRD § 17, pilote, sécurité, reprise |

Chaque porte est un **point de validation formel** avec un dossier de preuves
archivé. Une porte ne peut pas être franchie par simple écoulement du calendrier.

### 6.2 Sévérité des défauts

| Sévérité | Définition | Règle de sortie |
|---|---|---|
| Bloquant | Fuite inter-tenant, perte de données, faille critique, double paiement, paie non idempotente, parcours critique impossible, bulletin faux | Aucun toléré au pilote ni au go-live |
| Majeur | Parcours critique dégradé avec contournement lourd, écart de permission ou d'audit | Aucun sur les parcours critiques au go-live ; sinon acceptation écrite du PO et plan de correction |
| Mineur | Gêne d'usage, libellé, cosmétique, performance hors cible non critique | Corrigé selon priorité, suivi après go-live |

Un défaut ne devient jamais « acceptable » parce que la date approche. Une
dérogation est écrite, limitée, compensée et approuvée.

### 6.3 Correspondance avec les phases BMAD

| Phase BMAD | Traduction dans le plan | Preuve de clôture |
|---|---|---|
| Phase 10 — Backlog développeur | Estimation et découpage des 140 P0, ordre des sprints | Backlog estimé, dépendances confirmées — **réalisée** |
| Phase 11 — Validation PO | Verrouillage du périmètre et du calendrier | Validation écrite du PO — **réalisée** |
| Phase 12 — Développement | V0 à V4, démonstrations de fin de vague | G0 à G4 |
| Phase 13 — Tests | Automatisation continue, régression, recette pilote | Rapports de test, G5 |
| Phase 14 — Revue de code | Revue continue et revue finale des zones sensibles | Checklist de revue, G5 |
| Phase 15 — Revue de sécurité | Menaces, test d'intrusion, OWASP, permissions | Rapport de sécurité, G5 |
| Phase 16 — Revue de performance | Charge, budgets p95, pagination, exports | Rapport de performance, G5 |
| Phase 17 — Déploiement | Pilote puis go-live, migrations, stores, hypercare | Décision Go/No-Go, G5 |

Les phases 13 à 17 sont exécutées en continu pendant la construction, mais
**chacune possède une clôture formelle avant la mise en production**. Aucune
phase n'est considérée comme acquise par le seul respect du calendrier.

---

## 7. Protocole de pilote

### 7.1 Objectif

Réduire le risque de go-live en faisant exécuter les parcours critiques par de
vrais utilisateurs, avec de vraies données, sur une durée couvrant une clôture de
période et une clôture de caisse.

### 7.2 Établissements et périmètre

| Élément | Cible |
|---|---|
| Établissements | 2 à 3, dont un petit (≤ 150 élèves) et un moyen (≤ 400 élèves) |
| Utilisateurs | Direction, titulaire, enseignants, surveillant, comptable, caissier, gestionnaire de paie, parents |
| Langue et devises | Français, USD et CDF |
| Environnement | Production isolée, données réelles, sauvegardes et support renforcés |
| Appareils | Android API 26 bas de gamme, Android récent, iPhone iOS 16, iPhone récent |
| Durée | 6 semaines : préparation, exécution, revue |
| Données | Saisie assistée et contrôlée ; volume maîtrisé ; aucune importation de masse |

Le pilote inclut au minimum :

- clôture d'une période et génération/publication des bulletins ;
- synthèse annuelle et rattrapage si le calendrier le permet ;
- encaissement, reçu, soldes et clôture de caisse ;
- cycle de paie, approbation et paiement unique ;
- appel et notes hors ligne, puis synchronisation ;
- consultation parent sur web et mobile ;
- notifications, exports et rapports ;
- exercice de restauration et de retour arrière.

### 7.3 Mesures de sortie du pilote

| Dimension | Cible |
|---|---|
| Parcours critiques exécutés | 100 % |
| Bulletins de période publiés | 100 % des classes pilotes |
| Calculs de bulletins contestés pour erreur | 0 |
| Sessions de caisse clôturées | 100 %, écarts expliqués |
| Cycles de paie payés une seule fois | 100 % |
| Synchronisation hors ligne | ≥ 99 % des mutations, hors conflits |
| Conflits non résolus | < 0,5 % |
| Fuites inter-tenant | 0 |
| Incidents bloquants non résolus | 0 |
| Budgets p95 | Respectés sur les parcours critiques |
| Accessibilité | Aucun bloquant WCAG AA / TalkBack / VoiceOver |
| Adoption mobile des enseignants | ≥ 70 % des saisies de présences |
| Score SUS | ≥ 75 |
| Support | Tendance décroissante, aucun incident critique non traité |

Le pilote produit un **rapport de pilote** comprenant les mesures, les incidents,
les dérogations, les corrections et l'avis des établissements. Le rapport est une
pièce obligatoire de G5.

### 7.4 Gestion d'un pilote défavorable

En cas d'échec :

1. le go-live est suspendu ;
2. les défauts sont classés et corrigés selon leur sévérité ;
3. une nouvelle fenêtre de pilote est planifiée ;
4. le PO arbitre entre un report, une réduction de périmètre explicitement
   documentée ou un retour à la rentrée suivante ;
5. les établissements conservent leurs données et peuvent revenir à leur
   processus antérieur sans perte.

Aucun contournement de test n'est autorisé pour tenir la date de rentrée.

---

## 8. Go-live et exploitation

### 8.1 Séquence de mise en production

1. **Staging final** : migrations, smoke tests, restauration et validation de
   version.
2. **Pilote** : production isolée, données réelles, support renforcé.
3. **Décision Go/No-Go** : dossier G5, avis sécurité, exploitation et PO.
4. **Production générale** : déploiement bleu/vert ou progressif, migrations
   expand/contract, worker drainé, rollback applicatif prêt.
5. **Mobile** : Android en déploiement progressif (interne → fermé → public) ;
   iOS via TestFlight puis diffusion progressive.
6. **Hypercare** : 4 semaines de support renforcé, revue quotidienne des
   incidents, corrections limitées aux défauts bloquants ou majeurs.
7. **Revue post-lancement** : 30, 60 et 90 jours.

### 8.2 Conditions d'exploitation

- astreinte et canal d'incident définis avant le go-live ;
- alertes sur disponibilité, erreurs, latence, base, files, sauvegardes ;
- runbooks pour incident, restauration, indisponibilité d'un fournisseur,
  saturation et fuite suspectée ;
- sauvegardes chiffrées, PITR et export de tenant testés ;
- aucun secret dans le dépôt ; rotation documentée ;
- journal d'audit consultable par les rôles autorisés ;
- support de niveau 1 formé ; niveau 2 assuré par l'équipe produit ;
- politique de fenêtre de maintenance hors heures scolaires critiques ;
- communication de version, notes de release et documentation utilisateur.

### 8.3 Retour arrière

- application : retour à la version précédente sans perte de données ;
- schéma : migrations non destructives, compatibles N-1 ;
- mobile : rétrocompatibilité API et déploiement progressif ;
- établissement : conservation des données, export possible, retour au processus
  antérieur sans suppression ;
- incident majeur : décision documentée, communication aux établissements et
  post-mortem.

---

## 9. Releases post-MVP

### 9.1 `1.1.0` — Onboarding et encaissement étendu

**Cible** : 2027-12-17, avant le semestre de janvier 2028.

**Périmètre P1 (12 stories)**

| Domaine | Stories |
|---|---|
| Imports sécurisés | `US-23-01`, `US-23-02`, `US-23-03`, `US-23-04` |
| Élèves et notes | `US-07-07`, `US-11-07` |
| Paiement fournisseur | `US-13-14` |
| Mobile | `US-21-10`, `US-21-11`, `US-22-10`, `US-22-11` |
| Famille | `US-17-06` |

**Pourquoi cette priorité** : l'import de masse et l'encaissement fournisseur
réduisent la charge d'onboarding et l'usage manuel. Les fonctions mobiles de
caisse et de direction restent **en ligne uniquement**.

**Prérequis** : fournisseur de paiement choisi et contracté ; cadre d'import
sécurisé validé ; aucune régression P0 ; rétrocompatibilité API mobile.

### 9.2 `1.2.0` — Pilotage et conformité avancés

**Cible** : 2028-04-14.

**Périmètre P1 (13 stories)**

| Domaine | Stories |
|---|---|
| Droits des personnes | `US-18-05` |
| Plateforme | `US-05-08` |
| Emploi du temps | `US-09-04`, `US-09-05` |
| Vie scolaire | `US-10-04`, `US-10-05` |
| Bulletins | `US-12-09` |
| Finances | `US-13-11`, `US-13-12` |
| Paie | `US-14-08`, `US-14-09` |
| Notifications | `US-16-04`, `US-16-05` |

**Prérequis** : Q28 documentée et validée pour les déclarations ; textes
juridiques pour les consentements ; fournisseur SMS et budget ; format officiel
de bulletin ou nouvelle version `RDC-REF-Vx` ; aucune régression P0.

### 9.3 `2.0.0` — Extensions

**Cible** : rentrée 2028-2029.

**Périmètre P2 (7 stories)**

| Domaine | Stories |
|---|---|
| Ouverture d'une école sans accord de la plateforme | `US-05-07` |
| Centres de coût | `US-13-13` |
| Rapports personnalisés | `US-17-07` |
| Bibliothèque | `US-24-01`, `US-24-02`, `US-24-03`, `US-24-04` |

Ces stories ne sont planifiées qu'après validation d'un besoin réel, d'un modèle
économique et d'une capacité dédiée.

### 9.4 Contrôle des changements

- Un P1 ne peut pas être avancé dans le MVP sans décision PO, ré-estimation et
  compensation de capacité.
- Une story P1 entre en développement seulement si sa story est détaillée, ses
  dépendances sont satisfaites et ses tests de non-régression P0 sont planifiés.
- Une évolution du format officiel de bulletin crée une nouvelle version ; elle
  ne réécrit jamais un bulletin publié.
- Les P2 restent hors engagement tant qu'ils ne sont pas priorisés.

---

## 10. Risques, dépendances et échéances de décision

### 10.1 Registre des risques de release

| Risque | Probabilité | Impact | Réponse | Échéance |
|---|---|---|---|---|
| Q28 (règles de paie, cotisations, déclarations) non tranchée | Moyenne | Critique : blocage de la paie et du MVP | Expert-comptable engagé, ateliers, paramétrage, scénarios de test | Décision 2027-01-31 |
| Q29 (conformité de l'hébergement) non documentée | Moyenne | Critique : blocage de la production | Conseil juridique congolais, DPA, chiffrement, analyse de résidence | Avis 2027-03-31 |
| Imports de masse absents | Élevée | Élevé : onboarding lent, pilote limité | Volume maîtrisé, saisie assistée, `1.1.0` | Cadrage 2027-03-31 |
| Retard mobile/offline | Moyenne | Élevé : glissement de V4 et du pilote | Socles anticipés, contrats stables, parc d'appareils, tests en mode avion | Revue 2027-05-01 |
| Écoles pilotes non recrutées | Moyenne | Critique : pas de pilote, pas de go-live | Convention, accompagnement, contrepartie, plan de secours | Signature 2027-03-31 |
| Spécimen officiel de bulletin indisponible ou modifié | Moyenne | Moyen : évolution post-MVP | `RDC-REF-V1` versionné, `US-12-09` P1 | Continu |
| Revue App Store / Google Play retardée | Moyenne | Moyen : report de la disponibilité mobile | Soumission anticipée, build de recette, respect des politiques | Soumission 2027-07-16 |
| Antivirus indisponible ou faux positifs | Moyenne | Élevé : blocage des documents et PDF | Fournisseur choisi, quarantaine, tests de charge | Choix 2026-12-15 |
| Test d'intrusion tardif | Moyenne | Élevé : go-live retardé | Réservation et périmètre définis tôt | Réservation 2027-04-30 |
| Capacité ou estimation insuffisante | Moyenne | Élevé : glissement du calendrier | Phase 10, découpage des `L`, réserve S22, arbitrage PO | Phase 10 |
| Volume de données pilote sous-estimé | Moyenne | Moyen : retard d'onboarding | Modèles, contrôle, équipe d'onboarding, limite de volume | 2027-06-30 |
| Performance des bulletins ou paiements | Moyenne | Élevé : expérience dégradée | Tests de charge précoces, index, pagination, mesure continue | G3 / G5 |
| Fuite inter-tenant | Faible | Critique | RLS, tests croisés, revue, cloisonnement des caches/stocks/jobs | Continu |
| Paiement double ou paie double | Faible | Critique | Clés d'idempotence, contraintes, tests, audit | Continu |
| Dépendance à un fournisseur cloud | Faible | Moyen | IaC, sauvegardes, procédure de restauration, réversibilité documentée | G5 |

### 10.2 Dépendances externes et dates

| Dépendance | Usage | Échéance | Responsable |
|---|---|---|---|
| Fournisseur e-mail transactionnel | Vérification, reset, notifications | 2026-11-30 | Produit / Ops |
| Comptes et budget AWS `af-south-1` | Environnements et production | 2026-12-15 | Ops |
| Fournisseur antivirus | Uploads et PDF | 2026-12-15 | Sécurité |
| Q28 — règles de paie | Calcul, paiement, déclarations | 2027-01-31 | PO + expert-comptable |
| Q29 — avis juridique hébergement | Pilote et production | 2027-03-31 | PO + conseil juridique |
| Écoles pilotes | Recette | 2027-03-31 | PO |
| Comptes FCM / APNs et stores | Push et diffusion | 2027-03-31 | Mobile / Ops |
| Parc d'appareils réels | Recette mobile et accessibilité | 2027-04-30 | QA |
| Test d'intrusion réservé | Sécurité | 2027-04-30 | Sécurité |
| Données pilotes prêtes et contrôlées | Pilote | 2027-06-30 | Onboarding |
| Builds mobiles soumis | Stores | 2027-07-16 | Mobile |
| Rapport de pilote | Go/No-Go | 2027-08-27 | PO / QA |

---

## 11. Métriques de succès

### 11.1 À la sortie du pilote

- 100 % des parcours critiques exécutés ;
- 100 % des bulletins de période publiés pour les classes pilotes ;
- 0 erreur de calcul constatée sur les bulletins ;
- 100 % des sessions de caisse clôturées et expliquées ;
- 100 % des cycles de paie payés une seule fois ;
- 0 fuite inter-tenant ;
- synchronisation ≥ 99 %, conflits non résolus < 0,5 % ;
- SUS ≥ 75 ; adoption mobile des enseignants ≥ 70 % ;
- budgets p95 respectés sur les parcours critiques.

### 11.2 À 90 jours après le go-live

| Métrique | Cible |
|---|---|
| Disponibilité | ≥ 99,5 % |
| p95 lecture / écriture | < 300 ms / < 800 ms |
| Bulletins publiés dans les délais | 100 % |
| Écarts de caisse non expliqués | 0 |
| Paiements doubles | 0 |
| Paies doubles | 0 |
| Incidents de sécurité | 0 critique, 0 fuite |
| Taux de synchronisation mobile | ≥ 99 % |
| Tickets support par 100 utilisateurs | Tendance décroissante |
| Satisfaction des établissements | Revue trimestrielle, plan d'action |

---

## 12. Gouvernance

| Rituel | Fréquence | Sortie |
|---|---|---|
| Revue de sprint et démonstration | Toutes les 2 semaines | Acceptation des stories, risques |
| Revue de portes G0–G5 | À chaque fin de vague | Décision Go / No-Go de la porte |
| Revue de risque et dépendances | Hebdomadaire | Actions, responsables, échéances |
| Revue de sécurité et performance | Mensuelle puis à chaque porte | Constats, corrections, dérogations |
| Comité de pilotage PO / technique / ops | Bimensuel | Arbitrages de périmètre et de calendrier |
| Revue post-lancement | 30 / 60 / 90 jours | Plan de stabilisation |

**Règles de gouvernance**

- toute décision de report ou de dérogation est écrite et archivée ;
- le PO valide les portes et les changements de périmètre ;
- la sécurité et l'exploitation disposent d'un **droit de veto** sur un go-live
  non conforme ;
- un défaut bloquant ne peut pas être fermé sans preuve de correction et de
  non-régression ;
- les données du pilote sont traitées comme des données de production.

---

## 13. Validation

**Phase 9 validée par le Product Owner le 2026-10-17.**

Le Product Owner a validé :

1. la définition du **MVP = 140 stories P0**, avec web, Android et iOS à la
   disponibilité générale ;
2. le découpage en **vagues V0 à V5** et les portes G0 à G5 ;
3. le **scénario de calendrier** : développement à partir de novembre 2026,
   pilote en juillet-août 2027, disponibilité générale à la rentrée 2027-2028 ;
4. le **protocole de pilote**, ses mesures et la règle de go/no-go ;
5. le maintien des **imports de masse en P1**, avec onboarding assisté et volume
   pilote limité ;
6. le séquencement post-MVP `1.1.0` → `1.2.0` → `2.0.0` ;
7. les échéances de Q28 (2027-01-31) et Q29 (2027-03-31) comme **conditions de
   release**.

La **Phase 10 — Backlog développeur** est produite dans
[`developer-backlog.md`](developer-backlog.md) et validée en Phase 11. Aucun code
de production n'est écrit avant le démarrage de la Phase 12, au sprint S1, le
2026-11-09.

---

## 14. Validation Phase 11

**Phase 11 validée par le Product Owner le 2026-10-18.** Le Product Owner a
validé et verrouillé :

1. le périmètre MVP de **140 stories P0 / 704 points** ;
2. le backlog, le découpage des stories `L` et l'ordre des sprints S1 à S22 ;
3. le calendrier de référence, les portes G0 à G5 et le pilote ;
4. la chaîne documentaire des Phases 1 à 10 ;
5. l'autorisation de la Phase 12 à compter du 2026-11-09.

Le procès-verbal complet est dans
[`validation-phase-11.md`](validation-phase-11.md). Les conditions de release
Q28 et Q29 restent suivies avec échéances et responsables.
