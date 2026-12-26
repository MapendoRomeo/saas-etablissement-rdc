# Application iOS — Swift / SwiftUI

Application native pour les enseignants, les surveillants, la direction et les
familles (E-20, E-22). Elle consomme la même API que le web et Android ; le serveur
reste seul juge des droits et des données.

- **Stack** : Swift 5 (langage), SwiftUI, Swift Concurrency, URLSession, Keychain,
  BackgroundTasks, QuickLook, UserNotifications, AVFoundation et PhotosUI (photographier un papier, choisir
  une image). Aucune dépendance tierce.
- **Cible** : iOS 16 minimum (décision PO Q30), iPhone et iPad.
- **Bundle identifier** : `rdc.saasetablissement.app`.
- **Apparence** : [direction artistique](../../docs/ux/direction-artistique.md),
  composants SwiftUI natifs, thèmes clair et sombre selon le système.
- **Contrats** : [contrats-modules.md](../../docs/architecture/contrats-modules.md)
  et [iam-auth.md](../../docs/runbooks/iam-auth.md).

## Ce qui est vérifié, et comment

- **À chaque demande de fusion** (job `ios` de la CI, sur macOS) : l'application est construite, puis ses
  tests et ceux de `SaasKit` s'exécutent sur un simulateur ; une version Release est construite
  pour un vrai iPhone, sans signature.
- **`SaasKitTests`** : requête exacte, réponse réelle du serveur, erreurs, hors ligne, onglets et
  écrans de chaque rôle.
- **`SaasEtablissementTests`** : notifications du téléphone, de l'accord à l'écran ouvert, iOS et le
  serveur étant remplacés ; contrastes, zones à toucher de 44 points, plus grand texte sur
  320 points de large, documents effacés, contenu masqué ; ce que font les gestes d'une personne
  (`GestesTests` : corriger un appel validé avec son motif, commenter une note, changer son mot de passe ;
  `DocumentsDuPersonnelTests` : un papier photographié jusqu'au dossier d'un élève, un envoi coupé puis repris).
- **`SaasEtablissementInterfaceTests`** (schéma `Accessibilite`, étape « Accessibilité, écran par écran ») :
  l'application lancée, parcourue en enseignant puis en parent, et l'audit d'accessibilité du système sur
  vingt écrans. Un élément sans nom ou un rôle mal annoncé fait échouer ; le reste est écrit dans le
  journal, avec la raison en tête du fichier. L'argument `-ecole-d-essai` fait répondre l'application
  elle-même (`EcoleDEssai.swift`, en Debug seulement) : la version publiée n'en contient rien.
- **`CapturesTests`** : une image de chaque écran, publiée sept jours par la CI ([voir chaque écran](#voir-chaque-écran)).
  Il échoue si un écran reste vide ou n'obtient pas son contenu ; l'aspect, lui, se juge à l'œil.
- **Pas vérifié** : l'ordre de lecture de VoiceOver, le réseau faible et les notifications demandent un
  appareil réel
  ([parité, § 7](../../docs/planning/parite.md)).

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
├── SaasEtablissementTests/      tests qui demandent UIKit ou le bundle de l'application
└── SaasEtablissementInterfaceTests/  l'application lancée, écran par écran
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

### Voir chaque écran

`CapturesTests` ouvre la vraie application dans une école inventée (`EcoleInventee.swift`) et enregistre une
image par écran : iPhone 16 en clair, en sombre et en très grand texte (accessibilité 3), puis 320 points de
large, le plus étroit des iPhone servis, pour les écrans chargés. S'y ajoutent les états rares : rien à
montrer, réseau coupé, service en panne, hors ligne avec des saisies en attente, conflit.

- **En CI** : artefact `captures-iphone` du job `ios`. S'il contient `non-prises.txt`, la machine était trop
  lente : le test s'arrête après 2 min 20 et nomme les images qui manquent.
- **Sur un Mac** :

```bash
TEST_RUNNER_CAPTURES_DIR=/tmp/captures xcodebuild -project SaasEtablissement.xcodeproj -scheme SaasEtablissement \
  -destination 'platform=iOS Simulator,name=iPhone 16' -only-testing:SaasEtablissementTests/CapturesTests test
```

Les images ne montrent ni la barre d'état, ni le clavier, que le système dessine à part. Les heures de cours
suivent celle de l'essai, pour que « En ce moment » ait un contenu. Un écran nouveau s'ajoute à la liste de
`CapturesTests` ; ses réponses, à l'école inventée.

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
- Un PDF (bulletin, facture, reçu, fiche de paie) s'ouvre par un lien signé de quelques minutes
  (`POST /downloads`), demandé avec la session puis lu sans elle. Le serveur revérifie tout à
  l'ouverture et trace la consultation. Un lien expiré en route est redemandé une seule fois.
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
| Documents du personnel | En ligne seulement, lecture comme ajout : rien n'en est gardé sur l'appareil |
| Photos des élèves | Celles déjà vues, gardées avec les lectures et effacées avec elles |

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
- Un appel porte sur la journée, le matin, l'après-midi ou un cours : deux appels du même élève le même
  jour ne se mêlent pas. Déjà fait autrement (sur le site, pour la journée), il est montré avant d'en ouvrir
  un second ; une feuille seulement ouverte, où personne n'est noté, ne compte pas.
- Le jour et l'heure sont ceux de l'école (`tenant.timezone`) : le cours « en ce moment » en dépend. Restée
  ouverte depuis la veille, l'application repart du jour même.
- Un appel validé ne change plus sans motif, même sans réseau : l'appareil se souvient de ceux qu'il a validés.
  Une présence changée pendant que la validation part attend elle aussi son motif.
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
| Autre rôle | Accueil · Notifications · Classes · Profil |

Un onglet sans permission disparaît. Un compte qui cumule des rôles choisit son espace
dans « Plus » ou « Profil » : une secrétaire dont l'enfant est inscrit a les espaces Parent et Personnel.

D'autres écrans s'ouvrent depuis un onglet ou une notification. `NavigationParRole.ecrans` dit pour qui, sauf
le dernier :

| Écran | Depuis | Pour qui |
|---|---|---|
| Mes fiches de paie | Plus, Profil | Tout membre du personnel, module Paie souscrit |
| Justificatifs d'absence | Présences | Qui détient `attendance.justify` |
| Documents | Plus, Profil, accueil des autres rôles, fiche d'un élève, « Document refusé » | Le personnel, avec `document.read` et le module Documents ; ajouter demande `document.upload`. Jamais un parent ni un élève |
| Chercher un élève | Classes | Direction, avec `student.read` |
| Fiche d'un élève | Classes, recherche | Direction et surveillance, avec `attendance.read` |
| Emplois du temps de l'école | Classes | Direction, avec `timetable.read` |
| Sa semaine de cours | Accueil, « Emploi du temps publié » | Enseignant, avec `timetable.read` |
| Notes à compléter | « Notes à compléter », envoyée par la direction | Enseignant, avec `grade.create` |
| Ce que je reçois | Plus, Profil | Tout compte |

Un salaire, le motif d'une absence et le résultat d'une recherche ne sont jamais écrits sur l'appareil
(`LecteurApi.enLigne`) ; un document du personnel non plus (`ServiceDocuments` ne reçoit aucun stockage). Un
document ouvert est une copie temporaire protégée, effacée quand on referme la visionneuse ou que l'on quitte l'écran.

La photo d'un élève, s'il en a une, remplace ses initiales dans sa fiche, les listes et l'appel (`VignetteEleve`). Sur un
écran étroit ou à grand texte, la ligne d'appel garde la place du nom : la photo se voit en touchant l'élève.

## Documents du personnel

`Ecrans/Documents/` : la liste (UX-DOC-01) et l'ajout (UX-DOC-02).

- **Liste** : recherche, filtre par type et par rattachement, page par page jusqu'à la dernière. Chaque ligne dit à qui
  est le document, sa date, l'état de son analyse et, s'il y a lieu, pourquoi il ne s'ouvre pas ; un cadenas « Réservé »
  signale identité, santé et contrats. Une analyse en cours se suit d'elle-même.
- **Ajout** : une photo prise sur le moment, une image ou un fichier ; l'élève (ou une classe, un membre du personnel,
  l'école entière) ; le type, parmi ceux que le serveur ouvre à ce compte ; un nom proposé ; qui peut le lire.
- **Photo** : l'accord pour l'appareil photo se demande au moment du geste. Refusé, il reste l'image et le fichier.
  L'image est redressée, ramenée à 2 400 points de côté (une capture très longue garde sa largeur) et convertie en JPEG
  (une photo HEIC se lit alors partout), puis
  `FichierADeposer` en retire tout ce qui n'est pas l'image : lieu, date, appareil. Aucun autre fichier ne peut partir.
  Elle ne vit qu'en mémoire : jamais dans Photos, jamais dans un fichier, oubliée dès la réception ou l'abandon.
- **Réseau instable** : la barre montre la part réellement partie (`TransportHttp.deposer`). Un envoi coupé se reprend d'un
  geste, sur le même document : si le fichier était arrivé, il n'est pas renvoyé ; si l'adresse signée a expiré, le
  document en attente est retiré avant d'en ouvrir un autre. Quitter pendant un envoi demande confirmation et retire du
  serveur ce qui y attendait. Le téléphone ne se met pas en veille tant qu'un fichier part : iOS arrêterait l'envoi.
- **Suite** : l'état de l'analyse jusqu'à « Disponible » ou « Refusé », avec la raison donnée par le serveur.

## Notifications sur l'écran du téléphone

L'application s'inscrit auprès d'Apple avec `UserNotifications`, sans aucune dépendance
(`NotificationsPush.swift`). Le serveur envoie ; tant qu'il n'a pas les clés d'Apple, l'application ne
propose rien et ne demande rien ([runbook](../../docs/runbooks/notifications-push.md)).

- **Accord** : jamais demandé au lancement. La personne le donne depuis ses notifications ou « Ce que
  je reçois », après une phrase qui dit à quoi il sert. Refusé, l'application reste entière, et « Ce que
  je reçois » mène aux Réglages.
- **Inscription** : à l'ouverture de chaque session, puis quand Apple renouvelle le jeton (redemandé à
  chaque retour dans l'application). Le jeton n'est ni gardé, ni journalisé, ni affiché.
- **Retrait** : le serveur retire l'appareil avec sa session (déconnexion, changement d'école, accès
  perdu). À la déconnexion, l'application se désinscrit aussi d'Apple et efface les messages affichés :
  le téléphone se tait même sans réseau. Notifications coupées dans les Réglages : l'application le dit
  au serveur (`DELETE /notifications/devices/{id}`).
- **Écran verrouillé** : le titre neutre envoyé par le serveur (« Nouveau bulletin »), rien d'autre.
- **Message touché** : seul son identifiant sert. L'application relit la notification, puis les droits
  du compte, puis ouvre l'écran sur une page neuve. Sans session, elle attend la connexion ; dans une
  autre école, elle propose d'en changer ; droit perdu, elle le dit.
- **Où elle mène** : bulletins, notes, absences, factures, emploi du temps, documents ou dossier de l'enfant ;
  pour le personnel, fiches de paie, justificatifs, semaine de cours, notes à compléter, appareils
  connectés, et ses documents quand l'un d'eux est refusé. Le reste (une annonce, une dépense à approuver) se lit dans la liste.
- **Le bon enfant** : des notes ou un emploi du temps publiés ne nomment que la classe. L'application y
  cherche l'enfant ; au moindre doute, elle montre la liste au lieu d'en ouvrir un.
- **Travail en cours** : le personnel lit la page par-dessus ses onglets, y compris l'absence de son
  propre enfant ; la refermer le ramène à son appel. Un document ouvert se referme, une feuille où l'on
  écrit (motif, commentaire, décision) ne se referme pas, et la page attend la fin d'un document qui part.

| Configuration | `aps-environment` | Serveur d'Apple |
|---|---|---|
| Debug, installée depuis Xcode | `development` | essai (`sandbox`) |
| Release, TestFlight et App Store | `production` | production |

`APS_ENVIRONMENT` (`project.yml`) donne sa valeur au droit et à l'environnement annoncé au serveur. Il
reste à créer le compte Apple Developer : sans signature, un vrai iPhone n'obtient pas de jeton, et rien
n'a donc encore été reçu sur un appareil.

## Limites connues

- Un envoi coupé repart du début du fichier : le stockage ne sait pas reprendre au milieu. L'application fermée par iOS
  pendant l'envoi perd la photo, qu'elle n'écrit nulle part ; le serveur oublie seul ce document jamais arrivé.
- Un document se supprime sur le site.
- Sans réseau, l'appel par cours suit l'emploi du temps déjà lu sur l'appareil : l'enseignant y trouve ses
  cours ; un surveillant, qui n'en a pas, fait celui de la journée ou de la demi-journée.
- Une correction d'appel non enregistrée ne survit pas à la fermeture de l'application : elle attend son motif.
- Un collègue valide l'appel pendant qu'il est ouvert ici : l'application ne le sait pas encore, et le changement
  suivant part avec le motif par défaut du serveur.
- Les évaluations se créent sur le web ; une note publiée s'y corrige, avec un motif.
- Une note hors barème reste à l'écran, signalée, mais n'est pas conservée si l'on quitte
  la grille.
- Publier demande un compte Apple Developer : aucune archive signée n'a été produite.
