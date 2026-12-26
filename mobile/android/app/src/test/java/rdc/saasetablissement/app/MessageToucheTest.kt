package rdc.saasetablissement.app

import android.Manifest.permission.POST_NOTIFICATIONS
import android.content.Intent
import android.os.Bundle
import androidx.test.core.app.ApplicationProvider
import kotlinx.coroutines.runBlocking
import org.junit.After
import org.junit.Assert.assertEquals
import org.junit.Assert.assertNull
import org.junit.Assert.assertTrue
import org.junit.Test
import org.junit.runner.RunWith
import org.robolectric.Robolectric
import org.robolectric.RobolectricTestRunner
import org.robolectric.Shadows.shadowOf
import org.robolectric.annotation.Config
import rdc.saasetablissement.app.data.appareil.MessagesTelephone
import rdc.saasetablissement.app.outils.ApplicationDeTest

/** Le message touché passe de l'écran du téléphone à l'application, fermée ou déjà ouverte (US-21-07). */
@RunWith(RobolectricTestRunner::class)
@Config(sdk = [34], application = ApplicationDeTest::class)
class MessageToucheTest {
    private val application = ApplicationProvider.getApplicationContext<ApplicationDeTest>()
    private val touche get() = application.conteneur.messageTouche

    private fun appel(id: String) = Intent(application, MainActivity::class.java).putExtra(MessagesTelephone.MESSAGE, id)

    @After
    fun fermer() {
        application.deleteDatabase("saas-etablissement.db")
    }

    @Test
    fun `un message lance l'application, ou la rejoint si elle est ouverte`() {
        val activite = Robolectric.buildActivity(MainActivity::class.java, appel(PREMIER)).create()
        assertEquals(PREMIER, touche.value)
        activite.newIntent(appel(SECOND))
        assertEquals(SECOND, touche.value)
    }

    @Test
    fun `une rotation ne rouvre pas un message deja ouvert`() {
        Robolectric.buildActivity(MainActivity::class.java, appel(PREMIER)).create(Bundle())
        assertNull(touche.value)
    }

    @Test
    fun `un message en attente survit a l'arret de l'application`() {
        val garde = Bundle()
        Robolectric.buildActivity(MainActivity::class.java, appel(PREMIER)).create().start().stop().saveInstanceState(garde)
        // Un nouveau processus : la mémoire est perdue, pas ce qu'Android a gardé de l'écran.
        application.onCreate()
        assertNull(touche.value)

        Robolectric.buildActivity(MainActivity::class.java, appel(PREMIER)).create(garde)
        assertEquals(PREMIER, touche.value)
    }

    @Test
    fun `l'accord donne dans les reglages inscrit le telephone au retour`() {
        runBlocking { application.conteneur.session.connecter("jean@ecole.cd", "mot-de-passe-de-test") }
        val activite = Robolectric.buildActivity(MainActivity::class.java).create().start().resume().pause()
        assertTrue(application.inscriptions.isEmpty())

        shadowOf(application).grantPermissions(POST_NOTIFICATIONS)
        activite.resume()
        val limite = System.nanoTime() + 10_000_000_000
        while (application.inscriptions.isEmpty() && System.nanoTime() < limite) Thread.sleep(20)
        assertEquals(1, application.inscriptions.size)
    }

    private companion object {
        const val PREMIER = "0199b2c4-6f10-7a3e-9c51-2f6f0d1b7a01"
        const val SECOND = "0199b2c4-6f10-7a3e-9c51-2f6f0d1b7a02"
    }
}
