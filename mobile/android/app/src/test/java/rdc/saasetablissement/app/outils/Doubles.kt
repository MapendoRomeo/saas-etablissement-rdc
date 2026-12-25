package rdc.saasetablissement.app.outils

import io.ktor.client.engine.mock.MockEngine
import io.ktor.client.engine.mock.MockEngineConfig
import io.ktor.client.engine.mock.MockRequestHandleScope
import io.ktor.client.engine.mock.respond
import io.ktor.client.request.HttpRequestData
import io.ktor.client.request.HttpResponseData
import io.ktor.http.HttpStatusCode
import io.ktor.http.content.TextContent
import io.ktor.http.headersOf
import java.time.Instant
import kotlinx.coroutines.Dispatchers
import rdc.saasetablissement.app.data.reseau.ClientApi
import rdc.saasetablissement.app.data.session.DonneesLocales
import rdc.saasetablissement.app.data.session.ProprietaireLocal
import rdc.saasetablissement.app.data.session.SessionEnregistree
import rdc.saasetablissement.app.data.session.StockageSession
import rdc.saasetablissement.app.domain.Horloge

class HorlogeReglable(var instant: Instant = Instant.parse("2026-10-16T06:41:00Z")) : Horloge {
    private var millisecondes = 0L

    override fun maintenant(): Instant = instant
    override fun ecoule(): Long = millisecondes

    fun avancer(secondes: Long) {
        instant = instant.plusSeconds(secondes)
        millisecondes += secondes * 1000
    }
}

class StockageEnMemoire(
    private var session: SessionEnregistree? = null,
    private var proprietaire: ProprietaireLocal? = null,
) : StockageSession {
    val jetonsEcrits = mutableListOf<String>()

    override fun lire() = session
    override fun ecrire(session: SessionEnregistree) {
        this.session = session
        jetonsEcrits += session.jetonRafraichissement
    }

    override fun effacer() {
        session = null
    }

    override fun lireProprietaire() = proprietaire
    override fun ecrireProprietaire(proprietaire: ProprietaireLocal?) {
        this.proprietaire = proprietaire
    }
}

class DonneesEnMemoire(var saisies: Int = 0) : DonneesLocales {
    var purgesTotales = 0
    var purgesCache = 0

    override suspend fun toutEffacer() {
        purgesTotales++
        saisies = 0
    }

    override suspend fun effacerCache() {
        purgesCache++
    }

    override suspend fun nombreSaisiesNonEnvoyees() = saisies
}

/**
 * Serveur simulé : note les requêtes reçues et répond selon [reponse], sur le fil de l'appelant.
 * Par défaut il répondrait sur un fil d'arrière-plan, que `advanceUntilIdle` n'attend pas.
 */
class ServeurSimule(
    private val reponse: suspend MockRequestHandleScope.(HttpRequestData) -> HttpResponseData,
) {
    val requetes = mutableListOf<HttpRequestData>()

    val client = ClientApi(
        urlBase = "https://api.test/",
        moteur = MockEngine(
            MockEngineConfig().apply {
                dispatcher = Dispatchers.Unconfined
                addHandler { requete ->
                    requetes += requete
                    reponse(requete)
                }
            },
        ),
        agent = "SaasEtablissement/test (Android)",
    )

    fun chemins(): List<String> = requetes.map { it.url.encodedPath }
}

fun MockRequestHandleScope.json(
    corps: String,
    statut: HttpStatusCode = HttpStatusCode.OK,
    vararg entetes: Pair<String, String>,
): HttpResponseData = respond(
    content = corps,
    status = statut,
    headers = headersOf(
        "Content-Type" to listOf("application/json"),
        *entetes.map { (nom, valeur) -> nom to listOf(valeur) }.toTypedArray(),
    ),
)

fun MockRequestHandleScope.refus(
    statut: HttpStatusCode,
    code: String,
    vararg entetes: Pair<String, String>,
): HttpResponseData = json(
    """{"code":"$code","message":"interne","details":[],"request_id":"req_1","trace_id":"t"}""",
    statut,
    *entetes,
)

val HttpRequestData.texte: String get() = (body as? TextContent)?.text.orEmpty()

fun sessionOuverte(
    acces: String,
    rafraichissement: String,
    etablissement: String = "t1",
    utilisateur: String = "u1",
): String = """
    {"selection_required":false,"access_token":"$acces","refresh_token":"$rafraichissement",
     "token_type":"Bearer","expires_in":900,"refresh_expires_in":2592000,"user_id":"$utilisateur",
     "email":"jean@ecole.cd",
     "tenant":{"membership_id":"m1","tenant_id":"$etablissement","tenant_name":"École Lumière"},
     "memberships":[{"membership_id":"m1","tenant_id":"$etablissement","tenant_name":"École Lumière"}]}
""".trimIndent()
