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
│   ├── synchro/        file de saisies, moteur d'envoi, WorkManager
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
- Les fiches de paie, les motifs d'absence et les réglages de notification se lisent en ligne
  seulement : rien n'en est écrit sur l'appareil (`Lecteur.enLigne`).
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
| Appel et notes | Enregistrés sur le téléphone, envoyés au retour du réseau |
| Finances | Lecture seule, même en ligne : aucune écriture n'existe dans l'application |
| Fiches de paie, justificatifs, réglages de notification | En ligne seulement ; l'écran le dit |

À l'ouverture, l'application télécharge la journée de l'enseignant, les listes de
ses classes et ses trente dernières évaluations encore ouvertes.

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
| Élève | Accueil · Notifications · Profil |
| Surveillance | Présences · Classes · Notifications · Profil |
| Direction | Présences · Classes · Élèves · Notifications · Plus |
| Autre rôle | Notifications · Profil |

Hors des onglets : « Plus » ou « Profil » mène à ses fiches de paie (tout membre du personnel)
et au choix des notifications ; « Présences » aux justificatifs à traiter
(`attendance.justify`) ; une classe à ses notes, en lecture, pour la direction.

Un onglet sans permission disparaît. Un compte qui cumule des rôles choisit son
espace dans « Plus » ou « Profil ». À partir de 600 dp, un rail remplace la barre.

## Notifications push : ce qui manque

Les notifications se lisent dans l'application. **Aucun push n'est livré ni simulé.**
Pour l'activer :

1. créer un projet Firebase, y déclarer `rdc.saasetablissement.app` et fournir
   `google-services.json` hors du dépôt ;
2. ajouter `firebase-messaging` et le plugin `com.google.gms.google-services` ;
3. ouvrir dans l'API l'enregistrement et le retrait d'un jeton d'appareil ;
4. écrire une implémentation de `ServicePush` et la brancher dans `Conteneur` ;
5. enregistrer le jeton à la connexion, le retirer à la déconnexion, et ouvrir les
   notifications reçues par `destinationDe`, déjà utilisée par le centre de notifications.

## Limites connues

- `GET /sync/pull` n'est pas utilisé : la préparation hors ligne passe par les
  lectures ordinaires, plus gourmandes en requêtes.
- L'appel porte sur la journée (`session_type = daily`) ; les appels par demi-journée
  ou par cours se font sur le web.
- Les évaluations se créent sur le web ; le mobile en saisit les notes.
- Un parent ne dépose pas de justificatif : l'API le réserve à qui les traite (`attendance.justify`).
- Hors MVP mobile : encaissement, tableau de bord de direction.
- Aucun test instrumenté : les écrans sont vérifiés sur la JVM.
