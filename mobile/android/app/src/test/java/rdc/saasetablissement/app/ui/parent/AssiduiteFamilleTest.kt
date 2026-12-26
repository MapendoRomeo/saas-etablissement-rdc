package rdc.saasetablissement.app.ui.parent

import java.io.IOException
import java.time.LocalDate
import kotlinx.coroutines.flow.last
import kotlinx.coroutines.test.StandardTestDispatcher
import kotlinx.coroutines.test.runTest
import kotlinx.serialization.serializer
import org.junit.Assert.assertEquals
import org.junit.Assert.assertNull
import org.junit.Assert.assertTrue
import org.junit.Test
import rdc.saasetablissement.app.data.reseau.decoder
import rdc.saasetablissement.app.domain.modele.FinancesEnfant
import rdc.saasetablissement.app.outils.BancScolaire
import rdc.saasetablissement.app.outils.json
import rdc.saasetablissement.app.ui.composants.bilanPresences
import rdc.saasetablissement.app.ui.composants.momentDe

/** Assiduité d'un élève, lue par sa famille et par la direction (UX-ATT-06), et avance d'une famille. */
class AssiduiteFamilleTest {
    private val repartiteur = StandardTestDispatcher()

    @Test
    fun `les dates choisies partent au serveur, l'annee entiere sans dates`() = runTest(repartiteur) {
        val banc = BancScolaire(repartiteur) { json(HISTORIQUE) }
        banc.session.demarrer()

        banc.scolarite.presencesEnfant("e1", LocalDate.of(2026, 9, 1), LocalDate.of(2026, 9, 30)).last()
        val requete = banc.serveur.requetes.last().url
        assertEquals("/api/v1/family/children/e1/attendance", requete.encodedPath)
        assertEquals("2026-09-01", requete.parameters["from"])
        assertEquals("2026-09-30", requete.parameters["to"])

        banc.scolarite.presencesEnfant("e1", null, null).last()
        assertTrue(banc.serveur.requetes.last().url.parameters.isEmpty())
    }

    @Test
    fun `la direction lit l'assiduite d'un eleve en ligne, et rien n'en reste sur l'appareil`() = runTest(repartiteur) {
        var coupure = false
        val banc = BancScolaire(repartiteur) { if (coupure) throw IOException("coupure") else json(HISTORIQUE) }
        banc.session.demarrer()
        val historique = banc.scolarite.assiduiteEleve("e1", null, null).last().valeur!!
        assertEquals("/api/v1/attendance/students/e1/history", banc.serveur.requetes.last().url.encodedPath)
        assertEquals("1 absence à justifier · 1 absence justifiée · 1 retard", bilanPresences(historique).replace('\u00A0', ' '))
        assertEquals(listOf(null, "Matin", "07:30 · Mathématiques"), historique.evenements.map(::momentDe))
        // Un cours manqué un jour déjà compté reste écrit, sans s'additionner.
        assertEquals(listOf(true, true, false), historique.evenements.map { it.compte })
        coupure = true
        val sansReseau = banc.scolarite.assiduiteEleve("e1", null, null).last()
        assertNull("les motifs d'absence ne se gardent pas", sansReseau.valeur)
        assertTrue("l'écran dit pourquoi", sansReseau.erreur?.estTemporaire == true)
    }

    @Test
    fun `l'avance d'une famille se lit a part des avoirs`() {
        val finances = decoder(
            serializer<FinancesEnfant>(),
            """{"currency_totals":[{"currency":"USD","invoiced_minor":0,"credited_minor":0,"paid_minor":0,"balance_minor":0,
                "overdue_minor":0,"credit_minor":2500}],"invoices":[],"payments":[]}""",
        )
        assertEquals(2_500L, finances.totaux.single().avance)
        assertEquals(0L, finances.totaux.single().avoirs)
        // Un serveur plus ancien ne la donne pas : zéro, jamais une panne de lecture.
        val ancienne = decoder(serializer<FinancesEnfant>(), """{"currency_totals":[{"currency":"USD"}]}""")
        assertEquals(0L, ancienne.totaux.single().avance)
        assertNull(ancienne.factures.firstOrNull())
    }

    private companion object {
        const val HISTORIQUE = """{"from":"2026-09-01","to":"2026-10-16",
            "summary":{"present":30,"absent":1,"justified":1,"late":1,"rate":"93.9"},"records":[
            {"date":"2026-10-12","session_type":"daily","half_day":null,"slot_label":null,"start_time":null,"counted":true,
             "subject_name":null,"status":"absent_justified","minutes_late":null,"note":null},
            {"date":"2026-10-08","session_type":"half_day","half_day":"morning","slot_label":null,"start_time":null,"counted":true,
             "subject_name":null,"status":"late","minutes_late":15,"note":null},
            {"date":"2026-10-05","session_type":"course","half_day":null,"slot_label":"1re heure","start_time":"07:30","counted":false,
             "subject_name":"Mathématiques","status":"absent","minutes_late":null,"note":null}]}"""
    }
}
