package rdc.saasetablissement.app.domain.saisie

import java.time.LocalDate
import java.time.LocalTime
import rdc.saasetablissement.app.domain.formats.Formats
import rdc.saasetablissement.app.domain.modele.ClasseDuJour
import rdc.saasetablissement.app.domain.modele.CleAppel
import rdc.saasetablissement.app.domain.modele.ContenuSaisie
import rdc.saasetablissement.app.domain.modele.CoursDuJour
import rdc.saasetablissement.app.domain.modele.Creneau
import rdc.saasetablissement.app.domain.modele.EmploiDuTemps
import rdc.saasetablissement.app.domain.modele.JourneeCours
import rdc.saasetablissement.app.domain.modele.ResumeSeance
import rdc.saasetablissement.app.domain.modele.Saisie
import rdc.saasetablissement.app.domain.modele.StatutSaisie

/** Moment sur lequel porte un appel (FR-ATT-001) : deux moments, deux feuilles. */
enum class MomentAppel(val libelle: String, val typeSeance: String, val demiJournee: String? = null) {
    Journee("Journée", CleAppel.JOURNEE),
    Matin("Matin", CleAppel.DEMI_JOURNEE, "morning"),
    ApresMidi("Après-midi", CleAppel.DEMI_JOURNEE, "afternoon"),
    Cours("Cours", CleAppel.COURS),
    ;

    fun cle(classeId: String, date: String) = CleAppel(classeId, date, typeSeance, demiJournee)

    /** Ce que propose un jour neuf à qui avait choisi ce moment la veille : son après-midi ne vaut pas un matin. */
    fun leLendemain(heure: LocalTime): MomentAppel = if (demiJournee == null) this else demiJourneeDe(heure)
}

private fun demiJourneeDe(heure: LocalTime) =
    if (heure < LocalTime.NOON) MomentAppel.Matin else MomentAppel.ApresMidi

/** Feuille que le serveur connaît pour ce moment ; un cours a la sienne dans [CoursDuJour]. */
fun ClasseDuJour.seanceDe(moment: MomentAppel): ResumeSeance? = if (moment == MomentAppel.Journee) {
    seance ?: seances.firstOrNull { it.typeSeance == CleAppel.JOURNEE }
} else {
    seances.firstOrNull { it.typeSeance == moment.typeSeance && it.demiJournee == moment.demiJournee }
}

/** Appels terminés sur cet appareil, que le serveur les ait déjà reçus ou non. */
fun appelsTermines(saisies: List<Saisie>): Set<CleAppel> = saisies
    .filter { it.statut != StatutSaisie.Refusee }
    .mapNotNullTo(mutableSetOf()) { (it.contenu as? ContenuSaisie.ValidationAppel)?.appel }

/**
 * Appel qui attend dans cette classe ; nul si rien n'attend. Une classe déjà appelée par
 * demi-journée ou par cours, sur le site ou ici, ne reçoit pas en plus un appel de la journée.
 */
fun appelAttendu(
    classe: ClasseDuJour,
    date: String,
    heure: LocalTime,
    termines: Set<CleAppel> = emptySet(),
): MomentAppel? {
    fun termine(moment: MomentAppel) =
        classe.seanceDe(moment)?.validee == true || moment.cle(classe.classe.id, date) in termines
    fun commence(moment: MomentAppel) = classe.seanceDe(moment) != null || termine(moment)
    val parCours = classe.seances.any { it.typeSeance == CleAppel.COURS } ||
        termines.any { it.classeId == classe.classe.id && it.date == date && it.typeSeance == CleAppel.COURS }
    return when {
        commence(MomentAppel.Journee) -> MomentAppel.Journee.takeUnless(::termine)
        commence(MomentAppel.Matin) || commence(MomentAppel.ApresMidi) ->
            demiJourneeDe(heure).takeUnless(::termine)
        parCours -> null
        else -> MomentAppel.Journee
    }
}

/** Appel à ouvrir quand on touche la classe sans préciser de moment : celui qui attend, sinon le dernier fait. */
fun appelDuJour(
    classe: ClasseDuJour,
    date: String,
    heure: LocalTime,
    termines: Set<CleAppel> = emptySet(),
): MomentAppel = appelAttendu(classe, date, heure, termines)
    ?: listOf(MomentAppel.Journee, MomentAppel.ApresMidi, MomentAppel.Matin).firstOrNull {
        classe.seanceDe(it) != null || it.cle(classe.classe.id, date) in termines
    }
    ?: MomentAppel.Journee

/**
 * Ce qu'un appel de plus changerait pour une classe déjà appelée ce jour-là, sur le site ou ici ; nul si rien n'est à
 * dire. Le serveur accepte les deux, mais ne compte que le plus large : la journée, sinon les demi-journées, sinon les cours.
 */
fun rappelAvantAppel(
    classe: ClasseDuJour,
    date: String,
    moment: MomentAppel,
    termines: Set<CleAppel> = emptySet(),
): String? {
    if (classe.seanceDe(moment) != null || moment.cle(classe.classe.id, date) in termines) return null
    val dejaFaits = classe.seances.map { it.typeSeance } +
        termines.filter { it.classeId == classe.classe.id && it.date == date }.map { it.typeSeance }
    return when {
        moment == MomentAppel.Journee && CleAppel.COURS in dejaFaits ->
            "Cette classe a déjà des appels de cours ce jour-là. Une fois enregistré, celui de la journée comptera à leur place."
        moment != MomentAppel.Journee && (classe.seance != null || CleAppel.JOURNEE in dejaFaits) ->
            "Cette classe a déjà un appel de la journée : une fois validé, c'est lui qui compte. " +
                "Celui-ci s'ajoutera à l'historique, sans changer les totaux."
        else -> null
    }
}

fun CoursDuJour.cle(date: String) =
    CleAppel(classe.id, date, CleAppel.COURS, creneauId = creneauDeFeuille)

/** Le cours a lieu à cette heure ; la fin d'un cours est déjà le suivant. */
fun CoursDuJour.aLieuA(heure: LocalTime): Boolean {
    val debut = Formats.lireHeure(creneau.debut) ?: return false
    val fin = Formats.lireHeure(creneau.fin) ?: return false
    return debut <= heure && heure < fin
}

/**
 * Cours d'un enseignant ce jour-là, d'après son emploi du temps gardé sur l'appareil : de quoi
 * faire l'appel par cours un jour où le serveur n'a pas encore répondu.
 */
fun coursDepuisEmploi(emploi: EmploiDuTemps, date: LocalDate, seances: Map<CleAppel, ResumeSeance>): JourneeCours =
    JourneeCours(
        date = date.toString(),
        cours = emploi.cours
            .filter { it.jour == date.dayOfWeek.value }
            .sortedBy { it.debut }
            .mapNotNull { cours ->
                val classe = cours.classe ?: return@mapNotNull null
                val creneauId = cours.creneauId ?: return@mapNotNull null
                CoursDuJour(
                    classe = classe,
                    creneau = Creneau(creneauId, cours.debut, cours.fin),
                    matiere = cours.matiere,
                    enseignant = cours.enseignant,
                    salle = cours.salle,
                    mien = true,
                ).let { it.copy(seance = seances[it.cle(date.toString())]) }
            },
    )

/** Raison d'une correction, exigée une fois l'appel validé (BR-ATT-04), aux limites du serveur. */
object MotifCorrection {
    const val MINIMUM = 3
    const val MAXIMUM = 500
    const val MANQUANT = "Indiquez le motif de la correction, en trois lettres au moins."

    fun defaut(motif: String): String? = MANQUANT.takeIf { motif.trim().length < MINIMUM }
}
