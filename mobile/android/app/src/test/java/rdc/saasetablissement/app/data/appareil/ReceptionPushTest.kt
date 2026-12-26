package rdc.saasetablissement.app.data.appareil

import android.Manifest.permission.POST_NOTIFICATIONS
import android.app.Notification
import android.app.NotificationManager
import android.content.Intent
import androidx.test.core.app.ApplicationProvider
import java.util.UUID
import kotlinx.coroutines.runBlocking
import org.junit.After
import org.junit.Assert.assertEquals
import org.junit.Assert.assertNull
import org.junit.Assert.assertTrue
import org.junit.Before
import org.junit.Test
import org.junit.runner.RunWith
import org.robolectric.Robolectric
import org.robolectric.RobolectricTestRunner
import org.robolectric.Shadows.shadowOf
import org.robolectric.annotation.Config
import org.robolectric.shadows.ShadowLog
import rdc.saasetablissement.app.outils.ApplicationDeTest

/** Un message tel que Firebase le remet au service, application fermée comprise (US-21-07). */
@RunWith(RobolectricTestRunner::class)
@Config(sdk = [34], application = ApplicationDeTest::class)
class ReceptionPushTest {
    private val application = ApplicationProvider.getApplicationContext<ApplicationDeTest>()
    private val gestionnaire = application.getSystemService(NotificationManager::class.java)

    @Before
    fun preparer() = shadowOf(application).grantPermissions(POST_NOTIFICATIONS)

    @After
    fun fermer() {
        application.deleteDatabase("saas-etablissement.db")
    }

    /** Une session gardée par un lancement précédent ; Android redémarre l'application pour le message. */
    private fun sessionGardee() {
        runBlocking { application.conteneur.session.connecter("jean@ecole.cd", "mot-de-passe-de-test") }
        application.onCreate()
    }

    private fun attendreQue(condition: () -> Boolean) {
        val limite = System.nanoTime() + 10_000_000_000
        while (!condition()) {
            check(System.nanoTime() < limite) { "rien n'est venu" }
            Thread.sleep(20)
        }
    }

    private fun service() = Robolectric.buildService(ReceptionPush::class.java).create().get()

    /** Même forme que l'appel que les services Google adressent à l'application. */
    private fun messageDeGoogle() = Intent("com.google.android.c2dm.intent.RECEIVE")
        .putExtra("from", "1")
        // La bibliothèque écarte un message déjà reçu : chacun a son numéro.
        .putExtra("google.message_id", "0:${UUID.randomUUID()}")
        .putExtra("gcm.n.e", "1")
        .putExtra("gcm.n.title", "Nouveau bulletin")
        .putExtra("gcm.n.android_channel_id", "grades")
        .putExtra("gcm.n.tag", ID)
        .putExtra("gcm.n.visibility", "0")
        .putExtra("notification_id", ID)
        .putExtra("link", "/famille")

    @Test
    fun `l'application affiche elle-meme le message, avec sa version pour l'ecran verrouille`() {
        sessionGardee()
        service().handleIntent(messageDeGoogle())

        val message = gestionnaire.activeNotifications.single()
        assertEquals(ID, message.tag)
        assertEquals("grades", message.notification.channelId)
        assertEquals("Nouveau bulletin", message.notification.extras.getCharSequence(Notification.EXTRA_TITLE).toString())
        assertEquals(
            "Nouveau message de l'établissement",
            message.notification.publicVersion.extras.getCharSequence(Notification.EXTRA_TITLE).toString(),
        )
    }

    @Test
    fun `sans session ouverte, un message en retard ne s'affiche pas`() {
        service().handleIntent(messageDeGoogle())
        assertTrue(gestionnaire.activeNotifications.isEmpty())
    }

    @Test
    fun `les messages affiches suivent la personne, pas l'ecole ouverte`() {
        sessionGardee()
        service().handleIntent(messageDeGoogle())

        runBlocking { application.conteneur.session.changerEtablissement("t2") }
        assertEquals("t2", application.conteneur.session.profil?.etablissement?.id)
        assertEquals("l'autre école reste à portée d'un geste", 1, gestionnaire.activeNotifications.size)

        runBlocking { application.conteneur.session.deconnecter() }
        assertTrue("la personne suivante n'en trouve aucun", gestionnaire.activeNotifications.isEmpty())
    }

    @Test
    fun `se connecter inscrit le telephone, se deconnecter detruit son jeton`() {
        runBlocking { application.conteneur.session.connecter("jean@ecole.cd", "mot-de-passe-de-test") }
        attendreQue { application.inscriptions.size == 1 }
        val oublis = application.push.oublis
        application.conteneur.messageTouche.value = ID

        application.conteneur.deconnecter()
        assertNull("la personne suivante n'hérite pas du message touché", application.conteneur.messageTouche.value)
        attendreQue { application.push.oublis > oublis }
        // La purge en cours se termine avant que la base de ce test ne disparaisse.
        runBlocking { application.conteneur.session.deconnecter() }
    }

    @Test
    fun `un jeton renouvele par Google part a l'ecole, jamais au journal`() {
        sessionGardee()
        // Les deux lancements s'inscrivent d'abord : ils enverraient sinon eux-mêmes le nouveau jeton.
        attendreQue { application.inscriptions.size == 2 }
        application.push.valeur = JETON
        service().onNewToken(JETON)

        assertTrue("${application.inscriptions}", application.inscriptions.any { "\"token\":\"$JETON\"" in it })
        assertTrue(ShadowLog.getLogs().none { JETON in "${it.msg} ${it.throwable}" })
    }

    private companion object {
        const val ID = "0199b2c4-6f10-7a3e-9c51-2f6f0d1b7a01"
        const val JETON = "jeton-secret-de-ce-telephone"
    }
}
