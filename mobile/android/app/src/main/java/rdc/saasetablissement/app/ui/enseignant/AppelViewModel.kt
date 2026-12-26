package rdc.saasetablissement.app.ui.enseignant

import androidx.lifecycle.SavedStateHandle
import androidx.lifecycle.ViewModel
import androidx.lifecycle.viewModelScope
import java.time.Instant
import java.time.LocalDate
import kotlinx.coroutines.flow.MutableStateFlow
import kotlinx.coroutines.flow.SharingStarted
import kotlinx.coroutines.flow.StateFlow
import kotlinx.coroutines.flow.combine
import kotlinx.coroutines.flow.lastOrNull
import kotlinx.coroutines.flow.map
import kotlinx.coroutines.flow.stateIn
import kotlinx.coroutines.launch
import kotlinx.serialization.Serializable
import kotlinx.serialization.builtins.MapSerializer
import kotlinx.serialization.builtins.serializer
import rdc.saasetablissement.app.data.depots.DepotScolarite
import rdc.saasetablissement.app.data.reseau.ErreurApi
import rdc.saasetablissement.app.data.reseau.JsonApi
import rdc.saasetablissement.app.data.synchro.FileSaisies
import rdc.saasetablissement.app.domain.formats.Formats
import rdc.saasetablissement.app.domain.modele.CleAppel
import rdc.saasetablissement.app.domain.modele.ContenuSaisie
import rdc.saasetablissement.app.domain.modele.EtatLecture
import rdc.saasetablissement.app.domain.modele.FeuillePresence
import rdc.saasetablissement.app.domain.modele.Inscrit
import rdc.saasetablissement.app.domain.modele.ProfilSession
import rdc.saasetablissement.app.domain.modele.ResumeSeance
import rdc.saasetablissement.app.domain.modele.Saisie
import rdc.saasetablissement.app.domain.modele.StatutPresence
import rdc.saasetablissement.app.domain.modele.StatutSaisie
import rdc.saasetablissement.app.domain.saisie.LigneAppel
import rdc.saasetablissement.app.domain.saisie.MomentAppel
import rdc.saasetablissement.app.domain.saisie.MotifCorrection
import rdc.saasetablissement.app.domain.saisie.cle
import rdc.saasetablissement.app.domain.saisie.lignesAppel
import rdc.saasetablissement.app.domain.saisie.seanceDe

@Serializable
data class ChoixPresence(
    val statut: StatutPresence,
    val minutesRetard: Int? = null,
    val note: String? = null,
)

data class EtatAppel(
    val lignes: List<LigneAppel> = emptyList(),
    /** Choix de l'écran, pas encore enregistrés. */
    val brouillon: Map<String, ChoixPresence> = emptyMap(),
    val chargement: Boolean = true,
    val erreur: ErreurApi? = null,
    val copieDu: Instant? = null,
    /** Appel déjà validé : ce qui change ensuite est une correction, avec son motif (BR-ATT-04). */
    val validee: Boolean = false,
    /** Pourquoi cet appel se lit sans se modifier ; nul s'il se modifie. */
    val lectureSeule: String? = null,
    val message: String? = null,
) {
    fun choix(ligne: LigneAppel): ChoixPresence? = brouillon[ligne.inscriptionId]
        ?: ligne.statut?.let { ChoixPresence(it, ligne.minutesRetard, ligne.note) }

    val comptes: Map<StatutPresence, Int>
        get() = lignes.mapNotNull { choix(it)?.statut }.groupingBy { it }.eachCount()

    val sansStatut: Int get() = lignes.count { choix(it) == null }

    val modifie: Boolean get() = brouillon.isNotEmpty()
}

/** Feuille à laquelle l'écran de l'appel est attaché. */
data class FeuilleVisee(
    val cle: CleAppel,
    val classe: String,
    /** Moment avec les mots de l'utilisateur ; nul pour la journée entière. */
    val moment: String? = null,
    /** Identifiant donné par le serveur, s'il connaît déjà cette feuille. */
    val seanceId: String? = null,
    val validee: Boolean = false,
    /** Droit de faire cet appel selon la liste d'où l'on vient (`can_record`) ; connu même sans réseau. */
    val saisissable: Boolean = true,
    /** Ce que cet appel changerait, si la classe en a déjà un autre ce jour-là. */
    val rappel: String? = null,
)

/**
 * Appel d'une classe. Tout fonctionne sans réseau : la liste vient de la copie
 * locale et l'enregistrement passe toujours par la file de saisies.
 */
class AppelViewModel(
    private val profil: ProfilSession,
    private val visee: FeuilleVisee,
    private val scolarite: DepotScolarite,
    private val file: FileSaisies,
    private val sauvegarde: SavedStateHandle,
    private val demanderSynchro: () -> Unit,
) : ViewModel() {
    private val cle = visee.cle
    private val valideeSurServeur = MutableStateFlow(visee.validee)
    private val inscrits = MutableStateFlow(EtatLecture<List<Inscrit>>(enCours = true))
    private val feuille = MutableStateFlow(EtatLecture<FeuillePresence>(enCours = true))
    private val brouillon = MutableStateFlow(relireBrouillon())
    private val message = MutableStateFlow<String?>(null)
    private var avantToutPresent: Map<String, ChoixPresence>? = null

    val etat: StateFlow<EtatAppel> = combine(
        inscrits,
        combine(feuille, valideeSurServeur) { feuille, validee -> feuille to validee },
        file.observer(profil).map { saisies -> saisies.filter { it.contenu.groupe == cle.cle } },
        brouillon,
        message,
    ) { inscrits, (feuille, valideeSurServeur), saisies, brouillon, message ->
        val deLaFeuille = feuille.valeur?.lignes.orEmpty().map { it.inscriptionId to it.eleve }
        val deLaClasse = inscrits.valeur.orEmpty().map { it.inscriptionId to it.eleve }
        // Un appel validé ne se rouvre jamais : une copie prise avant sa validation ne la dément pas.
        val validee = feuille.valeur?.validee == true || valideeSurServeur || saisies.any(::validationEnvoyee)
        EtatAppel(
            lignes = lignesAppel(
                // La feuille du serveur fait foi ; la liste de classe suffit pour un nouvel appel.
                deLaFeuille.ifEmpty { deLaClasse },
                feuille.valeur,
                feuille.recuA,
                saisies,
            ),
            brouillon = brouillon,
            chargement = inscrits.enCours || feuille.enCours,
            erreur = inscrits.erreur.takeIf { inscrits.valeur == null && feuille.valeur == null },
            copieDu = inscrits.recuA.takeIf { inscrits.copieAncienne },
            validee = validee,
            lectureSeule = lectureSeule(feuille, validee),
            message = message,
        )
    }.stateIn(viewModelScope, SharingStarted.WhileSubscribed(5_000), EtatAppel(brouillon = brouillon.value))

    init {
        actualiser()
    }

    fun actualiser() {
        viewModelScope.launch { scolarite.inscrits(cle.classeId).collect { inscrits.value = it } }
        viewModelScope.launch {
            val id = visee.seanceId ?: seanceExistante()?.let {
                valideeSurServeur.value = it.validee
                it.id
            }
            if (id == null) {
                feuille.value = EtatLecture()
            } else {
                scolarite.feuillePresence(id, cle).collect { feuille.value = it }
            }
        }
    }

    /** Un collègue a pu commencer cet appel : ses statuts doivent apparaître avant toute saisie. */
    private suspend fun seanceExistante(): ResumeSeance? {
        val date = LocalDate.parse(cle.date)
        if (cle.typeSeance == CleAppel.COURS) {
            return scolarite.coursDuJour(date).lastOrNull()?.valeur?.cours?.firstOrNull { it.cle(cle.date) == cle }?.seance
        }
        val moment = MomentAppel.entries.firstOrNull { it.cle(cle.classeId, cle.date) == cle } ?: return null
        return scolarite.presencesDuJour(date).lastOrNull()?.valeur
            ?.classes?.firstOrNull { it.classe.id == cle.classeId }?.seanceDe(moment)
    }

    /** La validation partie de cet appareil, même si la feuille n'a pas été relue depuis. */
    private fun validationEnvoyee(saisie: Saisie) =
        saisie.contenu is ContenuSaisie.ValidationAppel && saisie.statut == StatutSaisie.Envoyee

    private fun lectureSeule(feuille: EtatLecture<FeuillePresence>, validee: Boolean): String? {
        val connue = feuille.valeur
        return when {
            connue?.verrouillee == true -> "Cet appel est verrouillé. Demandez une correction à la direction."
            !profil.faitAppel -> "Vous pouvez lire cet appel, pas le faire."
            validee && "attendance.update" !in profil.permissions ->
                "Cet appel est validé. Votre rôle ne permet pas de le corriger."
            // Une copie du téléphone ne dit pas qui peut y écrire : la saisie serait refusée au retour du réseau.
            !visee.saisissable && connue == null && feuille.erreur != null ->
                "Cet appel revient à un collègue, et ce téléphone n'en a pas le détail. Connectez-vous à Internet pour le lire."
            !visee.saisissable || connue?.modifiable == false ->
                "Vous pouvez lire cet appel, pas le modifier : il revient à un collègue, ou sa période est clôturée."
            // Refaire l'appel sans voir celui d'un collègue l'écraserait ou créerait un conflit par élève.
            validee && connue == null && !feuille.enCours && feuille.erreur != null ->
                "Cet appel est déjà fait, mais ce téléphone n'en a pas le détail. Connectez-vous à Internet pour le lire ou le corriger."
            else -> null
        }
    }

    fun choisir(inscriptionId: String, statut: StatutPresence) {
        val actuel = etat.value.lignes.firstOrNull { it.inscriptionId == inscriptionId } ?: return
        val precedent = etat.value.choix(actuel)
        avantToutPresent = null
        modifier(
            brouillon.value + (
                inscriptionId to ChoixPresence(
                    statut = statut,
                    minutesRetard = precedent?.minutesRetard.takeIf { statut == StatutPresence.Retard },
                    note = precedent?.note.takeIf { statut != StatutPresence.Present },
                )
                ),
        )
    }

    fun preciser(inscriptionId: String, minutesRetard: Int?, note: String?) {
        val ligne = etat.value.lignes.firstOrNull { it.inscriptionId == inscriptionId } ?: return
        val choix = etat.value.choix(ligne) ?: return
        modifier(
            brouillon.value + (
                inscriptionId to choix.copy(
                    minutesRetard = minutesRetard,
                    note = note?.trim()?.takeIf(String::isNotEmpty),
                )
                ),
        )
    }

    /** Ne touche que les élèves sans statut ; un second appui annule le premier. */
    fun basculerToutPresent() {
        val avant = avantToutPresent
        if (avant != null) {
            avantToutPresent = null
            modifier(avant)
            return
        }
        val absents = etat.value.lignes.filter { etat.value.choix(it) == null }
        if (absents.isEmpty()) return
        avantToutPresent = brouillon.value
        modifier(brouillon.value + absents.associate { it.inscriptionId to ChoixPresence(StatutPresence.Present) })
    }

    val toutPresentAnnulable: Boolean get() = avantToutPresent != null

    /** [motif] : exigé, et inscrit au journal de l'école, dès que l'appel est validé. */
    fun enregistrer(motif: String? = null, apres: () -> Unit) {
        val courant = etat.value
        val raison = motif?.trim().orEmpty()
        val manque = MotifCorrection.defaut(raison).takeIf { courant.validee }
        if (manque != null) {
            message.value = manque
            return
        }
        if (!courant.validee && courant.sansStatut > 0) {
            message.value = "${Formats.compter(courant.sansStatut, "élève")} sans statut. " +
                "Complétez l'appel avant de l'enregistrer."
            return
        }
        viewModelScope.launch {
            val presences = courant.lignes.mapNotNull { ligne ->
                val choix = brouillon.value[ligne.inscriptionId] ?: return@mapNotNull null
                ContenuSaisie.Presence(
                    appel = cle,
                    classe = visee.classe,
                    inscriptionId = ligne.inscriptionId,
                    eleve = ligne.eleve.nom,
                    statut = choix.statut,
                    minutesRetard = choix.minutesRetard,
                    note = choix.note,
                    versionBase = ligne.version,
                    moment = visee.moment,
                    motif = raison.takeIf { courant.validee },
                )
            }
            val validation = ContenuSaisie.ValidationAppel(cle, visee.classe, visee.moment)
            file.ajouter(profil, if (courant.validee) presences else presences + validation)
            avantToutPresent = null
            modifier(emptyMap())
            demanderSynchro()
            apres()
        }
    }

    fun effacerMessage() {
        message.value = null
    }

    private fun modifier(nouveau: Map<String, ChoixPresence>) {
        brouillon.value = nouveau
        message.value = null
        sauvegarde[BROUILLON] = JsonApi.encodeToString(SERIALISEUR, nouveau)
    }

    private fun relireBrouillon(): Map<String, ChoixPresence> =
        sauvegarde.get<String>(BROUILLON)?.let { JsonApi.decodeFromString(SERIALISEUR, it) }.orEmpty()

    private companion object {
        const val BROUILLON = "brouillon"
        val SERIALISEUR = MapSerializer(String.serializer(), ChoixPresence.serializer())
    }
}
