package rdc.saasetablissement.app.data.appareil

import android.content.Intent
import com.google.firebase.messaging.FirebaseMessagingService
import com.google.firebase.messaging.RemoteMessage
import kotlinx.coroutines.runBlocking
import rdc.saasetablissement.app.SaasApplication

/** Messages et jetons que Firebase remet, application ouverte ou non. */
class ReceptionPush : FirebaseMessagingService() {
    private val conteneur get() = (application as SaasApplication).conteneur

    /**
     * Application en arrière-plan, la bibliothèque affiche elle-même un message qui porte un titre :
     * sans version pour l'écran verrouillé, et même si plus aucune session n'est ouverte. Sans ses
     * marques, il arrive toujours à [onMessageReceived]. Si une version à venir les renommait, elle
     * l'afficherait encore avec le titre neutre et la visibilité privée que le serveur a fixés.
     */
    override fun handleIntent(intent: Intent) {
        intent.extras?.let { RemoteMessage(it).notification }?.let { recu ->
            intent.putExtra(MessagesTelephone.TITRE, recu.title)
            intent.putExtra(MessagesTelephone.CATEGORIE, recu.channelId)
            MARQUES.forEach(intent::removeExtra)
        }
        super.handleIntent(intent)
    }

    override fun onMessageReceived(message: RemoteMessage) = runBlocking {
        // Android a pu démarrer l'application pour ce seul message : la session se relit d'abord.
        conteneur.session.demarrer()
        if (conteneur.session.profil == null) return@runBlocking
        conteneur.messages.afficher(message.data)
        conteneur.notificationsChangees.tryEmit(Unit)
        Unit
    }

    @Suppress("OVERRIDE_DEPRECATION")
    override fun onNewToken(token: String) = runBlocking {
        conteneur.session.demarrer()
        conteneur.telephone.accorder()
    }

    private companion object {
        val MARQUES = listOf("gcm.n.e", "gcm.notification.e")
    }
}
