# Runbook — Les données d'une école : suspension, copie, fin de contrat

> Exigences : FR-SAAS-005, FR-SBS-006, BR-TEN-05, BR-SBS-05, NFR-020.
> Principe : les données appartiennent à l'école. Un impayé, une suspension ou un archivage
> ferme l'accès de travail ; il ne supprime rien et n'empêche jamais son propriétaire d'en
> reprendre une copie complète.

## 1. Ce que chaque état permet

| État de l'école | Ses membres | Son propriétaire | La plateforme |
|---|---|---|---|
| Ouverte, délai de grâce compris | travaillent | demande une copie dans *Configuration → Données de l'école* | peut lancer la copie sur demande écrite |
| Suspendue | ne se connectent plus | se connecte pour la copie seulement, à la page de connexion habituelle | peut lancer la copie, réactiver ou archiver |
| Archivée (définitif) | ne se connectent plus | comme pour une école suspendue | peut lancer la copie ; rien d'autre |

« Propriétaire » : le premier administrateur, invité par la plateforme à l'ouverture de
l'école. Il est marqué « Propriétaire » dans la liste des utilisateurs. Un directeur nommé
ensuite n'a pas ce droit.

## 2. Suspendre, puis archiver

1. **Suspendre** : *Plateforme → Établissements → l'école → Suspendre l'école*, avec le motif.
   Un impayé suspend tout seul à la fin du délai de grâce. La direction et la comptabilité
   reçoivent un e-mail avec le motif et, si *Plateforme → Paramètres* en a une, l'adresse où
   écrire.
2. **Régulariser** : *Réactiver l'école* rouvre tout, à l'identique.
3. **Archiver** : quand le contrat est fini. L'état est définitif. Avant de l'archiver :
   - vérifier que l'école a un propriétaire actif : sinon sa fiche l'écrit sous *Copie de ses
     données*. Après l'archivage, plus personne ne peut en inviter un (§ 3.3) ;
   - lui proposer sa copie, et attendre qu'elle soit téléchargée (§ 3).

## 3. Remettre la copie

### 3.1 L'école la demande elle-même

- École ouverte : *Configuration → Données de l'école → Préparer la copie*, avec
  confirmation d'identité.
- École suspendue ou archivée : page de connexion, adresse et mot de passe du propriétaire,
  second facteur s'il est actif. Le site ouvre la page *Reprendre les données* au lieu de
  l'application. L'accès dure trente minutes et se renouvelle en se reconnectant.
- Propriétaire qui travaille aussi dans une école ouverte : *Mon compte → Mes écoles
  fermées*.

La copie se prépare en quelques minutes. Un e-mail prévient **tous** les propriétaires de
l'école quand elle est prête, ou si elle a échoué. Elle s'efface après sept jours.

### 3.2 La plateforme la lance à sa demande

À faire quand le propriétaire ne parvient pas à la demander.

1. Garder la demande écrite (lettre, e-mail), et vérifier que son auteur est bien le
   propriétaire ou son représentant.
2. *Plateforme → Établissements → l'école → Copie de ses données → Lancer une copie* : écrire
   qui a demandé, quand et comment. Le texte est inscrit au journal de l'école et à celui de
   la plateforme. Permission : `saas.tenant.archive`, identité confirmée.
3. Suivre l'état sur la même fiche : *En préparation*, *Prête*, puis *Téléchargée par
   l'école* quand son propriétaire a pris tous les fichiers, et non le premier seulement.

La plateforme ne reçoit jamais la copie : aucune route ne la lui remet. Si le propriétaire
a perdu son second facteur : *Plateforme → Accès support → Débloquer un compte*, même quand
l'école est fermée ([`incidents.md`](incidents.md), § 4.5). S'il a perdu son mot de passe :
« Mot de passe oublié » à la page de connexion.

### 3.3 Il n'y a plus de propriétaire

Décès, départ, compte désactivé : la fiche de l'école l'écrit et la copie ne se lance pas.

- **École ouverte** : la plateforme invite un nouvel administrateur, par *Renvoyer
  l'invitation* sur la fiche de l'école, à l'adresse de la personne que l'école désigne par
  écrit. Une fois l'invitation acceptée, il est propriétaire et demande la copie.
- **École suspendue** : la réactiver, faire de même, puis la suspendre à nouveau.
- **École archivée** : l'état est définitif, personne ne peut plus accepter d'invitation.
  Décision du Product Owner, puis intervention en base, tracée comme un incident.

## 4. Ce que la copie contient

- Un ou plusieurs fichiers ZIP (64 Mo environ chacun), avec un tableau CSV par sujet, rangés
  en neuf dossiers : école, scolarité, élèves, personnel, présences, notes, finances, paie,
  comptes et journal.
- `LISEZ-MOI.txt` : la liste des tableaux, comment les lire, et ce qui n'y est pas.
- `relations.csv` : quelle colonne renvoie à quel tableau, pour reprendre les données dans un
  autre logiciel.
- Sur demande : les documents déposés et les photos des élèves. Un fichier que le stockage
  n'a plus est listé, jamais passé sous silence.
- **Jamais** : un mot de passe, une clé, un jeton, une donnée d'une autre école, même pour
  une personne membre des deux.

La liste exacte, table par table, est dans
`backend/crates/module-reporting/src/ecole/inventaire.rs`. Un essai la compare à
[`isolation-coverage.md`](../security/isolation-coverage.md) et à la base : une table ou une
colonne nouvelle le fait échouer tant que personne n'a décidé de l'exporter ou de l'écarter.

## 5. Si la préparation échoue

| Ce qu'on voit | Cause probable | Que faire |
|---|---|---|
| « Le stockage des fichiers n'est pas configuré » | `S3_*` absent de l'API | configurer le stockage ([infrastructure](infrastructure.md)) |
| Reste « En préparation » plus d'une demi-heure | worker arrêté, ou un autre gros export en cours | alerte `WorkerArrete` ; journal du worker : `ecole_copiee` à chaque étape finie, `evenement_reporte` à chaque attente |
| « La copie n'a pas pu être préparée » | trois essais ratés | journal du worker : `copie_abandonnee`, avec le motif ; corriger, puis redemander |
| Documents introuvables | fichiers perdus du stockage | la liste est dans l'archive ; restaurer le stockage ([sauvegarde](backup-restore.md)) puis redemander |

Une école ne prépare qu'une copie à la fois, et cinq par jour au plus, sans compter celles
qui ont échoué. Une copie est faite par étapes : un worker interrompu reprend au dernier
fichier joint.

## 6. Ce qui s'efface, ce qui reste

### 6.1 Ce qui s'efface tout seul

| Donnée | Quand | Ce qui reste |
|---|---|---|
| Fichier d'un document supprimé | 30 jours après la suppression (`DOCUMENTS_CONSERVATION_JOURS`, jamais moins) | sa fiche, et `document.purged` au journal |
| Envoi d'un document jamais confirmé | 24 heures | sa fiche, marquée supprimée |
| Gros export, copie d'une école | 7 jours | la ligne qui dit qui l'a demandé et quand |
| Photo d'un élève retirée ou remplacée | aussitôt | le journal dit qu'elle a changé |
| Lignes d'un import d'élèves laissées de côté | 30 jours sans y toucher, au dépôt du fichier suivant | les élèves déjà importés |
| Demande d'inscription d'une école | 90 jours après la réponse de la plateforme ; une demande encore à traiter reste | rien, sauf la trace de la décision au journal |
| Jeton d'un téléphone | à la fermeture ou à l'échéance de sa session | le nom du téléphone, ses dates et l'empreinte du jeton |
| Événement de la file du worker | 30 jours après son traitement ; un événement abandonné reste | rien |

Le ménage passe chaque heure ([`observability.md`](observability.md) § 4.3). Un fichier est
remplacé par un fichier vide : plus personne ne peut alors le prendre par l'application. Les
anciennes versions du stockage et ses sauvegardes le gardent encore un temps, écrit dans
[infrastructure](infrastructure.md), § 4.1.

### 6.2 Ce qui attend une décision (Q29)

Tout le reste, école archivée comprise, est conservé **sans limite** tant que la politique de
rétention n'est pas validée avec le conseil juridique (échéance : 31 mars 2027). D'ici là :

- aucune école n'est supprimée, et aucune commande ne le permet ;
- les sessions échues restent en base avec leur adresse IP et leur appareil, comme les jetons
  déjà utilisés, hachés ;
- ne promettre à une école ni une durée, ni un effacement.

Quand Q29 sera tranchée, compléter ici : durée après l'archivage, ce qui doit être gardé plus
longtemps (pièces comptables, bulletins publiés), qui décide de l'effacement et comment il
est prouvé.
