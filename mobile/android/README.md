# Application Android — Kotlin / Jetpack Compose

Application native pour les enseignants, les surveillants, la direction et les
familles (E-20, E-21). Elle consomme la même API que le web ; le serveur reste
seul juge des droits et des données.

- **Stack** : Kotlin, Jetpack Compose, Material 3, Coroutines/Flow, Ktor
  (moteur OkHttp), Room, WorkManager, BiometricPrompt (architecture § 12.2).
- **minSdk** 26 (Android 8.0), `targetSdk` 37, `compileSdk` 37.1.
- **Package** : `rdc.saasetablissement.app` (`.debug` en plus pour la variante de debug).
- **Apparence** : [direction artistique](../../docs/ux/direction-artistique.md), une
  feuille blanche sur la couverture du domaine ouvert, thèmes clair et sombre selon le
  système. La couleur d'une matière ou d'une personne vient du même calcul que le site
  (`ui/theme/Aplats.kt`, vérifié par `AplatsTest`).
- **Contrats** : [contrats-modules.md](../../docs/architecture/contrats-modules.md)
  et [iam-auth.md](../../docs/runbooks/iam-auth.md).

## Prérequis

| Outil | Version | Remarque |
|---|---|---|
| JDK | 17 minimum (17 et 21 vérifiés) | `JAVA_HOME` défini |
| Android SDK | `platforms;android-37.1`, `build-tools;36.0.0`, `platform-tools` | Android Studio ou `sdkmanager` |
| Gradle | 9.9.4, fourni par le wrapper | AGP 9.5.3 exige Gradle ≥ 9.6 |

Le chemin du SDK se donne par `ANDROID_HOME` ou par `local.properties`
(`sdk.dir=…`, jamais commité).

## Construire

```bash
./gradlew :app:assembleDebug        # app/build/outputs/apk/debug/app-debug.apk
./gradlew :app:testDebugUnitTest    # tests JVM, écrans compris (Robolectric)
./gradlew :app:lintDebug            # app/build/reports/lint-results-debug.html
./gradlew :app:assembleRelease -Psaas.api.url.release=https://…
```

Sous Windows, si Gradle échoue avec « Unable to establish loopback connection »,
le dossier `TEMP` refuse les sockets Unix de la JVM. Indiquez-en un autre :
`JAVA_TOOL_OPTIONS=-Djdk.net.unixdomain.tmpdir="C:\chemin\court"`.

### Réglages

Chaque réglage se lit, dans l'ordre, dans une propriété Gradle (`-P`), une
variable d'environnement ou `local.properties`. Aucun n'est commité.

| Propriété | Variable | Rôle |
|---|---|---|
| `saas.api.url.debug` | `SAAS_API_URL_DEBUG` | API de la variante debug. Par défaut `http://10.0.2.2:8081` (machine hôte vue de l'émulateur) |
| `saas.api.url.release` | `SAAS_API_URL_RELEASE` | API de production, **obligatoire et en HTTPS** : sans elle, le build release échoue |
| `saas.signature.fichier` | `SAAS_SIGNATURE_FICHIER` | Chemin du magasin de clés |
| `saas.signature.alias` | `SAAS_SIGNATURE_ALIAS` | Alias de la clé |
| `saas.signature.motDePasse` | `SAAS_SIGNATURE_MOT_DE_PASSE` | Mot de passe du magasin |
| `saas.signature.motDePasseCle` | `SAAS_SIGNATURE_MOT_DE_PASSE_CLE` | Mot de passe de la clé |
| `saas.firebase.*` | `SAAS_FIREBASE_*` | Projet Firebase, facultatif : [notifications](#notifications-sur-lécran-du-téléphone) |

Sans réglage de signature, `assembleRelease` produit un APK **non signé**, non
installable. La clé de production se crée une seule fois (`keytool -genkeypair`),
se garde hors du dépôt et se sauvegarde : la perdre interdit toute mise à jour.

Sur un téléphone branché en USB : `adb reverse tcp:8081 tcp:8081`, puis
`-Psaas.api.url.debug=http://127.0.0.1:8081`. Le trafic en clair n'est admis que
par la variante debug, vers `10.0.2.2`, `127.0.0.1` et `localhost`.

## Organisation

```text
app/src/main/java/rdc/saasetablissement/app/
├── Conteneur.kt        assemblage des dépendances, à la main
├── data/
│   ├── reseau/         client HTTP, erreurs typées, messages français par code stable
│   ├── session/        connexion, rotation des jetons, Keystore
│   ├── local/          base Room, copies chiffrées
│   ├── synchro/        file de saisies, moteur d'envoi, copie préparée hors ligne, WorkManager
│   ├── appareil/       ce qui dépend du téléphone : réseau, notifications, fichier à déposer
│   └── depots/         lectures des modules métier
├── domain/             modèles, formats, navigation par rôle, fusion des saisies
└── ui/                 écrans Compose, thème, composants
```

## Session et sécurité

- Le jeton d'accès reste en mémoire. Le jeton de rafraîchissement et le profil
  sont chiffrés (AES-256-GCM) par une clé Android Keystore non exportable.
- Le serveur révoque la session si un jeton de rafraîchissement est présenté deux
  fois. Les rotations passent donc une par une, ne sont jamais annulées en route,
  et le nouveau jeton est écrit sur disque avant d'être utilisé.
- La base locale contient des blocs chiffrés par une clé propre, elle-même
  protégée par Keystore. Elle est étiquetée par établissement et par compte.
- **Déconnexion, changement de compte ou d'établissement** : tout est effacé, clé
  comprise. L'application prévient si des saisies n'ont pas été envoyées.
- **Session refusée par le serveur** : les données consultées sont effacées. Seules
  les saisies non envoyées restent, chiffrées, jusqu'à la reconnexion du même
  compte. L'API ne distingue pas une révocation d'une expiration ou d'une réponse
  perdue ; tout effacer ferait perdre un appel à chaque coupure malheureuse.
- Verrouillage facultatif par biométrie ou code du téléphone après une minute en
  arrière-plan. Il protège l'écran, sans remplacer ni prolonger la session.
- Bulletins, reçus, factures et fiches de paie se téléchargent par un lien signé de quelques
  minutes (`POST /downloads`), que le serveur revérifie et trace à l'usage. Le jeton de session
  n'y est pas joint, et une adresse étrangère à l'API n'est jamais suivie. Face à un serveur
  plus ancien, sans cette route, l'application garde le téléchargement direct.
- Les fiches de paie, les justificatifs, l'assiduité d'un élève lue par le personnel et les réglages
  de notification se lisent en ligne seulement : rien n'en est écrit dans la base locale
  (`Lecteur.enLigne`). Un PDF ouvert n'a qu'une copie de travail, supprimée avec son écran.
  « Imprimer » la confie au service d'impression du téléphone ; sans ce service, le bouton n'existe pas.
- Les documents du personnel aussi, liste comprise : un titre dit déjà la santé ou la situation d'un élève.
  La photo d'un papier ne vit qu'en mémoire ([Documents de l'école](#documents-de-lécole)).
- La photo d'un élève, facultative, se garde chiffrée avec les autres lectures et part avec elles : déconnexion, changement
  d'école, accès retiré, ou photo que l'école a retirée.
- Un document partagé par l'école se lit à une adresse signée de courte durée, sans que le
  jeton de session y soit envoyé, et en `https` seulement (sauf si l'API est elle-même en
  clair, en développement). Sa copie est supprimée à la fermeture de l'écran, et au
  démarrage suivant si l'application a été arrêtée brutalement.
- Captures d'écran et aperçu des applications récentes bloqués en release. Aucune
  sauvegarde Android (`allowBackup=false`).

## Hors ligne

| Sans réseau | Comportement |
|---|---|
| Consultation | Dernière réponse connue de chaque écran, avec sa date |
| Appel (journée, demi-journée, cours) et notes | Enregistrés sur le téléphone, envoyés au retour du réseau |
| Un jour jamais ouvert | Les classes, leurs élèves et ses propres cours sont là : l'appel se fait |
| Finances | Lecture seule, même en ligne : aucune écriture n'existe dans l'application |
| Documents de l'école | En ligne seulement, lecture et ajout ; un envoi coupé se reprend d'un geste |
| Photos des élèves | Celles déjà vues ; les autres gardent leurs initiales |
| Fiches de paie, justificatifs, assiduité d'un élève (personnel), réglages de notification | En ligne seulement ; l'écran le dit |

À l'ouverture, puis au plus toutes les demi-heures, l'application de qui fait l'appel ou saisit des
notes prépare la suite (`DepotScolarite.preparerHorsLigne`) :

- la journée, son emploi du temps et les cours du lendemain, par les lectures ordinaires ;
- ce qui a changé dans ses classes, par `GET /sync/pull` (`CopieHorsLigne`) : classes, élèves,
  évaluations, appels des trente derniers jours, notes. Le curseur est gardé avec la copie, par
  école et par compte. Un enseignant tire tout ; un surveillant et la direction s'arrêtent aux
  listes, car les pointages d'une école entière pèseraient trop.

L'écran montre la plus récente des deux : la dernière réponse reçue ou la copie préparée, avec sa
date. Si le serveur retire un accès (`revoked`), tout ce qui avait été consulté est effacé, puis la
journée se relit. Face à un serveur sans cette route, l'application lit les listes et les trente
dernières évaluations ouvertes, une à une.

Hors ligne, un enseignant ne fait que l'appel de ses propres cours : le serveur refuserait celui d'un
collègue au retour du réseau. Ce droit (`can_record`) suit la feuille jusqu'à son écran, car la copie du
téléphone ne le connaît pas. Deux appels d'un même élève le même jour sont deux saisies : la clé porte
la classe, la date, le type, la demi-journée et le créneau.

« Présences » relit la date à chaque retour au premier plan. Un jour choisi, un matin ou un après-midi ne
valent que le jour même : l'application laissée ouverte la veille s'ouvre sur aujourd'hui.

Corriger un appel déjà validé, ou maintenir sa valeur devant celle d'un collègue, demande un motif,
envoyé dans `reason` (BR-ATT-04). Un appel validé ne se rouvre jamais : une copie plus ancienne de sa
feuille ne dispense pas du motif.

Chaque saisie porte un identifiant unique, conservé jusqu'à la réponse du serveur :
un renvoi ne crée jamais de doublon. Les envois passent par `POST /sync/push`, par
lots de cent, avec un délai croissant après un échec (15 s à 1 h, ±20 %). Un appel
n'est validé (`POST /attendance/sessions/{id}/submit`) qu'une fois toutes ses lignes
acceptées. Le centre de synchronisation montre ce qui attend, ce qui est refusé et
pourquoi, et les conflits avec les deux valeurs ; rien n'est tranché sans l'utilisateur.

## Navigation

| Espace | Onglets |
|---|---|
| Enseignant | Accueil · Classes · Présences · Notes · Plus |
| Parent | Accueil · Enfants · Paiements · Notifications · Profil |
| Élève | Accueil · Notes · Documents · Notifications · Profil |
| Surveillance | Présences · Classes · Notifications · Profil |
| Direction | Présences · Classes · Élèves · Notifications · Plus |
| Autre rôle | Accueil (son travail se fait sur le site) · Classes, s'il les lit · Notifications · Profil |

Hors des onglets : « Plus » ou « Profil » mène à ses fiches de paie (tout membre du personnel),
au choix des notifications et au changement de mot de passe ; « Présences » aux justificatifs à
traiter (`attendance.justify`) ; une classe à ses notes, en lecture, pour la direction ; « Classes » à
la semaine d'un enseignant ou d'une salle, pour la direction et la surveillance ; un élève à sa classe
et à son assiduité ; l'accueil de l'enseignant à toute sa semaine.

Les documents de l'école s'ouvrent depuis « Plus » ou « Profil », depuis l'accueil d'un comptable ou d'un bibliothécaire, et
depuis la fiche d'un élève (« Documents », « Ajouter un document »). Il faut un rôle de l'équipe et `document.read` ; ajouter
demande `document.upload`. Un parent ou un élève n'y a que ce que l'école partage avec lui, dans son propre espace.

Un onglet sans permission disparaît, comme les rubriques d'un module que l'école n'a pas
souscrit. Un compte qui cumule des rôles choisit son
espace dans « Plus » ou « Profil ». À partir de 600 dp, un rail remplace la barre.

## Documents de l'école

`ui/documents/` : la liste (UX-DOC-01) et l'ajout (UX-DOC-02), au-dessus de `DepotDocuments`.

- **Liste** : recherche, filtre par type et par rattachement, toutes les pages ; pour chacun, de qui il est, sa date, son
  état, et pourquoi il ne s'ouvre pas. Un cadenas « Réservé » marque l'identité, la santé, les contrats, les salaires, et
  ce que son auteur a réservé. Une analyse en cours se relit seule jusqu'à son résultat. L'ouverture passe par la
  visionneuse des documents partagés.
- **Appareil photo** : ouvert dans l'application (`AppareilPhoto`, Camera2, sans bibliothèque), et non dans celle du
  fabricant : la photo n'entre ni dans la galerie ni dans un fichier, et un petit téléphone n'arrête pas l'application
  pour faire place à une autre. L'accord se demande au moment du geste ; refusé, il reste l'image et le PDF.
- **Fichier** (`FichierADeposer`) : un PDF tel quel, ou une image redessinée en JPEG, droite, 2 400 points de côté au plus.
  Redessinée, elle ne peut porter ni le lieu, ni l'appareil de la prise de vue. La taille admise est celle que donne
  `GET /documents/settings`.
- **Envoi** (`EnvoiDocument`) : l'API réserve une place, le fichier part à une adresse signée sans le jeton de session,
  puis l'API vérifie ce qui est arrivé. Coupé, il reprend sur la même place : si le fichier était arrivé, il ne repart
  pas ; si l'adresse a expiré, l'ancienne place est retirée d'abord. Quitter prévient, puis retire la place. Le réseau
  perdu arrête l'envoi aussitôt, au lieu d'attendre le silence du serveur. Android peut arrêter une application en
  arrière-plan : l'écran reste allumé pendant l'envoi, et le demande.
- **Avancement** (`data/reseau/EnvoiSuivi.kt`) : le fichier se lit à mesure que la connexion le prend. `onUpload` de Ktor ne
  convient pas : il met d'abord un mégaoctet de côté, et la barre serait pleine avant que rien ne soit parti.

## Notifications sur l'écran du téléphone

Firebase Cloud Messaging remet un message application fermée. **Le projet Firebase n'existe pas encore** :
tout le chemin est écrit et testé sur la JVM, mais rien n'a été reçu sur un appareil. Sans réglages, Firebase
n'est pas initialisé, aucune autorisation n'est demandée pour ces messages, et « Ce que je reçois » dit que le
téléphone n'affiche rien application fermée. L'écran de synchronisation garde sa propre alerte, qui ne dépend
pas de Firebase : une saisie refusée pendant que l'application est fermée.

### Mettre en service

1. Créer le projet et y déclarer `rdc.saasetablissement.app`
   ([runbook](../../docs/runbooks/notifications-push.md) § 2) ; aussi `rdc.saasetablissement.app.debug`
   pour essayer la variante de développement.
2. Construire l'application avec ses quatre identifiants, publics. Il n'y a ni greffon ni
   `google-services.json` dans le dépôt : la console donne ce fichier, on y lit les valeurs.

| Propriété | Variable | Dans `google-services.json` |
|---|---|---|
| `saas.firebase.projet` | `SAAS_FIREBASE_PROJET` | `project_info.project_id` |
| `saas.firebase.expediteur` | `SAAS_FIREBASE_EXPEDITEUR` | `project_info.project_number` |
| `saas.firebase.application` | `SAAS_FIREBASE_APPLICATION` | `client_info.mobilesdk_app_id` |
| `saas.firebase.cleApi` | `SAAS_FIREBASE_CLE_API` | `api_key.current_key` |

Un groupe incomplet arrête la construction et nomme ce qui manque.

### Comment cela marche

- **Autorisation** : demandée une fois, depuis la liste des notifications ou « Ce que je reçois », après
  une phrase qui dit à quoi elle sert, et seulement si l'école sait écrire à un téléphone Android. L'écran de
  synchronisation, qui en a besoin pour son alerte, partage cette unique question. Refusée, l'application reste
  entière ; les réglages du téléphone permettent de changer d'avis.
- **Jeton** : créé après cet accord et une session ouverte, jamais avant. `InscriptionTelephone` l'envoie à
  chaque connexion, changement d'école ou renouvellement, et le détruit à la déconnexion. Il n'est ni
  journalisé, ni écrit par l'application.
- **Affichage** : `ReceptionPush` retire à la bibliothèque l'affichage automatique, et `MessagesTelephone`
  montre le titre figé du serveur, sur le canal de sa catégorie. L'écran verrouillé n'en montre qu'une version
  sans détail. Sans session ouverte, rien ne s'affiche ; se déconnecter retire les messages présents,
  changer d'école les garde.
- **Toucher** : le message n'apporte qu'un identifiant. `OuvertureMessage` le relit avec la session, relit les
  droits, puis ouvre la page par `destinationDe`. Session fermée : la page s'ouvre après la connexion. Autre
  école : l'application la nomme et propose de l'ouvrir. Droit perdu : elle le dit. Des notes en cours de
  saisie se retrouvent telles quelles dans leur onglet.
- **Téléphone sans services Google** : il ne peut pas être inscrit, et « Ce que je reçois » le dit.

## Limites connues

- L'emploi du temps n'est pas dans `GET /sync/pull` : au-delà du lendemain, « Cours » se déduit de
  l'emploi du temps gardé, donc seulement pour l'enseignant. L'appel de la journée et de la demi-journée
  reste possible à tous.
- Appels antérieurs à trente jours, et détail d'un appel jamais ouvert par un surveillant : en ligne.
- Le second facteur s'active à la connexion quand l'école l'impose ; de soi-même, sur le site.
- Les reçus d'encaissement du comptable se lisent sur le site.
- Les évaluations se créent sur le web ; le mobile en saisit les notes.
- Un parent ne dépose pas de justificatif : l'API le réserve à qui les traite (`attendance.justify`).
- Si Android arrête l'application avant l'envoi, le type, l'élève et le nom choisis reviennent, pas la photo : elle n'est
  écrite nulle part. Le serveur oublie seul une place jamais remplie, après un jour.
- Un document se supprime sur le site ; la photo d'un élève s'y ajoute et s'y retire.
- Hors MVP mobile : encaissement, tableau de bord de direction.
- Aucun test instrumenté : les écrans sont vérifiés sur la JVM.
