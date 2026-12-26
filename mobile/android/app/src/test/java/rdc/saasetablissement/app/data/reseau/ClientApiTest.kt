package rdc.saasetablissement.app.data.reseau

import io.ktor.http.HttpMethod
import io.ktor.http.HttpStatusCode
import java.io.IOException
import java.net.UnknownHostException
import kotlinx.coroutines.test.runTest
import org.junit.Assert.assertEquals
import org.junit.Assert.assertFalse
import org.junit.Assert.assertNull
import org.junit.Assert.assertTrue
import org.junit.Test
import rdc.saasetablissement.app.outils.ServeurSimule
import rdc.saasetablissement.app.outils.json
import rdc.saasetablissement.app.outils.refus
import rdc.saasetablissement.app.outils.texte

class ClientApiTest {
    private val lecture = RequeteApi(HttpMethod.Get, "/api/v1/me")

    private suspend fun erreurDe(serveur: ServeurSimule): ErreurApi =
        runCatching { serveur.client.texte(lecture, "jeton") }.exceptionOrNull() as ErreurApi

    @Test
    fun `la requete porte le jeton, la cle d'idempotence et le corps`() = runTest {
        val serveur = ServeurSimule { json("{}") }

        serveur.client.texte(
            RequeteApi(
                HttpMethod.Post,
                "/api/v1/sync/push",
                parametres = mapOf("page" to "2", "absent" to null),
                corps = """{"a":1}""",
                cleIdempotence = "cle-0001",
            ),
            jeton = "abc",
        )

        val requete = serveur.requetes.single()
        assertEquals("https://api.test/api/v1/sync/push?page=2", requete.url.toString())
        assertEquals("Bearer abc", requete.headers["Authorization"])
        assertEquals("cle-0001", requete.headers["Idempotency-Key"])
        assertEquals("""{"a":1}""", requete.texte)
        assertTrue(requete.headers["User-Agent"].orEmpty().contains("Android"))
    }

    @Test
    fun `un refus conserve code, details, reference et delai`() = runTest {
        val serveur = ServeurSimule {
            json(
                """{"code":"TOO_MANY_ATTEMPTS","message":"x","details":["email : invalide"],"request_id":"req_9"}""",
                HttpStatusCode.TooManyRequests,
                "Retry-After" to "20",
            )
        }

        val erreur = erreurDe(serveur) as ErreurApi.Refus

        assertEquals(429, erreur.statut)
        assertEquals("TOO_MANY_ATTEMPTS", erreur.code)
        assertEquals(listOf("email : invalide"), erreur.details)
        assertEquals("req_9", erreur.reference)
        assertEquals(20, erreur.attendreSecondes)
        assertTrue(erreur.estTemporaire)
        assertEquals("Trop de tentatives. Réessayez dans 20 secondes.", erreur.enMessage().texte)
    }

    @Test
    fun `une erreur 5xx ou une page HTML devient une panne reessayable`() = runTest {
        val panne = erreurDe(ServeurSimule { json("<html>502</html>", HttpStatusCode.BadGateway) })
        assertTrue(panne is ErreurApi.ServeurEnPanne)
        assertTrue(panne.estTemporaire)
    }

    @Test
    fun `une absence de reseau devient Injoignable`() = runTest {
        for (cause in listOf(UnknownHostException("api"), IOException("coupure"))) {
            val erreur = erreurDe(ServeurSimule { throw cause })
            assertTrue(erreur is ErreurApi.Injoignable)
            assertTrue(erreur.enMessage().horsLigne)
        }
    }

    @Test
    fun `une reponse d'un autre contrat ne fait pas planter l'application`() {
        val erreur = runCatching {
            decoder(kotlinx.serialization.serializer<Map<String, Int>>(), """{"a":"texte"}""")
        }.exceptionOrNull()
        assertTrue(erreur is ErreurApi.ReponseIllisible)
        assertFalse((erreur as ErreurApi).estTemporaire)
    }

    @Test
    fun `sans URL configuree, aucune requete n'est emise`() = runTest {
        val client = ClientApi("", io.ktor.client.engine.mock.MockEngine { error("appel inattendu") }, "test")
        assertTrue(runCatching { client.texte(lecture) }.exceptionOrNull() is ErreurApi.Injoignable)
    }

    @Test
    fun `le message du serveur n'est jamais affiche tel quel`() = runTest {
        val connu = erreurDe(ServeurSimule { refus(HttpStatusCode.Forbidden, "FORBIDDEN") }).enMessage()
        assertEquals("Votre rôle ne permet pas cette action. Contactez la direction.", connu.texte)
        assertEquals("req_1", connu.reference)

        val inconnu = erreurDe(ServeurSimule { refus(HttpStatusCode.Conflict, "CODE_FUTUR") }).enMessage()
        assertEquals("Modification concurrente", inconnu.titre)
        assertEquals("req_1", inconnu.reference)

        val module = erreurDe(ServeurSimule { refus(HttpStatusCode.Forbidden, "MODULE_NOT_SUBSCRIBED") }).enMessage()
        assertTrue("le rôle n'est pas en cause : ${module.texte}", "abonnement" in module.texte)
        val altere = erreurDe(ServeurSimule { refus(HttpStatusCode.Conflict, "REPORTCARD_ALTERED") }).enMessage()
        assertEquals("Bulletin non délivré", altere.titre)

        val saisie = erreurDe(ServeurSimule { refus(HttpStatusCode.Unauthorized, "INVALID_CREDENTIALS") }).enMessage()
        assertNull(saisie.reference)
    }

    @Test
    fun `les details de validation perdent leur nom de champ technique`() {
        assertEquals("L'adresse est obligatoire.", libelleDetail("email : L'adresse est obligatoire."))
        assertEquals("Attention : rien", libelleDetail("Attention : rien"))
        assertEquals("sans séparateur", libelleDetail("sans séparateur"))
    }

    @Test
    fun `les durees d'attente sont lisibles`() {
        assertEquals("une seconde", dureeLisible(1))
        assertEquals("45 secondes", dureeLisible(45))
        assertEquals("une minute", dureeLisible(60))
        assertEquals("5 minutes", dureeLisible(300))
        assertEquals("3 minutes", dureeLisible(121))
    }
}
