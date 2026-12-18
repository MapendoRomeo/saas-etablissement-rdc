# Application iOS — SwiftUI

Squelette de l'application native iOS (sprint S1 — EN-01-01).

- **Stack** : Swift, SwiftUI, Swift Concurrency, SwiftData (architecture § 12.3).
- **Cible** : iOS 16 minimum — décision PO Q30.
- **Bundle identifier** : `rdc.saasetablissement.app`.
- **Identité visuelle** : tokens du design system (`docs/ux/ux-design.md` § 9),
  pas de mode sombre au MVP.

## Prérequis

La compilation iOS exige **macOS avec Xcode** (16 ou plus récent) ; elle n'est
pas possible sous Windows ni Linux. Le projet Xcode n'est pas commité : il est
généré depuis `project.yml` avec [XcodeGen](https://github.com/yonaskolb/XcodeGen).

```bash
brew install xcodegen       # macOS uniquement
cd mobile/ios
xcodegen generate           # produit SaasEtablissement.xcodeproj
open SaasEtablissement.xcodeproj
```

## Commandes utiles (macOS)

```bash
xcodebuild -project SaasEtablissement.xcodeproj \
  -scheme SaasEtablissement \
  -destination 'platform=iOS Simulator,name=iPhone 16' \
  build test
```

## État au sprint S1

- Écran d'accueil SwiftUI minimal en français (placeholder, comme le web et Android).
- Test unitaire de base sur les tokens de couleur.
- Aucune dépendance réseau/offline (SwiftData, Keychain, BackgroundTasks, APNs)
  tant que les stories mobiles ne l'exigent pas (US-22-*).
- **Non compilé sur la machine de développement Windows** (voir runbook).
