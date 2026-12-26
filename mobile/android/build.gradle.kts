// Build racine du projet Android (application native Kotlin / Jetpack Compose).
// Les versions des plugins et des dépendances sont centralisées dans
// gradle/libs.versions.toml.

plugins {
    alias(libs.plugins.android.application) apply false
    alias(libs.plugins.kotlin.compose) apply false
    alias(libs.plugins.kotlin.serialization) apply false
    alias(libs.plugins.ksp) apply false
}
