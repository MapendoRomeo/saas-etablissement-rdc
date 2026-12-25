package rdc.saasetablissement.app.ui.navigation

import androidx.annotation.DrawableRes
import kotlinx.serialization.Serializable
import rdc.saasetablissement.app.R
import rdc.saasetablissement.app.domain.navigation.Onglet

/** Destinations de l'application ; les paramètres suffisent à rouvrir l'écran hors ligne. */
sealed interface Route {
    @Serializable data object Accueil : Route
    @Serializable data object Classes : Route
    @Serializable data object Presences : Route
    @Serializable data object Notes : Route
    @Serializable data object Eleves : Route
    @Serializable data object Enfants : Route
    @Serializable data object Paiements : Route
    @Serializable data object Notifications : Route
    @Serializable data object Profil : Route
    @Serializable data object Plus : Route

    @Serializable data class Classe(val id: String, val nom: String) : Route
    @Serializable data class EmploiDuTempsClasse(val id: String, val nom: String) : Route

    @Serializable
    data class Appel(
        val classeId: String,
        val classe: String,
        val date: String,
        val seanceId: String? = null,
    ) : Route

    @Serializable data class SaisieNotes(val evaluationId: String, val titre: String) : Route

    /** Notes en consultation : matières d'une classe, évaluations d'une matière, note de chaque élève. */
    @Serializable data class NotesClasse(val id: String, val classe: String) : Route
    @Serializable data class EvaluationsCours(val id: String, val matiere: String, val classe: String) : Route
    @Serializable data class NotesEvaluation(val id: String, val titre: String) : Route

    @Serializable data object Justificatifs : Route

    // Sans nom quand une notification ouvre l'écran : il est alors relu dans la liste des enfants.
    @Serializable data class Enfant(val id: String, val nom: String = "") : Route
    @Serializable data class NotesEnfant(val id: String, val nom: String = "") : Route
    @Serializable data class BulletinsEnfant(val id: String, val nom: String = "") : Route
    @Serializable data class AbsencesEnfant(val id: String, val nom: String = "") : Route
    @Serializable data class EmploiDuTempsEnfant(val id: String, val nom: String = "") : Route
    @Serializable data class DocumentsEnfant(val id: String, val nom: String = "") : Route

    /** [type] est le nom d'un [TypeDocument] : la navigation retrouve mal les énumérations sous R8. */
    @Serializable data class Document(val type: String, val id: String, val titre: String) : Route {
        constructor(type: TypeDocument, id: String, titre: String) : this(type.name, id, titre)
    }

    @Serializable data object FichesDePaie : Route
    @Serializable data object Preferences : Route
    @Serializable data object Synchronisation : Route
    @Serializable data object Appareils : Route
    @Serializable data object Etablissements : Route
    @Serializable data object Licences : Route
}

/** [Partage] : fichier déposé par l'école, de type variable ; les autres sont des PDF du serveur. */
enum class TypeDocument { Bulletin, Recu, Facture, FichePaie, Partage }

val Onglet.route: Route
    get() = when (this) {
        Onglet.Accueil -> Route.Accueil
        Onglet.Classes -> Route.Classes
        Onglet.Presences -> Route.Presences
        Onglet.Notes -> Route.Notes
        Onglet.Eleves -> Route.Eleves
        Onglet.Enfants -> Route.Enfants
        Onglet.Paiements -> Route.Paiements
        Onglet.Notifications -> Route.Notifications
        Onglet.Profil -> Route.Profil
        Onglet.Plus -> Route.Plus
    }

@get:DrawableRes
val Onglet.icone: Int
    get() = when (this) {
        Onglet.Accueil -> R.drawable.ic_accueil
        Onglet.Classes -> R.drawable.ic_classes
        Onglet.Presences -> R.drawable.ic_presences
        Onglet.Notes -> R.drawable.ic_notes
        Onglet.Eleves -> R.drawable.ic_eleve
        Onglet.Enfants -> R.drawable.ic_enfants
        Onglet.Paiements -> R.drawable.ic_paiements
        Onglet.Notifications -> R.drawable.ic_notifications
        Onglet.Profil -> R.drawable.ic_profil
        Onglet.Plus -> R.drawable.ic_plus
    }
