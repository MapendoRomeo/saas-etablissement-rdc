package rdc.saasetablissement.app.data.appareil

import android.content.Context
import com.google.firebase.FirebaseApp
import com.google.firebase.FirebaseOptions
import com.google.firebase.messaging.FirebaseMessaging
import kotlinx.coroutines.CancellationException
import kotlinx.coroutines.tasks.await
import rdc.saasetablissement.app.BuildConfig

/**
 * Jeton qui désigne cet appareil auprès de Google : qui le détient, avec la clé de l'école, peut lui
 * écrire. Il ne va qu'à l'API, jamais au journal ni dans un message d'erreur.
 */
interface ServicePush {
    /** Faux dans une version construite sans projet Firebase : rien n'est alors demandé ni promis. */
    val disponible: Boolean

    /** Nul si Google est injoignable, ou absent de cet appareil. */
    suspend fun jeton(): String?

    /** Détruit le jeton : Google ne remet plus rien à cet appareil. Sans jeton, sans effet. */
    suspend fun oublier()
}

object PushAbsent : ServicePush {
    override val disponible = false
    override suspend fun jeton(): String? = null
    override suspend fun oublier() = Unit
}

/** Identifiants publics d'un projet Firebase, donnés à la construction (mobile/android/README.md). */
class ReglagesFirebase(val projet: String, val application: String, val cleApi: String, val expediteur: String) {
    val complets: Boolean get() = listOf(projet, application, cleApi, expediteur).all(String::isNotBlank)
}

/** Sans réglages, Firebase n'est même pas initialisé. */
fun servicePush(
    contexte: Context,
    reglages: ReglagesFirebase = ReglagesFirebase(
        projet = BuildConfig.FIREBASE_PROJET,
        application = BuildConfig.FIREBASE_APPLICATION,
        cleApi = BuildConfig.FIREBASE_CLE_API,
        expediteur = BuildConfig.FIREBASE_EXPEDITEUR,
    ),
): ServicePush = if (reglages.complets) PushFirebase(contexte, reglages) else PushAbsent

/**
 * Google remplace peu à peu ces jetons par un identifiant d'installation. Les deux marchent ; le serveur
 * écrit à un jeton (`message.token`) : changer ici demande de changer aussi son envoi.
 */
@Suppress("DEPRECATION")
private class PushFirebase(contexte: Context, reglages: ReglagesFirebase) : ServicePush {
    init {
        FirebaseApp.initializeApp(
            contexte,
            FirebaseOptions.Builder()
                .setProjectId(reglages.projet)
                .setApplicationId(reglages.application)
                .setApiKey(reglages.cleApi)
                .setGcmSenderId(reglages.expediteur)
                .build(),
        )
    }

    override val disponible = true

    override suspend fun jeton(): String? = essayer { FirebaseMessaging.getInstance().token.await() }

    override suspend fun oublier() {
        essayer { FirebaseMessaging.getInstance().deleteToken().await() }
    }

    /** Sans réseau ou sans services Google, l'application continue ; [InscriptionTelephone] recommencera. */
    private suspend fun <T> essayer(appel: suspend () -> T): T? = try {
        appel()
    } catch (erreur: CancellationException) {
        throw erreur
    } catch (_: Exception) {
        null
    }
}
