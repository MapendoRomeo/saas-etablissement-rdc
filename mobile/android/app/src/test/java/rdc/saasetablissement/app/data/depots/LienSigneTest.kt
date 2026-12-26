package rdc.saasetablissement.app.data.depots

import io.ktor.client.engine.mock.MockRequestHandleScope
import io.ktor.client.engine.mock.respond
import io.ktor.client.request.HttpRequestData
import io.ktor.client.request.HttpResponseData
import io.ktor.http.HttpHeaders
import io.ktor.http.HttpMethod
import io.ktor.http.HttpStatusCode
import io.ktor.http.headersOf
import java.io.IOException
import kotlinx.coroutines.test.StandardTestDispatcher
import kotlinx.coroutines.test.TestScope
import kotlinx.coroutines.test.runTest
import org.junit.Assert.assertArrayEquals
import org.junit.Assert.assertEquals
import org.junit.Assert.assertNull
import org.junit.Assert.assertTrue
import org.junit.Assert.fail
import org.junit.Test
import rdc.saasetablissement.app.data.reseau.ErreurApi
import rdc.saasetablissement.app.data.reseau.enMessage
import rdc.saasetablissement.app.domain.modele.EtatSession
import rdc.saasetablissement.app.outils.BancScolaire
import rdc.saasetablissement.app.outils.json
import rdc.saasetablissement.app.outils.refus
import rdc.saasetablissement.app.outils.texte

/** Bulletins, reçus, factures et fiches de paie passent par un lien signé (US-21-06, US-21-08). */
class LienSigneTest {
    private val octets = byteArrayOf(0x25, 0x50, 0x44, 0x46, 1, 2, 3)

    private fun lien(url: String) = """{"url":"$url","expires_at":"2026-10-16T06:46:00Z"}"""

    /** [demande] répond à la création du lien, [usage] à sa lecture ; chacune reçoit son rang. */
    private fun TestScope.banc(
        demande: MockRequestHandleScope.(Int) -> HttpResponseData =
            { json(lien("/api/v1/downloads/jeton-$it"), HttpStatusCode.Created) },
        usage: MockRequestHandleScope.(Int) -> HttpResponseData = { fichier() },
    ): BancScolaire {
        var demandes = 0
        var usages = 0
        return BancScolaire(StandardTestDispatcher(testScheduler)) { requete ->
            val chemin = requete.url.encodedPath
            when {
                chemin == "/api/v1/downloads" -> demande(++demandes)
                chemin.startsWith("/api/v1/downloads/") -> usage(++usages)
                chemin.endsWith("/pdf") -> fichier()
                else -> refus(HttpStatusCode.NotFound, "NOT_FOUND")
            }
        }
    }

    private fun MockRequestHandleScope.fichier() =
        respond(octets, HttpStatusCode.OK, headersOf(HttpHeaders.ContentType, "application/pdf"))

    private fun BancScolaire.requetes(): List<HttpRequestData> =
        serveur.requetes.filterNot { it.url.encodedPath.contains("/auth/") }

    private suspend fun BancScolaire.refusDe(document: DocumentPdf): ErreurApi.Refus = try {
        scolarite.pdf(document)
        throw AssertionError("téléchargement refusé attendu")
    } catch (erreur: ErreurApi.Refus) {
        erreur
    }

    @Test
    fun `chaque PDF demande son lien avec la session, puis se lit sans elle`() = runTest {
        val documents = mapOf(
            DocumentPdf.Bulletin("b1") to "/api/v1/report-cards/b1/pdf",
            DocumentPdf.Recu("r1") to "/api/v1/finance/receipts/r1/pdf",
            DocumentPdf.Facture("f1") to "/api/v1/finance/invoices/f1/pdf",
            DocumentPdf.FichePaie("p1") to "/api/v1/payroll/payslips/p1/pdf",
        )
        for ((document, chemin) in documents) {
            val banc = banc()
            assertArrayEquals(octets, banc.scolarite.pdf(document))

            val (demande, lecture) = banc.requetes().also { assertEquals(chemin, 2, it.size) }
            assertEquals(HttpMethod.Post, demande.method)
            assertEquals("/api/v1/downloads", demande.url.encodedPath)
            assertEquals("""{"path":"$chemin"}""", demande.texte)
            assertEquals("Bearer a1", demande.headers[HttpHeaders.Authorization])

            assertEquals(HttpMethod.Get, lecture.method)
            assertEquals("https://api.test/api/v1/downloads/jeton-1", lecture.url.toString())
            assertNull("jeton de session joint au lien", lecture.headers[HttpHeaders.Authorization])
        }
    }

    @Test
    fun `un serveur plus ancien garde le telechargement direct`() = runTest {
        val banc = banc(demande = { refus(HttpStatusCode.NotFound, "NOT_FOUND") })

        assertArrayEquals(octets, banc.scolarite.pdf(DocumentPdf.Recu("r1")))

        val directe = banc.requetes().last()
        assertEquals("/api/v1/finance/receipts/r1/pdf", directe.url.encodedPath)
        assertEquals("Bearer a1", directe.headers[HttpHeaders.Authorization])
    }

    @Test
    fun `un lien expire en chemin est redemande une fois`() = runTest {
        val banc = banc(usage = { rang ->
            if (rang == 1) refus(HttpStatusCode.Unauthorized, "DOWNLOAD_LINK_EXPIRED") else fichier()
        })
        assertArrayEquals(octets, banc.scolarite.pdf(DocumentPdf.Bulletin("b1")))
        assertEquals(
            listOf("/api/v1/downloads", "/api/v1/downloads/jeton-1", "/api/v1/downloads", "/api/v1/downloads/jeton-2"),
            banc.cheminsMetier(),
        )
    }

    @Test
    fun `un second lien expire s'arrete la, sans fermer la session`() = runTest {
        val banc = banc(usage = { refus(HttpStatusCode.Unauthorized, "DOWNLOAD_LINK_EXPIRED") })
        banc.session.demarrer()

        val erreur = banc.refusDe(DocumentPdf.Bulletin("b1"))

        assertEquals("DOWNLOAD_LINK_EXPIRED", erreur.code)
        assertEquals("Lien expiré", erreur.enMessage().titre)
        assertEquals(4, banc.requetes().size)
        assertTrue(banc.session.etat.value is EtatSession.Ouverte)
    }

    @Test
    fun `un droit retire apres l'emission du lien se dit, sans nouvel essai`() = runTest {
        for ((statut, code) in listOf(HttpStatusCode.Forbidden to "FORBIDDEN", HttpStatusCode.NotFound to "NOT_FOUND")) {
            val banc = banc(usage = { refus(statut, code) })
            assertEquals(code, banc.refusDe(DocumentPdf.Facture("f1")).code)
            assertEquals(code, 2, banc.requetes().size)
        }
    }

    @Test
    fun `une adresse etrangere a l'API n'est jamais suivie`() = runTest {
        val adresses = listOf("https://ailleurs.test/x", "//ailleurs.test/x", "@ailleurs.test/x", "/api/v1/students", "")
        for (adresse in adresses) {
            val banc = banc(demande = { json(lien(adresse), HttpStatusCode.Created) })
            try {
                banc.scolarite.pdf(DocumentPdf.Bulletin("b1"))
                fail("adresse suivie : $adresse")
            } catch (_: ErreurApi.ReponseIllisible) {
                assertEquals(adresse, listOf("/api/v1/downloads"), banc.cheminsMetier())
            }
        }
    }

    @Test
    fun `sans reseau, l'echec s'explique`() = runTest {
        val banc = banc(demande = { throw IOException("coupure") })
        try {
            banc.scolarite.pdf(DocumentPdf.Bulletin("b1"))
            fail("échec attendu")
        } catch (erreur: ErreurApi.Injoignable) {
            assertTrue(erreur.enMessage().horsLigne)
        }
    }
}
