# Runbook — Notifications des téléphones

> Stories : **US-16-03**, **US-21-07** (Android), **US-22-07** (iPhone).
> Code : `backend/crates/module-notification/src/push*`, migration `0062`.
> État au 25 décembre 2026 : le serveur est prêt et testé contre de faux serveurs de
> Google et d'Apple. **Aucun compte Firebase ni Apple n'existe encore** : le canal est
> donc annoncé indisponible, rien ne part, et rien n'est simulé.

## 1. Comment cela marche

1. L'application s'inscrit après la connexion (`POST /api/v1/notifications/devices`).
   Son jeton est lié à la personne, à l'école et à la session du téléphone.
2. Chaque notification déposée dans la boîte passe par la file du worker. S'il y a un
   téléphone inscrit et si la préférence le permet, le worker écrit à Firebase
   (Android) ou à Apple (iPhone), une fois par téléphone.
3. Le téléphone affiche un titre figé (« Nouveau bulletin »), sans nom, montant ni note.
   Le détail se lit dans l'application, après contrôle de la session et des droits.

Ce que Google et Apple voient : le jeton du téléphone, ce titre, l'identifiant de la
notification et le chemin de la page à ouvrir.

| Réglage | Secret | API | Worker | Valeur |
|---|---|---|---|---|
| `FCM_PROJECT_ID` | non | oui | oui | identifiant du projet Firebase |
| `FCM_CREDENTIALS` | **oui** | non | oui | fichier JSON du compte de service : son chemin, ou son contenu |
| `APNS_TOPIC` | non | oui | oui | `rdc.saasetablissement.app` |
| `APNS_TEAM_ID` | non | non | oui | identifiant de l'équipe Apple, dix caractères |
| `APNS_KEY_ID` | non | non | oui | identifiant de la clé, dix caractères |
| `APNS_PRIVATE_KEY` | **oui** | non | oui | fichier `.p8` : son chemin, ou son contenu |

Les deux fournisseurs sont indépendants : l'un peut être en service sans l'autre. Un
groupe commencé doit être complet, sinon le worker s'arrête au démarrage et nomme le
réglage manquant.

## 2. Android : créer le projet Firebase

1. Sur `console.firebase.google.com`, créer un projet, sans Google Analytics. Son
   **identifiant** (Paramètres du projet, onglet Général) est `FCM_PROJECT_ID`.
2. Ajouter une application Android nommée `rdc.saasetablissement.app`. Les valeurs que
   Firebase affiche servent à construire l'application (`mobile/android/README.md`) ;
   le serveur n'en a pas besoin.
3. Dans la console Google Cloud du même projet, vérifier que l'API « Firebase Cloud
   Messaging API » est activée.
4. IAM, Comptes de service : créer un compte réservé au worker, avec le seul rôle
   « Administrateur de l'API Firebase Cloud Messaging »
   (`roles/firebasecloudmessaging.admin`). Le compte créé d'office par Firebase a bien
   plus de droits : ne pas l'utiliser.
5. Créer une clé **JSON** pour ce compte. Ce fichier est `FCM_CREDENTIALS`.

## 3. iPhone : créer la clé d'Apple

1. Sur `developer.apple.com`, Identifiers : ouvrir l'application
   `rdc.saasetablissement.app` et cocher **Push Notifications**.
2. Keys, « + » : nommer la clé, cocher **Apple Push Notifications service (APNs)**, pour
   les environnements d'essai et de production.
3. Télécharger le fichier `AuthKey_….p8` : Apple ne le donne **qu'une fois**. C'est
   `APNS_PRIVATE_KEY` ; les dix caractères affichés à côté sont `APNS_KEY_ID`.
4. `APNS_TEAM_ID` se lit dans Membership details.

## 4. Où mettre les fichiers

- **Jamais dans le dépôt**, même le temps d'un essai : il est public.
- Sur un poste de développement : dans un dossier personnel hors du dépôt, et son chemin
  dans `backend/.env` (ignoré par Git).
- En staging et en production : le contenu des deux fichiers va dans AWS Secrets
  Manager, puis dans `FCM_CREDENTIALS` et `APNS_PRIVATE_KEY` par le bloc `secrets` de la
  task definition du **worker seulement**. Leurs noms font échouer le déploiement s'ils
  sont écrits en clair ([`secrets-supply-chain.md`](secrets-supply-chain.md) § 2.4).
- L'API ne reçoit que `FCM_PROJECT_ID` et `APNS_TOPIC`, en clair : ils lui suffisent à
  annoncer le canal.
- Sortie réseau du worker, port 443 : `oauth2.googleapis.com`, `fcm.googleapis.com`,
  `api.push.apple.com`, `api.sandbox.push.apple.com`. Ces adresses sont figées dans le
  code ; aucune entrée n'est nécessaire.

## 5. Vérifier

1. Redémarrer l'API et le worker. Le worker écrit `notifications des téléphones en
   service` pour chaque plateforme ; sinon, il s'arrête et dit pourquoi.
2. `GET /api/v1/notifications/preferences` rend `channels.push: true` et les plateformes
   dans `push_platforms`. Les écrans montrent alors la colonne « Téléphone ».
3. Sur un vrai téléphone, se connecter avec un compte d'essai et accepter les
   notifications. L'inscription se voit avec le rôle propriétaire :
   `SELECT platform, environment, registered_at, disabled_reason FROM device_tokens;`
4. Depuis un compte de direction, envoyer une annonce au rôle de ce compte. Le téléphone
   affiche « Nouvelle annonce » en quelques secondes ; le worker écrit
   `telephone_prevenu`.
5. Couper « Téléphone » pour les annonces, recommencer : rien ne doit sonner.
6. Fermer la session du téléphone, recommencer : rien ne doit sonner, et
   `disabled_reason` vaut `session_closed`.

Une application installée depuis Xcode s'inscrit avec l'environnement `sandbox` ; celle
de TestFlight et de l'App Store, avec `production`.

## 6. Suivre

`SELECT * FROM push_mesures();` donne, par plateforme et sur vingt-quatre heures, les
messages envoyés, refusés, ouverts, et les téléphones retirés. Le worker l'écrit aussi
chaque heure (`telephones_sur_un_jour`). Ce sont des nombres, toutes écoles réunies :
ni école, ni compte, ni message.

| Journal du worker | Sens |
|---|---|
| `telephone_prevenu` | accepté par le fournisseur |
| `telephone_desactive` | jeton refusé : application désinstallée ou réinstallée. Normal, en petit nombre |
| `telephone_non_prevenu` | échec, avec son motif ; repris avec un délai croissant pendant une heure environ s'il est passager |
| `telephones_echus_retires` | téléphones de sessions arrivées à échéance (trente jours), retirés par le passage horaire |

Le jeton d'un téléphone n'est jamais journalisé. Il est effacé de la base dès qu'il ne
sert plus ; pour une session arrivée à échéance, dans l'heure.

| Motif | Cause probable | Que faire |
|---|---|---|
| `il manque …` au démarrage | groupe de réglages incomplet | ajouter le réglage nommé |
| `Google refuse le compte de service (400, invalid_grant)` | clé supprimée, ou horloge du serveur fausse | vérifier l'heure, puis la clé dans Google Cloud |
| `refus de Firebase (403, PERMISSION_DENIED)` | API non activée, ou rôle absent | § 2, étapes 3 et 4 |
| `refus de Firebase (403, SENDER_ID_MISMATCH)` | application construite avec un autre projet | aligner l'application et `FCM_PROJECT_ID` |
| `refus d'Apple (403, InvalidProviderToken)` | clé, équipe ou identifiant de clé faux | § 3, étapes 3 et 4 |
| `refus d'Apple (400, DeviceTokenNotForTopic)` | `APNS_TOPIC` n'est pas l'identifiant de l'application | le corriger |
| `délai dépassé en joignant …` | sortie réseau fermée, ou panne du fournisseur | § 4, puis la page d'état du fournisseur |
| beaucoup de `telephone_desactive` d'un coup, sur iPhone | application d'essai inscrite en `production`, ou l'inverse | vérifier l'environnement envoyé par l'application |

## 7. Changer une clé

1. Créer la nouvelle clé à côté de l'ancienne : les deux fournisseurs en acceptent deux.
2. Remplacer la valeur du secret, redémarrer le worker, refaire § 5, étape 4.
3. Supprimer l'ancienne clé. Si elle a fuité, la supprimer **d'abord** : les messages en
   attente repartiront avec la nouvelle.
