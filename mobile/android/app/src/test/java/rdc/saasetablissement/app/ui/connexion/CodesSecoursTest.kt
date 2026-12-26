package rdc.saasetablissement.app.ui.connexion

import android.app.Activity
import android.app.Application
import android.content.Intent
import android.net.Uri
import androidx.activity.ComponentActivity
import androidx.compose.ui.test.junit4.createAndroidComposeRule
import androidx.compose.ui.test.onNodeWithText
import androidx.compose.ui.test.performClick
import androidx.compose.ui.test.performScrollTo
import java.io.ByteArrayOutputStream
import org.junit.Assert.assertEquals
import org.junit.Assert.assertTrue
import org.junit.Rule
import org.junit.Test
import org.junit.runner.RunWith
import org.robolectric.RobolectricTestRunner
import org.robolectric.Shadows.shadowOf
import org.robolectric.annotation.Config
import org.robolectric.annotation.GraphicsMode
import rdc.saasetablissement.app.ui.theme.SaasEtablissementTheme

/** Les codes de secours ne s'affichent qu'une fois : ils se gardent d'un toucher (UX-AUTH-03). */
@RunWith(RobolectricTestRunner::class)
@GraphicsMode(GraphicsMode.Mode.NATIVE)
@Config(sdk = [34], application = Application::class, qualifiers = "w360dp-h740dp-xhdpi")
class CodesSecoursTest {
    @get:Rule
    val regle = createAndroidComposeRule<ComponentActivity>()

    private val codes = listOf("ABCDE-FGHIJ", "KLMNO-PQRST")

    private fun afficher() = regle.setContent {
        SaasEtablissementTheme { EcranCodesSecours(EtatConnexion(), codes) { } }
    }

    @Test
    fun `les codes s'enregistrent dans un fichier que la personne choisit`() {
        afficher()
        regle.onNodeWithText("Enregistrer dans un fichier").performScrollTo().performClick()
        val activite = shadowOf(regle.activity)
        val demande = activite.nextStartedActivityForResult
        assertEquals(Intent.ACTION_CREATE_DOCUMENT, demande.intent.action)
        assertEquals("codes-de-secours.txt", demande.intent.getStringExtra(Intent.EXTRA_TITLE))

        val adresse = Uri.parse("content://fichiers/codes")
        val sortie = ByteArrayOutputStream()
        shadowOf(regle.activity.contentResolver).registerOutputStream(adresse, sortie)
        activite.receiveResult(demande.intent, Activity.RESULT_OK, Intent().setData(adresse))
        regle.waitForIdle()

        assertEquals(texteCodesSecours(codes), sortie.toString("UTF-8"))
        assertTrue(codes.all { it in sortie.toString("UTF-8") })
        regle.onNodeWithText("Vos codes sont enregistrés dans le fichier choisi.").assertExists()
    }

    @Test
    fun `renoncer au fichier n'annonce rien`() {
        afficher()
        regle.onNodeWithText("Enregistrer dans un fichier").performScrollTo().performClick()
        val activite = shadowOf(regle.activity)
        activite.receiveResult(activite.nextStartedActivityForResult.intent, Activity.RESULT_CANCELED, null)
        regle.waitForIdle()
        regle.onNodeWithText("Vos codes sont enregistrés dans le fichier choisi.").assertDoesNotExist()
    }

    @Test
    fun `les codes se partagent vers l'application choisie`() {
        afficher()
        regle.onNodeWithText("Partager").performScrollTo().performClick()
        val choix = shadowOf(regle.activity).nextStartedActivity
        assertEquals(Intent.ACTION_CHOOSER, choix.action)
        @Suppress("DEPRECATION")
        val envoi = choix.getParcelableExtra<Intent>(Intent.EXTRA_INTENT)
        assertEquals("text/plain", envoi?.type)
        assertEquals(texteCodesSecours(codes), envoi?.getStringExtra(Intent.EXTRA_TEXT))
    }
}
