package rdc.saasetablissement.app.ui.theme

import androidx.compose.ui.graphics.Color
import org.junit.Assert.assertEquals
import org.junit.Test

/** Vérifie l'alignement des tokens du thème Android sur le design system. */
class ThemeTokensTest {
    @Test
    fun lesCouleursDuDesignSystemSontAligneesSurLesTokens() {
        assertEquals(Color(0xFF0F5C6E), Brand700)
        assertEquals(Color(0xFF146E83), Brand600)
        assertEquals(Color(0xFFE6F2F4), Brand50)
        assertEquals(Color(0xFFF2B705), Accent500)
        assertEquals(Color(0xFF16212B), Neutral950)
        assertEquals(Color(0xFF3D4A55), Neutral700)
        assertEquals(Color(0xFFD8DEE4), Neutral200)
        assertEquals(Color(0xFFF7F8FA), Neutral50)
        assertEquals(Color(0xFFFFFFFF), Surface)
        assertEquals(Color(0xFFB42318), Danger600)
    }

    @Test
    fun leSchemeDeCouleursUtiliseLesTokensDeMarqueEtDeStatut() {
        assertEquals(Brand700, LightColors.primary)
        assertEquals(Danger600, LightColors.error)
        assertEquals(Neutral50, LightColors.background)
        assertEquals(Neutral950, LightColors.onSurface)
    }
}
