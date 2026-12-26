package rdc.saasetablissement.app.data.synchro

import kotlinx.serialization.SerialName
import kotlinx.serialization.Serializable
import kotlinx.serialization.json.JsonElement
import kotlinx.serialization.json.JsonObject
import kotlinx.serialization.json.JsonPrimitive
import kotlinx.serialization.json.booleanOrNull
import kotlinx.serialization.json.buildJsonObject
import kotlinx.serialization.json.contentOrNull
import kotlinx.serialization.json.decodeFromJsonElement
import kotlinx.serialization.json.intOrNull
import kotlinx.serialization.json.longOrNull
import kotlinx.serialization.json.put
import rdc.saasetablissement.app.data.reseau.JsonApi
import rdc.saasetablissement.app.domain.formats.Formats
import rdc.saasetablissement.app.domain.modele.CleAppel
import rdc.saasetablissement.app.domain.modele.ContenuSaisie
import rdc.saasetablissement.app.domain.modele.StatutPresence
import rdc.saasetablissement.app.domain.modele.ValeurServeur

// `POST /sync/push` (contrats-modules.md § 4.13).

@Serializable
internal data class LotSaisies(val mutations: List<MutationEnvoyee>)

@Serializable
internal data class MutationEnvoyee(
    @SerialName("client_mutation_id") val id: String,
    val type: String,
    @SerialName("base_version") val versionBase: Long?,
    @SerialName("recorded_at") val saisieA: String,
    @SerialName("payload") val charge: JsonObject,
)

@Serializable
internal data class ReponseLot(@SerialName("results") val resultats: List<ResultatMutation> = emptyList())

@Serializable
internal data class ResultatMutation(
    @SerialName("client_mutation_id") val id: String,
    val status: String,
    val version: Long? = null,
    val code: String? = null,
    @SerialName("server") val serveur: JsonElement? = null,
)

internal fun ContenuSaisie.typeMutation(): String? = when (this) {
    is ContenuSaisie.Presence -> "attendance.record"
    is ContenuSaisie.Note -> "mark.record"
    // Pas de type dédié dans le lot : l'appel se valide par son propre endpoint.
    is ContenuSaisie.ValidationAppel -> null
}

internal val ContenuSaisie.versionBase: Long?
    get() = when (this) {
        is ContenuSaisie.Presence -> versionBase
        is ContenuSaisie.Note -> versionBase
        is ContenuSaisie.ValidationAppel -> null
    }

internal fun ContenuSaisie.avecVersionBase(version: Long?): ContenuSaisie = when (this) {
    is ContenuSaisie.Presence -> copy(versionBase = version)
    is ContenuSaisie.Note -> copy(versionBase = version)
    is ContenuSaisie.ValidationAppel -> this
}

internal fun ContenuSaisie.charge(): JsonObject = when (this) {
    is ContenuSaisie.Presence -> buildJsonObject {
        appel.champs().forEach { (cle, valeur) -> put(cle, valeur) }
        put("enrollment_id", inscriptionId)
        put("status", JsonApi.encodeToJsonElement(StatutPresence.serializer(), statut))
        minutesRetard?.let { put("minutes_late", it) }
        note?.let { put("note", it) }
        motif?.let { put("reason", it) }
    }
    is ContenuSaisie.Note -> buildJsonObject {
        put("evaluation_id", evaluationId)
        put("enrollment_id", inscriptionId)
        put("score", note?.toPlainString())
        put("is_absent", absent)
        // Nul efface le commentaire ; omis, le serveur garderait l'ancien.
        put("comment", commentaire)
    }
    is ContenuSaisie.ValidationAppel -> corpsOuverture(appel)
}

/** Corps de `POST /attendance/sessions`, qui crée ou retrouve la feuille. */
internal fun corpsOuverture(appel: CleAppel): JsonObject = buildJsonObject {
    appel.champs().forEach { (cle, valeur) -> put(cle, valeur) }
}

private fun CleAppel.champs(): Map<String, String> = buildMap {
    put("class_id", classeId)
    put("date", date)
    put("session_type", typeSeance)
    demiJournee?.let { put("half_day", it) }
    creneauId?.let { put("slot_id", it) }
}

/** Le contenu exact dépend du type ; un champ inconnu ou absent n'empêche pas d'afficher le conflit. */
internal fun lireValeurServeur(element: JsonElement?): ValeurServeur? {
    val objet = element as? JsonObject ?: return null
    fun champ(cle: String) = objet[cle] as? JsonPrimitive
    val auteur = (objet["updated_by"] ?: objet["recorded_by"] ?: objet["entered_by"]) as? JsonObject
    return ValeurServeur(
        version = champ("version")?.longOrNull,
        statut = champ("status")?.let {
            runCatching { JsonApi.decodeFromJsonElement<StatutPresence>(it) }.getOrNull()
        },
        minutesRetard = champ("minutes_late")?.intOrNull,
        note = champ("score")?.contentOrNull?.toBigDecimalOrNull(),
        absent = champ("is_absent")?.booleanOrNull ?: false,
        remarque = (champ("note") ?: champ("comment"))?.contentOrNull,
        auteur = (auteur?.get("label") as? JsonPrimitive)?.contentOrNull,
        modifieA = Formats.lireInstant(
            (champ("updated_at") ?: champ("recorded_at") ?: champ("entered_at"))?.contentOrNull,
        ),
    )
}
