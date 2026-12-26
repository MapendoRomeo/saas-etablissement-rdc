package rdc.saasetablissement.app.data.reseau

import io.ktor.client.HttpClient
import io.ktor.client.engine.HttpClientEngine
import io.ktor.client.plugins.HttpTimeout
import io.ktor.client.plugins.timeout
import io.ktor.client.request.HttpRequestBuilder
import io.ktor.client.request.header
import io.ktor.client.request.parameter
import io.ktor.client.request.request
import io.ktor.client.request.setBody
import io.ktor.client.statement.HttpResponse
import io.ktor.client.statement.bodyAsText
import io.ktor.client.statement.readRawBytes
import io.ktor.http.ContentType
import io.ktor.http.HttpHeaders
import io.ktor.http.HttpMethod
import io.ktor.http.HttpStatusCode
import io.ktor.http.URLParserException
import io.ktor.http.content.TextContent
import io.ktor.http.isSuccess
import java.io.IOException
import java.nio.channels.UnresolvedAddressException
import kotlinx.coroutines.CancellationException
import kotlinx.serialization.KSerializer
import kotlinx.serialization.SerializationException
import kotlinx.serialization.json.Json
import kotlinx.serialization.json.JsonArray
import kotlinx.serialization.json.JsonElement
import kotlinx.serialization.json.JsonObject
import kotlinx.serialization.json.JsonPrimitive
import kotlinx.serialization.json.contentOrNull
import rdc.saasetablissement.app.domain.modele.AdresseEnvoi

/** Requête à destination de l'API ; [chemin] est relatif à la racine du serveur. */
data class RequeteApi(
    val methode: HttpMethod,
    val chemin: String,
    val parametres: Map<String, String?> = emptyMap(),
    val corps: String? = null,
    val cleIdempotence: String? = null,
    /** Empreinte de la copie détenue : le serveur répond sans corps si rien n'a changé. */
    val empreinte: String? = null,
    /** Preuve d'une identité confirmée à l'instant, exigée par les actions sensibles. */
    val confirmation: String? = null,
)

/** [corps] est nul si la copie désignée par l'empreinte est toujours à jour (`304`). */
class ReponseApi(val corps: String?, val empreinte: String?)

/** Fichier lu hors de l'API, à une adresse signée ; [type] est celui qu'annonce le stockage. */
class FichierRecu(val octets: ByteArray, val type: String?)

/** Les champs ajoutés par une API plus récente sont ignorés (mobile N-1, architecture § 12.4). */
val JsonApi: Json = Json {
    ignoreUnknownKeys = true
    explicitNulls = false
    encodeDefaults = true
    coerceInputValues = true
}

/** Client HTTP bas niveau : émet une requête et ramène tout échec à une [ErreurApi]. */
class ClientApi(
    urlBase: String,
    moteur: HttpClientEngine,
    private val agent: String,
) {
    private val racine = urlBase.trimEnd('/')

    private val http = HttpClient(moteur) {
        expectSuccess = false
        followRedirects = false
        install(HttpTimeout) {
            connectTimeoutMillis = 10_000
            socketTimeoutMillis = 25_000
            requestTimeoutMillis = 40_000
        }
    }

    suspend fun texte(requete: RequeteApi, jeton: String? = null): String =
        executer(requete, jeton) { it.bodyAsText() }

    suspend fun reponse(requete: RequeteApi, jeton: String? = null): ReponseApi =
        executer(requete, jeton) {
            ReponseApi(
                corps = if (it.status == HttpStatusCode.NotModified) null else it.bodyAsText(),
                empreinte = it.headers[HttpHeaders.ETag],
            )
        }

    suspend fun octets(requete: RequeteApi, jeton: String? = null): ByteArray =
        executer(requete, jeton) { it.readRawBytes() }

    /**
     * Lit un fichier à l'adresse signée que l'API a donnée. Elle vaut autorisation : le jeton
     * de session n'est pas envoyé au stockage. Une adresse en clair n'est admise que si l'API
     * l'est elle-même, sur un poste de développement.
     */
    suspend fun fichierSigne(adresse: String): FichierRecu {
        val reponse = auStockage(adresse) { method = HttpMethod.Get }
        return joindre { FichierRecu(reponse.readRawBytes(), reponse.headers[HttpHeaders.ContentType]) }
    }

    /**
     * Dépose un fichier à l'adresse signée que l'API a donnée, aux mêmes conditions que [fichierSigne].
     * [progression] reçoit la part réellement partie, de 0 à 1.
     */
    suspend fun deposerSigne(envoi: AdresseEnvoi, octets: ByteArray, type: String, progression: (Float) -> Unit) {
        auStockage(envoi.url) {
            method = HttpMethod.Put
            // Un réseau lent met des minutes à envoyer une photo : seul un silence arrête l'envoi.
            timeout {
                requestTimeoutMillis = DUREE_ENVOI_MS
                socketTimeoutMillis = SILENCE_ENVOI_MS
            }
            envoi.entetes.filterKeys { !it.equals(HttpHeaders.ContentType, ignoreCase = true) }.forEach { (nom, valeur) -> header(nom, valeur) }
            setBody(CorpsSuivi(octets, ContentType.parse(type), progression))
        }
    }

    /** Hors de l'API, à une adresse qu'elle a signée : le jeton de session ne l'accompagne jamais. */
    private suspend fun auStockage(adresse: String, demande: HttpRequestBuilder.() -> Unit): HttpResponse {
        if (!adresseAdmise(adresse)) throw ErreurApi.ReponseIllisible()
        return joindre {
            val reponse = try {
                http.request(adresse) {
                    header(HttpHeaders.UserAgent, agent)
                    demande()
                }
            } catch (erreur: URLParserException) {
                throw ErreurApi.ReponseIllisible(erreur)
            }
            // Le stockage répond en XML et ses codes ne disent rien des droits du compte.
            if (reponse.status.value >= 500) throw ErreurApi.ServeurEnPanne(reponse.status.value)
            if (!reponse.status.isSuccess()) throw ErreurApi.Refus(reponse.status.value, code = "DOCUMENT_LINK_REFUSED")
            reponse
        }
    }

    private fun adresseAdmise(adresse: String): Boolean =
        adresse.startsWith("https://", ignoreCase = true) ||
            (adresse.startsWith("http://", ignoreCase = true) && racine.startsWith("http://", ignoreCase = true))

    private suspend fun <T> executer(
        requete: RequeteApi,
        jeton: String?,
        lire: suspend (HttpResponse) -> T,
    ): T {
        if (racine.isEmpty()) throw ErreurApi.Injoignable()
        return joindre {
            val reponse = http.request(racine + requete.chemin) {
                method = requete.methode
                header(HttpHeaders.UserAgent, agent)
                header(HttpHeaders.Accept, "application/json")
                header(HttpHeaders.AcceptLanguage, "fr")
                jeton?.let { header(HttpHeaders.Authorization, "Bearer $it") }
                requete.cleIdempotence?.let { header("Idempotency-Key", it) }
                requete.empreinte?.let { header(HttpHeaders.IfNoneMatch, it) }
                requete.confirmation?.let { header("X-Step-Up-Token", it) }
                requete.parametres.forEach { (nom, valeur) -> valeur?.let { parameter(nom, it) } }
                requete.corps?.let { setBody(TextContent(it, ContentType.Application.Json)) }
            }
            val inchangee = reponse.status == HttpStatusCode.NotModified && requete.empreinte != null
            if (reponse.status.isSuccess() || inchangee) return@joindre lire(reponse)
            throw erreurDepuis(
                statut = reponse.status.value,
                corps = reponse.bodyAsText(),
                attendre = reponse.headers[HttpHeaders.RetryAfter],
                reference = reponse.headers["x-request-id"],
            )
        }
    }

    private suspend fun <T> joindre(appel: suspend () -> T): T = try {
        appel()
    } catch (erreur: CancellationException) {
        throw erreur
    } catch (erreur: ErreurApi) {
        throw erreur
    } catch (erreur: IOException) {
        throw ErreurApi.Injoignable(erreur)
    } catch (erreur: UnresolvedAddressException) {
        throw ErreurApi.Injoignable(erreur)
    }

    private companion object {
        /** Durée de vie de l'adresse signée. */
        const val DUREE_ENVOI_MS = 15 * 60_000L

        /** Le temps que les derniers octets, déjà confiés au téléphone, quittent un réseau très lent. */
        const val SILENCE_ENVOI_MS = 120_000L
    }
}

/** Décode une réponse ; un contrat inattendu devient une erreur typée, jamais un plantage. */
fun <T> decoder(serialiseur: KSerializer<T>, texte: String): T = try {
    JsonApi.decodeFromString(serialiseur, texte)
} catch (erreur: SerializationException) {
    throw ErreurApi.ReponseIllisible(erreur)
} catch (erreur: IllegalArgumentException) {
    throw ErreurApi.ReponseIllisible(erreur)
}

internal fun erreurDepuis(
    statut: Int,
    corps: String,
    attendre: String?,
    reference: String?,
): ErreurApi {
    val objet = try {
        JsonApi.parseToJsonElement(corps) as? JsonObject
    } catch (_: SerializationException) {
        null
    }
    val ref = objet?.texte("request_id") ?: reference
    if (statut >= 500) return ErreurApi.ServeurEnPanne(statut, ref)
    return ErreurApi.Refus(
        statut = statut,
        code = objet?.texte("code") ?: "HTTP_$statut",
        details = (objet?.get("details") as? JsonArray).orEmpty().mapNotNull(::detailLisible),
        reference = ref,
        attendreSecondes = attendre?.trim()?.toIntOrNull()?.takeIf { it > 0 },
        corps = corps,
    )
}

private fun JsonObject.texte(cle: String): String? = (get(cle) as? JsonPrimitive)?.contentOrNull

private fun detailLisible(element: JsonElement): String? = when (element) {
    is JsonPrimitive -> element.contentOrNull
    is JsonObject -> element.texte("message")
    is JsonArray -> null
}
