// Application Android native — Kotlin / Jetpack Compose / Material 3
// (architecture § 12.2). minSdk 26 (Android 8.0), décision PO Q30.

import java.util.Properties

plugins {
    alias(libs.plugins.android.application)
    alias(libs.plugins.kotlin.compose)
    alias(libs.plugins.kotlin.serialization)
    alias(libs.plugins.ksp)
}

// Réglages propres au poste ou à la CI : propriété Gradle (-P), variable
// d'environnement ou local.properties (ignoré par Git), dans cet ordre.
val proprietesLocales = Properties().apply {
    val fichier = rootProject.file("local.properties")
    if (fichier.exists()) fichier.inputStream().use(::load)
}

fun reglage(cle: String, variable: String): String? =
    (providers.gradleProperty(cle).orNull
        ?: providers.environmentVariable(variable).orNull
        ?: proprietesLocales.getProperty(cle))
        ?.trim()
        ?.takeIf(String::isNotEmpty)

// 10.0.2.2 désigne la machine hôte depuis l'émulateur Android.
val urlApiDebug = reglage("saas.api.url.debug", "SAAS_API_URL_DEBUG") ?: "http://10.0.2.2:8081"
val urlApiRelease = reglage("saas.api.url.release", "SAAS_API_URL_RELEASE")

val fichierCleSignature = reglage("saas.signature.fichier", "SAAS_SIGNATURE_FICHIER")

// Identifiants publics du projet Firebase. Tous vides : l'application est construite sans
// notifications sur l'écran du téléphone, et le dit.
val firebase = mapOf(
    "FIREBASE_PROJET" to reglage("saas.firebase.projet", "SAAS_FIREBASE_PROJET"),
    "FIREBASE_APPLICATION" to reglage("saas.firebase.application", "SAAS_FIREBASE_APPLICATION"),
    "FIREBASE_CLE_API" to reglage("saas.firebase.cleApi", "SAAS_FIREBASE_CLE_API"),
    "FIREBASE_EXPEDITEUR" to reglage("saas.firebase.expediteur", "SAAS_FIREBASE_EXPEDITEUR"),
)
val firebaseManquants = firebase.filterValues { it == null }.keys
if (firebaseManquants.isNotEmpty() && firebaseManquants.size < firebase.size) {
    throw GradleException("Réglages Firebase incomplets : il manque ${firebaseManquants.joinToString { "SAAS_$it" }}.")
}

android {
    namespace = "rdc.saasetablissement.app"
    compileSdk = 37
    // API 37.1 requise par Compose (BOM 2026.12.00 / Compose 1.13).
    compileSdkMinor = 1

    defaultConfig {
        applicationId = "rdc.saasetablissement.app"
        minSdk = 26
        targetSdk = 37
        versionCode = 2
        versionName = "0.2.0"
        firebase.forEach { (nom, valeur) -> buildConfigField("String", nom, "\"${valeur.orEmpty()}\"") }
    }

    androidResources {
        // L'interface est entièrement en français : les traductions embarquées
        // par les bibliothèques sont écartées de l'APK.
        localeFilters += "fr"
    }

    signingConfigs {
        if (fichierCleSignature != null) {
            create("production") {
                storeFile = file(fichierCleSignature)
                storePassword = reglage("saas.signature.motDePasse", "SAAS_SIGNATURE_MOT_DE_PASSE")
                keyAlias = reglage("saas.signature.alias", "SAAS_SIGNATURE_ALIAS")
                keyPassword = reglage("saas.signature.motDePasseCle", "SAAS_SIGNATURE_MOT_DE_PASSE_CLE")
            }
        }
    }

    buildTypes {
        debug {
            applicationIdSuffix = ".debug"
            buildConfigField("String", "URL_API", "\"$urlApiDebug\"")
        }
        release {
            isMinifyEnabled = true
            isShrinkResources = true
            proguardFiles(
                getDefaultProguardFile("proguard-android-optimize.txt"),
                "proguard-rules.pro",
            )
            buildConfigField("String", "URL_API", "\"${urlApiRelease.orEmpty()}\"")
            signingConfig = signingConfigs.findByName("production")
        }
    }

    compileOptions {
        sourceCompatibility = JavaVersion.VERSION_17
        targetCompatibility = JavaVersion.VERSION_17
    }

    buildFeatures {
        compose = true
        buildConfig = true
    }

    testOptions {
        unitTests.isIncludeAndroidResources = true
    }
}

ksp {
    arg("room.schemaLocation", "$projectDir/schemas")
}

// Une version de production sans URL d'API (ou en clair) serait inutilisable :
// l'erreur est signalée au build plutôt que découverte chez l'utilisateur.
val verifierUrlApiRelease = tasks.register("verifierUrlApiRelease") {
    group = "verification"
    description = "Vérifie que l'URL HTTPS de l'API est fournie pour la variante release."
    val url = urlApiRelease
    doLast {
        if (url == null || !url.startsWith("https://")) {
            throw GradleException(
                "URL d'API de production absente ou non chiffrée. Fournissez " +
                    "-Psaas.api.url.release=https://… (ou SAAS_API_URL_RELEASE).",
            )
        }
    }
}
tasks.matching { it.name == "preReleaseBuild" }.configureEach {
    dependsOn(verifierUrlApiRelease)
}

dependencies {
    implementation(libs.androidx.core.ktx)
    implementation(libs.androidx.lifecycle.runtime.compose)
    implementation(libs.androidx.lifecycle.viewmodel.compose)
    implementation(libs.androidx.activity.compose)
    implementation(libs.androidx.navigation.compose)
    implementation(platform(libs.androidx.compose.bom))
    implementation(libs.androidx.compose.ui)
    implementation(libs.androidx.compose.ui.graphics)
    implementation(libs.androidx.compose.ui.tooling.preview)
    implementation(libs.androidx.compose.material3)
    implementation(libs.androidx.room.runtime)
    implementation(libs.androidx.work.runtime)
    implementation(libs.androidx.biometric)
    implementation(libs.firebase.messaging)
    implementation(libs.kotlinx.serialization.json)
    implementation(libs.kotlinx.coroutines.android)
    implementation(libs.ktor.client.core)
    implementation(libs.ktor.client.okhttp)
    ksp(libs.androidx.room.compiler)
    debugImplementation(libs.androidx.compose.ui.tooling)
    debugImplementation(libs.androidx.compose.ui.test.manifest)
    testImplementation(libs.junit)
    testImplementation(libs.kotlinx.coroutines.test)
    testImplementation(libs.ktor.client.mock)
    testImplementation(libs.robolectric)
    testImplementation(platform(libs.androidx.compose.bom))
    testImplementation(libs.androidx.compose.ui.test.junit4)
    testImplementation(libs.androidx.test.core)
}
