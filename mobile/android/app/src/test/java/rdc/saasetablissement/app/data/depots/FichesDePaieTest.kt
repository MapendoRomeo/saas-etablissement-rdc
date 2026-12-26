package rdc.saasetablissement.app.data.depots

import io.ktor.http.HttpHeaders
import io.ktor.http.HttpMethod
import java.io.IOException
import kotlinx.coroutines.flow.last
import kotlinx.coroutines.flow.toList
import kotlinx.coroutines.test.StandardTestDispatcher
import kotlinx.coroutines.test.runTest
import org.junit.Assert.assertEquals
import org.junit.Assert.assertNull
import org.junit.Assert.assertTrue
import org.junit.Test
import rdc.saasetablissement.app.data.reseau.ErreurApi
import rdc.saasetablissement.app.outils.BancScolaire
import rdc.saasetablissement.app.outils.json
import rdc.saasetablissement.app.ui.paie.detailFiche

/** Ses propres fiches de paie : lues en ligne, jamais écrites sur l'appareil. */
class FichesDePaieTest {
    private val repartiteur = StandardTestDispatcher()

    @Test
    fun `les fiches se lisent avec la session et ne laissent rien sur l'appareil`() = runTest(repartiteur) {
        val banc = BancScolaire(repartiteur) { json(FICHES) }
        banc.session.demarrer()

        val fiches = banc.scolarite.mesFichesDePaie().last().valeur.orEmpty()

        assertEquals(listOf("Décembre 2026", "Novembre 2026"), fiches.map { it.periode })
        assertEquals(listOf(1_250_000L, 45_050L), fiches.map { it.net })
        assertEquals(listOf("CDF", "USD"), fiches.map { it.devise })
        val requete = banc.serveur.requetes.last()
        assertEquals(HttpMethod.Get, requete.method)
        assertEquals("https://api.test/api/v1/payroll/me/payslips", requete.url.toString())
        assertEquals("Bearer a1", requete.headers[HttpHeaders.Authorization])
        assertTrue("salaire gardé dans la base", banc.documents.lignes.value.isEmpty())
        assertTrue("salaire dans la file hors ligne", banc.mutations.lignes.value.isEmpty())
    }

    @Test
    fun `sans reseau, aucune fiche deja lue ne reapparait`() = runTest(repartiteur) {
        var coupure = false
        val banc = BancScolaire(repartiteur) { if (coupure) throw IOException("coupure") else json(FICHES) }
        banc.session.demarrer()
        banc.scolarite.mesFichesDePaie().last()
        coupure = true

        val etats = banc.scolarite.mesFichesDePaie().toList()

        assertTrue(etats.all { it.valeur == null })
        assertTrue(etats.last().erreur is ErreurApi.Injoignable)
    }

    @Test
    fun `chaque fiche dit quand elle a ete versee, qu'elle attend, ou qu'elle est annulee`() = runTest(repartiteur) {
        val banc = BancScolaire(repartiteur) { json(FICHES) }
        banc.session.demarrer()
        val (versee, attendue) = banc.scolarite.mesFichesDePaie().last().valeur.orEmpty()

        assertEquals("Versée le 28/12/2026\nFDP-2026-00012", detailFiche(versee))
        assertNull(attendue.verseeLe)
        assertEquals("En attente de versement\nFDP-2026-00004", detailFiche(attendue))
        // Annulée après son versement, une fiche garde sa date : c'est l'annulation qui se lit.
        assertEquals("Annulée\nFDP-2026-00012", detailFiche(versee.copy(versement = "cancelled")))
    }

    private companion object {
        const val FICHES = """{"items":[
            {"id":"p1","number":"FDP-2026-00012","period_label":"Décembre 2026","period_start":"2026-12-01","period_end":"2026-12-31",
             "currency":"CDF","gross_minor":1400000,"net_minor":1250000,"payment_date":"2026-12-28","payment_status":"paid","correction":false,
             "generated_at":"2026-12-28T09:00:00Z"},
            {"id":"p2","number":"FDP-2026-00004","period_label":"Novembre 2026","period_start":"2026-11-01","period_end":"2026-11-30",
             "currency":"USD","gross_minor":50000,"net_minor":45050,"payment_date":null,"payment_status":"pending","correction":false,
             "generated_at":"2026-11-28T09:00:00Z"}]}"""
    }
}
