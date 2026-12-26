package rdc.saasetablissement.app

import android.app.Activity
import android.app.Application
import android.view.WindowManager.LayoutParams.FLAG_SECURE
import org.junit.Assert.assertEquals
import org.junit.Test
import org.junit.runner.RunWith
import org.robolectric.Robolectric
import org.robolectric.RobolectricTestRunner
import org.robolectric.annotation.Config

/** Un salaire ou un solde ne se voit ni en capture d'écran, ni dans les applications récentes. */
@RunWith(RobolectricTestRunner::class)
@Config(sdk = [34], application = Application::class)
class ProtectionEcranTest {
    private fun protection(developpement: Boolean): Int {
        val fenetre = Robolectric.buildActivity(Activity::class.java).create().get().window
        protegerContenu(fenetre, developpement)
        return fenetre.attributes.flags and FLAG_SECURE
    }

    @Test
    fun `la version publiee interdit l'apercu et la capture`() {
        assertEquals(FLAG_SECURE, protection(developpement = false))
    }

    @Test
    fun `seule la version de developpement les laisse libres, pour la recette`() {
        assertEquals(0, protection(developpement = true))
    }
}
