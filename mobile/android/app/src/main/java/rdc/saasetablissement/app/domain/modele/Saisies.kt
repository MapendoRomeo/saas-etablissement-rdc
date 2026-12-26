@file:UseSerializers(SerialiseurDecimal::class)

package rdc.saasetablissement.app.domain.modele

import java.math.BigDecimal
import java.time.Instant
import kotlinx.serialization.SerialName
import kotlinx.serialization.Serializable
import kotlinx.serialization.UseSerializers

/** États d'une saisie, noms persistés (architecture § 10.2). */
enum class StatutSaisie(val code: String) {
    EnAttente("PENDING"),
    EnCours("SYNCING"),
    Envoyee("SYNCED"),
    Refusee("FAILED"),
    Conflit("CONFLICT"),
    ;

    /** L'utilisateur doit décider : rien ne se débloquera tout seul. */
    val aTraiter: Boolean get() = this == Refusee || this == Conflit

    companion object {
        fun depuis(code: String): StatutSaisie = entries.firstOrNull { it.code == code } ?: EnAttente
    }
}

/** Appel d'une classe à un moment donné. */
@Serializable
data class CleAppel(
    val classeId: String,
    val date: String,
    val typeSeance: String = JOURNEE,
    val demiJournee: String? = null,
    val creneauId: String? = null,
) {
    val cle: String
        get() = listOf("appel", classeId, date, typeSeance, demiJournee ?: "-", creneauId ?: "-")
            .joinToString("/")

    companion object {
        const val JOURNEE = "daily"
        const val DEMI_JOURNEE = "half_day"
        const val COURS = "course"
    }
}

/**
 * Contenu d'une saisie hors ligne, chiffré sur l'appareil. Les libellés servent
 * au centre de synchronisation, qui doit rester lisible sans réseau.
 */
@Serializable
sealed interface ContenuSaisie {
    /** Objet modifié ; deux saisies de même cible partent l'une après l'autre. */
    val cible: String

    /** Feuille d'appel ou évaluation à laquelle la saisie appartient. */
    val groupe: String

    @Serializable
    @SerialName("presence")
    data class Presence(
        val appel: CleAppel,
        val classe: String,
        val inscriptionId: String,
        val eleve: String,
        val statut: StatutPresence,
        val minutesRetard: Int? = null,
        val note: String? = null,
        val versionBase: Long? = null,
        /** Moment de l'appel avec les mots de l'utilisateur ; nul pour la journée entière. */
        val moment: String? = null,
        /** Raison d'une correction, exigée dès que l'appel est validé (BR-ATT-04). */
        val motif: String? = null,
    ) : ContenuSaisie {
        override val groupe: String get() = appel.cle
        override val cible: String get() = "$groupe/$inscriptionId"
    }

    @Serializable
    @SerialName("note")
    data class Note(
        val evaluationId: String,
        val evaluation: String,
        val inscriptionId: String,
        val eleve: String,
        val note: BigDecimal?,
        val absent: Boolean = false,
        val commentaire: String? = null,
        val versionBase: Long? = null,
    ) : ContenuSaisie {
        override val groupe: String get() = groupeDe(evaluationId)
        override val cible: String get() = "$groupe/$inscriptionId"

        companion object {
            fun groupeDe(evaluationId: String) = "note/$evaluationId"
        }
    }

    /** Validation de l'appel, envoyée une fois toutes ses lignes acceptées. */
    @Serializable
    @SerialName("validation_appel")
    data class ValidationAppel(
        val appel: CleAppel,
        val classe: String,
        val moment: String? = null,
    ) : ContenuSaisie {
        override val groupe: String get() = appel.cle
        override val cible: String get() = "$groupe/validation"
    }
}

data class Saisie(
    val id: String,
    val contenu: ContenuSaisie,
    val statut: StatutSaisie,
    val creeA: Instant,
    val tentatives: Int = 0,
    val prochainEssaiA: Instant? = null,
    val erreur: String? = null,
    val serveur: ValeurServeur? = null,
    val versionServeur: Long? = null,
    val envoyeeA: Instant? = null,
)

/** Valeur détenue par le serveur lors d'un conflit. */
data class ValeurServeur(
    val version: Long?,
    val statut: StatutPresence? = null,
    val minutesRetard: Int? = null,
    val note: BigDecimal? = null,
    val absent: Boolean = false,
    /** Remarque d'une présence ou commentaire d'une note. */
    val remarque: String? = null,
    val auteur: String? = null,
    val modifieA: Instant? = null,
) {
    /**
     * La saisie réécrite avec la valeur du serveur ; une note vide en est une. Nul
     * si elle ne se renvoie pas.
     */
    fun commeContenu(local: ContenuSaisie): ContenuSaisie? = when (local) {
        is ContenuSaisie.Presence -> statut?.let {
            local.copy(statut = it, minutesRetard = minutesRetard, note = remarque, versionBase = version)
        }
        is ContenuSaisie.Note ->
            local.copy(note = note, absent = absent, commentaire = remarque, versionBase = version)
        is ContenuSaisie.ValidationAppel -> null
    }
}
