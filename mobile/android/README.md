# Application Android — Kotlin / Jetpack Compose

Squelette de l'application native Android (sprint S1 — EN-01-01).

- **Stack** : Kotlin, Jetpack Compose, Material 3, Coroutines/Flow (architecture § 12.2).
- **minSdk** : 26 (Android 8.0) — décision PO Q30 ; `targetSdk` : 37 ;
  `compileSdk` : 37.1 (API 37.1 requise par Compose BOM 2026.12.00 / Compose 1.13).
- **Package** : `rdc.saasetablissement.app`.
- **Identité visuelle** : tokens du design system (`docs/ux/ux-design.md` § 9),
  pas de mode sombre au MVP.

## Prérequis

| Outil | Version | Remarque |
|---|---|---|
| JDK | 17 minimum — **21** vérifié | `JAVA_HOME` défini |
| Android SDK | Plateforme `platforms;android-37.1`, `build-tools;36.0.0`, `platform-tools` | via Android Studio ou `sdkmanager` |
| Gradle | **9.9.4** (wrapper fourni : `gradlew` / `gradlew.bat`) | AGP 9.5.3 exige Gradle ≥ 9.6 |

Variables d'environnement attendues : `ANDROID_HOME` (ou `ANDROID_SDK_ROOT`) et
`JAVA_HOME`. Le fichier `local.properties` (`sdk.dir=...`) n'est jamais commité.

Installation des composants SDK en ligne de commande :

```bash
sdkmanager --licenses
sdkmanager "platform-tools" "platforms;android-37.1" "build-tools;36.0.0"
```

## Commandes utiles

Depuis `mobile/android` :

```bash
./gradlew :app:assembleDebug        # APK de debug → app/build/outputs/apk/debug/app-debug.apk
./gradlew :app:testDebugUnitTest    # tests unitaires JVM
./gradlew :app:lintDebug            # analyse lint Android (rapport dans app/build/reports/)
```

Sous Windows (Git Bash), si le chemin du SDK contient un espace, `ANDROID_HOME`
peut être passé entre guillemets ou via `local.properties` :

```properties
# mobile/android/local.properties (non commité)
sdk.dir=C\:\\Users\\<utilisateur>\\android-sdk
```

## État au sprint S1

- Écran d'accueil Compose minimal en français (placeholder, comme le web).
- Thème Material 3 initialisé avec les tokens de couleur du design system
  (`ui/theme/Theme.kt`).
- Wrapper Gradle 9.9.4 commité ; build, lint et tests unitaires vérifiés sur
  Windows 11 (JDK Temurin 21, Android SDK 37.1). Test unitaire de base des
  tokens du thème : `app/src/test/java/rdc/saasetablissement/app/ui/theme/ThemeTokensTest.kt`
  (`EN-01-02`).
- Aucune dépendance réseau/offline (Ktor, Room, WorkManager, FCM) tant que les
  stories mobiles ne l'exigent pas (elles seront ajoutées avec `US-22-*`, vagues V4/V5).
- Aucun test instrumenté à ce stade (nécessite un émulateur ou un appareil).
