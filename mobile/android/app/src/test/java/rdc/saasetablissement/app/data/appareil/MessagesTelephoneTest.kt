package rdc.saasetablissement.app.data.appareil

import android.Manifest.permission.POST_NOTIFICATIONS
import android.app.Application
import android.app.Notification
import android.app.NotificationManager
import android.content.Context
import android.content.Intent
import android.os.Build
import androidx.test.core.app.ApplicationProvider
import com.google.firebase.FirebaseApp
import java.io.File
import org.junit.Assert.assertEquals
import org.junit.Assert.assertFalse
import org.junit.Assert.assertNull
import org.junit.Assert.assertSame
import org.junit.Assert.assertTrue
import org.junit.Assume.assumeTrue
import org.junit.Before
import org.junit.Test
import org.junit.runner.RunWith
import org.robolectric.RobolectricTestRunner
import org.robolectric.Shadows.shadowOf
import org.robolectric.annotation.Config
import org.robolectric.util.ReflectionHelpers
import rdc.saasetablissement.app.MainActivity

/** Ce que le téléphone affiche hors de l'application, et ce qu'il n'affiche jamais (US-21-07). */
@RunWith(RobolectricTestRunner::class)
@Config(sdk = [34], application = Application::class)
class MessagesTelephoneTest {
    private val contexte = ApplicationProvider.getApplicationContext<Application>()
    private val gestionnaire = contexte.getSystemService(NotificationManager::class.java)
    private val messages = MessagesTelephone(contexte)

    @Before
    fun preparer() {
        shadowOf(contexte).grantPermissions(POST_NOTIFICATIONS)
        messages.preparerCanaux()
    }

    private fun recevoir(id: String = ID, titre: String = "Nouveau bulletin", categorie: String = "grades") =
        messages.afficher(mapOf("notification_id" to id, "title" to titre, "category" to categorie, "link" to "/famille"))

    private fun affichees() = gestionnaire.activeNotifications.toList()

    private val Notification.titre get() = extras.getCharSequence(Notification.EXTRA_TITLE)?.toString()

    @Test
    fun `l'ecran verrouille ne montre qu'une version sans detail`() {
        recevoir()

        val message = affichees().single().notification
        assertEquals("grades", message.channelId)
        assertEquals("Nouveau bulletin", message.titre)
        assertNull("rien d'autre que le titre", message.extras.getCharSequence(Notification.EXTRA_TEXT))
        assertEquals(Notification.VISIBILITY_PRIVATE, message.visibility)
        assertEquals("Nouveau message de l'établissement", message.publicVersion.titre)
        assertNull(message.publicVersion.extras.getCharSequence(Notification.EXTRA_TEXT))
    }

    @Test
    fun `chaque categorie du serveur a son canal`() {
        assertEquals(MessagesTelephone.CANAUX, gestionnaire.notificationChannels.associate { it.id to it.name.toString() })
        val catalogue = File("../../../backend/crates/module-notification/src/catalogue.rs")
        assumeTrue("copie sans le serveur", catalogue.exists())
        val categories = Regex("""\("([a-z_]+)", "([^"]+)"\)""")
            .findAll(catalogue.readText().substringAfter("pub const CATEGORIES").substringBefore("];"))
            .associate { it.groupValues[1] to it.groupValues[2] }
        assertEquals(categories, MessagesTelephone.CANAUX)
    }

    @Test
    fun `un message d'une categorie inconnue s'affiche quand meme, un message illisible jamais`() {
        recevoir(titre = " ", categorie = "voyages")
        val message = affichees().single().notification
        assertEquals("school", message.channelId)
        assertEquals("Nouveau message de l'établissement", message.titre)

        gestionnaire.cancelAll()
        recevoir(id = "../../auth/sessions")
        messages.afficher(mapOf("title" to "Nouveau bulletin"))
        assertTrue(affichees().isEmpty())
    }

    @Test
    fun `sans autorisation, rien ne s'affiche`() {
        shadowOf(contexte).denyPermissions(POST_NOTIFICATIONS)
        recevoir()
        assertTrue(affichees().isEmpty())
    }

    @Test
    fun `un message envoye deux fois n'en montre qu'un, et la deconnexion les retire tous`() {
        repeat(2) { recevoir() }
        recevoir(id = AUTRE, titre = "Absence signalée", categorie = "attendance")
        assertEquals(setOf(ID, AUTRE), affichees().map { it.tag }.toSet())
        assertEquals(2, affichees().size)
        messages.toutRetirer()
        assertTrue(affichees().isEmpty())
    }

    @Test
    fun `toucher un message rend le sien, et une seule fois`() {
        recevoir()
        recevoir(id = AUTRE)
        val appels = affichees().associate { it.tag to shadowOf(it.notification.contentIntent).savedIntent }
        assertEquals(mapOf(ID to ID, AUTRE to AUTRE), appels.mapValues { (_, appel) -> messageTouche(appel) })
        assertTrue(appels.values.all { it.component?.className == MainActivity::class.java.name })

        val rejoue = Intent(appels.getValue(ID)).addFlags(Intent.FLAG_ACTIVITY_LAUNCHED_FROM_HISTORY)
        assertNull("rouvrir l'application depuis les récentes ne rouvre pas le message", messageTouche(rejoue))
        assertNull(messageTouche(Intent(Intent.ACTION_MAIN)))
        assertNull(messageTouche(Intent().putExtra("notification_id", "../me")))
    }

    @Test
    fun `la question d'Android se pose une fois, et « Plus tard » la laisse dans les preferences`() {
        val preferences = contexte.getSharedPreferences("preferences", Context.MODE_PRIVATE)
        val autorisation = AutorisationNotifications(contexte, preferences)
        assertTrue(autorisation.accordee)
        assertFalse(autorisation.aDemander || autorisation.aProposer)

        shadowOf(contexte).denyPermissions(POST_NOTIFICATIONS)
        assertTrue(autorisation.aDemander && autorisation.aProposer)
        autorisation.remettre()
        assertTrue(autorisation.aDemander)
        assertFalse(autorisation.aProposer)
        autorisation.repondre()
        assertFalse(autorisation.aDemander)
    }

    @Test
    fun `avant Android 13, seuls les reglages du telephone les coupent`() {
        val autorisation = AutorisationNotifications(contexte, contexte.getSharedPreferences("preferences", Context.MODE_PRIVATE))
        shadowOf(contexte).denyPermissions(POST_NOTIFICATIONS)
        val version = Build.VERSION.SDK_INT
        ReflectionHelpers.setStaticField(Build.VERSION::class.java, "SDK_INT", Build.VERSION_CODES.S_V2)
        try {
            assertTrue(autorisation.accordee)
            shadowOf(gestionnaire).setNotificationsEnabled(false)
            assertFalse(autorisation.accordee)
            assertFalse("aucune question n'existe", autorisation.aDemander)
        } finally {
            ReflectionHelpers.setStaticField(Build.VERSION::class.java, "SDK_INT", version)
        }
    }

    @Test
    fun `sans reglages, Firebase n'est meme pas initialise`() {
        assertSame(PushAbsent, servicePush(contexte, ReglagesFirebase("", "", "", "")))
        assertSame("un réglage manque", PushAbsent, servicePush(contexte, ReglagesFirebase("ecole-essai", "1:1:android:1", "", "1")))
        assertTrue(FirebaseApp.getApps(contexte).isEmpty())
    }

    @Test
    fun `avec ses reglages, Firebase s'initialise sans fichier google-services`() {
        val service = servicePush(contexte, ReglagesFirebase("ecole-essai", "1:1:android:1", "cle-d-essai", "1"))
        try {
            assertTrue(service.disponible)
            assertEquals("ecole-essai", FirebaseApp.getInstance().options.projectId)
        } finally {
            FirebaseApp.getInstance().delete()
        }
    }

    private companion object {
        const val ID = "0199b2c4-6f10-7a3e-9c51-2f6f0d1b7a01"
        const val AUTRE = "0199b2c4-6f10-7a3e-9c51-2f6f0d1b7a02"
    }
}
