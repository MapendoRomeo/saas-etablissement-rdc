package rdc.saasetablissement.app.ui.navigation

import kotlinx.serialization.json.JsonPrimitive
import kotlinx.serialization.json.contentOrNull
import rdc.saasetablissement.app.domain.modele.Enfant
import rdc.saasetablissement.app.domain.modele.NotificationRecue
import rdc.saasetablissement.app.domain.modele.ProfilSession
import rdc.saasetablissement.app.domain.modele.RefEleve
import rdc.saasetablissement.app.domain.navigation.Espace
import rdc.saasetablissement.app.domain.navigation.Onglet
import rdc.saasetablissement.app.domain.navigation.espacesDe
import rdc.saasetablissement.app.domain.navigation.ongletsDe

/** Écran à ouvrir depuis une notification, et enfant qu'elle concerne s'il est connu. */
data class Destination(val route: Route, val eleveId: String? = null)

/** Le message mène au dossier d'un enfant : le compte doit lui être encore lié. */
val NotificationRecue.versUneFamille: Boolean get() = lien.orEmpty().startsWith("/famille") || type == DOCUMENT_PARTAGE

/**
 * Le serveur envoie un chemin du site web et, en données, l'élève concerné ; ce que
 * l'application ne sait pas ouvrir rend `null`. Le lien ne donne aucun droit : l'écran
 * ouvert relit ses données avec la session.
 */
fun destinationDe(notification: NotificationRecue, enfants: List<Enfant> = emptyList()): Destination? {
    val lien = notification.lien?.takeIf { it.startsWith("/") } ?: return null
    val segments = lien.substringBefore('?').split('/').filter(String::isNotEmpty)
    return when {
        segments.firstOrNull() == "famille" -> destinationFamiliale(notification, lien, segments.getOrNull(1), enfants)
        // Le lien est celui des documents du personnel ; le type, lui, ne va qu'aux familles.
        notification.type == DOCUMENT_PARTAGE -> destinationFamiliale(notification, lien, null, enfants)
        segments.firstOrNull() == "enseignement" && segments.getOrNull(1) in NOTES_A_SAISIR -> Destination(Route.Notes)
        segments == FICHES_DE_PAIE -> Destination(Route.FichesDePaie)
        segments == APPAREILS -> Destination(Route.Appareils)
        segments == EMPLOI_DU_TEMPS -> Destination(Route.MaSemaine)
        segments == DOCUMENTS_ECOLE -> Destination(Route.DocumentsEcole())
        segments == PRESENCES && parametre(lien, "onglet") == "justificatifs" -> Destination(Route.Justificatifs)
        else -> null
    }
}

/**
 * L'écran existe pour ce compte, quel que soit l'espace affiché : un enseignant lit l'absence de
 * son propre enfant sans passer d'abord à l'espace des parents.
 */
fun peutOuvrir(route: Route, profil: ProfilSession): Boolean {
    val espaces = espacesDe(profil)
    return when (route) {
        Route.FichesDePaie -> profil.litSesFichesDePaie
        Route.Justificatifs -> profil.traiteJustificatifs
        Route.Appareils -> true
        is Route.DocumentsEcole -> profil.litDocuments
        Route.MaSemaine -> Espace.Enseignant in espaces
        Route.Notes ->
            Espace.Enseignant in espaces && Onglet.Notes in ongletsDe(Espace.Enseignant, profil.permissions, profil.modules)
        // Un élève ne lit pas la situation financière de sa famille.
        Route.Paiements -> Espace.Parent in espaces && profil.souscrit("finance")
        // Les autres liens mènent au dossier d'un enfant, ou au sien pour un élève.
        else -> Espace.Parent in espaces || Espace.Eleve in espaces
    }
}

/** Un élève n'a qu'un dossier, le sien : un message qui ne le nomme pas l'ouvre, sans passer par une liste d'enfants. */
fun dossierDeSoi(profil: ProfilSession): List<Enfant> {
    val id = profil.eleveId?.takeIf { Espace.Parent !in espacesDe(profil) } ?: return emptyList()
    return listOf(Enfant(RefEleve(id = id, nom = "")))
}

private fun destinationFamiliale(
    notification: NotificationRecue,
    lien: String,
    eleveDuLien: String?,
    enfants: List<Enfant>,
): Destination {
    val eleve = listOf(eleveDuLien, notification.donnee("student_id"))
        .firstOrNull { it != null && IDENTIFIANT.matches(it) }
        ?: eleveConcerne(notification, enfants)
    val rubrique = parametre(lien, "onglet") ?: notification.type.substringBefore('.')
    val route = when {
        rubrique in PAIEMENTS -> Route.Paiements
        eleve == null -> Route.Enfants
        rubrique in ABSENCES -> Route.AbsencesEnfant(eleve)
        rubrique in BULLETINS -> Route.BulletinsEnfant(eleve)
        rubrique in NOTES -> Route.NotesEnfant(eleve)
        rubrique in HORAIRES -> Route.EmploiDuTempsEnfant(eleve)
        rubrique in DOCUMENTS -> Route.DocumentsEnfant(eleve)
        else -> Route.Enfant(eleve)
    }
    return Destination(route, eleve)
}

/**
 * Des notes, un horaire ou un document ne nomment pas l'élève : c'est l'unique enfant du compte, ou le seul de
 * la classe. Sinon la personne choisit : en ouvrir un au hasard ferait lire les notes de l'un pour celles de l'autre.
 */
private fun eleveConcerne(notification: NotificationRecue, enfants: List<Enfant>): String? {
    val classe = notification.donnee("class_id")
    val vise = enfants.singleOrNull() ?: enfants.filter { classe != null && it.classe?.id == classe }.singleOrNull()
    return vise?.eleve?.id
}

private fun NotificationRecue.donnee(nom: String): String? = (donnees[nom] as? JsonPrimitive)?.contentOrNull

private fun parametre(lien: String, nom: String): String? = lien.substringAfter('?', "")
    .split('&')
    .firstOrNull { it.startsWith("$nom=") }
    ?.substringAfter('=')
    ?.takeIf(String::isNotEmpty)

private val FICHES_DE_PAIE = listOf("compte", "fiches-de-paie")
private val APPAREILS = listOf("compte", "sessions")
private val EMPLOI_DU_TEMPS = listOf("scolarite", "emploi-du-temps")
private val PRESENCES = listOf("scolarite", "presences")
private val DOCUMENTS_ECOLE = listOf("documents")
private val NOTES_A_SAISIR = setOf("evaluations", "notes-manquantes")
private const val DOCUMENT_PARTAGE = "document.available"

// Clé d'onglet du site, puis famille du type de notification.
private val PAIEMENTS = setOf("paiements", "invoice", "payment")
private val ABSENCES = setOf("absences", "attendance")
private val BULLETINS = setOf("bulletins", "reportcard")
private val NOTES = setOf("notes", "evaluation", "mark")
private val HORAIRES = setOf("horaires", "timetable")
private val DOCUMENTS = setOf("documents", "document")

private val IDENTIFIANT = Regex("[0-9a-fA-F]{8}(-[0-9a-fA-F]{4}){3}-[0-9a-fA-F]{12}")
