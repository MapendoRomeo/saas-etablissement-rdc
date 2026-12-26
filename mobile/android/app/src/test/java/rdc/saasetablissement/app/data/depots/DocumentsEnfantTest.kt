package rdc.saasetablissement.app.data.depots

import io.ktor.client.engine.mock.MockEngine
import io.ktor.client.engine.mock.respond
import io.ktor.client.request.HttpRequestData
import io.ktor.http.HttpHeaders
import io.ktor.http.HttpStatusCode
import io.ktor.http.headersOf
import kotlinx.coroutines.flow.last
import kotlinx.coroutines.test.StandardTestDispatcher
import kotlinx.coroutines.test.TestScope
import kotlinx.coroutines.test.runTest
import org.junit.Assert.assertArrayEquals
import org.junit.Assert.assertEquals
import org.junit.Assert.assertFalse
import org.junit.Assert.assertNull
import org.junit.Assert.assertTrue
import org.junit.Assert.fail
import org.junit.Test
import rdc.saasetablissement.app.data.reseau.ClientApi
import rdc.saasetablissement.app.data.reseau.ErreurApi
import rdc.saasetablissement.app.outils.BancScolaire
import rdc.saasetablissement.app.outils.json
import rdc.saasetablissement.app.outils.refus

/** Documents partagés avec la famille : liste, adresse signée, et ce qui ne doit jamais partir avec elle. */
class DocumentsEnfantTest {
    private val octets = byteArrayOf(0x25, 0x50, 0x44, 0x46, 1, 2, 3)
    private val adresse = "https://stockage.test/ecole/d1?X-Amz-Signature=a%2Fb%2Bc&X-Amz-Expires=60"

    private fun TestScope.banc(lien: String = adresse, stockage: HttpStatusCode = HttpStatusCode.OK) =
        BancScolaire(StandardTestDispatcher(testScheduler)) { requete ->
            when {
                requete.url.host == "stockage.test" ->
                    respond(octets, stockage, headersOf(HttpHeaders.ContentType, "application/pdf"))
                requete.url.encodedPath == "/api/v1/documents" -> json(LISTE)
                requete.url.encodedPath == "/api/v1/documents/d1/download" ->
                    json("""{"url":"$lien","expires_in":60,"original_filename":"reglement.pdf","mime_type":"application/pdf"}""")
                else -> refus(HttpStatusCode.NotFound, "NOT_FOUND")
            }
        }

    private fun BancScolaire.versLeStockage(): List<HttpRequestData> =
        serveur.requetes.filter { it.url.host != "api.test" }

    @Test
    fun `la liste ne demande que les documents de l'enfant`() = runTest {
        val banc = banc()
        banc.session.demarrer()
        val documents = banc.scolarite.documentsEnfant("e1").last().valeur?.elements.orEmpty()

        val requete = banc.serveur.requetes.last { it.url.encodedPath == "/api/v1/documents" }
        assertEquals("student", requete.url.parameters["owner_type"])
        assertEquals("e1", requete.url.parameters["owner_id"])
        assertEquals("sans taille, le serveur s'arrête à vingt-cinq", "100", requete.url.parameters["page_size"])
        assertEquals(listOf("Règlement intérieur", "photo.jpg", "Document"), documents.map { it.nom })
        assertTrue(documents[0].telechargeable)
        assertFalse("sans mention du serveur, rien ne s'ouvre", documents[2].telechargeable)
    }

    @Test
    fun `le fichier se lit a l'adresse signee sans le jeton de session`() = runTest {
        val banc = banc()
        val (lien, recu) = banc.scolarite.documentPartage("d1")

        assertArrayEquals(octets, recu.octets)
        assertEquals("reglement.pdf", lien.nomFichier)
        val demande = banc.serveur.requetes.last { it.url.encodedPath.endsWith("/download") }
        assertEquals("Bearer a1", demande.headers[HttpHeaders.Authorization])
        val lecture = banc.versLeStockage().single()
        assertNull("jeton envoyé au stockage", lecture.headers[HttpHeaders.Authorization])
        // Une signature réencodée serait refusée par le stockage.
        assertEquals(adresse, lecture.url.toString())
    }

    @Test
    fun `une adresse en clair ou illisible n'est jamais suivie si l'API est chiffree`() = runTest {
        for (lien in listOf("http://stockage.test/d1", "ftp://stockage.test/d1", "file:///data/d1", "/d1", "")) {
            val banc = banc(lien)
            try {
                banc.scolarite.documentPartage("d1")
                fail("adresse suivie : $lien")
            } catch (_: ErreurApi.ReponseIllisible) {
                assertTrue(lien, banc.versLeStockage().isEmpty())
            }
        }
    }

    @Test
    fun `une API de developpement en clair admet un stockage en clair`() = runTest {
        val moteur = MockEngine { respond(octets, HttpStatusCode.OK) }
        val client = ClientApi("http://10.0.2.2:8081", moteur, "test")
        assertArrayEquals(octets, client.fichierSigne("http://10.0.2.2:9000/d1").octets)
    }

    @Test
    fun `une adresse perimee s'explique sans accuser les droits du compte`() = runTest {
        val banc = banc(stockage = HttpStatusCode.Forbidden)
        try {
            banc.scolarite.documentPartage("d1")
            fail("lecture refusée attendue")
        } catch (erreur: ErreurApi.Refus) {
            assertEquals("DOCUMENT_LINK_REFUSED", erreur.code)
        }
    }

    private companion object {
        const val LISTE = """{"items":[
            {"id":"d1","title":"Règlement intérieur","category":"administrative","category_label":"Administratif",
             "original_filename":"reglement.pdf","mime_type":"application/pdf","can_download":true,"created_at":"2026-10-01T08:00:00Z"},
            {"id":"d2","title":" ","original_filename":"photo.jpg","mime_type":"image/jpeg","can_download":true,"created_at":"2026-10-02T08:00:00Z"},
            {"id":"d3"}]}"""
    }
}
