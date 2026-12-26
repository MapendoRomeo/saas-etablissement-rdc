package rdc.saasetablissement.app.ui.composants

import java.time.Instant
import org.junit.Assert.assertEquals
import org.junit.Assert.assertFalse
import org.junit.Assert.assertTrue
import org.junit.Test
import rdc.saasetablissement.app.domain.modele.BilanPresences
import rdc.saasetablissement.app.domain.modele.CleAppel
import rdc.saasetablissement.app.domain.modele.ContenuSaisie
import rdc.saasetablissement.app.domain.modele.HistoriquePresences
import rdc.saasetablissement.app.domain.modele.Saisie
import rdc.saasetablissement.app.domain.modele.StatutPresence
import rdc.saasetablissement.app.domain.modele.StatutSaisie
import rdc.saasetablissement.app.ui.synchro.regrouper
import rdc.saasetablissement.app.ui.synchro.valeurLocale

/** Un cours manqué n'est pas une journée d'absence, et un refus dit ce qui s'est passé. */
class UnitesEtRefusTest {
    private fun String.lisible() = replace('\u00A0', ' ')

    @Test
    fun `un total d'absences dit s'il compte des cours`() {
        assertEquals("1 absence", compterAbsences(1, 0).lisible())
        assertEquals("6 cours manqués", compterAbsences(6, 6).lisible())
        assertEquals("5 absences, dont 3 cours", compterAbsences(5, 3).lisible())
        val mele = HistoriquePresences(bilan = BilanPresences(absents = 4, justifies = 1, absentsDeCours = 4, justifiesDeCours = 1))
        assertEquals("4 cours manqués à justifier · 1 cours manqué justifié", bilanPresences(mele).lisible())
        // Un serveur plus ancien ne dit pas l'unité : comme avant.
        assertEquals("2 absences à justifier", bilanPresences(HistoriquePresences(bilan = BilanPresences(absents = 2))).lisible())
        assertEquals("Aucune absence ni retard", bilanPresences(HistoriquePresences()))
    }

    private fun refusee(appel: CleAppel, code: String, moment: String? = null) = Saisie(
        "id-${appel.cle}-$code",
        ContenuSaisie.Presence(appel, "1re A", "i1", "ILUNGA Marie", StatutPresence.Retard, 10, "Bus", moment = moment),
        StatutSaisie.Refusee, Instant.EPOCH, erreur = code,
    )

    @Test
    fun `le refus d'un cours en dit la raison`() {
        val cours = CleAppel("c1", "2026-10-16", CleAppel.COURS, creneauId = "h1")
        assertTrue(motifRefus(refusee(cours, "FORBIDDEN")).startsWith("ce cours ne vous est pas affecté"))
        assertTrue(motifRefus(refusee(cours, "NOT_FOUND")).startsWith("ce cours n'est plus à cette heure"))
        val journee = CleAppel("c1", "2026-10-16")
        assertFalse(motifRefus(refusee(journee, "FORBIDDEN")).contains("cours"))
        // Pendant un remplacement, l'appel de la classe revient à un autre : le rôle, lui, n'a pas changé.
        assertTrue(motifRefus(refusee(journee, "FORBIDDEN")).startsWith("cet appel revient à une autre personne"))
    }

    @Test
    fun `deux appels du meme jour se distinguent dans la file`() {
        val matin = refusee(CleAppel("c1", "2026-10-16", CleAppel.DEMI_JOURNEE, "morning"), "X", "Matin")
        val cours = refusee(CleAppel("c1", "2026-10-16", CleAppel.COURS, creneauId = "h1"), "X", "Maths, 08:20")
        assertEquals(
            listOf("Matin · 16/10/2026 · 1 élève", "Maths, 08:20 · 16/10/2026 · 1 élève"),
            regrouper(listOf(matin, cours)).map { it.detail.lisible() },
        )
        // Un conflit peut ne porter que sur les minutes ou la remarque : elles se lisent.
        assertEquals("retard · 10 min · Bus", valeurLocale(matin.contenu))
    }
}
