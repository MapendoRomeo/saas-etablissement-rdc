package rdc.saasetablissement.app.data.synchro

import android.Manifest
import android.app.NotificationChannel
import android.app.NotificationManager
import android.app.PendingIntent
import android.content.Context
import android.content.Intent
import android.content.pm.PackageManager
import android.os.Build
import androidx.core.app.NotificationCompat
import androidx.core.app.NotificationManagerCompat
import androidx.core.content.ContextCompat
import androidx.work.BackoffPolicy
import androidx.work.Constraints
import androidx.work.CoroutineWorker
import androidx.work.ExistingWorkPolicy
import androidx.work.NetworkType
import androidx.work.OneTimeWorkRequestBuilder
import androidx.work.WorkManager
import androidx.work.WorkerParameters
import java.util.concurrent.TimeUnit
import rdc.saasetablissement.app.MainActivity
import rdc.saasetablissement.app.R
import rdc.saasetablissement.app.SaasApplication

/** Programme l'envoi dès qu'un réseau est disponible, application fermée comprise. */
class PlanificateurSynchro(private val contexte: Context) {
    fun planifier() {
        val travail = OneTimeWorkRequestBuilder<TravailSynchro>()
            .setConstraints(
                Constraints.Builder().setRequiredNetworkType(NetworkType.CONNECTED).build(),
            )
            // L'application au premier plan envoie d'abord elle-même.
            .setInitialDelay(20, TimeUnit.SECONDS)
            .setBackoffCriteria(BackoffPolicy.EXPONENTIAL, 30, TimeUnit.SECONDS)
            .build()
        WorkManager.getInstance(contexte)
            .enqueueUniqueWork(NOM, ExistingWorkPolicy.REPLACE, travail)
    }

    private companion object {
        const val NOM = "envoi-saisies"
    }
}

class TravailSynchro(
    contexte: Context,
    parametres: WorkerParameters,
) : CoroutineWorker(contexte, parametres) {

    override suspend fun doWork(): Result {
        val conteneur = (applicationContext as SaasApplication).conteneur
        conteneur.session.demarrer()
        val avant = conteneur.saisiesATraiter()
        val bilan = conteneur.synchro.synchroniser()
        val apres = conteneur.saisiesATraiter()
        if (apres > avant && !conteneur.auPremierPlan) signaler()
        return if (bilan == Bilan.AReprendre) Result.retry() else Result.success()
    }

    /** Aucun nom ni note : le détail se lit dans l'application, après déverrouillage. */
    private fun signaler() {
        if (Build.VERSION.SDK_INT >= Build.VERSION_CODES.TIRAMISU &&
            ContextCompat.checkSelfPermission(
                applicationContext,
                Manifest.permission.POST_NOTIFICATIONS,
            ) != PackageManager.PERMISSION_GRANTED
        ) {
            return
        }
        val gestionnaire = NotificationManagerCompat.from(applicationContext)
        gestionnaire.createNotificationChannel(
            NotificationChannel(
                CANAL,
                applicationContext.getString(R.string.canal_synchro),
                NotificationManager.IMPORTANCE_DEFAULT,
            ).apply { description = applicationContext.getString(R.string.canal_synchro_description) },
        )
        gestionnaire.notify(
            NOTIFICATION,
            NotificationCompat.Builder(applicationContext, CANAL)
                .setSmallIcon(R.drawable.ic_synchro)
                .setContentTitle("Une saisie demande votre attention")
                .setContentText("Ouvrez l'application pour la vérifier.")
                .setVisibility(NotificationCompat.VISIBILITY_PRIVATE)
                .setAutoCancel(true)
                .setContentIntent(
                    PendingIntent.getActivity(
                        applicationContext,
                        0,
                        Intent(applicationContext, MainActivity::class.java),
                        PendingIntent.FLAG_IMMUTABLE,
                    ),
                )
                .build(),
        )
    }

    private companion object {
        const val CANAL = "envoi-saisies"
        const val NOTIFICATION = 1
    }
}
