# Stories — Finances, paie, notifications et rapports

> Stories P0 détaillées. Convention et DoD : [`README.md`](README.md).

---

## E-13 — Finances scolaires

### US-13-01 — Configurer les frais, les modes de paiement et les caisses

- **Epic** : E-13 · **Priorité** : P0 · **Taille** : M
- **En tant que** comptable, **je veux** configurer les types de frais, leurs
  montants, leurs échéanciers, les modes de paiement autorisés et les caisses,
  **afin de** facturer et encaisser conformément aux règles de l'établissement.
- **Critères d'acceptation**
  - [ ] Le comptable crée des types de frais (inscription, scolarité, examen,
    autres) rattachés à une année scolaire et à un niveau, une classe, une section
    ou une catégorie d'élève.
  - [ ] Chaque frais possède un libellé, un montant, une devise d'origine (USD ou
    CDF) et un échéancier.
  - [ ] Le comptable active ou désactive les modes de paiement autorisés (espèces,
    virement, mobile money, carte, autre) et les caisses/caissiers.
  - [ ] Les montants sont saisis en unités mineures, sans flottant.
  - [ ] Une grille ou un mode de paiement utilisé est versionné et non modifiable
    rétroactivement ; un changement s'applique aux opérations futures.
  - [ ] Les permissions financières dédiées sont vérifiées côté serveur.
  - [ ] Toute création, modification, activation ou désactivation est auditée.
- **Dépend de** : E-06 (années, niveaux, classes), E-03 (permissions).
- **Références** : FR-FIN-001, FR-FIN-002 ; UX-FIN-01 ; architecture § 10.2.

### US-13-02 — Facturer les frais d'un élève

- **Epic** : E-13 · **Priorité** : P0 · **Taille** : M
- **En tant que** comptable, **je veux** générer les factures d'inscription, **afin
  de** rendre les frais exigibles.
- **Critères d'acceptation**
  - [ ] La facture reprend les frais applicables à l'inscription.
  - [ ] Chaque ligne porte un montant, une devise et une échéance.
  - [ ] Une facture émise est immuable ; les corrections passent par un avoir.
  - [ ] Une facture ne peut pas être émise dans un autre tenant.
  - [ ] L'émission est auditée.
- **Références** : FR-FIN-003, FR-FIN-005 ; UX-FIN-01.

### US-13-03 — Enregistrer les dépenses de l'école

- **Epic** : E-13 · **Priorité** : P0 · **Taille** : M
- **En tant que** comptable, **je veux** enregistrer les dépenses, **afin de** suivre
  les sorties de trésorerie.
- **Critères d'acceptation**
  - [ ] Une dépense possède catégorie, bénéficiaire, montant, devise, date et pièce.
  - [ ] La saisie exige une connexion et une permission financière.
  - [ ] Les montants sont conservés dans leur devise d'origine avec équivalent.
  - [ ] Une dépense payée est immuable ; la correction passe par une contre-écriture.
  - [ ] La création et la validation sont auditées.
- **Références** : FR-FIN-014, FR-FIN-015 ; UX-FIN-03.

### US-13-04 — Encaisser un paiement au guichet

- **Epic** : E-13 · **Priorité** : P0 · **Taille** : M
- **En tant que** caissier, **je veux** enregistrer un paiement en espèces ou par
  virement, **afin de** solder une facture.
- **Critères d'acceptation**
  - [ ] Le paiement est saisi en ligne, jamais depuis un mode hors ligne.
  - [ ] Seuls les modes de paiement et caisses actifs, configurés par le comptable,
    sont proposés.
  - [ ] Le mode de paiement est obligatoire et contrôlé côté serveur.
  - [ ] La caisse est identifiée et rattachée au caissier ou à l'opération.
  - [ ] Le montant ne peut pas dépasser le solde sans traitement explicite.
  - [ ] Un paiement confirmé est immuable ; l'annulation est une opération inverse.
  - [ ] Le paiement et son reçu sont auditables.
- **Références** : FR-FIN-006, FR-FIN-007, FR-FIN-010, FR-FIN-018, FR-FIN-019 ;
  règle « paiements jamais hors ligne ».

### US-13-05 — Émettre et imprimer un reçu

- **Epic** : E-13 · **Priorité** : P0 · **Taille** : M
- **En tant que** caissier, **je veux** remettre un reçu, **afin de** prouver le
  paiement.
- **Critères d'acceptation**
  - [ ] Le numéro de reçu est unique et non réutilisable.
  - [ ] Le reçu affiche montant, devise, taux éventuel, date, élève et mode.
  - [ ] Un reçu peut être réimprimé sans créer de doublon.
  - [ ] Le format respecte l'identité de l'établissement.
  - [ ] L'émission est auditée.
- **Références** : FR-FIN-006, FR-FIN-007, FR-FIN-021 ; UX-FIN-04.

### US-13-06 — Appliquer remises, exonérations et échéanciers

- **Epic** : E-13 · **Priorité** : P0 · **Taille** : M
- **En tant que** comptable, **je veux** accorder une remise ou un échéancier, **afin
  de** traiter les situations particulières.
- **Critères d'acceptation**
  - [ ] Une remise possède un motif, un auteur et éventuellement une pièce.
  - [ ] L'exonération totale produit un solde nul documenté.
  - [ ] Un échéancier répartit la dette sans dépasser le montant dû.
  - [ ] Les décisions sont auditables et visibles par le parent concerné.
  - [ ] Aucune remise ne peut rendre un montant négatif.
- **Références** : FR-FIN-004 ; UX-FIN-05.

### US-13-07 — Suivre les soldes et les échéances

- **Epic** : E-13 · **Priorité** : P0 · **Taille** : M
- **En tant que** comptable, **je veux** voir les impayés et échéances, **afin de**
  relancer les familles.
- **Critères d'acceptation**
  - [ ] Le solde est calculé à partir des factures, paiements et avoirs.
  - [ ] La vue signale les échéances dépassées.
  - [ ] Les listes sont filtrées par année, classe et statut.
  - [ ] Le parent ne voit que ses enfants.
  - [ ] Les totaux sont cohérents après chaque opération.
- **Références** : FR-FIN-016, FR-FIN-022, FR-STD-012 ; UX-FIN-06.

### US-13-08 — Rembourser ou annuler un paiement

- **Epic** : E-13 · **Priorité** : P0 · **Taille** : M
- **En tant que** responsable financier, **je veux** traiter un remboursement, **afin
  de** corriger un encaissement.
- **Critères d'acceptation**
  - [ ] Aucun paiement confirmé n'est supprimé ni modifié.
  - [ ] Le remboursement crée une opération inverse liée à l'original.
  - [ ] Le motif et l'approbateur sont enregistrés.
  - [ ] Le remboursement est rapproché du paiement ou de la pièce d'origine.
  - [ ] Le reçu et le solde sont mis à jour de façon cohérente.
- **Références** : FR-FIN-009, FR-FIN-010 ; architecture § 10.3.

### US-13-09 — Clôturer la caisse journalière

- **Epic** : E-13 · **Priorité** : P0 · **Taille** : M
- **En tant que** caissier, **je veux** clôturer ma caisse, **afin de** contrôler les
  espèces.
- **Critères d'acceptation**
  - [ ] La clôture récapitule les paiements par mode, par caisse et par devise.
  - [ ] L'écart entre attendu et compté est enregistré et justifié.
  - [ ] Une caisse ou une journée clôturée n'accepte plus de nouveaux encaissements
    non autorisés.
  - [ ] La clôture est auditable et consultable par la direction.
- **Références** : FR-FIN-020 ; UX-FIN-07.

### US-13-10 — Saisir, valider et figer le taux USD/CDF

- **Epic** : E-13 · **Priorité** : P0 · **Taille** : M
- **En tant que** comptable, **je veux** gérer le taux de change, **afin de** convertir
  les montants sans perte de traçabilité.
- **Critères d'acceptation**
  - [ ] Le taux est saisi, validé et historisé avec date et auteur.
  - [ ] Un taux utilisé est figé sur l'opération concernée.
  - [ ] Une modification ultérieure n'altère aucune opération passée.
  - [ ] Les montants d'origine en USD et CDF restent visibles.
  - [ ] La saisie et la validation sont auditées.
- **Références** : FR-FIN-011, FR-FIN-012, FR-FIN-023, FR-FIN-024, FR-FIN-017 ;
  architecture ADR-08.

### US-13-11 — Relancer les impayés — P1

- **Epic** : E-13 · **Priorité** : P1 · **Taille** : M
- **Besoin** : règles de relance, canaux e-mail/in-app, historique et suspension
  éventuelle selon la politique de l'école.
- **Références** : FR-FIN-016, FR-NTF-003 ; E-16.

### US-13-12 — Exporter la comptabilité — P1

- **Epic** : E-13 · **Priorité** : P1 · **Taille** : M
- **Besoin** : export structuré des factures, paiements, avoirs et remboursements,
  protégé et audité.
- **Références** : FR-FIN-003, FR-FIN-006, FR-RPT-006.

### US-13-13 — Gérer plusieurs centres de coût — P2

- **Epic** : E-13 · **Priorité** : P2 · **Taille** : L → à découper
- **Besoin** : affecter recettes et dépenses à des campus ou activités, avec
  consolidation.

### US-13-14 — Payer une facture en ligne via un fournisseur — P1

- **Epic** : E-13 · **Priorité** : P1 · **Taille** : L → à découper
- **Besoin** : initier un paiement en ligne (mobile money/carte) depuis le portail
  parent, vérifier le webhook signé, rapprocher la facture et émettre le reçu, sans
  jamais libérer la dette avant confirmation serveur.
- **Dépend de** : fournisseur et contrat de paiement (post-MVP selon DRC-007),
  FR-API-008.
- **Références** : FR-FIN-006, FR-FIN-010, FR-FIN-018, FR-FIN-019.

---

## E-14 — Paie

### US-14-01 — Configurer les rubriques de paie

- **Epic** : E-14 · **Priorité** : P0 · **Taille** : M
- **En tant qu'** administrateur paie, **je veux** définir les rubriques, **afin de**
  calculer les salaires selon les règles de l'école.
- **Critères d'acceptation**
  - [ ] Les rubriques distinguent gains, retenues et cotisations.
  - [ ] Chaque rubrique a un code, un libellé et une règle de calcul.
  - [ ] Les rubriques légalement obligatoires sont signalées (Q28).
  - [ ] Une rubrique utilisée est versionnée.
  - [ ] Les modifications sont auditées.
- **Références** : FR-HR-007, FR-PAY-005 ; Q28.

### US-14-02 — Préparer un cycle de paie

- **Epic** : E-14 · **Priorité** : P0 · **Taille** : M
- **En tant qu'** administrateur paie, **je veux** préparer une période, **afin de**
  calculer les salaires dus.
- **Critères d'acceptation**
  - [ ] Un cycle couvre une période et une population définie.
  - [ ] Chaque salarié retenu possède un contrat actif.
  - [ ] Un doublon de cycle pour la même période et population est rejeté.
  - [ ] Les absences et éléments variables nécessaires sont repris.
  - [ ] Le cycle est audité.
- **Références** : FR-HR-008, FR-PAY-010 ; UX-PAY-01.

### US-14-03 — Calculer les salaires

- **Epic** : E-14 · **Priorité** : P0 · **Taille** : L → à découper
- **En tant qu'** administrateur paie, **je veux** calculer les bulletins, **afin de**
  préparer le paiement.
- **Critères d'acceptation**
  - [ ] Le calcul reprend salaire de base, rubriques et retenues applicables.
  - [ ] Les montants sont calculés sans flottant, avec la devise du contrat.
  - [ ] Le taux de change éventuel est figé au moment du calcul.
  - [ ] Une anomalie (contrat manquant, montant incohérent) bloque la validation.
  - [ ] Le calcul est rejouable et journalisé.
- **Références** : FR-PAY-001, FR-PAY-008, FR-HR-004, FR-HR-006 ; architecture § 10.2.

### US-14-04 — Valider et approuver la paie

- **Epic** : E-14 · **Priorité** : P0 · **Taille** : M
- **En tant que** direction, **je veux** approuver un cycle de paie, **afin de**
  autoriser son paiement.
- **Critères d'acceptation**
  - [ ] La validation exige une permission dédiée et un second contrôle.
  - [ ] Un cycle approuvé est immuable.
  - [ ] La répartition par rubrique et par salarié est consultable.
  - [ ] Toute correction après approbation exige une procédure d'annulation motivée.
  - [ ] Validation et approbation sont auditées.
- **Références** : FR-PAY-002, FR-PAY-003, FR-AUD-003 ; UX-PAY-02.

### US-14-05 — Enregistrer le paiement des salaires

- **Epic** : E-14 · **Priorité** : P0 · **Taille** : L → à découper
- **En tant qu'** administrateur paie, **je veux** enregistrer les versements, **afin
  de** clôturer la paie sans double paiement.
- **Critères d'acceptation**
  - [ ] Le paiement est saisi ou déclenché en ligne, jamais depuis un mode hors ligne.
  - [ ] Chaque versement est idempotent et lié au bulletin.
  - [ ] La référence et la preuve du versement sont conservées.
  - [ ] Un échec laisse le bulletin en état non payé et alertable.
  - [ ] Les versements et statuts sont audités.
- **Dépend de** : règles bancaires et pièces de paiement (Q28).
- **Références** : FR-PAY-004, FR-PAY-008 ; règle « paies jamais hors ligne ».

### US-14-06 — Générer et consulter les fiches de paie

- **Epic** : E-14 · **Priorité** : P0 · **Taille** : M
- **En tant que** salarié autorisé, **je veux** consulter ma fiche, **afin de**
  vérifier mon salaire.
- **Critères d'acceptation**
  - [ ] La fiche reprend les rubriques, bases et montants.
  - [ ] Seul le salarié concerné et les rôles autorisés y accèdent.
  - [ ] Le PDF est généré depuis les données approuvées.
  - [ ] Le téléchargement passe par une URL signée.
  - [ ] Chaque accès est audité.
- **Références** : FR-PAY-001, FR-PAY-006, FR-DOC-005, FR-AUTH-010 ; UX-PAY-03.

### US-14-07 — Annuler et corriger un cycle clos

- **Epic** : E-14 · **Priorité** : P0 · **Taille** : M
- **En tant que** direction, **je veux** corriger une paie erronée, **afin de**
  préserver l'historique.
- **Critères d'acceptation**
  - [ ] Aucun bulletin approuvé n'est modifié directement.
  - [ ] L'annulation crée un cycle inverse avec motif et approbation.
  - [ ] Les paiements éventuels sont rapprochés ou remboursés selon la procédure.
  - [ ] Les écarts sont visibles et auditables.
- **Références** : FR-PAY-002, FR-PAY-004, FR-FIN-010 ; architecture § 10.3.

### US-14-08 — Exporter la paie vers la comptabilité — P1

- **Epic** : E-14 · **Priorité** : P1 · **Taille** : M
- **Besoin** : export des cycles approuvés par rubrique et période, protégé et audité.

### US-14-09 — Déclarations sociales et fiscales — P1

- **Epic** : E-14 · **Priorité** : P1 · **Taille** : L → à découper
- **Dépend de** : cadrage fiscal et social RDC (Q28).

---

## E-16 — Notifications

### US-16-01 — Consulter sa boîte de notifications

- **Epic** : E-16 · **Priorité** : P0 · **Taille** : M
- **En tant qu'** utilisateur, **je veux** retrouver mes notifications, **afin de**
  ne rien manquer.
- **Critères d'acceptation**
  - [ ] La boîte est propre à l'utilisateur et au tenant.
  - [ ] Les notifications affichent date, type et lien vers la ressource.
  - [ ] Une notification lue reste consultable.
  - [ ] Aucune donnée d'un autre tenant n'est présente dans le contenu ou le lien.
  - [ ] L'accès aux ressources suit les permissions au moment de la consultation.
- **Références** : FR-NTF-001, FR-NTF-005 ; UX-NOT-01.

### US-16-02 — Envoyer les notifications des événements métier

- **Epic** : E-16 · **Priorité** : P0 · **Taille** : M
- **En tant que** plateforme, **je veux** transformer les événements en notifications,
  **afin d'** informer les bons destinataires.
- **Critères d'acceptation**
  - [ ] Les événements d'inscription, paiement, publication de bulletin et paie sont
    pris en charge.
  - [ ] Les modèles sont en français et utilisent les formats locaux.
  - [ ] L'envoi est idempotent et journalisé.
  - [ ] Les secrets et données sensibles ne figurent pas dans les messages.
  - [ ] Un échec d'envoi est retenté sans doublon.
- **Références** : FR-NTF-002..FR-NTF-005 ; E-10/E-12 émettent les événements.

### US-16-03 — Envoyer des push et gérer les préférences

- **Epic** : E-16 · **Priorité** : P0 · **Taille** : M
- **En tant qu'** utilisateur mobile, **je veux** recevoir les notifications
  importantes, **afin d'** agir rapidement.
- **Critères d'acceptation**
  - [ ] Les jetons push sont liés à l'utilisateur, l'appareil et le tenant.
  - [ ] Les préférences par catégorie sont respectées.
  - [ ] Un jeton invalide est désactivé sans affecter les autres appareils.
  - [ ] Le deep link ouvre la ressource uniquement si l'utilisateur y a accès.
  - [ ] Les envois et ouvertures sont observables sans exposer de contenu sensible.
- **Références** : FR-NTF-001, FR-NTF-005, FR-NTF-007 ; E-21, E-22.

### US-16-04 — Envoyer des SMS — P1

- **Epic** : E-16 · **Priorité** : P1 · **Taille** : M
- **Dépend de** : fournisseur SMS et budget.
- **Références** : FR-NTF-006.

### US-16-05 — Campagnes et segmentation — P1

- **Epic** : E-16 · **Priorité** : P1 · **Taille** : M
- **Besoin** : communiquer à une population ciblée avec aperçu, consentement et
  historique.
- **Références** : FR-NTF-006, FR-NTF-007.

---

## E-17 — Tableaux de bord, rapports et exports

### US-17-01 — Tableau de bord de la direction

- **Epic** : E-17 · **Priorité** : P0 · **Taille** : M
- **En tant que** direction, **je veux** une vue synthétique, **afin de** piloter
  l'école.
- **Critères d'acceptation**
  - [ ] Le tableau de bord affiche effectifs, recouvrement, assiduité et résultats.
  - [ ] Les indicateurs respectent la portée et l'année active.
  - [ ] Les données sont bornées au tenant.
  - [ ] Les états chargement, vide et erreur sont couverts.
  - [ ] Les indicateurs sont cohérents avec les rapports détaillés.
- **Références** : FR-RPT-001, FR-RPT-002, FR-RPT-008 ; UX-DASH-01.

### US-17-02 — Produire les rapports financiers

- **Epic** : E-17 · **Priorité** : P0 · **Taille** : M
- **En tant que** comptable, **je veux** des rapports de recouvrement, **afin de**
  suivre la trésorerie.
- **Critères d'acceptation**
  - [ ] Les rapports couvrent factures, encaissements, impayés et remboursements.
  - [ ] Les filtres incluent période, classe, devise et mode de paiement.
  - [ ] Les totaux sont recalculés à partir des opérations, sans double comptage.
  - [ ] L'accès est limité aux rôles financiers.
  - [ ] Les exports sont protégés et audités.
- **Références** : FR-RPT-005, FR-RPT-006, FR-RPT-008 ; UX-RPT-01.

### US-17-03 — Produire les rapports académiques et d'assiduité

- **Epic** : E-17 · **Priorité** : P0 · **Taille** : M
- **En tant que** direction, **je veux** des rapports pédagogiques, **afin d'**
  analyser les résultats.
- **Critères d'acceptation**
  - [ ] Les rapports couvrent résultats par classe/matière et assiduité.
  - [ ] Les données proviennent de résultats verrouillés ou publiés.
  - [ ] Les rangs et ex aequo restent cohérents avec les bulletins.
  - [ ] Les parents n'accèdent qu'à leurs enfants.
  - [ ] Les exports sont audités.
- **Références** : FR-RPT-003, FR-RPT-004, FR-RPT-006, FR-RPT-008 ; UX-RPT-02.

### US-17-04 — Exporter en PDF et CSV de façon sécurisée

- **Epic** : E-17 · **Priorité** : P0 · **Taille** : M
- **En tant qu'** utilisateur autorisé, **je veux** exporter un rapport, **afin de**
  le partager ou l'archiver.
- **Critères d'acceptation**
  - [ ] Les exports volumineux sont générés en arrière-plan.
  - [ ] Le fichier est stocké sous le préfixe tenant et téléchargé par URL signée.
  - [ ] L'export est limité aux permissions et données de l'acteur.
  - [ ] Les données sensibles sont masquées si l'acteur n'y a pas droit.
  - [ ] Génération et téléchargement sont audités.
- **Références** : FR-RPT-006, FR-RPT-007, FR-API-003 ; architecture § 9.7.

### US-17-05 — Produire les rapports de personnel et de paie

- **Epic** : E-17 · **Priorité** : P0 · **Taille** : M
- **En tant que** direction, **je veux** des états du personnel, **afin de** suivre
  l'organisation et la masse salariale.
- **Critères d'acceptation**
  - [ ] Les états couvrent effectifs, contrats, affectations et cycles de paie.
  - [ ] Les données salariales exigent une permission dédiée.
  - [ ] Un salarié ne voit que ses propres éléments.
  - [ ] Les exports sont protégés et audités.
- **Références** : FR-RPT-005, FR-RPT-006, FR-PAY-009 ; UX-RPT-03.

### US-17-06 — Tableau de bord personnel et familial — P1

- **Epic** : E-17 · **Priorité** : P1 · **Taille** : M
- **Besoin** : vue parent (enfants, soldes, bulletins) et vue enseignant (classes,
  saisies en attente).
- **Références** : FR-RPT-001.

### US-17-07 — Rapports personnalisés — P2

- **Epic** : E-17 · **Priorité** : P2 · **Taille** : L → à découper
- **Besoin** : constructeur de rapports avec champs autorisés, sans accès SQL ni
  contournement des permissions.

---

## Index P1/P2

| ID | Intention | Dépend de |
|---|---|---|
| US-13-11 | Relances d'impayés | E-13, E-16 |
| US-13-12 | Export comptable | E-13, E-17 |
| US-13-13 | Centres de coût | E-13 |
| US-13-14 | Paiement en ligne via fournisseur | Post-MVP, FR-API-008 |
| US-14-08 | Export paie vers comptabilité | E-14, E-17 |
| US-14-09 | Déclarations sociales/fiscales | Q28 |
| US-16-04 | SMS | Fournisseur SMS |
| US-16-05 | Campagnes | E-16, consentements |
| US-17-06 | Tableau de bord personnel/famille | E-17 |
| US-17-07 | Rapports personnalisés | E-17 |
