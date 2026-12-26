@file:UseSerializers(SerialiseurDecimal::class)

package rdc.saasetablissement.app.data.synchro

import java.math.BigDecimal
import kotlinx.serialization.SerialName
import kotlinx.serialization.Serializable
import kotlinx.serialization.UseSerializers
import rdc.saasetablissement.app.domain.modele.CleAppel
import rdc.saasetablissement.app.domain.modele.Evaluation
import rdc.saasetablissement.app.domain.modele.RefEleve
import rdc.saasetablissement.app.domain.modele.SerialiseurDecimal
import rdc.saasetablissement.app.domain.modele.StatutPresence

// `GET /sync/pull` (contrats-modules.md § 4.13), et ce que l'appareil en garde.

@Serializable
internal data class PageTiree(
    @SerialName("cursor") val curseur: String? = null,
    @SerialName("has_more") val suite: Boolean = false,
    /** Un accès a été retiré : l'appareil efface ce qu'il détient. */
    @SerialName("revoked") val retiree: Boolean = false,
    val classes: List<ClasseTiree> = emptyList(),
    @SerialName("students") val eleves: List<EleveTire> = emptyList(),
    val evaluations: List<Evaluation> = emptyList(),
    @SerialName("sessions") val seances: List<SeanceTiree> = emptyList(),
    @SerialName("attendance") val presences: List<PresenceTiree> = emptyList(),
    @SerialName("marks") val notes: List<NoteTiree> = emptyList(),
    @SerialName("deleted") val supprimes: List<Suppression> = emptyList(),
)

@Serializable
internal data class ClasseTiree(
    val id: String,
    @SerialName("display_name") val nom: String,
    val status: String? = null,
)

@Serializable
internal data class EleveTire(
    @SerialName("enrollment_id") val inscriptionId: String,
    @SerialName("class_id") val classeId: String,
    @SerialName("student") val eleve: RefEleve,
    @SerialName("gender") val sexe: String? = null,
    /** Faux pour un élève sorti de la classe, livré une dernière fois. */
    @SerialName("active") val actif: Boolean = true,
)

@Serializable
internal data class SeanceTiree(
    val id: String,
    @SerialName("class_id") val classeId: String,
    val date: String,
    @SerialName("session_type") val typeSeance: String = CleAppel.JOURNEE,
    @SerialName("half_day") val demiJournee: String? = null,
    @SerialName("slot_id") val creneauId: String? = null,
    val status: String,
) {
    val appel: CleAppel get() = CleAppel(classeId, date, typeSeance, demiJournee, creneauId)
}

@Serializable
internal data class PresenceTiree(
    @SerialName("class_id") val classeId: String,
    val date: String,
    @SerialName("session_type") val typeSeance: String = CleAppel.JOURNEE,
    @SerialName("half_day") val demiJournee: String? = null,
    @SerialName("slot_id") val creneauId: String? = null,
    @SerialName("enrollment_id") val inscriptionId: String,
    val status: StatutPresence? = null,
    @SerialName("minutes_late") val minutesRetard: Int? = null,
    val note: String? = null,
    val version: Long? = null,
) {
    val appel: CleAppel get() = CleAppel(classeId, date, typeSeance, demiJournee, creneauId)
}

@Serializable
internal data class NoteTiree(
    @SerialName("evaluation_id") val evaluationId: String,
    @SerialName("enrollment_id") val inscriptionId: String,
    @SerialName("score") val note: BigDecimal? = null,
    @SerialName("is_absent") val absent: Boolean = false,
    @SerialName("comment") val commentaire: String? = null,
    val status: String? = null,
    val version: Long? = null,
)

@Serializable
internal data class Suppression(val type: String, val id: String)

/** Position atteinte, et date jusqu'à laquelle chaque partie de la copie est sûre d'être à jour. */
@Serializable
internal data class EtatCopie(
    val curseur: String? = null,
    /** Classes et élèves. */
    val elevesA: Long? = null,
    /** Évaluations et feuilles d'appel. */
    val seancesA: Long? = null,
    /** Statuts de chaque appel et notes. */
    val entiereA: Long? = null,
)
