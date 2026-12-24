# Application iOS — Swift / SwiftUI

Application native pour les enseignants, les surveillants, la direction et les
familles (E-20, E-22). Elle consomme la même API que le web et Android ; le serveur
reste seul juge des droits et des données.

- **Stack** : Swift 5 (langage), SwiftUI, Swift Concurrency, URLSession, Keychain,
  BackgroundTasks, QuickLook. Aucune dépendance tierce.
- **Cible** : iOS 16 minimum (décision PO Q30), iPhone et iPad.
- **Bundle identifier** : `rdc.saasetablissement.app`.
- **Apparence** : [direction artistique](../../docs/ux/direction-artistique.md),
  composants SwiftUI natifs, thèmes clair et sombre selon le système.
- **Contrats** : [contrats-modules.md](../../docs/architecture/contrats-modules.md)
  et [iam-auth.md](../../docs/runbooks/iam-auth.md).

## Ce qui est vérifié, et comment

<!-- verification -->

## Organisation

```text
mobile/ios/
├── project.yml                  projet Xcode, généré par XcodeGen (jamais commité)
├── SaasKit/                     paquet Swift, Foundation seulement : se teste sans Xcode
│   └── Sources/SaasKit/
│       ├── Reseau/              client HTTP, erreurs typées, messages français par code stable
│       ├── Session/             connexion, rotation des jetons
│       ├── Modeles/             réponses de l'API
│       ├── Local/               fichiers protégés, cache de lecture
│       ├── HorsLigne/           file de saisies, moteur d'envoi, copie tirée du serveur
│       ├── Services/            lectures et écritures par métier
│       ├── Navigation/          espaces et onglets par rôle, liens des notifications
│       └── Formats/             montants, dates (Africa/Kinshasa), notes
├── SaasEtablissement/           application SwiftUI : écrans, Keychain, biométrie, arrière-plan
└── SaasEtablissementTests/      tests qui demandent UIKit ou le bundle de l'application
```

Toute règle qui peut se passer d'un écran vit dans `SaasKit`. Un type public construit
par l'application a besoin d'un `public init` : l'initialiseur par défaut d'une `struct`
publique reste interne au paquet.

## Construire

Compiler l'application exige **macOS avec Xcode 16** ou plus récent.

```bash
brew install xcodegen
cd mobile/ios
xcodegen generate
xcodebuild -project SaasEtablissement.xcodeproj -scheme SaasEtablissement \
  -destination 'platform=iOS Simulator,name=iPhone 16' build test
```

Le schéma `SaasEtablissement` exécute les tests de l'application et ceux de `SaasKit`.
La logique se teste aussi sans Xcode, sous macOS, Linux ou WSL, avec une chaîne
[swift.org](https://www.swift.org/install/) 5.10 ou plus récente :

```bash
cd mobile/ios/SaasKit
swift test
```

### Adresse de l'API

`API_BASE_URL` est un réglage de construction, recopié dans `Info.plist`.

| Configuration | Valeur | Remarque |
|---|---|---|
| Debug | `http://localhost:8081` | API locale, jointe par le simulateur ; le HTTP n'est admis que vers un hôte local |
| Release | vide | À fournir en HTTPS : `xcodebuild … API_BASE_URL=https://…`. Sinon l'application affiche un message de configuration et ne se connecte pas |

## Session et sécurité

- Le jeton d'accès reste en mémoire. Le jeton de rafraîchissement est dans le Keychain
  (`AfterFirstUnlockThisDeviceOnly`, nécessaire à la synchronisation en arrière-plan) : ni
  sauvegardé, ni transféré vers un autre appareil.
- Le serveur révoque la session si un jeton de rafraîchissement est présenté deux fois.
  Les rotations passent donc une par une, continuent si l'écran se ferme, et le nouveau
  jeton est écrit avant d'être utilisé.
- Chaque requête porte le compte et l'établissement qui l'ont émise : elle n'est jamais
  rejouée dans un autre établissement après une bascule.
- **Déconnexion, changement de compte ou d'établissement** : tout est effacé.
  L'application prévient si des saisies n'ont pas été envoyées.
- **Session refusée par le serveur** : les données consultées sont effacées. Seules les
  saisies non envoyées restent, jusqu'à la reconnexion du même compte : l'API ne
  distingue pas une révocation d'une réponse perdue sur un réseau faible.
- Déverrouillage facultatif par Face ID ou Touch ID après une minute en arrière-plan. Il
  protège l'écran, sans remplacer ni prolonger la session. Le contenu est masqué dans le
  sélecteur d'applications.

## Hors ligne

| Sans réseau | Comportement |
|---|---|
| Consultation | Dernière réponse connue de chaque écran, avec sa date |
| Appel et notes | Enregistrés sur l'appareil, envoyés au retour du réseau |
| Finances | Lecture seule, même en ligne : l'application ne contient aucune écriture financière |

- `GET /sync/pull` tient à jour une copie des classes, élèves, évaluations, appels de
  trente jours et notes de l'enseignant : une classe jamais ouverte est disponible sans
  réseau. Seuls les changements sont téléchargés. Si un accès est retiré, la copie et le
  cache sont effacés, puis reconstruits.
- Une saisie suit toujours le même chemin, avec ou sans réseau : file sur l'appareil,
  puis `POST /sync/push` par lots de cent. Son identifiant est conservé jusqu'à la
  réponse : un renvoi ne crée pas de doublon.
- Après un échec : 5 secondes, puis un délai doublé jusqu'à 15 minutes, ou celui que le
  serveur demande (`Retry-After`). Un lot refusé en bloc est coupé en deux pour isoler la
  saisie fautive.
- Un appel n'est transmis (`POST /attendance/sessions/{id}/submit`) qu'une fois complet
  et toutes ses lignes acceptées. Quitter l'écran garde les statuts posés, sans le transmettre.
- Conflit : les deux valeurs, l'auteur et l'heure ; l'utilisateur tranche. Son choix est
  renvoyé au serveur, qui l'inscrit au journal d'audit.
- iOS décide seul du moment des tâches d'arrière-plan. L'envoi au retour dans
  l'application reste le chemin principal.

### Écart avec l'architecture : pas de SwiftData

L'architecture (§ 12.3) prévoit SwiftData, qui exige iOS 17 ; la cible validée est
iOS 16. Les données locales sont des fichiers JSON écrits de façon atomique, protégés
par iOS (`completeUntilFirstUserAuthentication`), exclus des sauvegardes et séparés par
compte et par établissement. Le volume, quelques classes et trente jours d'appels, ne
justifie pas Core Data. `StockageFichiers` isole ce choix : le remplacer ne touche pas
aux écrans.

## Navigation

| Espace | Onglets |
|---|---|
| Enseignant | Accueil · Classes · Présences · Notes · Plus |
| Direction | Accueil · Classes · Présences · Notes · Plus |
| Surveillance | Accueil · Présences · Classes · Notifications · Profil |
| Parent | Accueil · Enfants · Paiements · Notifications · Profil |
| Élève | Accueil · Notifications · Profil |
| Autre rôle | Notifications · Classes · Profil |

Un onglet sans permission disparaît. Un compte qui cumule des rôles choisit son espace
dans « Plus » ou « Profil ».

## Notifications push : ce qui manque

Les notifications se lisent dans l'application. **Aucun push n'est livré ni simulé.**
Pour l'activer :

1. un compte Apple Developer payant, pour créer l'identifiant de l'application et la clé
   APNs (`.p8`), gardée hors du dépôt ;
2. la capacité *Push Notifications* dans `project.yml` et une signature valide ;
3. dans l'API, l'enregistrement et le retrait d'un jeton d'appareil : aucune route n'existe ;
4. une implémentation du protocole `EnregistrementPush`, appelée à la connexion et à la
   déconnexion. `DestinationNotification` ouvre déjà le bon écran depuis une notification.

## Limites connues

- L'appel porte sur la journée (`session_type = daily`) ; par demi-journée ou par cours,
  il se fait sur le web.
- Les évaluations se créent sur le web ; une note publiée s'y corrige, avec un motif.
- Une note hors barème reste à l'écran, signalée, mais n'est pas conservée si l'on quitte
  la grille.
- Les préférences de notification se règlent sur le web.
- Aucune icône d'application n'est fournie : l'App Store la refuserait.
- Publier demande un compte Apple Developer : aucune archive signée n'a été produite.
