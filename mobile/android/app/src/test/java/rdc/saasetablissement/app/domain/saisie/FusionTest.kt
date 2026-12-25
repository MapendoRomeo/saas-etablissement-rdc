package rdc.saasetablissement.app.domain.saisie

import java.math.BigDecimal
import java.time.Instant
import org.junit.Assert.assertEquals
import org.junit.Assert.assertNull
import org.junit.Assert.assertTrue
import org.junit.Test
import rdc.saasetablissement.app.domain.modele.CleAppel
import rdc.saasetablissement.app.domain.modele.ContenuSaisie
import rdc.saasetablissement.app.domain.modele.Evaluation
import rdc.saasetablissement.app.domain.modele.FeuilleNotes
import rdc.saasetablissement.app.domain.modele.LigneNote
import rdc.saasetablissement.app.domain.modele.PeriodeRef
import rdc.saasetablissement.app.domain.modele.RefClasse
import rdc.saasetablissement.app.domain.modele.RefEleve
import rdc.saasetablissement.app.domain.modele.RefNommee
import rdc.saasetablissement.app.domain.modele.Saisie
import rdc.saasetablissement.app.domain.modele.StatutPresence
import rdc.saasetablissement.app.domain.modele.StatutSaisie
import rdc.saasetablissement.app.domain.modele.ValeurServeur

class FusionTest {
    private val t0: Instant = Instant.parse("2026-10-16T06:00:00Z")
    private val eleve = RefEleve("s1", "MUKENDI Jean")
    private val feuille = FeuilleNotes(
        Evaluation(
            id = "ev1", titre = "Interrogation", classe = RefClasse("c1", "1re A"),
            matiere = RefNommee("m1", "Mathématiques"), periode = PeriodeRef("p1", "P1"),
            date = "2026-10-10", maximum = BigDecimal("20"),
        ),
        modifiable = true,
        lignes = listOf(LigneNote("e1", eleve, note = BigDecimal("15"), version = 5)),
    )

    private fun saisie(statut: StatutSaisie, envoyeeA: Instant? = null, versionServeur: Long? = null, serveur: ValeurServeur? = null) =
        Saisie(
            id = "x",
            contenu = ContenuSaisie.Note("ev1", "Interrogation", "e1", eleve.nom, BigDecimal("12"), versionBase = 5),
            statut = statut, creeA = t0, envoyeeA = envoyeeA, versionServeur = versionServeur, serveur = serveur,
        )

    @Test
    fun `sans saisie locale, la valeur du serveur s'affiche`() {
        val ligne = lignesEvaluation(feuille, t0, emptyList()).single()
        assertEquals(BigDecimal("15"), ligne.note)
        assertEquals(5L, ligne.version)
        assertNull(ligne.saisie)
    }

    @Test
    fun `une saisie en attente recouvre la valeur du serveur`() {
        val ligne = lignesEvaluation(feuille, t0, listOf(saisie(StatutSaisie.EnAttente))).single()
        assertEquals(BigDecimal("12"), ligne.note)
        assertEquals(StatutSaisie.EnAttente, ligne.saisie?.statut)
    }

    @Test
    fun `une saisie acceptee tient jusqu'a la relecture de la feuille`() {
        val envoyee = saisie(StatutSaisie.Envoyee, envoyeeA = t0.plusSeconds(60), versionServeur = 6)

        val avant = lignesEvaluation(feuille, t0, listOf(envoyee)).single()
        assertEquals(BigDecimal("12"), avant.note)
        assertEquals(6L, avant.version)
        assertNull(avant.saisie)

        val apres = lignesEvaluation(feuille, t0.plusSeconds(120), listOf(envoyee)).single()
        assertEquals(BigDecimal("15"), apres.note)
    }

    @Test
    fun `un conflit garde la valeur locale et la version du serveur`() {
        val ligne = lignesEvaluation(
            feuille, t0, listOf(saisie(StatutSaisie.Conflit, serveur = ValeurServeur(version = 8))),
        ).single()
        assertEquals(BigDecimal("12"), ligne.note)
        assertEquals(8L, ligne.version)
    }

    @Test
    fun `un appel jamais ouvert part de la liste de classe, sans statut`() {
        val lignes = lignesAppel(listOf("e1" to eleve), null, null, emptyList())
        assertNull(lignes.single().statut)
        assertNull(lignes.single().version)
    }

    @Test
    fun `un appel enregistre hors ligne se relit avant tout envoi`() {
        val cle = CleAppel("c1", "2026-10-16")
        val presence = Saisie(
            "y", ContenuSaisie.Presence(cle, "1re A", "e1", eleve.nom, StatutPresence.Retard, 10, "Transport"),
            StatutSaisie.EnAttente, t0,
        )
        val validation = Saisie("z", ContenuSaisie.ValidationAppel(cle, "1re A"), StatutSaisie.EnAttente, t0)

        val ligne = lignesAppel(listOf("e1" to eleve), null, null, listOf(presence, validation)).single()

        assertEquals(StatutPresence.Retard, ligne.statut)
        assertEquals(10, ligne.minutesRetard)
        assertEquals("Transport", ligne.note)
    }

    @Test
    fun `une note est bornee par le maximum de l'evaluation`() {
        val maximum = BigDecimal("20.00")
        assertEquals(NoteSaisie.Vide, lireNote("  ", maximum))
        assertEquals(NoteSaisie.Valide(BigDecimal("14.5")), lireNote("14,5", maximum))
        assertEquals(NoteSaisie.Valide(BigDecimal("20")), lireNote("20", maximum))
        assertEquals("La note doit être comprise entre 0 et 20.", (lireNote("20,5", maximum) as NoteSaisie.Invalide).message)
        assertTrue(lireNote("-1", maximum) is NoteSaisie.Invalide)
        assertTrue(lireNote("abc", maximum) is NoteSaisie.Invalide)
        assertTrue(lireNote("12,345", maximum) is NoteSaisie.Invalide)
    }
}
