package rdc.saasetablissement.app.ui.composants

import org.junit.Assert.assertEquals
import org.junit.Test
import rdc.saasetablissement.app.domain.formats.Formats

class TuilesTest {
    @Test
    fun `l'unite se separe du nombre sans le couper`() {
        assertEquals("1\u00A0200,00" to "USD", decouperChiffre(Formats.montant(120_000, "USD")))
        assertEquals("125\u00A0000" to "CDF", decouperChiffre(Formats.montant(125_000, "CDF")))
        assertEquals("−600,00" to "USD", decouperChiffre(Formats.montant(-60_000, "USD")))
        assertEquals("70,5" to "%", decouperChiffre(Formats.pourcentage("70.45".toBigDecimal())))
        assertEquals(
            "14,5" to "/\u00A020",
            decouperChiffre(Formats.note("14.50".toBigDecimal(), "20.00".toBigDecimal())),
        )
        assertEquals("0" to "absence", decouperChiffre(Formats.compter(0, "absence")))
    }

    @Test
    fun `un texte sans nombre reste entier`() {
        assertEquals("Aucune note" to "", decouperChiffre("Aucune note"))
        assertEquals("" to "", decouperChiffre(""))
    }

    @Test
    fun `les initiales prennent le premier et le dernier mot`() {
        assertEquals("MJ", initialesDe("Mukendi Kabeya Jean"))
        assertEquals("ÉG", initialesDe("  élise   grâce "))
        assertEquals("G", initialesDe("Grâce"))
        assertEquals("", initialesDe(" "))
    }

    @Test
    fun `la part faite reste entre zero et un`() {
        assertEquals(0.5f, partFaite(3, 6), 0f)
        assertEquals(1f, partFaite(7, 6), 0f)
        assertEquals(0f, partFaite(-1, 6), 0f)
        assertEquals("rien à faire", 0f, partFaite(0, 0), 0f)
    }
}
