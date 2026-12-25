@file:UseSerializers(SerialiseurDecimal::class)

package rdc.saasetablissement.app.domain.modele

import java.math.BigDecimal
import kotlinx.serialization.SerialName
import kotlinx.serialization.Serializable
import kotlinx.serialization.UseSerializers
import kotlinx.serialization.json.JsonObject

// Formes JSON de docs/architecture/contrats-modules.md.

@Serializable
data class Elements<T>(@SerialName("items") val elements: List<T> = emptyList())

@Serializable
data class PageElements<T>(
    @SerialName("items") val elements: List<T> = emptyList(),
    val page: Int = 1,
    val total: Int = 0,
)

@Serializable
data class RefClasse(val id: String, @SerialName("display_name") val nom: String)

@Serializable
data class RefEleve(
    val id: String,
    @SerialName("display_name") val nom: String,
    val matricule: String? = null,
)

@Serializable
data class RefNommee(val id: String, @SerialName("name") val nom: String)

// --- Identité et droits (`GET /me`) ---

@Serializable
data class Moi(
    @SerialName("tenant") val etablissement: MonEtablissement,
    @SerialName("is_owner") val proprietaire: Boolean = false,
    val roles: List<MonRole> = emptyList(),
    val permissions: List<String> = emptyList(),
    val modules: List<String>? = null,
    @SerialName("person") val personne: MaPersonne? = null,
    @SerialName("profiles") val profils: MesProfils = MesProfils(),
    @SerialName("current_year") val annee: RefNommee? = null,
)

@Serializable
data class MonEtablissement(val id: String, @SerialName("name") val nom: String)

@Serializable
data class MonRole(val code: String, @SerialName("name") val nom: String? = null)

@Serializable
data class MaPersonne(val id: String, @SerialName("display_name") val nom: String)

@Serializable
data class MesProfils(
    @SerialName("teacher_id") val enseignantId: String? = null,
    @SerialName("guardian_id") val tuteurId: String? = null,
    @SerialName("student_id") val eleveId: String? = null,
    @SerialName("employee_id") val employeId: String? = null,
)

// --- Classes et élèves ---

@Serializable
data class Classe(
    val id: String,
    @SerialName("display_name") val nom: String,
    @SerialName("student_count") val effectif: Int = 0,
    @Serializable(SerialiseurLibelle::class)
    @SerialName("homeroom_teacher") val titulaire: String? = null,
)

@Serializable
data class Inscrit(
    @SerialName("enrollment_id") val inscriptionId: String,
    @SerialName("student") val eleve: RefEleve,
    @SerialName("gender") val sexe: String? = null,
    @SerialName("birth_date") val naissance: String? = null,
)

@Serializable
data class FicheListeEleve(
    val id: String,
    @SerialName("display_name") val nom: String,
    val matricule: String? = null,
    @SerialName("class") val classe: RefClasse? = null,
    val status: String? = null,
)

// --- Emploi du temps ---

@Serializable
data class EmploiDuTemps(
    @SerialName("entries") val cours: List<CoursPlanifie> = emptyList(),
    @SerialName("published_at") val publieA: String? = null,
)

@Serializable
data class CoursPlanifie(
    val id: String,
    /** 1 = lundi … 7 = dimanche. */
    @SerialName("day_of_week") val jour: Int,
    @SerialName("start_time") val debut: String,
    @SerialName("end_time") val fin: String,
    @SerialName("subject") val matiere: RefNommee,
    @SerialName("class") val classe: RefClasse? = null,
    @Serializable(SerialiseurLibelle::class)
    @SerialName("teacher") val enseignant: String? = null,
    @SerialName("room") val salle: RefNommee? = null,
)

// --- Présences ---

@Serializable
enum class StatutPresence(val libelle: String, val initiale: String, val court: String = libelle) {
    @SerialName("present") Present("Présent", "P"),
    @SerialName("absent") Absent("Absent", "A"),
    @SerialName("late") Retard("Retard", "R"),
    @SerialName("absent_justified") Justifie("Absence justifiée", "J", "Justifié"),
}

@Serializable
data class JourneePresences(
    val date: String,
    val classes: List<ClasseDuJour> = emptyList(),
)

@Serializable
data class ClasseDuJour(
    @SerialName("class") val classe: RefClasse,
    @SerialName("student_count") val effectif: Int = 0,
    /** Le serveur écarte les jours futurs et les classes hors du périmètre de saisie. */
    @SerialName("can_record") val saisissable: Boolean = true,
    @SerialName("session") val seance: ResumeSeance? = null,
)

@Serializable
data class ResumeSeance(
    val id: String,
    val status: String,
    @SerialName("present") val presents: Int = 0,
    @SerialName("absent") val absents: Int = 0,
    @SerialName("late") val retards: Int = 0,
)

@Serializable
data class FeuillePresence(
    val id: String,
    @SerialName("class") val classe: RefClasse,
    val date: String,
    val status: String = "open",
    @SerialName("records") val lignes: List<LignePresence> = emptyList(),
) {
    val verrouillee: Boolean get() = status == "locked"
}

@Serializable
data class LignePresence(
    @SerialName("enrollment_id") val inscriptionId: String,
    @SerialName("student") val eleve: RefEleve,
    val status: StatutPresence? = null,
    @SerialName("minutes_late") val minutesRetard: Int? = null,
    val note: String? = null,
    val version: Long? = null,
)

@Serializable
data class HistoriquePresences(
    @SerialName("summary") val bilan: BilanPresences = BilanPresences(),
    @SerialName("records") val evenements: List<EvenementPresence> = emptyList(),
)

@Serializable
data class BilanPresences(
    @SerialName("present") val presents: Int = 0,
    @SerialName("absent") val absents: Int = 0,
    @SerialName("justified") val justifies: Int = 0,
    @SerialName("late") val retards: Int = 0,
)

@Serializable
data class EvenementPresence(
    val date: String,
    @SerialName("session_type") val typeSeance: String? = null,
    val status: StatutPresence? = null,
    @SerialName("minutes_late") val minutesRetard: Int? = null,
    val note: String? = null,
)

/**
 * Demande de justification d'une absence. Le motif peut toucher à la santé ou à la
 * famille : il se lit en ligne et n'est jamais gardé sur l'appareil.
 */
@Serializable
data class Justificatif(
    val id: String,
    @SerialName("student") val eleve: RefEleve,
    @SerialName("class") val classe: RefClasse,
    @SerialName("start_date") val debut: String,
    @SerialName("end_date") val fin: String,
    @SerialName("reason") val motif: String,
    @SerialName("document_id") val pieceId: String? = null,
    @Serializable(SerialiseurLibelle::class)
    @SerialName("submitted_by") val auteur: String? = null,
    @SerialName("created_at") val creeA: String? = null,
    /** Absences déjà relevées à ces dates, qu'une acceptation justifierait. */
    @SerialName("unjustified_count") val absencesARegler: Int = 0,
)

@Serializable
data class DecisionJustificatif(
    @SerialName("status") val decision: String,
    val note: String? = null,
)

/** Ce que la décision a changé ; une feuille verrouillée garde son absence. */
@Serializable
data class EffetDecision(
    @SerialName("justified_records") val justifiees: Int = 0,
    @SerialName("locked_records") val verrouillees: Int = 0,
)

// --- Évaluations et notes ---

/** Matière enseignée dans une classe, point d'entrée de la consultation des notes. */
@Serializable
data class CoursDeClasse(
    @SerialName("class_subject_id") val id: String,
    @SerialName("subject") val matiere: RefNommee,
    @Serializable(SerialiseurLibelle::class)
    @SerialName("teacher") val enseignant: String? = null,
)

@Serializable
data class PeriodeRef(
    val id: String,
    @SerialName("name") val nom: String,
    val status: String? = null,
)

@Serializable
data class Evaluation(
    val id: String,
    @SerialName("title") val titre: String,
    @SerialName("class") val classe: RefClasse,
    @SerialName("subject") val matiere: RefNommee,
    @SerialName("period") val periode: PeriodeRef,
    @Serializable(SerialiseurLibelle::class)
    @SerialName("category") val categorie: String? = null,
    @SerialName("evaluation_date") val date: String,
    @SerialName("max_score") val maximum: BigDecimal,
    val status: String = "open",
    @SerialName("entered_count") val saisies: Int = 0,
    @SerialName("student_count") val effectif: Int = 0,
) {
    val publiee: Boolean get() = status == "published"

    /** Il reste des notes à saisir et la période les accepte encore. */
    val aCompleter: Boolean
        get() = !publiee && saisies < effectif && periode.status !in setOf("closed", "locked")
}

@Serializable
data class FeuilleNotes(
    val evaluation: Evaluation,
    @SerialName("editable") val modifiable: Boolean = false,
    @SerialName("marks") val lignes: List<LigneNote> = emptyList(),
)

@Serializable
data class LigneNote(
    @SerialName("enrollment_id") val inscriptionId: String,
    @SerialName("student") val eleve: RefEleve,
    @SerialName("score") val note: BigDecimal? = null,
    @SerialName("is_absent") val absent: Boolean = false,
    @SerialName("comment") val commentaire: String? = null,
    val status: String? = null,
    val version: Long? = null,
)

// --- Notifications ---

@Serializable
data class NotificationRecue(
    val id: String,
    @SerialName("notification_type") val type: String = "",
    @SerialName("title") val titre: String,
    @SerialName("body") val corps: String,
    @SerialName("link") val lien: String? = null,
    @SerialName("data") val donnees: JsonObject = JsonObject(emptyMap()),
    @SerialName("read_at") val lueA: String? = null,
    @SerialName("created_at") val creeA: String,
)

@Serializable
data class CompteNonLues(@SerialName("unread") val nonLues: Int = 0)

/** Canal de réception, sous son nom dans l'API. */
enum class CanalNotification(val code: String, val libelle: String) {
    Application("in_app", "Application"),
    Courriel("email", "E-mail"),
    Telephone("push", "Téléphone"),
}

@Serializable
data class PreferencesNotifications(
    @SerialName("items") val types: List<PreferenceType> = emptyList(),
    val categories: List<CategorieNotification> = emptyList(),
    /** Canaux en service ; un canal absent ou faux ne se règle pas. */
    @SerialName("channels") val canaux: Map<String, Boolean> = emptyMap(),
    /** Téléphones que le serveur sait joindre ; nul s'il ne le précise pas. */
    @SerialName("push_platforms") val telephones: List<String>? = null,
) {
    /** Rien n'est promis sur un téléphone Android si seuls les iPhone sont servis. */
    val enService: List<CanalNotification>
        get() = CanalNotification.entries.filter { canal ->
            canaux[canal.code] == true &&
                (canal != CanalNotification.Telephone || telephones == null || "android" in telephones)
        }

    fun avec(type: PreferenceType) = copy(types = types.map { if (it.type == type.type) type else it })
}

@Serializable
data class CategorieNotification(val code: String, @SerialName("label") val libelle: String)

@Serializable
data class PreferenceType(
    @SerialName("notification_type") val type: String,
    @SerialName("label") val libelle: String,
    val description: String? = null,
    @SerialName("category") val categorie: String,
    @SerialName("locked_channels") val imposes: List<String> = emptyList(),
    @SerialName("in_app") val application: Boolean = true,
    @SerialName("email") val courriel: Boolean = false,
    @SerialName("push") val telephone: Boolean = false,
) {
    fun recoit(canal: CanalNotification): Boolean = when (canal) {
        CanalNotification.Application -> application
        CanalNotification.Courriel -> courriel
        CanalNotification.Telephone -> telephone
    }
}
