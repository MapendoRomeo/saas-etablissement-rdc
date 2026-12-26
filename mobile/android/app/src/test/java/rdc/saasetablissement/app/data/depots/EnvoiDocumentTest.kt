package rdc.saasetablissement.app.data.depots

import io.ktor.client.request.HttpRequestData
import io.ktor.http.HttpHeaders
import io.ktor.http.HttpMethod
import io.ktor.http.HttpStatusCode
import kotlinx.coroutines.test.StandardTestDispatcher
import kotlinx.coroutines.test.TestScope
import kotlinx.coroutines.test.runTest
import org.junit.Assert.assertArrayEquals
import org.junit.Assert.assertEquals
import org.junit.Assert.assertNotNull
import org.junit.Assert.assertNull
import org.junit.Assert.assertTrue
import org.junit.Assert.fail
import org.junit.Test
import rdc.saasetablissement.app.data.appareil.FichierADeposer
import rdc.saasetablissement.app.data.reseau.ErreurApi
import rdc.saasetablissement.app.domain.modele.AccesDocument
import rdc.saasetablissement.app.domain.modele.EntiteDocument
import rdc.saasetablissement.app.domain.modele.EtatAnalyse
import rdc.saasetablissement.app.domain.modele.SujetDocument
import rdc.saasetablissement.app.outils.BancScolaire
import rdc.saasetablissement.app.outils.EcoleDeDocuments
import rdc.saasetablissement.app.outils.EcoleDeDocuments.Moment
import rdc.saasetablissement.app.outils.refus
import rdc.saasetablissement.app.outils.texte
import rdc.saasetablissement.app.outils.versLeStockage

/** Un document part une fois et une seule, où que le réseau tombe (UX-DOC-02). */
class EnvoiDocumentTest {
    private val ecole = EcoleDeDocuments()
    private val octets = "%PDF-1.7 acte de naissance".toByteArray() + ByteArray(60_000) { it.toByte() }
    private val nouveau = NouveauDocument(
        SujetDocument(EntiteDocument.Eleve, "s1", "ILUNGA MUTOMBO Marie"),
        categorie = "school_record",
        titre = "  Bulletin de  l'an dernier 2025/2026 ",
        acces = AccesDocument.Equipe,
        fichier = FichierADeposer.preparer(octets, "acte.pdf", 1_000_000),
    )

    private fun TestScope.banc() = BancScolaire(StandardTestDispatcher(testScheduler)) { requete ->
        ecole.repondre(this, requete) ?: refus(HttpStatusCode.NotFound, "NOT_FOUND")
    }

    /** « POST documents », « PUT depot/d1 »… dans l'ordre. */
    private fun BancScolaire.gestes(): List<String> = serveur.requetes.filterNot { "/auth/" in it.url.encodedPath }
        .map { "${it.method.value} ${it.url.encodedPath.removePrefix("/api/v1/").removePrefix("/")}" }

    private suspend fun EnvoiDocument.echouer(): ErreurApi = try {
        envoyer { }
        throw AssertionError("envoi coupé attendu")
    } catch (erreur: ErreurApi) {
        erreur
    }

    private fun envoi(requete: HttpRequestData) = requete.versLeStockage && requete.method == HttpMethod.Put
    private fun reservation(requete: HttpRequestData) = requete.method == HttpMethod.Post && requete.url.encodedPath == "/api/v1/documents"
    private fun confirmation(requete: HttpRequestData) = requete.url.encodedPath.endsWith("/complete")

    @Test
    fun `la place se reserve, le fichier part sans la session, puis l'ecole verifie`() = runTest {
        val banc = banc()
        val parts = mutableListOf<Float>()

        val recu = banc.depotDocuments.envoi(nouveau).envoyer(parts::add)

        assertEquals(listOf("POST documents", "PUT depot/d1", "POST documents/d1/complete"), banc.gestes())
        assertEquals(EtatAnalyse.EnCours, recu.etat)
        val (reservation, envoi) = banc.serveur.requetes.filterNot { "/auth/" in it.url.encodedPath }
        assertEquals(
            """{"owner_type":"student","owner_id":"s1","category":"school_record","title":"Bulletin de l'an dernier 2025/2026",""" +
                """"original_filename":"Bulletin de l'an dernier 2025-2026.pdf","mime_type":"application/pdf","size_bytes":${octets.size},"access_level":"staff"}""",
            reservation.texte,
        )
        assertEquals("Bearer a1", reservation.headers[HttpHeaders.Authorization])
        assertNotNull(reservation.headers["Idempotency-Key"])
        assertNull("jeton de session envoyé au stockage", envoi.headers[HttpHeaders.Authorization])
        assertEquals("https://stockage.test/depot/d1?X-Amz-Signature=a%2Fb1", envoi.url.toString())
        assertEquals("application/pdf", envoi.body.contentType.toString())
        assertEquals("sans longueur annoncée, le stockage refuserait", octets.size.toLong(), envoi.body.contentLength)
        assertArrayEquals(octets, ecole.fiches.single().fichier)
        assertTrue("progression croissante : $parts", parts.size > 1 && parts == parts.sorted())
        assertEquals(1f, parts.last())
    }

    @Test
    fun `coupe pendant l'envoi, le fichier repart sur le meme document`() = runTest {
        val banc = banc()
        val envoi = banc.depotDocuments.envoi(nouveau)
        ecole.couper(Moment.AvantTraitement, ::envoi)
        assertTrue(envoi.echouer() is ErreurApi.Injoignable)

        envoi.envoyer { }

        assertEquals(
            listOf("POST documents", "PUT depot/d1", "POST documents/d1/complete", "PUT depot/d1", "POST documents/d1/complete"),
            banc.gestes(),
        )
        assertArrayEquals(octets, ecole.fiches.single().fichier)
    }

    @Test
    fun `un fichier arrive dont la reponse s'est perdue ne repart pas`() = runTest {
        for (perdue in listOf(::envoi, ::confirmation)) {
            ecole.fiches.clear()
            val banc = banc()
            val envoi = banc.depotDocuments.envoi(nouveau)
            ecole.couper(Moment.ReponsePerdue, perdue)
            envoi.echouer()

            assertEquals(EtatAnalyse.EnCours, envoi.envoyer { }.etat)

            assertEquals("un seul envoi du fichier", 1, banc.serveur.requetes.count(::envoi))
            assertEquals("un seul document", 1, ecole.fiches.size)
        }
    }

    @Test
    fun `une place ouverte sans que le telephone le sache est retiree avant d'en ouvrir une autre`() = runTest {
        val banc = banc()
        val envoi = banc.depotDocuments.envoi(nouveau)
        ecole.couper(Moment.ReponsePerdue, ::reservation)
        envoi.echouer()
        assertEquals(1, ecole.fiches.size)

        envoi.envoyer { }

        assertEquals(
            listOf("POST documents", "GET documents", "DELETE documents/d1", "POST documents", "PUT depot/d2", "POST documents/d2/complete"),
            banc.gestes(),
        )
        val recherche = banc.serveur.requetes.single { it.method == HttpMethod.Get }.url.parameters
        assertEquals(listOf("student", "s1", "school_record", "pending"), listOf("owner_type", "owner_id", "category", "status").map(recherche::get))
        assertEquals(listOf("d2"), ecole.fiches.map { it.id })
    }

    @Test
    fun `une place inachevee d'un autre document reste en place`() = runTest {
        val banc = banc()
        val autre = NouveauDocument(nouveau.sujet, nouveau.categorie, "Autre papier", nouveau.acces, nouveau.fichier)
        ecole.couper(Moment.AvantTraitement, ::envoi)
        banc.depotDocuments.envoi(autre).echouer()

        val envoi = banc.depotDocuments.envoi(nouveau)
        ecole.couper(Moment.ReponsePerdue, ::reservation)
        envoi.echouer()
        envoi.envoyer { }

        assertEquals(listOf("Autre papier", nouveau.titre), ecole.fiches.map { it.champ("title") })
    }

    @Test
    fun `apres quinze minutes, une nouvelle adresse remplace l'ancienne sans second document`() = runTest {
        val banc = banc()
        val envoi = banc.depotDocuments.envoi(nouveau)
        ecole.couper(Moment.AvantTraitement, ::envoi)
        envoi.echouer()
        banc.horloge.avancer(900)

        envoi.envoyer { }

        assertEquals(listOf("d2"), ecole.fiches.map { it.id })
        assertTrue("DELETE documents/d1" in banc.gestes())
    }

    @Test
    fun `une adresse que le stockage refuse est redemandee a la reprise`() = runTest {
        val banc = banc()
        val envoi = banc.depotDocuments.envoi(nouveau)
        ecole.refuser(HttpStatusCode.Forbidden, ::envoi)
        assertEquals("DOCUMENT_LINK_REFUSED", (envoi.echouer() as ErreurApi.Refus).code)

        envoi.envoyer { }

        assertEquals(listOf("d2"), ecole.fiches.map { it.id })
    }

    @Test
    fun `abandonner ne laisse rien sur le serveur, et rien a retirer apres un refus`() = runTest {
        val banc = banc()
        val coupe = banc.depotDocuments.envoi(nouveau)
        ecole.couper(Moment.AvantTraitement, ::envoi)
        coupe.echouer()
        coupe.abandonner()
        assertTrue(ecole.fiches.isEmpty())

        val inconnu = banc.depotDocuments.envoi(nouveau)
        ecole.couper(Moment.ReponsePerdue, ::reservation)
        inconnu.echouer()
        inconnu.abandonner()
        assertTrue(ecole.fiches.isEmpty())

        val refuse = banc.depotDocuments.envoi(nouveau)
        ecole.refuser(HttpStatusCode.Forbidden, ::reservation)
        refuse.echouer()
        val avant = banc.serveur.requetes.size
        refuse.abandonner()
        assertEquals("aucune requête pour rien", avant, banc.serveur.requetes.size)
    }

    @Test
    fun `une adresse en clair n'est jamais suivie`() = runTest {
        val banc = banc()
        ecole.stockage = "http"
        try {
            banc.depotDocuments.envoi(nouveau).envoyer { }
            fail("envoi en clair")
        } catch (_: ErreurApi.ReponseIllisible) {
            assertTrue(banc.serveur.requetes.none { it.versLeStockage })
        }
    }
}
