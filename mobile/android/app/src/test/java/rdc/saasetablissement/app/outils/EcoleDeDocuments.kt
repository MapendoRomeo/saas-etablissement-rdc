package rdc.saasetablissement.app.outils

import io.ktor.client.engine.mock.MockRequestHandleScope
import io.ktor.client.engine.mock.respond
import io.ktor.client.engine.mock.toByteArray
import io.ktor.client.request.HttpRequestData
import io.ktor.client.request.HttpResponseData
import io.ktor.http.HttpMethod
import io.ktor.http.HttpStatusCode
import java.io.IOException
import java.util.concurrent.CopyOnWriteArrayList
import kotlinx.coroutines.CompletableDeferred
import kotlinx.serialization.json.Json
import kotlinx.serialization.json.JsonObject
import kotlinx.serialization.json.contentOrNull
import kotlinx.serialization.json.jsonObject
import kotlinx.serialization.json.jsonPrimitive

/**
 * Ce que l'API et le stockage gardent d'un document déposé (module-document, `televersement.rs`), coupures de réseau
 * comprises : c'est ici que se compte un doublon.
 */
class EcoleDeDocuments {
    class Fiche(val id: String, val demande: JsonObject) {
        @Volatile var fichier: ByteArray? = null

        @Volatile var etat = "awaiting_upload"

        @Volatile var message = "Le fichier n'a pas encore été reçu."

        fun champ(nom: String): String? = demande[nom]?.jsonPrimitive?.contentOrNull
    }

    enum class Moment { AvantTraitement, ReponsePerdue }

    val fiches = CopyOnWriteArrayList<Fiche>()

    @Volatile var reglages = REGLAGES

    /** Protocole des adresses signées. */
    @Volatile var stockage = "https"

    /** Retient le fichier en route tant qu'elle n'a pas abouti. */
    @Volatile var envoiRetenu: CompletableDeferred<Unit>? = null

    private var ouverts = 0
    private var coupure: Pair<Moment, (HttpRequestData) -> Boolean>? = null
    private var refus: Pair<HttpStatusCode, (HttpRequestData) -> Boolean>? = null

    /** Le réseau tombe à la prochaine requête visée, avant ou après que le serveur l'a traitée. */
    fun couper(moment: Moment, requete: (HttpRequestData) -> Boolean) {
        coupure = moment to requete
    }

    fun refuser(statut: HttpStatusCode, requete: (HttpRequestData) -> Boolean) {
        refus = statut to requete
    }

    /** Résultat de l'analyse, que l'application vient relire. */
    fun analyser(etat: String, message: String) = fiches.forEach {
        it.etat = etat
        it.message = message
    }

    /** Nul si la requête ne concerne pas les documents. */
    suspend fun repondre(portee: MockRequestHandleScope, requete: HttpRequestData): HttpResponseData? {
        if (requete.url.host != "stockage.test" && !requete.url.encodedPath.startsWith("/api/v1/documents")) return null
        val coupee = coupure?.takeIf { (_, visee) -> visee(requete) }?.first
        if (coupee != null) coupure = null
        if (coupee == Moment.AvantTraitement) throw IOException("réseau coupé")
        val refusee = refus?.takeIf { (_, visee) -> visee(requete) }?.first
        if (refusee != null) {
            refus = null
            return portee.refus(refusee, "FORBIDDEN")
        }
        val reponse = portee.traiter(requete)
        if (coupee == Moment.ReponsePerdue) throw IOException("réponse perdue")
        return reponse
    }

    private suspend fun MockRequestHandleScope.traiter(requete: HttpRequestData): HttpResponseData {
        val segments = requete.url.encodedPath.split('/').filter(String::isNotEmpty)
        if (requete.url.host == "stockage.test") {
            val fiche = fiches.firstOrNull { it.id == segments.last() } ?: return refus(HttpStatusCode.NotFound, "NoSuchKey")
            envoiRetenu?.await()
            fiche.fichier = requete.body.toByteArray()
            return respond("", HttpStatusCode.OK)
        }
        val id = segments.getOrNull(3)
        val fiche = fiches.firstOrNull { it.id == id }
        return when {
            id == "settings" -> json(reglages)
            id == null && requete.method == HttpMethod.Post -> ouvrir(requete)
            id == null -> json(
                fiches.filter { fiche ->
                    listOf("owner_type", "owner_id", "category").all { nom ->
                        requete.url.parameters[nom] == null || requete.url.parameters[nom] == fiche.champ(nom)
                    } && (requete.url.parameters["status"] != "pending" || fiche.etat == "awaiting_upload")
                }.let { """{"items":[${it.joinToString(",", transform = ::enJson)}],"page":1,"page_size":100,"total":${it.size}}""" },
            )
            fiche == null -> refus(HttpStatusCode.NotFound, "NOT_FOUND")
            requete.method == HttpMethod.Delete -> {
                fiches -= fiche
                respond("", HttpStatusCode.NoContent)
            }
            segments.last() == "complete" -> confirmer(fiche)
            segments.last() == "scan" -> {
                fiche.etat = "pending"
                json(enJson(fiche))
            }
            else -> json(enJson(fiche))
        }
    }

    private fun MockRequestHandleScope.ouvrir(requete: HttpRequestData): HttpResponseData {
        val fiche = Fiche("d${++ouverts}", Json.parseToJsonElement(requete.texte).jsonObject)
        fiches += fiche
        return json(
            """{"document":${enJson(fiche)},"upload":{"method":"PUT","url":"$stockage://stockage.test/depot/${fiche.id}?X-Amz-Signature=a%2Fb$ouverts",
                "headers":{"Content-Type":"${fiche.champ("mime_type")}"},"expires_in":900}}""",
            HttpStatusCode.Created,
        )
    }

    private fun MockRequestHandleScope.confirmer(fiche: Fiche): HttpResponseData {
        if (fiche.fichier == null) return refus(HttpStatusCode.Conflict, "UPLOAD_MISSING")
        if (fiche.etat == "awaiting_upload") {
            fiche.etat = "pending"
            fiche.message = "Analyse antivirus en cours."
        }
        return json(enJson(fiche))
    }

    private fun enJson(fiche: Fiche): String = """{"id":"${fiche.id}","title":"${fiche.champ("title")}","category":"${fiche.champ("category")}",
        "category_label":"Dossier scolaire","original_filename":"${fiche.champ("original_filename")}","mime_type":"${fiche.champ("mime_type")}",
        "size_bytes":${fiche.champ("size_bytes")},"access_level":"${fiche.champ("access_level") ?: "restricted"}",
        "sensitive":${fiche.champ("access_level") == null},"status":"x","scan":{"state":"${fiche.etat}","message":"${fiche.message}"},
        "owner":{"type":"${fiche.champ("owner_type")}","id":"${fiche.champ("owner_id")}","label":"ILUNGA MUTOMBO Marie","year_id":null},
        "created_at":"2026-10-16T06:41:00Z","can_download":${fiche.etat == "clean"},"can_delete":true,"can_rescan":${fiche.etat == "failed"}}"""

    companion object {
        const val REGLAGES = """{"max_size_bytes":20971520,"mime_types":[{"code":"application/pdf","label":"PDF"}],
            "categories":[
             {"code":"identity","label":"Pièce d'identité","owner_types":["student","employee"],"sensitive":true},
             {"code":"school_record","label":"Dossier scolaire","owner_types":["student"],"sensitive":false},
             {"code":"regulation","label":"Règlement ou circulaire","owner_types":["school","class"],"sensitive":false},
             {"code":"other","label":"Autre document","owner_types":[],"sensitive":false}],
            "storage_available":true,"scanner_available":true}"""
    }
}

val HttpRequestData.versLeStockage: Boolean get() = url.host == "stockage.test"
