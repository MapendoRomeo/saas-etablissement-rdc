package rdc.saasetablissement.app.domain.saisie

import java.time.LocalDate
import java.time.LocalTime
import org.junit.Assert.assertEquals
import org.junit.Assert.assertFalse
import org.junit.Assert.assertNull
import org.junit.Assert.assertTrue
import org.junit.Test
import rdc.saasetablissement.app.domain.modele.ClasseDuJour
import rdc.saasetablissement.app.domain.modele.CleAppel
import rdc.saasetablissement.app.domain.modele.CoursDuJour
import rdc.saasetablissement.app.domain.modele.CoursPlanifie
import rdc.saasetablissement.app.domain.modele.Creneau
import rdc.saasetablissement.app.domain.modele.EmploiDuTemps
import rdc.saasetablissement.app.domain.modele.RefClasse
import rdc.saasetablissement.app.domain.modele.RefNommee
import rdc.saasetablissement.app.domain.modele.ResumeSeance

/** Quel appel ouvrir, et lequel ne pas créer en double (FR-ATT-001). */
class AppelsTest {
    private val jour = "2026-10-16"
    private val matinee = LocalTime.of(8, 0)
    private val apresMidi = LocalTime.of(14, 0)
    private val classe = ClasseDuJour(RefClasse("c1", "1re A"))

    private fun avec(vararg seances: ResumeSeance) =
        classe.copy(seance = seances.firstOrNull { it.typeSeance == CleAppel.JOURNEE }, seances = seances.toList())

    private fun seance(type: String, demiJournee: String? = null, creneau: String? = null, status: String = "submitted") =
        ResumeSeance("s-$type-$demiJournee-$creneau", status, type, demiJournee, creneau)

    @Test
    fun `chaque moment d'une classe a sa propre feuille`() {
        val cles = listOf(
            MomentAppel.Journee.cle("c1", jour),
            MomentAppel.Matin.cle("c1", jour),
            MomentAppel.ApresMidi.cle("c1", jour),
            CleAppel("c1", jour, CleAppel.COURS, creneauId = "h1"),
            CleAppel("c1", jour, CleAppel.COURS, creneauId = "h2"),
        )
        assertEquals(cles.size, cles.map { it.cle }.distinct().size)
    }

    @Test
    fun `sans rien de commence, on attend l'appel de la journee`() {
        assertEquals(MomentAppel.Journee, appelAttendu(classe, jour, matinee))
        assertEquals(MomentAppel.Journee, appelAttendu(avec(seance(CleAppel.JOURNEE, status = "open")), jour, matinee))
        assertNull(appelAttendu(avec(seance(CleAppel.JOURNEE)), jour, matinee))
    }

    @Test
    fun `l'appel du matin fait sur le site n'en appelle pas un de la journee`() {
        val matin = avec(seance(CleAppel.DEMI_JOURNEE, "morning"))
        assertNull("rien à faire avant midi", appelAttendu(matin, jour, matinee))
        assertEquals(MomentAppel.ApresMidi, appelAttendu(matin, jour, apresMidi))
        // « Faire l'appel » rouvre alors la feuille du matin, sans en créer une seconde.
        assertEquals(MomentAppel.Matin, appelDuJour(matin, jour, matinee))
        assertEquals("s-half_day-morning-null", matin.seanceDe(MomentAppel.Matin)?.id)
        assertNull(matin.seanceDe(MomentAppel.Journee))
        assertNull(matin.seanceDe(MomentAppel.ApresMidi))
    }

    @Test
    fun `l'apres-midi choisi la veille ne vaut pas le matin suivant`() {
        assertEquals(MomentAppel.Matin, MomentAppel.ApresMidi.leLendemain(matinee))
        assertEquals(MomentAppel.ApresMidi, MomentAppel.Matin.leLendemain(apresMidi))
        // L'habitude de l'école, journée ou cours, reste la même.
        assertEquals(MomentAppel.Journee, MomentAppel.Journee.leLendemain(apresMidi))
        assertEquals(MomentAppel.Cours, MomentAppel.Cours.leLendemain(matinee))
    }

    @Test
    fun `une classe appelee cours par cours ne recoit pas en plus un appel de la journee`() {
        assertNull(appelAttendu(avec(seance(CleAppel.COURS, creneau = "h1")), jour, matinee))
        // Même règle pour un appel terminé ici, que le serveur n'a pas encore reçu.
        val ici = setOf(CleAppel("c1", jour, CleAppel.COURS, creneauId = "h1"))
        assertNull(appelAttendu(classe, jour, matinee, ici))
        assertEquals(MomentAppel.Journee, appelAttendu(classe, "2026-10-17", matinee, ici))
    }

    @Test
    fun `un appel de plus dit ce qu'il change avant d'etre fait`() {
        assertNull("rien n'est encore fait", rappelAvantAppel(classe, jour, MomentAppel.Journee))
        val parCours = avec(seance(CleAppel.COURS, creneau = "h1"))
        assertTrue(rappelAvantAppel(parCours, jour, MomentAppel.Journee).orEmpty().contains("comptera à leur place"))
        val faite = avec(seance(CleAppel.JOURNEE))
        assertTrue(rappelAvantAppel(faite, jour, MomentAppel.Matin).orEmpty().contains("sans changer les totaux"))
        assertNull("rouvrir la même feuille n'en ajoute pas une", rappelAvantAppel(faite, jour, MomentAppel.Journee))
        assertNull("matin et après-midi se complètent", rappelAvantAppel(avec(seance(CleAppel.DEMI_JOURNEE, "morning")), jour, MomentAppel.ApresMidi))
        // Même règle pour un appel terminé ici, que le serveur n'a pas encore reçu.
        val ici = setOf(MomentAppel.Journee.cle("c1", jour))
        assertTrue(rappelAvantAppel(classe, jour, MomentAppel.ApresMidi, ici) != null)
        assertNull(rappelAvantAppel(classe, jour, MomentAppel.Journee, ici))
    }

    @Test
    fun `un appel de demi-journee termine hors ligne compte aussitot`() {
        val ici = setOf(MomentAppel.Matin.cle("c1", jour))
        assertNull(appelAttendu(classe, jour, matinee, ici))
        assertEquals(MomentAppel.ApresMidi, appelAttendu(classe, jour, apresMidi, ici))
    }

    @Test
    fun `les cours d'un jour se retrouvent dans l'emploi du temps garde`() {
        val emploi = EmploiDuTemps(
            listOf(
                planifie("p2", 5, "10:00", "10:50", "h2"),
                planifie("p1", 5, "08:00", "09:40", "h1"),
                planifie("p3", 1, "07:30", "09:10", "h0"),
            ),
        )
        val fait = CleAppel("c1", jour, CleAppel.COURS, creneauId = "h2")
        val cours = coursDepuisEmploi(emploi, LocalDate.parse(jour), mapOf(fait to seance(CleAppel.COURS, creneau = "h2"))).cours

        assertEquals("seulement le vendredi, dans l'ordre des heures", listOf("h1", "h2"), cours.map { it.creneau.id })
        assertTrue(cours.all { it.mien && it.saisissable })
        assertNull(cours[0].seance)
        assertTrue("un appel déjà connu garde sa feuille", cours[1].seance?.validee == true)
    }

    @Test
    fun `le cours en ce moment s'arrete quand le suivant commence`() {
        val cours = CoursDuJour(classe.classe, Creneau("h1", "08:00", "09:40"))
        assertFalse(cours.aLieuA(LocalTime.of(7, 59)))
        assertTrue(cours.aLieuA(LocalTime.of(8, 0)))
        assertFalse(cours.aLieuA(LocalTime.of(9, 40)))
    }

    @Test
    fun `un horaire decale garde la feuille de son cours`() {
        val cours = CoursDuJour(classe.classe, Creneau("nouveau", "08:10", "09:00"), seance = seance(CleAppel.COURS, creneau = "ancien"))
        assertEquals("ancien", cours.cle(jour).creneauId)
        assertEquals("nouveau", cours.copy(seance = null).cle(jour).creneauId)
    }

    private fun planifie(id: String, jour: Int, debut: String, fin: String, creneau: String) =
        CoursPlanifie(id, creneau, jour, debut, fin, RefNommee("m1", "Maths"), classe.classe)
}
