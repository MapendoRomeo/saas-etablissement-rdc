package rdc.saasetablissement.app.ui.connexion

import android.app.Application
import android.content.Intent
import android.graphics.Bitmap
import android.graphics.Canvas
import android.graphics.Color
import androidx.activity.ComponentActivity
import androidx.compose.ui.test.junit4.createAndroidComposeRule
import androidx.compose.ui.test.onNodeWithContentDescription
import androidx.compose.ui.test.onNodeWithText
import androidx.compose.ui.test.performClick
import androidx.compose.ui.test.performScrollTo
import androidx.test.core.app.ApplicationProvider
import java.io.File
import kotlin.math.floor
import org.junit.Assert.assertEquals
import org.junit.Rule
import org.junit.Test
import org.junit.runner.RunWith
import org.robolectric.RobolectricTestRunner
import org.robolectric.Shadows.shadowOf
import org.robolectric.annotation.Config
import org.robolectric.annotation.GraphicsMode
import rdc.saasetablissement.app.domain.CodeQr
import rdc.saasetablissement.app.domain.modele.CleMfa
import rdc.saasetablissement.app.ui.theme.SaasEtablissementTheme

/** Relier son compte à une application d'authentification : d'un toucher, ou par un autre téléphone (UX-AUTH-03). */
@RunWith(RobolectricTestRunner::class)
@GraphicsMode(GraphicsMode.Mode.NATIVE)
@Config(sdk = [34], application = Application::class, qualifiers = "w360dp-h740dp-xhdpi")
class ActivationSecondFacteurTest {
    @get:Rule
    val regle = createAndroidComposeRule<ComponentActivity>()

    private val adresse = "otpauth://totp/SaaS:jean%40ecole.cd?secret=JBSWY3DPEHPK3PXP&issuer=SaaS"

    private fun afficher() = regle.setContent {
        SaasEtablissementTheme {
            EcranActivationMfa(
                EtatConnexion(), EtapeConnexion.ActivationMfa("ticket", CleMfa("JBSWY3DPEHPK3PXP", adresse)),
                onRecharger = {}, onConfirmer = {}, onAnnuler = {},
            )
        }
    }

    @Test
    fun `un toucher ouvre l'application d'authentification avec la cle du compte`() {
        afficher()
        regle.onNodeWithText("Ouvrir l'application d'authentification").performScrollTo().performClick()
        val ouverture = shadowOf(regle.activity).nextStartedActivity
        assertEquals(Intent.ACTION_VIEW, ouverture.action)
        assertEquals(adresse, ouverture.dataString)
    }

    @Test
    fun `sans application installee, l'ecran dit quoi faire`() {
        shadowOf(ApplicationProvider.getApplicationContext<Application>()).checkActivities(true)
        afficher()
        regle.onNodeWithText("Ouvrir l'application d'authentification").performScrollTo().performClick()
        regle.waitForIdle()
        regle.onNodeWithText("Aucune application d'authentification n'est installée", substring = true).assertExists()
    }

    /** Chaque module se relit au centre de sa case, marge blanche comprise : c'est ce que verra l'autre téléphone. */
    private fun assertDessine(code: CodeQr) {
        regle.waitForIdle()
        val cadre = regle.onNodeWithContentDescription("Code QR d'activation").fetchSemanticsNode().boundsInRoot
        val vue = regle.activity.window.decorView
        val image = Bitmap.createBitmap(vue.width, vue.height, Bitmap.Config.ARGB_8888)
        regle.runOnUiThread { vue.draw(Canvas(image)) }
        File("build/captures").apply { mkdirs() }.resolve("second-facteur-code-qr.png").outputStream().use {
            image.compress(Bitmap.CompressFormat.PNG, 100, it)
        }
        assertEquals("le code entier est à l'écran", cadre.width, cadre.height, 1f)
        val module = floor(cadre.width / (code.taille + 8))
        val debut = (cadre.width - module * code.taille) / 2
        for (y in -4 until code.taille + 4) {
            for (x in -4 until code.taille + 4) {
                val dedans = x in 0 until code.taille && y in 0 until code.taille
                val couleur = image.getPixel(
                    (cadre.left + debut + (x + 0.5f) * module).toInt(),
                    (cadre.top + debut + (y + 0.5f) * module).toInt(),
                )
                assertEquals("module $x, $y", if (dedans && code.noir(x, y)) Color.BLACK else Color.WHITE, couleur)
            }
        }
    }

    @Test
    fun `le code QR sert a qui a son application sur un autre telephone`() {
        afficher()
        regle.onNodeWithContentDescription("Code QR d'activation").assertDoesNotExist()
        regle.onNodeWithText("Utiliser un autre téléphone").performScrollTo().performClick()
        regle.waitForIdle()
        regle.onNodeWithContentDescription("Code QR d'activation").performScrollTo()
        assertDessine(CodeQr.de(adresse)!!)
        regle.onNodeWithText("Masquer le code QR").performScrollTo().performClick()
        regle.waitForIdle()
        regle.onNodeWithContentDescription("Code QR d'activation").assertDoesNotExist()
    }
}
