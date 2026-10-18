# CAS D'UTILISATION — SaaS de gestion d'établissements scolaires (RDC)

| Champ | Valeur |
|---|---|
| Document | Use Cases (BMAD — Phase 2 : Analysis) |
| Version | 1.4 — Frais, modes de paiement, caisses et versions mobiles actés |
| Date | 2026-10-17 |
| Statut | **Validé (Phase 11, PO, 2026-10-18)** — périmètre MVP verrouillé ; voir [validation Phase 11](../planning/validation-phase-11.md) |
| Entrées | `docs/business/product-brief.md`, `docs/requirements/prd.md` |
| Portée | Web, Android, iOS (parité utile par rôle) — RDC, USD/CDF, français |

> **Conventions.** Chaque cas d'utilisation porte un identifiant `UC-DOMAINE-NNN`.
> Les priorités suivent le PRD (`P0` MVP). Les permissions sont indicatives du PRD
> et seront figées en Phase 4. Les scénarios GIVEN/WHEN/THEN détaillés relèvent des
> Stories (Phase 7) ; ce document décrit les **flux métier** et leurs exceptions.
> **Mobile** : sauf mention contraire, chaque UC est disponible sur les trois clients
> pour un utilisateur disposant de la permission, avec une UX adaptée à la plateforme.

---

## 1. Acteurs

| Acteur | Type | Portée |
|---|---|---|
| Visiteur | Humain | Demandeur d'inscription d'établissement |
| SUPER_ADMIN | Interne SaaS | Global |
| SUPER_COMPTABLE | Interne SaaS | Global finances |
| Promoteur | Tenant | Établissement privé |
| Directeur | Tenant | Maternelle/primaire |
| Préfet des études | Tenant | Secondaire |
| Directeur des études | Tenant | Secondaire |
| Directeur des disciplines | Tenant | Secondaire |
| Surveillant | Tenant | Secondaire |
| Comptable | Tenant | Finances/paie |
| Bibliothécaire | Tenant | Bibliothèque |
| Enseignant | Tenant | Classes/matières affectées |
| Parent / Tuteur | Tenant | Ses enfants |
| Élève | Tenant | Lui-même |
| Personnel | Tenant | Permissions composées |
| Système | Technique | Jobs, synchronisation, notifications |

---

## 2. Catalogue des cas d'utilisation

### 2.1 Socle SaaS

| ID | Cas d'utilisation | Acteur(s) | Prio | FR |
|---|---|---|---|---|
| UC-SAS-001 | Demander l'inscription d'un établissement | Visiteur | P0 | FR-SAAS-001 |
| UC-SAS-002 | Traiter une demande d'inscription | SUPER_ADMIN | P0 | FR-SAAS-002, 003 |
| UC-SAS-003 | Activer, suspendre, réactiver un tenant | SUPER_ADMIN | P0 | FR-SAAS-004, 005 |
| UC-SAS-004 | Gérer plans et abonnements | SUPER_ADMIN | P0 | FR-SAAS-006, FR-SBS-001/002/005 |
| UC-SAS-005 | Facturer et encaisser l'abonnement SaaS | SUPER_COMPTABLE | P0 | FR-SBS-003, FR-SAAS-007 |
| UC-SAS-006 | Consulter les statistiques globales | SUPER_ADMIN | P0 | FR-SAAS-008 |
| UC-SAS-007 | Accéder au tenant en mode support | SUPER_ADMIN | P1 | FR-SAAS-009 |
| UC-SAS-008 | Gérer les comptes globaux | SUPER_ADMIN | P0 | FR-SAAS-011 |
| UC-SAS-009 | Consulter les impayés SaaS | SUPER_COMPTABLE | P1 | FR-SBS-004, FR-SAAS-012 |

### 2.2 Configure l'établissement

| ID | Cas d'utilisation | Acteur(s) | Prio | FR |
|---|---|---|---|---|
| UC-TNT-001 | Configurer l'identité et les paramètres de l'école | Promoteur/Directeur | P0 | FR-TNT-001/002/006/008/009 |
| UC-TNT-002 | Créer une année scolaire et ses périodes | Direction | P0 | FR-TNT-003/004 |
| UC-TNT-003 | Gérer les campus | Direction | P1 | FR-TNT-005 |
| UC-TNT-004 | Consulter l'abonnement de l'école | Promoteur | P0 | FR-TNT-007 |
| UC-ACD-001 | Activer les niveaux et cycles | Direction | P0 | FR-ACD-001/002 |
| UC-ACD-002 | Créer et configurer les sections du secondaire | Direction | P0 | FR-ACD-003/004 |
| UC-ACD-003 | Créer une classe (dont classes parallèles) | Direction | P0 | FR-ACD-005/006/007/008/010 |
| UC-ACD-004 | Archiver une classe | Direction | P0 | FR-ACD-009 |
| UC-ACD-005 | Gérer les matières | Direction | P0 | FR-ACD-011/012 |
| UC-ACD-006 | Gérer salles et créneaux | Direction | P1 | FR-ACD-013/014 |
| UC-ACD-007 | Configurer les cours d'une classe (dont cours optionnels) | Direction/Préfet | P0 | FR-ACD-016/017/018, FR-RCP-014/015 |

### 2.3 Identités et accès

| ID | Cas d'utilisation | Acteur(s) | Prio | FR |
|---|---|---|---|---|
| UC-AUTH-001 | Se connecter | Tous | P0 | FR-AUTH-001/002/005 |
| UC-AUTH-002 | Rafraîchir ou révoquer une session | Utilisateur | P0 | FR-AUTH-002/003/009 |
| UC-AUTH-003 | Réinitialiser son mot de passe | Utilisateur | P0 | FR-AUTH-004 |
| UC-AUTH-004 | Activer le MFA | Rôles sensibles | P0 | FR-AUTH-006 |
| UC-AUTH-005 | Changer de tenant | Utilisateur multi-tenant | P0 | FR-IAM-002, FR-AUTH-008 |
| UC-AUTH-006 | Déverrouiller par biométrie | Utilisateur mobile | P1 | FR-AUTH-007 |
| UC-IAM-001 | Créer/inviter un utilisateur | Direction | P0 | FR-IAM-001/011 |
| UC-IAM-002 | Créer un rôle personnalisé | Promoteur/Directeur | P0 | FR-IAM-005/006/008 |
| UC-IAM-003 | Assigner/retirer un rôle | Direction | P0 | FR-IAM-003/007/009 |
| UC-IAM-004 | Désactiver un utilisateur | Direction | P0 | FR-IAM-015 |
| UC-IAM-005 | Consulter et révoquer ses sessions | Utilisateur | P0 | FR-IAM-013 |

### 2.4 Employés et paie

| ID | Cas d'utilisation | Acteur(s) | Prio | FR |
|---|---|---|---|---|
| UC-HR-001 | Créer un employé sans compte utilisateur | Comptable/Direction | P0 | FR-HR-001/002/003 |
| UC-HR-002 | Créer et gérer un contrat | Comptable/Direction | P0 | FR-HR-004/005/006 |
| UC-HR-003 | Enregistrer primes, retenues et avances | Comptable | P0 | FR-HR-007 |
| UC-HR-004 | Consulter l'historique d'un employé | Comptable/Direction | P0 | FR-HR-008, FR-PAY-007 |
| UC-PAY-001 | Préparer un cycle de paie | Comptable | P0 | FR-HR-008, FR-PAY-001 |
| UC-PAY-002 | Approuver un cycle de paie | Direction/Promoteur | P0 | FR-PAY-003 |
| UC-PAY-003 | Payer un cycle et générer les bulletins | Comptable | P0 | FR-PAY-002/004/008 |
| UC-PAY-004 | Consulter/exporter les états de paie | Comptable/Direction | P1 | FR-PAY-009 |
| UC-PAY-005 | Consulter son bulletin de paie | Employé | P1 | FR-PAY-007/008 |

### 2.5 Élèves, parents, enseignants

| ID | Cas d'utilisation | Acteur(s) | Prio | FR |
|---|---|---|---|---|
| UC-STD-001 | Créer un élève | Direction/Secrétariat | P0 | FR-STD-001/002/003 |
| UC-STD-002 | Modifier un élève | Direction/Secrétariat | P0 | FR-STD-004 |
| UC-STD-003 | Archiver/restaurer un élève | Direction | P0 | FR-STD-004/013 |
| UC-STD-004 | Inscrire un élève dans une année et une classe | Direction/Secrétariat | P0 | FR-STD-005/006/013 |
| UC-STD-005 | Changer un élève de classe en cours d'année | Direction | P0 | FR-STD-007, BR-STD-05 |
| UC-STD-006 | Réinscrire un élève pour une nouvelle année | Direction/Secrétariat | P0 | FR-STD-008 |
| UC-STD-007 | Lier un parent à un élève | Direction/Secrétariat | P0 | FR-STD-010/011 |
| UC-STD-008 | Importer des élèves | Secrétariat | P1 | FR-STD-014 |
| UC-STD-009 | Consulter le dossier de son enfant | Parent | P0 | FR-STD-012, FR-NOT-009, FR-RCP-007 |
| UC-STD-010 | Consulter son propre dossier | Élève | P1 | FR-STD-015 |
| UC-TCH-001 | Affecter un titulaire (fondamental) | Direction | P0 | FR-TCH-002 |
| UC-TCH-002 | Affecter un enseignant à une matière/classe (secondaire) | Préfet/Direction | P0 | FR-TCH-003/004 |
| UC-TCH-003 | Remplacer un enseignant | Direction | P0 | FR-TCH-005/007 |
| UC-TCH-004 | Consulter ses affectations | Enseignant | P0 | FR-TCH-009 |

### 2.6 Vie scolaire, évaluation et bulletins

| ID | Cas d'utilisation | Acteur(s) | Prio | FR |
|---|---|---|---|---|
| UC-ATT-001 | Saisir les présences en ligne | Enseignant/Surveillant | P0 | FR-ATT-001/002/006 |
| UC-ATT-002 | Saisir les présences hors ligne | Enseignant | P0 | FR-ATT-009, FR-OFF-* |
| UC-ATT-003 | Corriger une présence | Enseignant/Surveillant | P0 | FR-ATT-004 |
| UC-ATT-004 | Justifier une absence | Parent/Élève/Surveillant | P1 | FR-ATT-005 |
| UC-ATT-005 | Consulter les statistiques de présence | Direction/Surveillant | P1 | FR-ATT-008 |
| UC-EXM-001 | Créer une évaluation | Enseignant/Préfet | P0 | FR-EXM-001/002/003 |
| UC-NOT-001 | Saisir des notes | Enseignant | P0 | FR-NOT-001/002/003/007 |
| UC-NOT-002 | Corriger une note publiée | Préfet/Direction | P0 | FR-NOT-004/005 |
| UC-NOT-003 | Consulter les notes publiées | Parent/Élève | P0 | FR-NOT-009 |
| UC-RCP-001 | Générer les bulletins d'une classe | Préfet/Direction | P0 | FR-RCP-001/002/007/014/015/016/017/018/019/020/021 |
| UC-RCP-002 | Publier les bulletins | Préfet/Direction | P0 | FR-RCP-002/003/008/017/019 |
| UC-RCP-003 | Corriger un bulletin (avenant) | Direction | P0 | FR-RCP-003 |
| UC-RCP-004 | Exporter les bulletins | Direction | P1 | FR-RCP-006 |
| UC-RCP-005 | Gérer les versions du modèle de bulletin | Super Admin/Direction | P1 | FR-RCP-010/019 |

### 2.7 Emploi du temps

| ID | Cas d'utilisation | Acteur(s) | Prio | FR |
|---|---|---|---|---|
| UC-TTB-001 | Créer une entrée d'emploi du temps | Préfet/Direction | P0 | FR-TTB-001/002/003/004 |
| UC-TTB-002 | Détecter et résoudre un conflit | Préfet/Direction | P0 | FR-TTB-003/008 |
| UC-TTB-003 | Publier l'emploi du temps | Préfet/Direction | P1 | FR-TTB-005 |
| UC-TTB-004 | Substituer un enseignant ponctuellement | Préfet/Direction | P1 | FR-TTB-006 |
| UC-TTB-005 | Consulter son emploi du temps | Enseignant/Élève/Parent | P0 | FR-TTB-007 |

### 2.8 Finances

| ID | Cas d'utilisation | Acteur(s) | Prio | FR |
|---|---|---|---|---|
| UC-FIN-001 | Configurer les frais, modes de paiement et caisses | Comptable | P0 | FR-FIN-001/002 |
| UC-FIN-002 | Générer des factures | Comptable | P0 | FR-FIN-003/004 |
| UC-FIN-003 | Enregistrer un paiement dans la même devise | Comptable | P0 | FR-FIN-006/007 |
| UC-FIN-004 | Enregistrer un paiement CDF sur facture USD | Comptable | P0 | FR-FIN-011/012/017 |
| UC-FIN-005 | Annuler ou rembourser un paiement/facture | Comptable/Direction | P1 | FR-FIN-009/010 |
| UC-FIN-006 | Suivre les impayés | Comptable/Direction | P0 | FR-FIN-016/022 |
| UC-FIN-007 | Enregistrer une dépense | Comptable | P0 | FR-FIN-014/015 |
| UC-FIN-008 | Exporter les rapports financiers | Comptable/Direction | P0 | FR-FIN-013, FR-RPT-005/006 |
| UC-FIN-009 | Gérer un crédit/trop-perçu | Comptable | P1 | FR-FIN-008 |
| UC-FIN-010 | Clôturer une journée de caisse | Comptable | P1 | FR-FIN-020 |
| UC-FIN-011 | Saisir et valider un taux USD/CDF | Comptable | P0 | FR-FIN-023/024, BR-FIN-03 |

### 2.9 Support et exploitation

| ID | Cas d'utilisation | Acteur(s) | Prio | FR |
|---|---|---|---|---|
| UC-LIB-001 | Prêter un ouvrage | Bibliothécaire | P2 | FR-LIB-001/002 |
| UC-LIB-002 | Retourner un ouvrage | Bibliothécaire | P2 | FR-LIB-002/003 |
| UC-NTF-001 | Notifier une absence | Système | P1 | FR-NTF-003/005 |
| UC-NTF-002 | Notifier la publication d'un bulletin | Système | P1 | FR-RCP-002, FR-NTF-003 |
| UC-NTF-003 | Gérer ses préférences de notification | Utilisateur | P2 | FR-NTF-007 |
| UC-DOC-001 | Téléverser un document | Utilisateur autorisé | P0 | FR-DOC-001/002/003 |
| UC-DOC-002 | Consulter un document | Utilisateur autorisé | P0 | FR-DOC-003/004 |
| UC-RPT-001 | Consulter un tableau de bord | Direction/Comptable | P1 | FR-RPT-001 |
| UC-RPT-002 | Générer et exporter un rapport | Direction/Comptable | P0 | FR-RPT-002..007 |
| UC-AUD-001 | Consulter le journal d'audit | Direction/Promoteur | P0 | FR-AUD-001..004 |
| UC-OFF-001 | Synchroniser les actions hors ligne | Système/Utilisateur | P0 | FR-OFF-002..005/009 |
| UC-OFF-002 | Résoudre un conflit de synchronisation | Utilisateur | P0 | FR-OFF-005 |
| UC-SUP-001 | Tenter un accès inter-tenant (abus) | Attaquant | P0 | MT-05, BR-IAM-05 |

---

## 3. Cas d'utilisation détaillés (parcours critiques)

### UC-SAS-002 — Traiter une demande d'inscription d'établissement

- **Acteur principal** : SUPER_ADMIN.
- **Objectif** : valider ou refuser un établissement et provisionner son tenant.
- **Préconditions** : demande soumise avec informations minimales et contacts valides.
- **Postconditions (succès)** : tenant créé (`pending_activation`), administrateur
  initial invité, demande marquée acceptée, audit créé.
- **Postconditions (échec)** : demande refusée avec motif, aucun tenant créé.
- **Permissions** : `saas.tenant.read`, `saas.tenant.approve`.
- **FR liées** : FR-SAAS-001/002/003/004, FR-SBS-001, BR-TEN-01/06.

**Flux principal**
1. Le SUPER_ADMIN consulte la file des demandes.
2. Il ouvre une demande et vérifie l'identité, les niveaux et les contacts.
3. Il accepte la demande et choisit le plan initial/essai.
4. Le système crée le tenant, l'école, l'année scolaire initiale (brouillon) et
   l'invitation de l'administrateur.
5. Une notification est envoyée au demandeur ; un audit est enregistré.

**Alternatives**
- A1 — Informations incomplètes : la demande est mise en attente et un complément
  est demandé ; aucune création.
- A2 — Refus : motif obligatoire, notification, audit ; la demande peut être
  rouverte si le demandeur fournit de nouveaux éléments.
- A3 — Doublon probable (même école déjà existante) : avertissement ; fusion ou
  refus selon décision tracée.

**Exceptions**
- E1 — Échec de création transactionnelle : aucun tenant partiel n'est visible ;
  l'opération est rejouable avec idempotence.
- E2 — E-mail d'invitation non délivré : l'administrateur peut renvoyer l'invitation.

---

### UC-SAS-003 — Activer, suspendre, réactiver un tenant

- **Acteur principal** : SUPER_ADMIN.
- **Objectif** : piloter le cycle de vie d'un tenant selon l'abonnement et le contrat.
- **Préconditions** : tenant existant ; motif disponible pour toute suspension.
- **Postconditions** : état du tenant mis à jour ; sessions éventuellement révoquées ;
  notification ; audit.
- **Permissions** : `saas.tenant.suspend`, `saas.tenant.approve`.
- **FR liées** : FR-SAAS-004/005, FR-SBS-004, BR-TEN-03/04.

**Flux principal**
1. Le SUPER_ADMIN sélectionne le tenant et l'action.
2. Le système vérifie la transition autorisée (`active→suspended`, etc.).
3. Le motif est saisi (suspension) ou la régularisation est vérifiée (réactivation).
4. L'état est mis à jour ; selon le cas, les sessions métier sont révoquées.
5. Les administrateurs du tenant sont notifiés ; l'audit est créé.

**Alternatives**
- A1 — Suspension pour impayé : applique la politique de grâce et notifie avant
  blocage.
- A2 — Réactivation : vérifie le paiement/accord ; restaure l'accès sans perte de
  données.
- A3 — Archivage : interdit si des obligations de rétention sont en cours ; sinon
  tenant en lecture seule, export disponible.

**Exceptions**
- E1 — Transition interdite : refus explicite, aucun effet.
- E2 — Incident d'envoi de notification : l'état est appliqué, l'échec est journalisé
  et rejouable.

---

### UC-TNT-002 — Créer une année scolaire et ses périodes

- **Acteur principal** : Directeur/Préfet (permission `academic.year.manage`).
- **Objectif** : ouvrir une année et définir ses périodes d'évaluation.
- **Préconditions** : école configurée ; au moins un niveau actif.
- **Postconditions (succès)** : année créée en `planned` ; périodes créées et
  validées ; une seule année `active`.
- **Permissions** : `academic.year.manage`.
- **FR liées** : FR-TNT-003/004, FR-ACD-001, BR-ACD-01/02.

**Flux principal**
1. L'acteur crée une année (libellé, dates).
2. Il ajoute les périodes (nom, dates, ordre).
3. Le système vérifie l'absence de chevauchement et la cohérence des dates.
4. L'acteur active l'année ; le système vérifie qu'aucune autre année n'est active.
5. L'audit est enregistré.

**Alternatives**
- A1 — Année existante : duplication contrôlée, avec réinitialisation des données
  opérationnelles (pas des historiques).
- A2 — Périodes non adjacentes : autorisé seulement si la configuration l'exige ;
  avertissement.

**Exceptions**
- E1 — Chevauchement de périodes : refus.
- E2 — Activation d'une deuxième année : refus ; clôture préalable requise.

---

### UC-ACD-003 — Créer une classe (et des classes parallèles)

- **Acteur principal** : Directeur/Préfet (permission `academic.class.manage`).
- **Objectif** : créer une classe unique ou plusieurs parallèles (A, B, C…).
- **Préconditions** : année `planned` ou `active` ; grade actif ; section applicable.
- **Postconditions** : classe(s) créée(s), unique(s), rattachée(s) à l'année.
- **Permissions** : `academic.class.manage`.
- **FR liées** : FR-ACD-005/006/007/008, BR-ACD-05/06.

**Flux principal**
1. L'acteur choisit l'année, le grade, la section (si secondaire) et le campus.
2. Il saisit une ou plusieurs parallèles (ex. `A`, `B`, `C`, `Bis`).
3. Il définit la capacité et le nom d'affichage (ou applique le modèle).
4. Le système vérifie l'unicité et les contraintes.
5. Les classes sont créées ; l'audit est enregistré.

**Alternatives**
- A1 — Parallèle déjà existante : refus avec indication de la classe en conflit.
- A2 — Capacité dépassée plus tard : selon configuration, avertissement ou blocage
  à l'inscription.
- A3 — Création en masse : l'acteur fournit une plage (`A` à `F`) ; chaque classe
  est validée individuellement.

**Exceptions**
- E1 — Grade sans section requise : refus si le niveau exige une section.
- E2 — Année clôturée : refus.

---

### UC-ACD-007 — Configurer les cours d'une classe (dont optionnels)

- **Acteur principal** : Directeur/Préfet (permission `academic.class_subject.manage`).
- **Objectif** : définir la liste réelle des cours suivis par une classe, y compris
  les cours optionnels propres à cette classe, et leurs coefficients effectifs.
- **Préconditions** : classe `planned` ou `active` ; offres de matières existantes
  pour le grade/section/année.
- **Postconditions** : liste `ClassSubject` enregistrée ; nombre de cours et
  coefficients effectifs disponibles pour l'emploi du temps, les notes et le bulletin ;
  audit.
- **Permissions** : `academic.class_subject.manage`.
- **FR liées** : FR-ACD-016/017/018, FR-RCP-014/015, FR-NOT-007.

**Flux principal**
1. L'acteur choisit l'année et la classe.
2. Le système propose les cours obligatoires issus des offres du grade/section.
3. L'acteur valide les cours obligatoires, ajoute un ou plusieurs cours optionnels
   (offre existante ou offre créée pour la section), et peut surcharger le coefficient
   effectif de chaque cours.
4. Le système vérifie l'unicité, la cohérence de l'offre avec la classe et
   `coefficient > 0`.
5. La liste est enregistrée ; les brouillons de bulletin de la classe sont recalculés,
   jamais les bulletins publiés ; audit.

**Alternatives**
- A1 — Copier la liste d'une autre classe de la même section comme point de départ.
- A2 — Désactiver un cours optionnel en cours d'année : possible tant que les notes
  et bulletins ne sont pas publiés ; les notes existantes sont conservées.
- A3 — Cours optionnel partagé par plusieurs classes : la même offre est instanciée
  dans chaque classe concernée.

**Exceptions**
- E1 — Doublon de cours dans la classe : refus.
- E2 — Offre incohérente avec le grade/section/année : refus.
- E3 — Coefficient ≤ 0 : refus.
- E4 — Bulletin déjà publié : la modification ne modifie pas le bulletin ; un avenant
  ou un nouveau bulletin est requis.

---

### UC-IAM-002 — Créer un rôle personnalisé

- **Acteur principal** : Promoteur/Directeur (permission `role.create`).
- **Objectif** : donner un accès précis à un personnel (secrétaire, infirmier, etc.).
- **Préconditions** : catalogue de permissions chargé ; acteur possédant lui-même
  les permissions sélectionnées.
- **Postconditions** : rôle créé, assignable, audité ; aucune permission globale.
- **Permissions** : `role.create`, `permission` correspondantes.
- **FR liées** : FR-IAM-005/006/008, BR-IAM-01/02/03.

**Flux principal**
1. L'acteur nomme le rôle et choisit son périmètre (tenant, niveaux/classes).
2. Il sélectionne des permissions de tenant.
3. Le système filtre les permissions non détenues par l'acteur et les permissions SaaS.
4. Il enregistre ; le rôle est disponible pour assignation.
5. Un audit est créé.

**Alternatives**
- A1 — Rôle équivalent existant : avertissement de doublon, création possible avec
  nom distinct.
- A2 — Retrait d'une permission à un rôle utilisé : impact calculé ; les sessions
  concernées perdent la permission immédiatement.

**Exceptions**
- E1 — Permission SaaS ou hors périmètre : refus.
- E2 — Nom en conflit avec un rôle système : refus.

---

### UC-IAM-003 — Assigner un rôle

- **Acteur principal** : Direction (permission `role.assign`).
- **Objectif** : accorder les accès d'un utilisateur dans le tenant.
- **Préconditions** : utilisateur membre ; rôle existant ; règle d'applicabilité
  respectée (ex. secondaire présent).
- **Postconditions** : rôle assigné ; permissions effectives immédiatement ; audit.
- **Permissions** : `role.assign`.
- **FR liées** : FR-IAM-003/007/009, BR-IAM-04/06.

**Flux principal**
1. L'acteur sélectionne l'utilisateur et un ou plusieurs rôles.
2. Le système vérifie l'appartenance au tenant et l'applicabilité.
3. Il vérifie que l'acteur détient les permissions qu'il attribue.
4. L'assignation est enregistrée ; les caches d'autorisation sont invalidés.
5. Un audit est créé (ancien/nouveau).

**Alternatives**
- A1 — Rôle incompatible (secondaire absent) : refus explicite.
- A2 — Retrait : immédiat, sessions recalculées.

**Exceptions**
- E1 — Utilisateur désactivé : refus.
- E2 — Auto-attribution au-delà de ses droits : refus.

---

### UC-AUTH-001 — Se connecter

- **Acteur principal** : Utilisateur.
- **Objectif** : obtenir une session sécurisée dans le bon tenant.
- **Préconditions** : compte actif ; tenant actif (ou rôle SaaS) ; identifiant vérifié.
- **Postconditions (succès)** : tokens émis ; contexte tenant déterminé ; audit de
  connexion ; appareil enregistré.
- **Permissions** : aucune (endpoint public limité).
- **FR liées** : FR-AUTH-001/002/005/008/010, BR-IAM-06.

**Flux principal**
1. L'utilisateur saisit son adresse e-mail et son mot de passe.
2. Le système applique le rate limiting et vérifie le hash Argon2id.
3. Si MFA est activé, un second facteur est demandé.
4. Le système détermine les appartenances ; si plusieurs tenants, un choix explicite
   est présenté.
5. Les tokens sont émis (access court, refresh rotatif) ; la session est journalisée.

**Alternatives**
- A1 — Compte multi-tenant : choix du tenant ; aucun contexte par défaut silencieux.
- A2 — MFA échoué : nouvelle tentative limitée ; verrouillage temporaire.
- A3 — Compte sans appartenance active : accès refusé avec message générique.

**Exceptions**
- E1 — Identifiants invalides : message générique, pas d'énumération de comptes.
- E2 — Tenant suspendu : connexion métier refusée ; message indiquant de contacter
  l'établissement.
- E3 — Trop de tentatives : blocage temporaire, audit, alerte.

---

### UC-AUTH-005 — Changer de tenant

- **Acteur principal** : Utilisateur appartenant à plusieurs tenants.
- **Objectif** : basculer de contexte sans mélange de données.
- **Préconditions** : appartenance active dans le tenant cible.
- **Postconditions** : nouveau contexte ; tokens ou scope réémis ; cache local purgé
  sur mobile ; aucune donnée de l'ancien tenant visible.
- **Permissions** : appartenance au tenant cible.
- **FR liées** : FR-IAM-002, FR-AUTH-008, FR-OFF-007, MT-10.

**Flux principal**
1. L'utilisateur ouvre le sélecteur de tenant.
2. Le système liste uniquement les appartenances autorisées.
3. L'utilisateur choisit le tenant.
4. Le serveur vérifie l'appartenance, réémet le contexte et invalide les caches.
5. Le client recharge les données du nouveau tenant.

**Exceptions**
- E1 — Appartenance révoquée entre-temps : refus, retour au contexte précédent sûr.
- E2 — Mobile hors ligne : le changement de tenant est refusé tant que la
  vérification serveur n'est pas possible ; le cache est purgé.

---

### UC-HR-001 — Créer un employé sans compte utilisateur

- **Acteur principal** : Comptable/Direction (permission `employee.create`).
- **Objectif** : enregistrer un travailleur rémunéré sans accès applicatif.
- **Préconditions** : fonction et contrat connus ; aucune exigence de compte.
- **Postconditions** : employé et contrat créés ; paie possible ; aucun compte.
- **Permissions** : `employee.create`, `contract.create`.
- **FR liées** : FR-HR-001/002/003/004, FR-PAY-006, BR-IAM-08.

**Flux principal**
1. L'acteur crée l'employé (identité, fonction, date d'embauche, matricule).
2. Il optionnellement lie un utilisateur existant, ou laisse vide.
3. Il crée le contrat (type, dates, salaire, devise).
4. Le système vérifie l'unicité du matricule et la cohérence des dates.
5. L'employé devient éligible à la paie ; audit.

**Alternatives**
- A1 — Lien utilisateur créé plus tard : possible, sans perte de paie.
- A2 — Aucun contrat : employé créé en `draft`, non éligible à la paie tant qu'un
  contrat actif n'existe pas.

**Exceptions**
- E1 — Matricule dupliqué : refus.
- E2 — Contrats qui se chevauchent : refus ou avertissement selon la politique.

---

### UC-PAY-001 — Préparer un cycle de paie

- **Acteur principal** : Comptable (permission `payroll.create`).
- **Objectif** : calculer la paie d'une période pour les employés éligibles.
- **Préconditions** : période de paie ouverte ; contrats actifs ; éléments variables
  saisis.
- **Postconditions** : cycle `draft` avec lignes calculées ; aucun paiement.
- **Permissions** : `payroll.create`, `salary.read`.
- **FR liées** : FR-HR-008, FR-PAY-001/007/008, BR-PAY-02/03.

**Flux principal**
1. Le comptable choisit la période et vérifie les employés éligibles.
2. Il ajoute/ajuste primes, retenues et avances selon permissions.
3. Le système calcule les lignes (base, ajouts, retenues, avances, net) en unité
   mineure et dans la devise du contrat.
4. Les anomalies (contrat absent, montant incohérent) sont listées.
5. Le cycle est enregistré en brouillon ; audit.

**Alternatives**
- A1 — Employé sans contrat actif : exclu avec avertissement ; inclusion motivée
  possible si autorisée.
- A2 — Avance supérieure au net : refus ou plafonnement configuré.

**Exceptions**
- E1 — Devise manquante : refus.
- E2 — Période déjà clôturée : refus.

---

### UC-PAY-002 — Approuver un cycle de paie

- **Acteur principal** : Direction/Promoteur (permission `payroll.approve`).
- **Objectif** : valider un cycle avant paiement.
- **Préconditions** : cycle `draft` complet ; acteur différent du créateur.
- **Postconditions** : cycle `approved`, immuable ; audit.
- **Permissions** : `payroll.approve`.
- **FR liées** : FR-PAY-002/003, BR-PAY-04/05.

**Flux principal**
1. L'approbateur consulte le récapitulatif et les lignes.
2. Il vérifie les anomalies et la masse salariale.
3. Il approuve ou rejette avec motif.
4. En cas d'approbation, le cycle devient immuable ; audit.

**Exceptions**
- E1 — Auto-approbation : refus, sauf dérogation motivée et auditée.
- E2 — Données modifiées entre consultation et approbation : la version est
  vérifiée ; conflit renvoyé.

---

### UC-PAY-003 — Payer un cycle de paie

- **Acteur principal** : Comptable (permission `payroll.pay`).
- **Objectif** : enregistrer le paiement du cycle et générer les bulletins.
- **Préconditions** : cycle `approved` ; mode de paiement disponible.
- **Postconditions** : cycle `paid` ; paiement unique ; bulletins PDF ; audit.
- **Permissions** : `payroll.pay`.
- **FR liées** : FR-PAY-004/008, BR-PAY-06/07.

**Flux principal**
1. Le comptable choisit la date, la devise et la référence de paiement.
2. Le système applique le taux du jour si la devise diffère du contrat.
3. Il vérifie l'idempotence et l'absence de paiement existant.
4. Le paiement est enregistré ; les bulletins sont générés.
5. L'audit est créé ; les employés autorisés peuvent consulter leur bulletin.

**Exceptions**
- E1 — Double paiement : refus.
- E2 — Taux manquant : refus, saisie demandée.
- E3 — Échec de génération PDF : le paiement reste valide, la génération est
  rejouable ; aucune donnée perdue.

---

### UC-STD-001 — Créer un élève

- **Acteur principal** : Direction/Secrétariat (permission `student.create`).
- **Objectif** : enregistrer un élève dans le tenant, sans inscription.
- **Préconditions** : tenant actif ; acteur autorisé.
- **Postconditions** : élève créé avec matricule unique ; audit ; aucune visibilité
  inter-tenant.
- **Permissions** : `student.create`.
- **FR liées** : FR-STD-001/002/003, BR-STD-01/04.

**Flux principal**
1. L'acteur saisit identité, date de naissance, genre et contacts.
2. Le système propose un matricule ou valide la saisie.
3. Il détecte les doublons probables et affiche un avertissement.
4. L'acteur confirme ; l'élève est créé dans le tenant courant.
5. Un audit est créé.

**Alternatives**
- A1 — Doublon confirmé : création autorisée, les deux fiches restent distinctes.
- A2 — Photo ajoutée : upload sécurisé, validation de type/taille.

**Exceptions**
- E1 — Matricule dupliqué : refus avec indication.
- E2 — Tentative d'écriture dans un autre tenant : refus `403`/`404` et incident
  journalisé.

---

### UC-STD-004 — Inscrire un élève dans une année et une classe

- **Acteur principal** : Direction/Secrétariat (permission `enrollment.create`).
- **Objectif** : rendre l'élève actif dans une année et une classe.
- **Préconditions** : élève existant ; année active/planifiée ; classe valide.
- **Postconditions** : inscription active unique ; élève visible dans la classe ;
  audit.
- **Permissions** : `enrollment.create`.
- **FR liées** : FR-STD-005/006, BR-STD-02/03.

**Flux principal**
1. L'acteur sélectionne l'élève, l'année et la classe.
2. Le système vérifie l'unicité de l'inscription active et la cohérence
   année/classe/campus.
3. Il vérifie la capacité (avertissement ou blocage selon configuration).
4. L'inscription est créée ; les frais applicables peuvent être proposés.
5. L'audit est créé.

**Alternatives**
- A1 — Réinscription : l'acteur confirme la nouvelle année ; une nouvelle inscription
  est créée, l'historique est conservé.
- A2 — Élève archivé : restauration proposée avant inscription.

**Exceptions**
- E1 — Inscription active déjà existante : refus.
- E2 — Classe d'une autre année : refus.
- E3 — Classe archivée : refus.

---

### UC-STD-005 — Changer un élève de classe en cours d'année

- **Acteur principal** : Direction (permission `enrollment.transfer`).
- **Objectif** : transférer un élève sans perdre son historique.
- **Préconditions** : inscription active ; classe cible ouverte.
- **Postconditions** : nouvelle affectation datée ; historique conservé ; audit ;
  notes/présences antérieures inchangées.
- **Permissions** : `enrollment.transfer`.
- **FR liées** : FR-STD-007, BR-STD-05.

**Flux principal**
1. L'acteur sélectionne l'élève et la classe cible.
2. Il saisit la date d'effet et le motif.
3. Le système clôt l'affectation courante et crée la nouvelle.
4. Les sessions futures reflètent la nouvelle classe.
5. L'audit est créé ; les enseignants concernés voient l'élève selon les dates.

**Exceptions**
- E1 — Date antérieure à la dernière note : autorisée uniquement avec permission
  renforcée et audit.
- E2 — Classe cible pleine : avertissement/blocage selon configuration.

---

### UC-STD-007 — Lier un parent à un élève

- **Acteur principal** : Direction/Secrétariat (permission `parent.link.manage`).
- **Objectif** : donner au parent l'accès aux données de son enfant.
- **Préconditions** : élève existant ; parent existant ou à créer.
- **Postconditions** : lien actif et vérifié ; accès limité à cet enfant ; audit.
- **Permissions** : `parent.link.manage`.
- **FR liées** : FR-STD-010/011/012, BR-STD-07/08.

**Flux principal**
1. L'acteur recherche le parent par e-mail (identifiant de connexion) ou par nom,
   ou le crée ; une adresse e-mail valide est requise pour l'activation du compte.
2. Il définit la relation (père, mère, tuteur, autre) et le contact principal.
3. Le système vérifie l'absence de lien actif identique.
4. Le lien est créé ; le parent peut être invité à activer son compte.
5. L'audit est créé.

**Alternatives**
- A1 — Parent déjà lié à d'autres enfants : lien ajouté, accès élargi à ses seuls
  enfants.
- A2 — Parent dans un autre tenant : compte séparé ou appartenance multiple ; aucun
  accès croisé automatique.

**Exceptions**
- E1 — Lien en doublon : refus.
- E2 — Parent désactivé : réactivation proposée.

---

### UC-STD-009 — Consulter le dossier de son enfant (parent)

- **Acteur principal** : Parent.
- **Objectif** : consulter notes publiées, présences, emploi du temps, frais et
  notifications de son enfant.
- **Préconditions** : lien actif ; tenant actif ; données publiées/autoritées.
- **Postconditions** : lecture seule ; aucune donnée d'un autre enfant.
- **Permissions** : accès parent (dérivé du lien).
- **FR liées** : FR-STD-012/015, FR-NOT-009, FR-RCP-007, FR-ATT-008, FR-TTB-007,
  BR-STD-07/08.

**Flux principal**
1. Le parent se connecte et sélectionne un enfant (si plusieurs).
2. Le système vérifie le lien actif dans le tenant courant.
3. Il affiche uniquement les données autorisées et publiées.
4. Toute demande d'une ressource non liée est refusée sans fuite d'existence.

**Alternatives**
- A1 — Enfant archivé : consultation de l'historique selon la politique, sans
  nouvelles données.
- A2 — Paiement en ligne indisponible : affichage des montants et instructions de
  règlement, sans saisie.

**Exceptions**
- E1 — Lien révoqué : accès refusé immédiatement.
- E2 — Changement de tenant : cache purgé, aucune liste fusionnée.

---

### UC-TCH-002 — Affecter un enseignant à une matière et une classe (secondaire)

- **Acteur principal** : Préfet/Direction (permission `assignment.manage`).
- **Objectif** : définir qui enseigne quoi, où et sur quelle période.
- **Préconditions** : enseignant et classe de l'année ; matière active.
- **Postconditions** : affectation active unique ; historique ; audit.
- **Permissions** : `assignment.manage`.
- **FR liées** : FR-TCH-003/004/005/007, BR-TCH-02/04.

**Flux principal**
1. L'acteur sélectionne année, classe, matière et enseignant.
2. Il saisit heures/semaine, dates de début/fin et statut.
3. Le système vérifie l'unicité et les chevauchements d'emploi du temps.
4. L'affectation est créée ; l'enseignant y accède.
5. L'audit est créé.

**Alternatives**
- A1 — Remplacement : une affectation de remplacement datée est créée sans supprimer
  l'originale.
- A2 — Co-enseignement : refusé au MVP ; nécessite une évolution de modèle.

**Exceptions**
- E1 — Affectation active déjà existante pour ce triplet : refus.
- E2 — Enseignant déjà occupé sur le créneau : conflit signalé.

---

### UC-ATT-002 — Saisir les présences hors ligne et synchroniser

- **Acteur principal** : Enseignant.
- **Objectif** : enregistrer les présences sans réseau, puis synchroniser.
- **Préconditions** : enseignant affecté ; classe/session disponible en cache ;
  appareil authentifié ; session locale non expirée.
- **Postconditions** : présences enregistrées côté serveur une seule fois ; statut
  de synchronisation à jour ; conflits signalés.
- **Permissions** : `attendance.create`.
- **FR liées** : FR-ATT-001/002/009, FR-OFF-001..010, BR-ATT-06/07.

**Flux principal**
1. L'enseignant ouvre la session de sa classe (données en cache).
2. Il marque les statuts et valide ; l'action est stockée localement avec une clé
   d'idempotence et l'horodatage client.
3. L'UI affiche `PENDING`.
4. Au retour du réseau, la file se vide ; chaque envoi est acquitté.
5. En cas de succès, l'état passe `SYNCED` ; en cas de conflit, la politique serveur
   s'applique et l'utilisateur est informé.

**Alternatives**
- A1 — Réseau absent longtemps : l'action reste `PENDING` ; aucune perte.
- A2 — Échec transitoire : retry avec backoff.
- A3 — Échec définitif (session clôturée, affectation retirée) : `FAILED` avec
  explication et action.

**Exceptions**
- E1 — Conflit avec une saisie serveur plus récente : dernière version serveur
  gagnante, conflit audité, l'enseignant peut corriger.
- E2 — Déconnexion/changement de tenant : cache et file purgés selon la politique ;
  aucune fuite inter-tenant.
- E3 — Horloge incorrecte : l'horodatage serveur fait autorité ; l'horodatage client
  est conservé comme métadonnée.

---

### UC-NOT-001 — Saisir des notes

- **Acteur principal** : Enseignant.
- **Objectif** : enregistrer les notes d'une évaluation pour ses élèves.
- **Préconditions** : affectation active ; période ouverte ; évaluation existante ;
  élèves inscrits.
- **Postconditions** : notes enregistrées et auditées ; moyennes recalculées ;
  conformité aux bornes.
- **Permissions** : `grade.create`, `grade.read`.
- **FR liées** : FR-NOT-001/002/003/006/007, BR-NOT-01..04, BR-TCH-03.

**Flux principal**
1. L'enseignant ouvre l'évaluation et la liste des élèves.
2. Il saisit chaque note (ou marque non évalué).
3. Le système valide les bornes et l'affectation.
4. Les notes sont enregistrées (ou mises en file si hors ligne).
5. Les moyennes sont recalculées selon les règles configurées ; audit.

**Alternatives**
- A1 — Saisie hors ligne : file d'attente, idempotence, synchronisation.
- A2 — Élève non évalué : règle configurée (exclusion/zéro), visible dans le calcul.

**Exceptions**
- E1 — Note hors bornes : refus.
- E2 — Période fermée : refus sauf réouverture autorisée.
- E3 — Enseignant non affecté : refus `403`.
- E4 — Note déjà publiée : refus sauf permission de correction.

---

### UC-NOT-002 — Corriger une note publiée

- **Acteur principal** : Préfet/Direction (permission `grade.update`).
- **Objectif** : corriger une erreur après publication, avec traçabilité.
- **Préconditions** : note existante et publiée ; motif obligatoire.
- **Postconditions** : note corrigée, historique conservé, bulletin impacté traité
  par avenant, audit.
- **Permissions** : `grade.update`, éventuellement `reportcard.publish`.
- **FR liées** : FR-NOT-004/005, FR-RCP-003, BR-NOT-04/07.

**Flux principal**
1. L'acteur ouvre la note, saisit la nouvelle valeur et le motif.
2. Le système vérifie la permission, la période et l'impact sur les bulletins.
3. La note est corrigée ; la valeur précédente est conservée dans l'audit.
4. Si un bulletin est publié, un avenant est créé et publié après vérification.
5. Les personnes concernées sont notifiées.

**Exceptions**
- E1 — Tentative sans permission : refus.
- E2 — Bulletin verrouillé : correction via avenant uniquement.
- E3 — Période clôturée : réouverture exceptionnelle requise.

---

### UC-RCP-001 — Générer les bulletins d'une classe

- **Acteur principal** : Préfet/Direction.
- **Objectif** : produire les bulletins d'une période à partir des notes, en
  respectant le nombre réel de cours de la classe (dont les cours optionnels) et
  leur pondération.
- **Préconditions** : période définie ; cours de la classe configurés ; notes saisies ;
  barèmes et coefficients effectifs configurés.
- **Postconditions** : bulletins en brouillon générés avec totaux et moyenne
  pondérée, rang et arrondi ; anomalies signalées ; aucune publication automatique.
- **Permissions** : `reportcard.generate`.
- **FR liées** : FR-RCP-001/002/004/005/010/011/012/014/015/016/017/018/019/020/021,
  FR-ACD-016/017, BR-NOT-05/06/09/10.
- **Modèle** : le format de référence `RDC-REF-V1` est versionné et adopté par
  délégation du Product Owner ; il remplace l'attente d'un spécimen officiel. La
  liste des cours est celle des **`ClassSubject` actives de la classe**, y compris
  les **cours optionnels** ; aucune liste ni aucun nombre de cours n'est codé en
  dur. Le repêchage n'apparaît que s'il est activé.

**Flux principal**
1. L'acteur choisit année, classe et période.
2. Le système détermine la liste des cours actifs de la classe (N variable) et le
   coefficient effectif de chacun (surcharge de classe sinon offre).
3. Le système vérifie la complétude des notes et signale les manquants.
4. Il calcule les totaux, maxima, moyennes pondérées, absences et rang ; en cas
   d'ex æquo, il applique l'ordre alphabétique ; il arrondit à une décimale ; il
   calcule le repêchage s'il est activé et, pour un bulletin annuel, la synthèse
   annuelle selon la règle configurée ; il conserve la trace du format, de la
   formule, des coefficients et des règles utilisés.
5. Les bulletins sont générés en brouillon (PDF + données), avec autant de lignes
   que de cours, les cours optionnels identifiés, la version de template
   `RDC-REF-V1` et une pagination si nécessaire.
6. L'acteur peut les prévisualiser et les corriger avant publication.

**Alternatives**
- A1 — Notes manquantes : génération possible avec avertissement, ou bloquée selon
  configuration.
- A2 — Génération en masse : job asynchrone avec suivi.
- A3 — Classes d'une même section avec des cours optionnels différents : chaque
  bulletin utilise la liste propre à sa classe ; les totaux sont recalculés.

**Exceptions**
- E1 — Barème incohérent : refus et liste des erreurs.
- E2 — Élève sans inscription active : exclu avec avertissement.
- E3 — Coefficient manquant ou ≤ 0 : refus avec liste des cours à corriger.
- E4 — Aucun cours actif : génération impossible.

---

### UC-RCP-002 — Publier les bulletins

- **Acteur principal** : Préfet/Direction.
- **Objectif** : rendre les bulletins visibles aux parents/élèves de façon contrôlée.
- **Préconditions** : bulletins brouillon vérifiés ; notes complètes.
- **Postconditions** : bulletins publiés immuables ; notes verrouillées ; notifications
  envoyées ; audit.
- **Permissions** : `reportcard.publish`.
- **FR liées** : FR-RCP-002/003/007/008/017/019, BR-NOT-07/08.

**Flux principal**
1. L'acteur vérifie le lot et confirme la publication.
2. Le système marque les bulletins `published`, verrouille les notes et fige dans le
   snapshot : format et version de template, coefficients, formule semestrielle et
   annuelle, règle de classement, arrondi, repêchage et décision.
3. Les notifications sont planifiées (push/e-mail) pour les parents/élèves liés.
4. L'audit est créé (qui, quand, lot).

**Exceptions**
- E1 — Bulletin incomplet : publication partielle interdite par défaut.
- E2 — Échec de notification : publication maintenue, envoi rejoué.
- E3 — Demande de dépublication : procédure exceptionnelle, auditée, avec avenant.

---

### UC-TTB-001 — Créer une entrée d'emploi du temps et détecter les conflits

- **Acteur principal** : Préfet/Direction.
- **Objectif** : planifier un cours sans conflit enseignant/classe/salle.
- **Préconditions** : affectation active ; créneau et salle disponibles.
- **Postconditions** : entrée créée ou conflit explicitement refusé.
- **Permissions** : `timetable.manage`.
- **FR liées** : FR-TTB-001/002/003/004, BR-TTB-01..04.

**Flux principal**
1. L'acteur choisit classe, matière, enseignant, salle et créneau.
2. Le système vérifie les conflits enseignant, classe et salle.
3. Il vérifie le volume horaire et la validité de l'affectation.
4. L'entrée est enregistrée en brouillon ; les conflits sont affichés avant validation.
5. L'audit est créé.

**Alternatives**
- A1 — Salle indisponible : proposition de salles alternatives.
- A2 — Dépassement de volume : avertissement ; blocage si configuré.

**Exceptions**
- E1 — Conflit : refus avec détail du conflit.
- E2 — Affectation expirée : refus.
- E3 — Modification simultanée : contrôle de version, conflit signalé.

---

### UC-FIN-002 — Générer des factures

- **Acteur principal** : Comptable.
- **Objectif** : facturer les frais applicables aux élèves d'une période.
- **Préconditions** : frais configurés ; inscriptions actives ; exercice ouvert.
- **Postconditions** : factures numérotées, statut émis, traçabilité ; aucune
  duplication.
- **Permissions** : `invoice.create`.
- **FR liées** : FR-FIN-001/002/003/004, BR-FIN-01/07/08.

**Flux principal**
1. Le comptable choisit l'année, les frais et le périmètre (classe/niveau/élève).
2. Le système calcule les montants applicables, réductions et échéances.
3. Il affiche une prévisualisation et les anomalies (exonérations, doublons).
4. Le comptable confirme ; les factures sont générées avec numéros uniques.
5. L'audit est créé ; les parents peuvent consulter les montants.

**Alternatives**
- A1 — Génération individuelle : facture unique.
- A2 — Échéancier : plusieurs échéances liées à la facture.
- A3 — Élève exonéré : facture à zéro ou non générée selon la règle.

**Exceptions**
- E1 — Doublon détecté (même frais, même élève, même période) : bloqué avec option
  de correction.
- E2 — Séquence de numérotation interrompue : reprise transactionnelle, pas de trou
  silencieux.

---

### UC-FIN-004 — Enregistrer un paiement CDF sur une facture USD

- **Acteur principal** : Comptable.
- **Objectif** : encaisser en CDF une facture libellée en USD en conservant la
  traçabilité du taux et de l'équivalent.
- **Préconditions** : facture émise avec solde ; taux disponible ; caisse ouverte.
- **Postconditions** : paiement enregistré avec devise, taux, équivalent, reçu ;
  facture mise à jour ; audit.
- **Permissions** : `payment.create`.
- **FR liées** : FR-FIN-006/007/011/012/017/019/023/024, BR-FIN-01..06/10.

**Flux principal**
1. Le comptable sélectionne la facture en USD.
2. Il saisit le montant en CDF et la référence de paiement.
3. Le système affiche le taux applicable (saisi et validé par le comptable, avec
   source et horodatage) et l'équivalent USD.
4. Le comptable confirme ; le paiement est enregistré avec `Idempotency-Key`.
5. Un reçu bilingue de devise (CDF + USD) est généré ; le solde est recalculé.
6. L'audit est créé.

**Alternatives**
- A1 — Paiement partiel : solde restant mis à jour, échéance suivante visible.
- A2 — Taux saisi manuellement : autorisé selon permission, motif requis, audit.
- A3 — Trop-perçu : montant excédentaire versé en crédit, jamais perdu.

**Exceptions**
- E1 — Taux absent : refus, saisie demandée.
- E2 — Paiement dupliqué (même clé) : renvoi de la réponse existante, pas de doublon.
- E3 — Facture annulée : refus.
- E4 — Devise non supportée : refus.

---

### UC-FIN-011 — Saisir et valider un taux USD/CDF

- **Acteur principal** : Comptable (permission `exchange_rate.manage`).
- **Objectif** : disposer d'un taux fiable, historisé et opposable pour les
  transactions bi-devise.
- **Préconditions** : tenant actif ; permission ; devise source et cible supportées.
- **Postconditions** : taux enregistré avec source, date d'effet, auteur et
  validateur ; utilisable pour les nouvelles transactions ; immuable dès utilisation.
- **Permissions** : `exchange_rate.manage`.
- **FR liées** : FR-FIN-011/012/023/024, FR-TNT-006, BR-FIN-03/10.

**Flux principal**
1. Le comptable saisit la devise source, la devise cible, le taux, la date d'effet
   et la source (taux du marché, banque, décision interne).
2. Il valide le taux ; le système vérifie les champs et l'absence de doublon.
3. Le taux devient disponible pour les transactions dont la date est couverte.
4. Une transaction qui l'utilise fige le taux et empêche sa modification.

**Alternatives**
- A1 — Nouveau taux pour la même journée : autorisé avec motif ; le taux le plus
  récent à la date d'effet s'applique aux nouvelles transactions.
- A2 — Correction d'un taux non encore utilisé : possible avec audit.
- A3 — Taux utilisé par des transactions : correction interdite ; créer un nouveau
  taux.

**Exceptions**
- E1 — Taux ≤ 0 ou incohérent : refus.
- E2 — Chevauchement non résolu de taux pour la même date : le système demande une
  priorité explicite ou refuse.

---

### UC-FIN-005 — Annuler ou rembourser

- **Acteur principal** : Comptable/Direction (permission dédiée).
- **Objectif** : corriger un encaissement erroné ou rembourser un parent.
- **Préconditions** : paiement/facture existant ; motif ; autorisation.
- **Postconditions** : contre-écriture ou remboursement tracé ; reçu ; audit ;
  aucune suppression.
- **Permissions** : `payment.refund`, `payment.update`, `invoice.void`.
- **FR liées** : FR-FIN-009/010, BR-FIN-05/06/09.

**Flux principal**
1. L'acteur sélectionne le paiement/facture et l'action.
2. Il saisit le motif et, pour un remboursement, le mode de restitution.
3. Le système vérifie les permissions et l'état.
4. Il crée la contre-écriture ou le remboursement, met à jour les soldes.
5. Un reçu/avis est généré ; l'audit est créé.

**Exceptions**
- E1 — Paiement déjà remboursé : refus.
- E2 — Période financière clôturée : réouverture exceptionnelle requise.
- E3 — Montant supérieur au paiement : refus.

---

### UC-AUD-001 — Consulter le journal d'audit

- **Acteur principal** : Promoteur/Direction (permission `audit.read`).
- **Objectif** : vérifier qui a modifié quoi, quand et depuis quel appareil.
- **Préconditions** : tenant actif ; permission.
- **Postconditions** : consultation en lecture seule ; export éventuel ; l'audit
  n'est jamais modifié.
- **Permissions** : `audit.read`.
- **FR liées** : FR-AUD-001..007.

**Flux principal**
1. L'acteur ouvre le journal et filtre par période, utilisateur, action, ressource.
2. Le système applique la portée du tenant.
3. Il affiche les événements avec valeurs avant/après et métadonnées.
4. L'acteur peut exporter le résultat selon permission.

**Exceptions**
- E1 — Tentative de modification/suppression : impossible par conception.
- E2 — Accès hors tenant : refus.

---

### UC-OFF-001 — Synchroniser les actions hors ligne

- **Acteur principal** : Utilisateur mobile / Système.
- **Objectif** : envoyer les actions en attente de façon fiable et idempotente.
- **Préconditions** : file locale non vide ; authentification valide ; réseau
  disponible.
- **Postconditions** : chaque action est `SYNCED` ou `FAILED` avec raison ; aucune
  duplication ; conflits audités.
- **Permissions** : celles des actions concernées, revérifiées côté serveur.
- **FR liées** : FR-OFF-002..009, FR-ATT-009, FR-NOT-006.

**Flux principal**
1. Le client envoie les actions dans l'ordre, avec clé d'idempotence et version.
2. Le serveur valide session, tenant et permission actuels.
3. Il applique l'action si elle est valide ; sinon renvoie un conflit/refus.
4. Le client met à jour les états (`SYNCED`, `FAILED`) et l'UI.
5. Les échecs définitifs sont expliqués et peuvent être corrigés.

**Exceptions**
- E1 — Token expiré : synchronisation suspendue, réauthentification requise.
- E2 — Conflit de version : politique explicite, notification à l'utilisateur.
- E3 — Action devenue interdite (rôle retiré) : refus, action conservée en `FAILED`
  pour consultation, pas d'application.

---

### UC-OFF-002 — Résoudre un conflit de synchronisation

- **Acteur principal** : Utilisateur.
- **Objectif** : comprendre et traiter une action rejetée/conflit.
- **Préconditions** : action `FAILED` ou conflit signalé.
- **Postconditions** : action rejouée, corrigée ou abandonnée avec trace.
- **Permissions** : celles de l'action concernée.
- **FR liées** : FR-OFF-005/009.

**Flux principal**
1. L'utilisateur ouvre la file et le détail du conflit.
2. L'UI affiche la version locale, la version serveur et la règle appliquée.
3. L'utilisateur choisit « recharger la version serveur » ou « corriger et renvoyer »
   selon les droits.
4. L'action est clôturée ; le conflit est audité.

**Exceptions**
- E1 — Conflit non résoluble par l'utilisateur : escalade au support/administrateur.
- E2 — Données financières : jamais en conflit offline (les paiements ne sont pas
  hors ligne).

---

### UC-SUP-001 — Tentative d'accès inter-tenant (cas d'abus)

- **Acteur** : Utilisateur malveillant ou fautif.
- **Objectif (défensif)** : vérifier que le système refuse tout accès croisé.
- **Préconditions** : utilisateur authentifié dans au moins un tenant.
- **Comportement attendu** : refus (`403`/`404` sans fuite), aucune donnée renvoyée,
  incident journalisé, rate limiting appliqué.
- **Contrôles** : appartenance serveur, RLS, contraintes composites, tests
  d'intégration dédiés.
- **FR liées** : MT-01..10, BR-IAM-05, FR-STD-012.

**Scénarios testés**
1. Remplacer l'ID d'un élève par celui d'un autre tenant.
2. Manipuler un paramètre `tenant_id` ou un en-tête de contexte.
3. Réutiliser un token d'un tenant après changement de contexte.
4. Accéder à une URL de document signée d'un autre tenant.
5. Tenter d'assigner un rôle d'un autre tenant.
6. Tenter d'exporter un rapport avec un filtre de tenant forgé.

**Résultat attendu** : tous refusés, aucune fuite, aucun cache contaminé, audit.

---

## 4. Parcours utilisateurs de bout en bout

### 4.1 Onboarding d'un établissement

1. Visiteur soumet la demande (UC-SAS-001).
2. SUPER_ADMIN vérifie et accepte (UC-SAS-002).
3. Le tenant est créé en attente d'activation ; l'administrateur est invité.
4. L'école choisit un plan et règle l'abonnement (UC-SAS-005).
5. Le tenant est activé (UC-SAS-003).
6. La direction configure l'école, l'année et la structure (UC-TNT-001/002,
   UC-ACD-001..003).
7. Les utilisateurs et rôles sont créés (UC-IAM-001..003).
8. Les enseignants, employés et élèves sont importés/créés et affectés.
9. Les frais sont configurés et les factures générées.
10. L'établissement entre en exploitation.

### 4.2 Année scolaire — cycle de vie

1. Création de l'année en brouillon (UC-TNT-002).
2. Création des classes et affectations.
3. Inscriptions/réinscriptions (UC-STD-004/006).
4. Ouverture des périodes et des saisies.
5. Présences et notes au fil de l'année (UC-ATT-001, UC-NOT-001).
6. Génération et publication des bulletins (UC-RCP-001/002).
7. Facturation et encaissements (UC-FIN-002..004).
8. Paie mensuelle (UC-PAY-001..003).
9. Clôture de l'année : notes verrouillées, rapports, archivage.
10. Réinscription vers l'année suivante.

### 4.3 Journée d'un enseignant

1. Connexion (UC-AUTH-001) ; consultation de l'emploi du temps (UC-TTB-005).
2. Prise de présences, en ligne ou hors ligne (UC-ATT-001/002).
3. Saisie des notes si la période est ouverte (UC-NOT-001).
4. Consultation de l'état de synchronisation (UC-OFF-001).
5. Traitement d'un éventuel conflit (UC-OFF-002).

### 4.4 Parcours comptable

1. Configuration des frais (UC-FIN-001).
2. Génération des factures (UC-FIN-002).
3. Encaissements USD/CDF et reçus (UC-FIN-003/004).
4. Suivi des impayés et relances (UC-FIN-006).
5. Dépenses (UC-FIN-007).
6. Préparation, approbation et paiement de la paie (UC-PAY-001..003).
7. Exports et rapports bi-devise (UC-FIN-008).

### 4.5 Parcours parent

1. Réception des identifiants fournis par l'école.
2. Connexion et activation (UC-AUTH-001).
3. Consultation des enfants liés (UC-STD-009).
4. Consultation des notes publiées, présences, emploi du temps.
5. Consultation des frais et reçus.
6. Réception des notifications.

---

## 5. Matrice de traçabilité (extrait)

| Domaine | Cas d'utilisation | Exigences PRD |
|---|---|---|
| Onboarding | UC-SAS-001..003 | FR-SAAS-001..005, FR-SBS-001, BR-TEN-* |
| Structure | UC-TNT-002, UC-ACD-001..007 | FR-ACD-*, BR-ACD-* |
| Accès | UC-AUTH-001..005, UC-IAM-001..005 | FR-AUTH-*, FR-IAM-*, BR-IAM-* |
| Personnel/paie | UC-HR-001..004, UC-PAY-001..005 | FR-HR-*, FR-PAY-*, BR-PAY-* |
| Élèves/parents | UC-STD-001..010 | FR-STD-*, BR-STD-* |
| Enseignants | UC-TCH-001..004 | FR-TCH-*, BR-TCH-* |
| Présences | UC-ATT-001..005, UC-OFF-001/002 | FR-ATT-*, FR-OFF-* |
| Notes/bulletins | UC-EXM-001, UC-NOT-001..003, UC-RCP-001..005 | FR-EXM-*, FR-NOT-*, FR-RCP-* |
| Emploi du temps | UC-TTB-001..005 | FR-TTB-* |
| Finance | UC-FIN-001..010 | FR-FIN-*, BR-FIN-* |
| Sécurité | UC-SUP-001 | MT-*, FR-AUD-*, NFR-006 |
| Offline | UC-ATT-002, UC-OFF-001/002 | FR-OFF-*, NFR-003 |
| Audit | UC-AUD-001 | FR-AUD-* |

---

## 6. Points ouverts après la validation

> **Validé (Phase 11, 2026-10-18)** : les cas d'usage sont validés. Les points
> ci-dessous restent suivis sans modifier le périmètre P0.

| ID | Sujet | Impact |
|---|---|---|
| Q19 | Gouvernance du taux USD/CDF | **Résolu** : saisi/validé par le comptable (UC-FIN-011) |
| Q23 | Identifiant de connexion et activation parent | **Résolu** : e-mail + mot de passe au MVP ; accompagnement des parents sans e-mail à prévoir (UC-AUTH-001, UC-STD-007) |
| Q25 | Échelle de notation par défaut et seuils | UC-NOT-001, UC-RCP-001 |
| Q26 | Format exact du bulletin et signatures | **Résolu (PO, 2026-10-17)** : format de référence `RDC-REF-V1` adopté par délégation, versionné ; un spécimen officiel ultérieur crée une nouvelle version (UC-RCP-001/002) |
| Q34 | Coefficients, formule de moyenne, ex æquo et arrondi | **Résolu (PO, 2026-10-17)** : coefficients effectifs configurés par école (offre/classe), formule pondérée semestrielle et annuelle, ex æquo alphabétique, arrondi à une décimale ; aucune table codée en dur (UC-RCP-001) |
| Q27 | Structure des frais et échéanciers | **Résolu (PO, 2026-10-17)** : le comptable configure types de frais, montants, échéanciers, modes de paiement et caisses ; opérations toujours en ligne (UC-FIN-001) |
| Q28 | Règles de paie et cotisations | UC-PAY-001..003 |
| Q29 | Rétention des données et anonymisation | UC-STD-003, UC-AUD-001 |
| Q30 | Versions minimales Android/iOS | **Résolu (PO, 2026-10-17)** : Android 8.0 (API 26) minimum, iOS 16 minimum ; appareils d'entrée de gamme (tous les UC mobile) |
| Q33 | Format d'import initial | UC-STD-008 |

> **Phases 1 à 11 validées.** Le développement (Phase 12) démarre au sprint S1,
> le 2026-11-09. Q28 et Q29 restent des conditions de release.
