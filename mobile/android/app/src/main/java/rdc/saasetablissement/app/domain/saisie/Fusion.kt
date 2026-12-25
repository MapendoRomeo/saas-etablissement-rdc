package rdc.saasetablissement.app.domain.saisie

import java.math.BigDecimal
import java.time.Instant
import rdc.saasetablissement.app.domain.formats.Formats
import rdc.saasetablissement.app.domain.modele.ContenuSaisie
import rdc.saasetablissement.app.domain.modele.FeuilleNotes
import rdc.saasetablissement.app.domain.modele.FeuillePresence
import rdc.saasetablissement.app.domain.modele.RefEleve
import rdc.saasetablissement.app.domain.modele.Saisie
import rdc.saasetablissement.app.domain.modele.StatutPresence
import rdc.saasetablissement.app.domain.modele.StatutSaisie

data class LigneAppel(
    val inscriptionId: String,
    val eleve: RefEleve,
    val statut: StatutPresence? = null,
    val minutesRetard: Int? = null,
    val note: String? = null,
    val version: Long? = null,
    /** Saisie locale que le serveur n'a pas encore acceptée. */
    val saisie: Saisie? = null,
)

data class LigneEvaluation(
    val inscriptionId: String,
    val eleve: RefEleve,
    val note: BigDecimal? = null,
    val absent: Boolean = false,
    val commentaire: String? = null,
    val version: Long? = null,
    val saisie: Saisie? = null,
)

/**
 * Lignes d'un appel : valeurs du serveur, recouvertes par les saisies de cet
 * appareil. Une saisie acceptée cesse de compter dès que la feuille a été relue.
 */
fun lignesAppel(
    eleves: List<Pair<String, RefEleve>>,
    feuille: FeuillePresence?,
    recuA: Instant?,
    saisies: List<Saisie>,
): List<LigneAppel> {
    val serveur = feuille?.lignes.orEmpty().associateBy { it.inscriptionId }
    val locales = dernieres(saisies, recuA)
    return eleves.map { (inscriptionId, eleve) ->
        val base = serveur[inscriptionId]
        val saisie = locales[inscriptionId]
        val locale = saisie?.contenu as? ContenuSaisie.Presence
        if (locale == null) {
            LigneAppel(inscriptionId, eleve, base?.status, base?.minutesRetard, base?.note, base?.version)
        } else {
            LigneAppel(
                inscriptionId = inscriptionId,
                eleve = eleve,
                statut = locale.statut,
                minutesRetard = locale.minutesRetard,
                note = locale.note,
                version = versionConnue(saisie, base?.version),
                saisie = saisie.takeIf { it.statut != StatutSaisie.Envoyee },
            )
        }
    }
}

fun lignesEvaluation(feuille: FeuilleNotes, recuA: Instant?, saisies: List<Saisie>): List<LigneEvaluation> {
    val locales = dernieres(saisies, recuA)
    return feuille.lignes.map { base ->
        val saisie = locales[base.inscriptionId]
        val locale = saisie?.contenu as? ContenuSaisie.Note
        if (locale == null) {
            LigneEvaluation(
                base.inscriptionId, base.eleve, base.note, base.absent, base.commentaire, base.version,
            )
        } else {
            LigneEvaluation(
                inscriptionId = base.inscriptionId,
                eleve = base.eleve,
                note = locale.note,
                absent = locale.absent,
                commentaire = locale.commentaire,
                version = versionConnue(saisie, base.version),
                saisie = saisie.takeIf { it.statut != StatutSaisie.Envoyee },
            )
        }
    }
}

private fun dernieres(saisies: List<Saisie>, recuA: Instant?): Map<String, Saisie> = saisies
    .filter { saisie ->
        val relue = saisie.statut == StatutSaisie.Envoyee && recuA != null &&
            saisie.envoyeeA?.isAfter(recuA) != true
        !relue
    }
    .mapNotNull { saisie ->
        when (val contenu = saisie.contenu) {
            is ContenuSaisie.Presence -> contenu.inscriptionId to saisie
            is ContenuSaisie.Note -> contenu.inscriptionId to saisie
            is ContenuSaisie.ValidationAppel -> null
        }
    }
    .toMap()

private fun versionConnue(saisie: Saisie, duServeur: Long?): Long? =
    saisie.versionServeur ?: saisie.serveur?.version ?: when (val contenu = saisie.contenu) {
        is ContenuSaisie.Presence -> contenu.versionBase
        is ContenuSaisie.Note -> contenu.versionBase
        is ContenuSaisie.ValidationAppel -> null
    } ?: duServeur

/** Contrôle local d'une note ; le serveur refait ce contrôle et garde le dernier mot. */
sealed interface NoteSaisie {
    data object Vide : NoteSaisie
    data class Valide(val valeur: BigDecimal) : NoteSaisie
    data class Invalide(val message: String) : NoteSaisie
}

fun lireNote(texte: String, maximum: BigDecimal): NoteSaisie {
    if (texte.isBlank()) return NoteSaisie.Vide
    val valeur = Formats.lireNombre(texte)
    val bornes = "La note doit être comprise entre 0 et ${Formats.nombre(maximum)}."
    return when {
        valeur == null || valeur > maximum -> NoteSaisie.Invalide(bornes)
        // La base conserve deux décimales : au-delà, le serveur arrondirait en silence.
        valeur.stripTrailingZeros().scale() > 2 ->
            NoteSaisie.Invalide("Deux chiffres après la virgule au maximum.")
        else -> NoteSaisie.Valide(valeur)
    }
}
