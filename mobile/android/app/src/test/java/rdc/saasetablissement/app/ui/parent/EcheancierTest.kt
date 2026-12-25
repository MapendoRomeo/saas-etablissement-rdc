package rdc.saasetablissement.app.ui.parent

import android.app.Application
import androidx.compose.runtime.CompositionLocalProvider
import androidx.compose.ui.platform.LocalDensity
import androidx.compose.ui.test.junit4.createComposeRule
import androidx.compose.ui.test.onNodeWithText
import androidx.compose.ui.unit.Density
import org.junit.Assert.assertEquals
import org.junit.Rule
import org.junit.Test
import org.junit.runner.RunWith
import org.robolectric.RobolectricTestRunner
import org.robolectric.annotation.Config
import org.robolectric.annotation.GraphicsMode
import rdc.saasetablissement.app.domain.modele.Echeance
import rdc.saasetablissement.app.domain.modele.Echeancier
import rdc.saasetablissement.app.domain.modele.Facture
import rdc.saasetablissement.app.outils.motsCoupes
import rdc.saasetablissement.app.ui.theme.SaasEtablissementTheme

/** L'échéancier d'une famille se lit aussi en francs congolais, texte agrandi, sur un petit écran. */
@RunWith(RobolectricTestRunner::class)
@GraphicsMode(GraphicsMode.Mode.NATIVE)
@Config(sdk = [34], application = Application::class, qualifiers = "w360dp-h740dp-xhdpi")
class EcheancierTest {
    @get:Rule
    val regle = createComposeRule()

    @Test
    fun `aucun mot de l'echeancier n'est coupe quand le texte double`() {
        val facture = Facture(
            id = "f1", devise = "CDF", total = 1_350_000, solde = 1_350_000, status = "issued",
            echeancier = Echeancier(motif = "Perte d'emploi du père", accordeA = "2026-09-20T09:00:00Z"),
            echeances = listOf(
                Echeance("Échéance 1", "2026-10-10", montant = 450_000, enRetard = true),
                Echeance("Échéance 2", "2026-11-10", montant = 900_000, couvert = 100_000),
            ),
        )
        regle.setContent {
            SaasEtablissementTheme {
                CompositionLocalProvider(LocalDensity provides Density(LocalDensity.current.density, fontScale = 2f)) {
                    EcheancierAccorde(facture)
                }
            }
        }
        regle.onNodeWithText("450\u00A0000\u00A0CDF", useUnmergedTree = true).assertExists()
        assertEquals(emptyList<String>(), regle.motsCoupes())
    }
}
