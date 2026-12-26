# Runbook — Incidents et astreinte

> Story : **US-25-05** — Exploiter la production avec alertes (astreinte, canal,
> post-mortem). Références : [plan de release](../planning/mvp-release-plan.md),
> § 6.2, § 8.2 et § 8.3 ; architecture § 16.6.
> Alertes et procédures détaillées : [`alertes.md`](alertes.md).
> **Rien ici n'a encore servi** : aucune école n'utilise le service, aucune astreinte n'est
> nommée.

Ce dépôt est public. N'y écrire ni nom, ni numéro, ni adresse, ni nom d'école, ni détail
d'une faille non corrigée. Cela vaut aussi pour les issues et les pull requests.

## 1. À décider par le propriétaire

Tant que les lignes marquées **bloquant** ne sont pas remplies, le lancement est refusé
(plan de release, § 8.2 : « astreinte et canal d'incident définis avant le go-live »).
Écrire la décision ici ; garder les noms et numéros dans l'annuaire privé.

| N° | Question | Proposition | Décision | Date |
|---|---|---|---|---|
| 1 | Qui assure l'astreinte ? **Bloquant** | Au moins deux personnes, une semaine chacune, relève le lundi à 9 h, heure de Kinshasa | _à remplir_ | |
| 2 | Qui la remplace si elle ne répond pas ? **Bloquant** | Le responsable technique | _à remplir_ | |
| 3 | Quel canal d'incident ? **Bloquant** | Un groupe de messagerie réservé à l'équipe, un fil par incident | _à remplir_ | |
| 4 | Par quoi l'astreinte est-elle réveillée ? **Bloquant** | Un appel téléphonique, pas seulement un message : outil à choisir | _à remplir_ | |
| 5 | Où est l'annuaire (noms, numéros, écoles) ? **Bloquant** | Un document privé, lisible sans passer par le service lui-même | _à remplir_ | |
| 6 | L'astreinte couvre-t-elle la nuit et le dimanche ? | Oui pour « Critique », non pour le reste (§ 2) | _à remplir_ | |
| 7 | Comment une école signale-t-elle un problème ? **Bloquant** | Un numéro et une adresse uniques, tenus par le support de niveau 1 | _à remplir_ | |
| 8 | Où l'état du service est-il affiché ? | Une page hébergée hors d'AWS, ou à défaut un message aux directions | _à remplir_ | |
| 9 | Qui parle aux écoles, qui parle aux familles ? **Bloquant** | Nous aux directions ; chaque école à ses familles, avec notre texte | _à remplir_ | |

## 2. Gravités

Elles suivent la sévérité des défauts du plan de release (§ 6.2). Les délais sont des
propositions, compatibles avec un rétablissement en 4 heures (NFR-005).

| Gravité | Quand | Exemples | Première réponse | Nouvelles |
|---|---|---|---|---|
| **Critique** (défaut bloquant) | Une école ne peut plus travailler, ou des données, de l'argent ou des bulletins sont faux, perdus ou visibles par d'autres | Service injoignable ; une école voit une autre ; paiement ou paie en double ; bulletin publié faux ; aucune sauvegarde depuis 30 h | 15 min, jour et nuit | toutes les 30 min |
| **Majeure** (défaut majeur) | Un parcours critique marche mal, mais on peut faire autrement | Lenteur ; documents ou e-mails bloqués ; synchronisation refusée ; une sauvegarde en échec | 1 h, de 6 h à 20 h, heure de Kinshasa | toutes les 2 h |
| **Mineure** (défaut mineur) | Gêne sans conséquence sur les données | Libellé, écran lent isolé | Jour ouvré suivant | à la clôture |

- Un doute entre deux gravités : prendre la plus haute, redescendre ensuite.
- Une Majeure non résolue en 4 heures devient Critique.
- Une fuite **supposée** se traite comme une fuite, jusqu'à preuve du contraire.

## 3. Qui prévient qui

| Quand | Qui prévient | Qui est prévenu | Comment |
|---|---|---|---|
| Une alerte part | l'outil | l'astreinte | appel ou message, selon la gravité |
| Une école appelle | support de niveau 1 | l'astreinte | canal d'incident, avec l'heure et l'écran concerné |
| Pas de réponse en 15 min (Critique) | l'outil ou le support | le remplaçant, puis le Product Owner | appel |
| Critique ouvert | astreinte | responsable technique et Product Owner | canal, puis appel |
| Fuite supposée | astreinte | Sécurité et Product Owner | appel immédiat |
| Service arrêté plus de 15 min | Product Owner | directions des écoles touchées | modèle C du [dossier de sortie](../planning/dossier-de-sortie.md), § 5.2 |
| Argent ou paie en cause | Product Owner | direction et comptable des écoles touchées | appel, puis écrit |
| Données personnelles en cause | Product Owner | conseil juridique, puis directions touchées | appel. L'obligation de prévenir une autorité en RDC est à confirmer avec lui (Q29) |
| Retour à la normale | Product Owner | tous ceux qui ont été prévenus | modèle D |

**Qui décide**

| Décision | Qui | Pourquoi |
|---|---|---|
| Revenir à la version précédente | l'astreinte, seule, sans attendre | aucune donnée perdue |
| Couper l'accès pendant une fuite confirmée | l'astreinte, puis elle prévient | chaque minute compte |
| Restaurer la base | le Product Owner, sur avis du responsable technique | tout ce qui est écrit après le point choisi est perdu |
| Écrire aux écoles | le Product Owner | une seule voix |
| Déclarer l'incident clos | le responsable de l'incident | après les contrôles du § 4.1 |

## 4. Conduite à tenir

### 4.1 Déroulé commun

1. **Répondre** dans le canal : « je prends ». Noter l'heure.
2. **Ouvrir un fil** : heure de début, ce qui ne marche pas, pour qui, gravité.
3. **Nommer un responsable de l'incident.** Il coordonne et écrit ; s'ils sont deux, l'autre
   répare.
4. **Un déploiement récent ?** Revenir en arrière d'abord
   ([`deploy-staging.md`](deploy-staging.md), § 6). En production, la procédure reste à
   écrire avec l'environnement.
5. **Suivre la procédure de l'alerte** ([`alertes.md`](alertes.md), § 3). Écrire dans le fil
   chaque action et son heure.
6. **Prévenir** selon le § 3.
7. **Vérifier avant de clore** : `GET /health/ready` répond `ok` ; une connexion, une lecture
   et une écriture passent ; l'alerte est retombée depuis 30 minutes ; une personne de
   l'école confirme.
8. **Noter** l'incident au journal ; s'il a touché la base, aussi dans
   [`backup-restore.md`](backup-restore.md), § 10. Post-mortem si le § 6 le demande.

Pendant l'incident : ne supprimer aucune donnée, aucun journal, aucune sauvegarde ; ne pas
corriger la base à la main ; demander aux écoles de ne pas ressaisir un paiement.

### 4.2 Fuite suspectée ou compte détourné

1. Appeler Sécurité et le Product Owner. Ne rien écrire de public.
2. Garder les preuves : heures, `trace_id`, export du journal d'audit
   (`GET /api/v1/audit/events/export`). Ne pas effacer les journaux.
3. Limiter les dégâts :
   - un compte d'une école : sa direction ferme ses sessions puis le désactive, depuis sa
     fiche (*Administration → Utilisateurs*). La plateforme n'a pas ce pouvoir ;
   - un compte de la plateforme : *Plateforme → Comptes*, retirer son accès. Sans autre accès,
     toutes ses sessions se ferment ;
   - une école, ou une direction qui ne répond pas : la suspendre depuis la plateforme. Ses
     sessions se ferment aussitôt, ses données restent ;
   - plusieurs écoles se voient entre elles : arrêter le service `api`.
4. Un secret a pu sortir : le remplacer dans Secrets Manager et redéployer
   ([`secrets-supply-chain.md`](secrets-supply-chain.md), § 2.3).
   - `AUTH_JWT_SECRET` : tout jeton d'accès déjà émis est refusé, mais aucune session ne se
     ferme. Fermer aussi celles qui sont en cause.
   - `AUTH_MFA_ENCRYPTION_KEY` : les seconds facteurs en place ne se lisent plus. Chacun doit
     remplacer le sien (§ 4.5) : à ne changer que si elle a vraiment pu sortir.
5. Établir ce qui a été vu, par qui, pour quelles écoles, avant tout message.
6. Prévenir selon le § 3. Le service ne rouvre qu'avec l'accord de Sécurité.

### 4.3 Un fournisseur ne répond plus

| Fournisseur | Ce qui s'arrête | Ce qui continue | Que faire |
|---|---|---|---|
| E-mail | notifications par e-mail ; liens d'invitation, de mot de passe oublié et de suivi d'une demande d'inscription | tout le reste ; les notifications se lisent dans le site et les applications | notifications : le worker réessaie environ une heure, puis abandonne. Les liens ne sont pas réessayés : les faire redemander une fois l'envoi rétabli |
| Firebase, Apple | messages affichés sur les téléphones | tout le reste, e-mails compris | rien : le worker réessaie environ une heure, puis abandonne ([`notifications-push.md`](notifications-push.md), § 6) |
| Antivirus | ouverture des documents déposés | le reste | rien n'est perdu : si l'antivirus n'est pas réglé, l'analyse est redemandée toutes les 10 minutes ; s'il échoue une heure, la relancer depuis l'écran du document |
| Stockage objet | dépôt et lecture des documents, gros exports, copie des données d'une école | reçus, factures, bulletins et fiches de paie, faits à partir de la base ; logo de l'école et photos des élèves | vérifier l'état de S3 ; sinon [`backup-restore.md`](backup-restore.md), § 8 |
| Redis | la limitation de débit, donc une protection | tout le reste | rétablir vite : une protection manque tant que Redis est arrêté |
| Région AWS | tout | la saisie hors ligne des présences et des notes sur téléphone | prévenir les écoles ; la reprise dans une autre région n'est pas prête ([`backup-restore.md`](backup-restore.md), § 12) |
| GitHub | déploiements et sauvegarde planifiée | le service | sauvegarde manuelle si l'arrêt dépasse 24 heures |

### 4.4 Saturation

Suivre `ConnexionsSaturees`, `LecturesLentes` et `FileEnRetard` dans
[`alertes.md`](alertes.md). Ne pas relever les limites de débit pour « laisser passer » :
elles empêchent une école de prendre tout le service.

### 4.5 Second facteur perdu, plus assez de codes de secours

Sans téléphone, deux codes de secours suffisent : un pour se connecter, un autre pour
« Mon compte », « Remplacer mon second facteur ». Avec moins, seul le support peut aider :

1. **Vérifier son identité par un autre canal que l'e-mail** : appeler un numéro déjà connu,
   ou la direction de son école. Une demande arrivée par e-mail ne prouve rien : la boîte a
   pu être prise.
2. Mot de passe oublié aussi : le lui faire changer d'abord (« Mot de passe oublié » sur l'écran
   de connexion). Un nouveau mot de passe annule le lien de l'étape 4.
3. *Plateforme → Accès support*, « Débloquer un compte » : son adresse exacte, et comment son
   identité a été vérifiée. Chacune de ses écoles lit ce motif dans son journal.
4. Un lien part à son adresse, valable une heure et une seule fois. Rien n'est retiré :
   l'ancien second facteur sert jusqu'à ce qu'elle ait donné son mot de passe et activé le
   nouveau, ce qui ferme toutes ses sessions.
5. Aucun message reçu : vérifier l'adresse et l'envoi des e-mails, puis recommencer. Une
   nouvelle demande annule la précédente.

Droit : `saas.support.access` (`SUPER_ADMIN`). Le propriétaire d'une école suspendue ou
archivée se débloque de la même façon, pour reprendre ses données : aucune session ne s'ouvre
pour autant ([`donnees-d-une-ecole.md`](donnees-d-une-ecole.md)). Personne ne se débloque
soi-même : il faut toujours au moins deux administrateurs de la plateforme. S'il n'en reste
qu'un et qu'il est bloqué, en nommer un autre avec `compte-plateforme`
([`infrastructure.md`](infrastructure.md), § 3.4), qui le débloquera.

Un appel qui presse, qui refuse d'être rappelé, ou un compte qui n'a rien demandé : traiter
comme un compte détourné (§ 4.2).

## 5. Prévenir les écoles et les familles

Modèles prêts à envoyer : [dossier de sortie](../planning/dossier-de-sortie.md), § 5. Trois
règles :

- dire ce qui ne marche pas, ce que l'école peut faire en attendant, et l'heure du prochain
  message ; tenir cette heure même sans nouvelle ;
- ne pas annoncer une cause ni un délai qui ne sont pas certains ;
- ne jamais citer une autre école.

## 6. Post-mortem

Obligatoire pour toute Critique, et pour une Majeure qui revient dans le mois. Rédigé dans
les cinq jours ouvrés par le responsable de l'incident, relu en équipe. On y cherche ce qui
a rendu l'erreur possible, jamais un coupable.

Le garder dans l'espace privé de l'équipe. Une version sans donnée sensible peut aller dans
le dépôt une fois la correction en service.

```markdown
# Post-mortem — <titre court>

- Date et durée : <début> → <fin> (heure de Kinshasa), soit <durée>
- Gravité : Critique / Majeure
- Écoles touchées : <nombre> ; personnes touchées : <estimation>
- Responsable de l'incident : <rôle>
- Rédigé le : <date>, relu le : <date>

## Ce qui s'est passé
<Trois phrases, compréhensibles par une école.>

## Conséquences
- Pour les écoles : <ce qu'elles n'ont pas pu faire>
- Données perdues, fausses ou vues par d'autres : <aucune / lesquelles, combien>
- Argent : <aucun / montants à vérifier, par qui>
- Dernière donnée récupérée si restauration (RPO) : <...> ; durée (RTO) : <...>

## Déroulé
| Heure | Fait ou action | Source (alerte, journal, appel) |
|---|---|---|
| | Début réel | |
| | Première alerte ou premier appel | |
| | Première réponse | |
| | Cause trouvée | |
| | Service rétabli | |
| | Incident clos | |

## Causes
- Cause directe : <...>
- Ce qui l'a rendue possible : <test, contrôle ou limite qui manquait>
- Pourquoi on ne l'a pas vue plus tôt : <...>

## Ce qui a aidé, ce qui a gêné
- Aidé : <...>
- Gêné : <alerte absente ou trop bavarde, procédure fausse, accès manquant>

## Actions
| Action | Type (éviter / détecter / réparer plus vite) | Qui (rôle) | Échéance | Preuve de fin |
|---|---|---|---|---|
| | | | | |

Un défaut bloquant ne se ferme pas sans preuve de correction et de non-régression.
```

## 7. Ce qui reste, et qui le fait

| Reste à faire | Qui |
|---|---|
| Remplir le § 1, valider les délais du § 2 | Product Owner |
| Créer l'annuaire privé, le canal et l'outil d'appel | DevOps / SRE |
| Confirmer les obligations en cas de fuite de données (Q29) | Product Owner et conseil juridique |
| Écrire le retour arrière de production | DevOps / SRE, avec l'environnement |
| Jouer un incident fictif avant le pilote et un avant l'ouverture | toute l'équipe, relevé au journal |
