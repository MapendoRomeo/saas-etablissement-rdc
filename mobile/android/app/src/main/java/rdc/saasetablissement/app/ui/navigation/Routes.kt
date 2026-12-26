package rdc.saasetablissement.app.ui.navigation

import androidx.annotation.DrawableRes
import kotlinx.serialization.Serializable
import rdc.saasetablissement.app.R
import rdc.saasetablissement.app.domain.modele.CleAppel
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
    @Serializable data object Documents : Route
    @Serializable data object Notifications : Route
    @Serializable data object Profil : Route
    @Serializable data object Plus : Route

    @Serializable data class Classe(val id: String, val nom: String) : Route
    @Serializable data class EmploiDuTempsClasse(val id: String, val nom: String) : Route

    /**
     * [moment] : le cours ou la demi-journée avec les mots de l'utilisateur, nul pour la journée entière.
     * [saisissable] : faux pour l'appel d'un collègue, que l'on ouvre seulement pour le lire.
     * [rappel] : la classe a déjà un autre appel ce jour-là, et celui-ci n'est pas sans effet.
     */
    @Serializable
    data class Appel(
        val classeId: String,
        val classe: String,
        val date: String,
        val seanceId: String? = null,
        val typeSeance: String = CleAppel.JOURNEE,
        val demiJournee: String? = null,
        val creneauId: String? = null,
        val moment: String? = null,
        val validee: Boolean = false,
        val saisissable: Boolean = true,
        val rappel: String? = null,
    ) : Route

    @Serializable data object MaSemaine : Route

    /** Semaine d'un enseignant ou d'une salle, pour la direction. */
    @Serializable data object Horaires : Route
    @Serializable data class HoraireEnseignant(val id: String, val nom: String) : Route
    @Serializable data class HoraireSalle(val id: String, val nom: String) : Route

    /** Classe et assiduité d'un élève, pour le personnel. */
    @Serializable
    data class Eleve(
        val id: String,
        val nom: String,
        val matricule: String? = null,
        val classe: String? = null,
        /** Version de sa photo ; nulle s'il n'en a pas. */
        val photo: String? = null,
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

    /** Documents de l'école, pour le personnel ; avec un élève, ceux de son dossier seulement. */
    @Serializable data class DocumentsEcole(val eleveId: String? = null, val eleve: String? = null) : Route
    @Serializable data class AjoutDocument(val eleveId: String? = null, val eleve: String? = null) : Route

    @Serializable data object MotDePasse : Route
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
        Onglet.Documents -> Route.Documents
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
        Onglet.Documents -> R.drawable.ic_document
        Onglet.Notifications -> R.drawable.ic_notifications
        Onglet.Profil -> R.drawable.ic_profil
        Onglet.Plus -> R.drawable.ic_plus
    }
