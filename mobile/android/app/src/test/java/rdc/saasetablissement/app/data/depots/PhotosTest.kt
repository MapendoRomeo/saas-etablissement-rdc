package rdc.saasetablissement.app.data.depots

import io.ktor.client.engine.mock.respond
import io.ktor.http.HttpStatusCode
import java.io.IOException
import kotlinx.coroutines.flow.last
import kotlinx.coroutines.test.StandardTestDispatcher
import kotlinx.coroutines.test.TestScope
import kotlinx.coroutines.test.runTest
import org.junit.Assert.assertArrayEquals
import org.junit.Assert.assertEquals
import org.junit.Assert.assertFalse
import org.junit.Assert.assertNull
import org.junit.Assert.assertTrue
import org.junit.Test
import rdc.saasetablissement.app.outils.BancScolaire
import rdc.saasetablissement.app.outils.json
import rdc.saasetablissement.app.outils.refus

/** Photo d'un élève sur le téléphone (FR-STD-001) : lue une fois, chiffrée, et partie avec la session. */
class PhotosTest {
    private val image = byteArrayOf(-1, -40, -1, -32, 1, 2, 3)
    private var enLigne = true
    private var photo = HttpStatusCode.OK
    private var versions = mapOf("s1" to "v1", "s2" to "v2")

    private fun TestScope.banc() = BancScolaire(StandardTestDispatcher(testScheduler)) { requete ->
        if (!enLigne) throw IOException("hors ligne")
        when {
            requete.url.encodedPath == "/api/v1/students/photos" -> json(
                versions.entries.joinToString(",", """{"items":[""", "]}") { """{"student_id":"${it.key}","photo_version":"${it.value}"}""" },
            )
            photo == HttpStatusCode.OK || photo == HttpStatusCode.NoContent ->
                respond(if (photo == HttpStatusCode.OK) image else ByteArray(0), photo)
            else -> refus(photo, "NOT_FOUND")
        }
    }

    private fun BancScolaire.lectures(eleve: String) = serveur.chemins().count { it == "/api/v1/students/$eleve/photo" }

    private fun BancScolaire.gardees() = documents.lignes.value.map { it.cle }.filter { it.endsWith("/photo") }

    @Test
    fun `une photo se lit une fois par version, puis sans reseau`() = runTest {
        val banc = banc()
        banc.session.demarrer()
        assertArrayEquals(image, banc.photos.image("s1", "v1"))
        enLigne = false
        assertArrayEquals(image, banc.photos.image("s1", "v1"))
        assertNull("remplacée par l'école, l'ancienne ne se montre plus", banc.photos.image("s1", "v1b"))
        enLigne = true
        banc.photos.image("s1", "v1b")
        assertEquals(2 + 1, banc.lectures("s1"))
        assertFalse("image en clair dans la base", banc.documents.lignes.value.any { it.contenu.contentEquals(image) })
    }

    @Test
    fun `une classe dit qui a une photo, et une photo retiree quitte l'appareil`() = runTest {
        val banc = banc()
        banc.session.demarrer()
        assertEquals(versions, banc.photos.deLaClasse("c1").last().valeur)
        assertEquals("c1", banc.serveur.requetes.last().url.parameters["class_id"])
        banc.photos.image("s1", "v1")
        banc.photos.image("s2", "v2")

        versions = mapOf("s1" to "v1")
        assertEquals(versions, banc.photos.deLaClasse("c1").last().valeur)
        assertEquals(listOf("/api/v1/students/s1/photo"), banc.gardees())

        // Sans réseau, la classe garde ce qu'elle savait, et rien ne s'efface.
        enLigne = false
        assertEquals(versions, banc.photos.deLaClasse("c1").last().valeur)
        assertEquals(1, banc.gardees().size)
    }

    @Test
    fun `sans photo, ou hors du perimetre, il reste les initiales et aucune copie`() = runTest {
        for (reponse in listOf(HttpStatusCode.NoContent, HttpStatusCode.NotFound, HttpStatusCode.ServiceUnavailable)) {
            val banc = banc()
            banc.session.demarrer()
            photo = reponse
            assertNull("$reponse", banc.photos.image("s1", "v1"))
            assertTrue(banc.gardees().isEmpty())
        }
    }

    @Test
    fun `un acces retire efface la photo deja vue`() = runTest {
        val banc = banc()
        banc.session.demarrer()
        banc.photos.image("s1", "v1")
        photo = HttpStatusCode.NotFound
        assertNull(banc.photos.image("s1", "v2"))
        assertTrue(banc.gardees().isEmpty())
    }

    @Test
    fun `la deconnexion pendant la lecture n'ecrit rien`() = runTest {
        val banc = banc()
        banc.session.demarrer()
        banc.documents.pendantEcriture = { banc.session.deconnecter() }
        banc.photos.image("s1", "v1")
        assertTrue(banc.gardees().isEmpty())
    }
}
