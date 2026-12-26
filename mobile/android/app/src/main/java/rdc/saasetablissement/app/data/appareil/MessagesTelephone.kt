package rdc.saasetablissement.app.data.appareil

import android.Manifest
import android.app.PendingIntent
import android.content.Context
import android.content.Intent
import android.content.SharedPreferences
import android.content.pm.PackageManager
import android.net.Uri
import android.os.Build
import androidx.core.app.NotificationChannelCompat
import androidx.core.app.NotificationCompat
import androidx.core.app.NotificationManagerCompat
import androidx.core.content.ContextCompat
import androidx.core.content.edit
import rdc.saasetablissement.app.MainActivity
import rdc.saasetablissement.app.R

/**
 * Autorisation d'afficher des notifications. Android 13 la fait donner par l'utilisateur ; avant, elle
 * est acquise, sauf s'il l'a coupée dans les réglages du téléphone.
 */
class AutorisationNotifications(private val contexte: Context, private val preferences: SharedPreferences) {
    val accordee: Boolean
        get() = ContextCompat.checkSelfPermission(contexte, Manifest.permission.POST_NOTIFICATIONS) ==
            PackageManager.PERMISSION_GRANTED

    /** La question n'est posée qu'une fois : la réponse se change ensuite dans les réglages. */
    val aDemander: Boolean
        get() = Build.VERSION.SDK_INT >= Build.VERSION_CODES.TIRAMISU && !accordee && !preferences.getBoolean(REPONDUE, false)

    /** Après « Plus tard », seul l'écran des préférences la propose encore. */
    val aProposer: Boolean get() = aDemander && !preferences.getBoolean(REMISE, false)

    fun repondre() = preferences.edit { putBoolean(REPONDUE, true) }

    fun remettre() = preferences.edit { putBoolean(REMISE, true) }

    private companion object {
        const val REPONDUE = "notifications_repondue"
        const val REMISE = "notifications_remise"
    }
}

/**
 * Messages affichés hors de l'application. Le serveur n'envoie qu'un titre figé par type, « Nouveau
 * bulletin » ; un téléphone qui masque le contenu à l'écran verrouillé ne montre même pas ce titre.
 */
class MessagesTelephone(private val contexte: Context) {
    private val gestionnaire = NotificationManagerCompat.from(contexte)

    /** Un canal par catégorie : chacune se règle à part dans les réglages du téléphone. */
    fun preparerCanaux() = gestionnaire.createNotificationChannelsCompat(
        CANAUX.map { (code, libelle) ->
            NotificationChannelCompat.Builder(code, NotificationManagerCompat.IMPORTANCE_DEFAULT)
                .setName(libelle)
                .build()
        },
    )

    fun afficher(donnees: Map<String, String>) {
        val id = donnees[MESSAGE]?.takeIf(IDENTIFIANT::matches) ?: return
        if (ContextCompat.checkSelfPermission(contexte, Manifest.permission.POST_NOTIFICATIONS) !=
            PackageManager.PERMISSION_GRANTED
        ) {
            return
        }
        // Une catégorie ajoutée par un serveur plus récent n'a pas encore son canal.
        val canal = donnees[CATEGORIE]?.takeIf(CANAUX::containsKey) ?: CANAL_GENERAL
        gestionnaire.notify(
            id,
            0,
            message(canal, donnees[TITRE]?.takeIf(String::isNotBlank) ?: SANS_DETAIL)
                .setVisibility(NotificationCompat.VISIBILITY_PRIVATE)
                .setPublicVersion(message(canal, SANS_DETAIL).build())
                .setContentIntent(ouvrir(id))
                .setAutoCancel(true)
                // Un message que le serveur envoie deux fois remplace le premier sans sonner de nouveau.
                .setOnlyAlertOnce(true)
                .build(),
        )
    }

    fun toutRetirer() = gestionnaire.cancelAll()

    private fun message(canal: String, titre: String) = NotificationCompat.Builder(contexte, canal)
        .setSmallIcon(R.drawable.ic_notifications)
        .setColor(ContextCompat.getColor(contexte, R.color.icone_fond))
        .setContentTitle(titre)

    private fun ouvrir(id: String): PendingIntent = PendingIntent.getActivity(
        contexte,
        0,
        Intent(contexte, MainActivity::class.java)
            // Deux appels qui ne diffèrent que par leurs extras n'en feraient qu'un.
            .setData(Uri.fromParts("notification", id, null))
            .putExtra(MESSAGE, id)
            .addFlags(
                Intent.FLAG_ACTIVITY_NEW_TASK or Intent.FLAG_ACTIVITY_CLEAR_TOP or Intent.FLAG_ACTIVITY_SINGLE_TOP,
            ),
        PendingIntent.FLAG_IMMUTABLE or PendingIntent.FLAG_UPDATE_CURRENT,
    )

    companion object {
        /** Clés du message : la première vient du serveur, [ReceptionPush] ajoute les deux autres. */
        const val MESSAGE = "notification_id"
        const val TITRE = "title"
        const val CATEGORIE = "category"

        internal const val SANS_DETAIL = "Nouveau message de l'établissement"
        private const val CANAL_GENERAL = "school"

        /** Catégories du serveur (`module-notification/src/catalogue.rs`), dans son ordre. */
        internal val CANAUX = mapOf(
            "account" to "Compte et sécurité",
            CANAL_GENERAL to "Vie de l'établissement",
            "enrollment" to "Inscriptions",
            "attendance" to "Présences",
            "grades" to "Notes et bulletins",
            "finance" to "Finances",
            "staff" to "Personnel et paie",
            "documents" to "Documents et exports",
            "subscription" to "Abonnement",
        )
    }
}

/** Message que l'utilisateur vient de toucher ; nul pour un lancement ordinaire de l'application. */
fun messageTouche(intent: Intent): String? = intent.getStringExtra(MessagesTelephone.MESSAGE)
    ?.takeIf(IDENTIFIANT::matches)
    // Rouvrir l'application depuis les applications récentes rejoue l'appel d'origine.
    ?.takeIf { intent.flags and Intent.FLAG_ACTIVITY_LAUNCHED_FROM_HISTORY == 0 }

/** L'identifiant entre dans une adresse de l'API : rien d'autre qu'un UUID n'est accepté. */
private val IDENTIFIANT = Regex("[0-9a-fA-F]{8}(-[0-9a-fA-F]{4}){3}-[0-9a-fA-F]{12}")
