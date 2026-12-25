package rdc.saasetablissement.app.ui.justificatifs

import androidx.lifecycle.ViewModel
import androidx.lifecycle.viewModelScope
import kotlinx.coroutines.CoroutineScope
import kotlinx.coroutines.Job
import kotlinx.coroutines.flow.MutableStateFlow
import kotlinx.coroutines.flow.StateFlow
import kotlinx.coroutines.flow.asStateFlow
import kotlinx.coroutines.flow.update
import kotlinx.coroutines.launch
import rdc.saasetablissement.app.data.depots.DepotScolarite
import rdc.saasetablissement.app.data.reseau.ErreurApi
import rdc.saasetablissement.app.data.reseau.MessageErreur
import rdc.saasetablissement.app.data.reseau.enMessage
import rdc.saasetablissement.app.domain.formats.Formats
import rdc.saasetablissement.app.domain.modele.EffetDecision
import rdc.saasetablissement.app.domain.modele.EtatLecture
import rdc.saasetablissement.app.domain.modele.Justificatif
import rdc.saasetablissement.app.domain.modele.PageElements

data class EtatJustificatifs(
    val liste: EtatLecture<PageElements<Justificatif>> = EtatLecture(enCours = true),
    /** Demande affichée ; nulle : la liste. */
    val ouvert: Justificatif? = null,
    val note: String = "",
    val noteManquante: Boolean = false,
    /** Décision en route : vrai pour une acceptation, faux pour un refus. */
    val envoi: Boolean? = null,
    val erreur: MessageErreur? = null,
    /** Effet de la dernière décision, annoncé au-dessus de la liste. */
    val resultat: String? = null,
)

/** [portee] mène une décision à son terme même si l'écran se ferme. */
class JustificatifsViewModel(
    private val scolarite: DepotScolarite,
    private val portee: CoroutineScope,
) : ViewModel() {
    private val _etat = MutableStateFlow(EtatJustificatifs())
    val etat: StateFlow<EtatJustificatifs> = _etat.asStateFlow()
    private var lecture: Job? = null

    fun charger() {
        lecture?.cancel()
        lecture = viewModelScope.launch {
            scolarite.justificatifsATraiter().collect { recu ->
                _etat.update { it.copy(liste = if (recu.enCours) it.liste.copy(enCours = true) else recu) }
            }
        }
    }

    fun ouvrir(justificatif: Justificatif) =
        _etat.update { it.copy(ouvert = justificatif, note = "", noteManquante = false, erreur = null, resultat = null) }

    fun fermer() = _etat.update { it.copy(ouvert = null, erreur = null) }

    fun noter(texte: String) = _etat.update { it.copy(note = texte.take(LONGUEUR_NOTE), noteManquante = false) }

    fun decider(accepte: Boolean) {
        val courant = _etat.value
        val justificatif = courant.ouvert ?: return
        if (courant.envoi != null) return
        if (!accepte && courant.note.isBlank()) {
            _etat.update { it.copy(noteManquante = true) }
            return
        }
        _etat.update { it.copy(envoi = accepte, erreur = null) }
        portee.launch {
            val (resultat, erreur) = try {
                resumeDecision(accepte, scolarite.traiterJustificatif(justificatif.id, accepte, courant.note)) to null
            } catch (erreur: ErreurApi) {
                null to erreur.enMessage()
            }
            _etat.update {
                it.copy(envoi = null, erreur = erreur, resultat = resultat, ouvert = if (erreur == null) null else it.ouvert)
            }
            charger()
        }
    }

    private companion object {
        /** Limite du serveur. */
        const val LONGUEUR_NOTE = 500
    }
}

/** Ce que la décision a changé, avec ce qu'une feuille verrouillée n'a pas laissé faire. */
internal fun resumeDecision(accepte: Boolean, effet: EffetDecision): String {
    if (!accepte) return "Justificatif refusé."
    val change = if (effet.justifiees > 0) {
        "${Formats.compter(effet.justifiees, "absence justifiée", "absences justifiées")}."
    } else {
        "Justificatif accepté."
    }
    if (effet.verrouillees == 0) return change
    val restees = Formats.compter(effet.verrouillees, "feuille verrouillée n'a", "feuilles verrouillées n'ont")
    return "$change $restees pas changé."
}
