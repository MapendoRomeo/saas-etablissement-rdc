package rdc.saasetablissement.app.ui.navigation

import kotlinx.serialization.json.JsonPrimitive
import rdc.saasetablissement.app.domain.modele.NotificationRecue

/** Écran à ouvrir depuis une notification, et enfant qu'elle concerne s'il est connu. */
data class Destination(val route: Route, val eleveId: String? = null)

/**
 * Le serveur envoie un chemin du site web et, en données, l'élève concerné ; ce que
 * l'application ne sait pas ouvrir rend `null`. Le lien ne donne aucun droit : l'écran
 * ouvert relit ses données avec la session.
 */
fun destinationDe(notification: NotificationRecue): Destination? {
    val lien = notification.lien?.takeIf { it.startsWith("/") } ?: return null
    val segments = lien.substringBefore('?').split('/').filter(String::isNotEmpty)
    return when {
        segments.firstOrNull() == "famille" -> destinationFamiliale(notification, lien, segments)
        segments == FICHES_DE_PAIE -> Destination(Route.FichesDePaie)
        segments == PRESENCES && parametre(lien, "onglet") == "justificatifs" -> Destination(Route.Justificatifs)
        else -> null
    }
}

private fun destinationFamiliale(notification: NotificationRecue, lien: String, segments: List<String>): Destination {
    val eleve = listOf(segments.getOrNull(1), (notification.donnees["student_id"] as? JsonPrimitive)?.content)
        .firstOrNull { it != null && IDENTIFIANT.matches(it) }
    val rubrique = parametre(lien, "onglet") ?: notification.type.substringBefore('.')
    val route = when {
        rubrique in PAIEMENTS -> Route.Paiements
        eleve == null -> Route.Enfants
        rubrique in ABSENCES -> Route.AbsencesEnfant(eleve)
        rubrique in BULLETINS -> Route.BulletinsEnfant(eleve)
        rubrique in NOTES -> Route.NotesEnfant(eleve)
        rubrique in HORAIRES -> Route.EmploiDuTempsEnfant(eleve)
        else -> Route.Enfant(eleve)
    }
    return Destination(route, eleve)
}

private fun parametre(lien: String, nom: String): String? = lien.substringAfter('?', "")
    .split('&')
    .firstOrNull { it.startsWith("$nom=") }
    ?.substringAfter('=')
    ?.takeIf(String::isNotEmpty)

private val FICHES_DE_PAIE = listOf("compte", "fiches-de-paie")
private val PRESENCES = listOf("scolarite", "presences")

// Clé d'onglet du site, puis famille du type de notification.
private val PAIEMENTS = setOf("paiements", "invoice", "payment")
private val ABSENCES = setOf("absences", "attendance")
private val BULLETINS = setOf("bulletins", "reportcard")
private val NOTES = setOf("notes", "evaluation", "mark")
private val HORAIRES = setOf("horaires", "timetable")

private val IDENTIFIANT = Regex("[0-9a-fA-F]{8}(-[0-9a-fA-F]{4}){3}-[0-9a-fA-F]{12}")
