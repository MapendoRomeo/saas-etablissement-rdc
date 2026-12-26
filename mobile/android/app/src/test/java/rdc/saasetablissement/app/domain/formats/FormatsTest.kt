package rdc.saasetablissement.app.domain.formats

import java.math.BigDecimal
import java.time.Instant
import java.time.LocalDate
import java.time.LocalTime
import org.junit.Assert.assertEquals
import org.junit.Assert.assertNull
import org.junit.Test

class FormatsTest {
    /** Les espaces insécables sont rendues visibles pour comparer sans ambiguïté. */
    private fun String.visible() = replace('\u00A0', '_')

    @Test
    fun `les montants suivent l'unite mineure de leur devise`() {
        assertEquals("1_200,00_USD", Formats.montant(120_000, "USD").visible())
        assertEquals("0,05_USD", Formats.montant(5, "USD").visible())
        assertEquals("1_710_000_CDF", Formats.montant(1_710_000, "CDF").visible())
        assertEquals("0_CDF", Formats.montant(0, "CDF").visible())
        assertEquals("−12,50_USD", Formats.montant(-1_250, "USD").visible())
        assertEquals("92_233_720_368_547_758,07_USD", Formats.montant(Long.MAX_VALUE, "USD").visible())
    }

    @Test
    fun `un fichier se pese comme sur le site`() {
        assertEquals("1_Ko", Formats.taille(12).visible())
        assertEquals("640,5_Ko", Formats.taille(655_872).visible())
        assertEquals("1,8_Mo", Formats.taille(1_887_437).visible())
        assertEquals("20_Mo", Formats.taille(20L * 1024 * 1024).visible())
    }

    @Test
    fun `les dates suivent le format francais`() {
        val date = LocalDate.of(2026, 10, 17)
        assertEquals("17/10/2026", Formats.dateCourte(date))
        assertEquals("17 octobre 2026", Formats.dateLongue(date))
        assertEquals("Samedi 17 octobre 2026", Formats.dateAvecJour(date))
        assertEquals("1er janvier 2027", Formats.dateLongue(LocalDate.of(2027, 1, 1)))
        assertEquals("11 janvier 2027", Formats.dateLongue(LocalDate.of(2027, 1, 11)))
        assertEquals("08:05", Formats.heure(LocalTime.of(8, 5)))
    }

    @Test
    fun `un instant s'affiche a l'heure de Kinshasa`() {
        val instant = Instant.parse("2026-10-16T23:30:00Z")
        assertEquals("17/10/2026 à 00:30", Formats.dateHeure(instant))
        assertEquals(LocalDate.of(2026, 10, 17), Formats.aujourdhui(instant))
        assertEquals("aujourd'hui à 00:30", Formats.dateHeureRelative(instant, instant.plusSeconds(3600)))
        assertEquals("hier à 00:30", Formats.dateHeureRelative(instant, instant.plusSeconds(86_400)))
        assertEquals("17/10/2026 à 00:30", Formats.dateHeureRelative(instant, instant.plusSeconds(200_000)))
    }

    @Test
    fun `les notes et pourcentages utilisent la virgule`() {
        assertEquals("14,5_/_20", Formats.note(BigDecimal("14.50"), BigDecimal("20.00")).visible())
        assertEquals("100", Formats.nombre(BigDecimal("100.00")))
        assertEquals("70,5_%", Formats.pourcentage(BigDecimal("70.45")).visible())
    }

    @Test
    fun `la saisie d'une note accepte virgule et point`() {
        assertEquals(BigDecimal("14.5"), Formats.lireNombre("14,5"))
        assertEquals(BigDecimal("14.5"), Formats.lireNombre(" 14.5 "))
        assertEquals(BigDecimal("0"), Formats.lireNombre("0"))
        listOf("", "-1", "1e5", "abc", "1,2,3", ",5").forEach { assertNull(it, Formats.lireNombre(it)) }
    }

    @Test
    fun `le nom suit l'ordre des documents scolaires`() {
        assertEquals("MUKENDI KABEYA Jean", Formats.nomComplet("Mukendi", "Kabeya", "Jean"))
        assertEquals("ILUNGA Marie", Formats.nomComplet("ilunga", null, "Marie"))
        assertEquals("ILUNGA", Formats.nomComplet("ilunga", "  ", null))
    }

    @Test
    fun `une date illisible est ignoree`() {
        assertEquals(LocalDate.of(2026, 10, 17), Formats.lireDate("2026-10-17"))
        assertEquals(LocalDate.of(2026, 10, 17), Formats.lireDate("2026-10-17T08:00:00Z"))
        assertEquals(LocalTime.of(8, 0), Formats.lireHeure("08:00:00"))
        assertEquals(Instant.parse("2026-10-17T07:41:00Z"), Formats.lireInstant("2026-10-17T08:41:00+01:00"))
        assertNull(Formats.lireDate("17/10/2026"))
        assertNull(Formats.lireInstant(null))
    }

    @Test
    fun `le pluriel suit la regle francaise`() {
        assertEquals("0_élève", Formats.compter(0, "élève").visible())
        assertEquals("1_élève", Formats.compter(1, "élève").visible())
        assertEquals("28_élèves", Formats.compter(28, "élève").visible())
    }
}
