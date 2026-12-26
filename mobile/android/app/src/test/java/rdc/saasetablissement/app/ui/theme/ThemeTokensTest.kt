package rdc.saasetablissement.app.ui.theme

import androidx.compose.ui.graphics.Color
import androidx.compose.ui.graphics.luminance
import kotlin.math.max
import kotlin.math.min
import org.junit.Assert.assertEquals
import org.junit.Assert.assertTrue
import org.junit.Test

/** Vérifie l'alignement du thème sur docs/ux/direction-artistique.md § 3. */
class ThemeTokensTest {
    private val palettes = listOf(PaletteClaire, PaletteSombre)

    @Test
    fun `les roles Material suivent les tokens de la direction artistique`() {
        val clair = PaletteClaire.enSchema(sombre = false)
        assertEquals(Color(0xFF0F5C6E), clair.primary)
        assertEquals(Color(0xFFFFFFFF), clair.background)
        assertEquals(Color(0xFF7C8B90), clair.outline)
        assertEquals(Color(0xFFB3261E), clair.error)

        val sombre = PaletteSombre.enSchema(sombre = true)
        assertEquals(Color(0xFF74CBDC), sombre.primary)
        assertEquals(Color(0xFF10262C), sombre.onPrimary)
        assertEquals(Color(0xFF141C1F), sombre.background)
        assertEquals(Color(0xFF1C262A), sombre.surfaceContainerHigh)
    }

    @Test
    fun `les textes atteignent un contraste de 4,5 en clair comme en sombre`() {
        for (palette in palettes) {
            val paires = listOf(
                palette.texte1 to palette.fond,
                palette.texte1 to palette.structure,
                palette.texte1 to palette.survol,
                palette.texte2 to palette.structure,
                palette.texte2 to palette.survol,
                palette.texte3 to palette.structure,
                palette.texte3 to palette.selection,
                palette.action to palette.fond,
                palette.action to palette.structure,
                palette.surAction to palette.action,
                palette.surBouton to palette.bouton,
                palette.surBouton to palette.boutonDanger,
                palette.surEncre to palette.encre,
                palette.surSelection to palette.selection,
                palette.surSelection to palette.selectionNav,
                palette.succes to palette.succesFond,
                palette.alerte to palette.alerteFond,
                palette.danger to palette.dangerFond,
                palette.danger to palette.structure,
                palette.info to palette.infoFond,
            )
            paires.forEach { (texte, fond) -> exiger(4.5f, texte, fond) }
        }
    }

    @Test
    fun `chaque aplat porte son encre, le texte et le lien`() {
        for (palette in palettes) {
            assertEquals("aplat sans couleur", Aplat.entries.toSet(), palette.teintes.keys)
            palette.teintes.values.forEach { teinte ->
                // Le contrat annonce 7,4 au plus faible : l'encre d'un aplat y remplace le texte.
                exiger(7f, teinte.encre, teinte.fond)
                exiger(4.5f, palette.texte1, teinte.fond)
                exiger(4.5f, palette.texte2, teinte.fond)
                exiger(4.5f, palette.action, teinte.fond)
                // Onglet choisi, posé sur la couverture ; initiales inversées sur leur propre aplat.
                exiger(4.5f, teinte.encre, palette.selectionNav)
            }
        }
    }

    @Test
    fun `un aplat ne se confond pas avec un etat`() {
        for (palette in palettes) {
            val etats = setOf(palette.succesFond, palette.alerteFond, palette.dangerFond, palette.infoFond)
            assertTrue(palette.teintes.values.none { it.fond in etats })
        }
    }

    @Test
    fun `le contour des champs atteint un contraste de 3`() {
        for (palette in palettes) {
            exiger(3f, palette.bordureChamp, palette.fond)
            exiger(3f, palette.bordureChamp, palette.eleve)
        }
    }

    private fun exiger(minimum: Float, texte: Color, fond: Color) {
        val obtenu = contraste(texte, fond)
        assertTrue("$texte sur $fond : $obtenu", obtenu >= minimum)
    }

    private fun contraste(a: Color, b: Color): Float {
        val (la, lb) = a.luminance() to b.luminance()
        return (max(la, lb) + 0.05f) / (min(la, lb) + 0.05f)
    }
}
