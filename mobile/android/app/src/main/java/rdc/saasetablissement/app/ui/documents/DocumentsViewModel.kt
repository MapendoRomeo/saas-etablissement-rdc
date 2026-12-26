package rdc.saasetablissement.app.ui.documents

import androidx.lifecycle.ViewModel
import androidx.lifecycle.viewModelScope
import kotlinx.coroutines.Job
import kotlinx.coroutines.delay
import kotlinx.coroutines.flow.Flow
import kotlinx.coroutines.flow.MutableStateFlow
import kotlinx.coroutines.flow.StateFlow
import kotlinx.coroutines.flow.asStateFlow
import kotlinx.coroutines.flow.update
import kotlinx.coroutines.launch
import rdc.saasetablissement.app.data.depots.DepotDocuments
import rdc.saasetablissement.app.data.reseau.ErreurApi
import rdc.saasetablissement.app.data.reseau.MessageErreur
import rdc.saasetablissement.app.data.reseau.enMessage
import rdc.saasetablissement.app.domain.Horloge
import rdc.saasetablissement.app.domain.modele.DocumentDepose
import rdc.saasetablissement.app.domain.modele.EtatAnalyse
import rdc.saasetablissement.app.domain.modele.EtatLecture
import rdc.saasetablissement.app.domain.modele.FiltreDocuments
import rdc.saasetablissement.app.domain.modele.ReglagesDocuments

data class EtatDocuments(
    val filtre: FiltreDocuments,
    val liste: EtatLecture<List<DocumentDepose>> = EtatLecture(enCours = true),
    val total: Int = 0,
    /** Types proposés au filtre ; nuls tant que le serveur ne les a pas dits. */
    val reglages: ReglagesDocuments? = null,
    val suiteEnCours: Boolean = false,
    /** La liste affichée est restée, mais sa relecture ou sa suite a échoué. */
    val echec: MessageErreur? = null,
) {
    val aUneSuite: Boolean get() = (liste.valeur?.size ?: 0) < total
}

/** Recherche et liste des documents (UX-DOC-01), en ligne : rien n'en est écrit sur l'appareil. */
class DocumentsViewModel(
    private val documents: DepotDocuments,
    private val horloge: Horloge,
    changements: Flow<Unit>,
    filtre: FiltreDocuments,
) : ViewModel() {
    private val _etat = MutableStateFlow(EtatDocuments(filtre))
    val etat: StateFlow<EtatDocuments> = _etat.asStateFlow()

    private var page = 0
    private var lueA = 0L
    private var lecture: Job? = null
    private var suivi: Job? = null
    private var visible = false

    init {
        viewModelScope.launch { changements.collect { charger() } }
    }

    /** L'écran revient : d'un document ouvert, la liste reste où elle était ; après une longue absence, elle se relit. */
    fun revenir() {
        visible = true
        if (page == 0 || horloge.ecoule() - lueA > FRAICHEUR_MS) charger() else suivreLesAnalyses()
    }

    /** L'écran n'est plus visible : plus rien ne se relit derrière lui. */
    fun quitter() {
        visible = false
        suivi?.cancel()
    }

    fun filtrer(filtre: FiltreDocuments) {
        if (filtre == _etat.value.filtre) return
        _etat.update { EtatDocuments(filtre, reglages = it.reglages) }
        charger()
    }

    fun charger() {
        val filtre = _etat.value.filtre
        lecture?.cancel()
        _etat.update { it.copy(liste = it.liste.copy(enCours = true, erreur = null), suiteEnCours = false, echec = null) }
        lecture = viewModelScope.launch {
            launch { lireReglages() }
            try {
                val lue = documents.page(filtre, 1)
                page = 1
                lueA = horloge.ecoule()
                _etat.update { it.copy(liste = EtatLecture(lue.elements), total = lue.total) }
                suivreLesAnalyses()
            } catch (erreur: ErreurApi) {
                _etat.update { courant ->
                    // Un refus : ce qui était affiché ne doit plus l'être. Une panne : la liste reste, et le dit.
                    val gardee = courant.liste.valeur.takeIf { erreur.estTemporaire }
                    if (gardee == null) {
                        courant.copy(liste = EtatLecture(erreur = erreur), total = 0)
                    } else {
                        courant.copy(liste = EtatLecture(gardee), echec = erreur.enMessage())
                    }
                }
            }
        }
    }

    fun chargerLaSuite() {
        val courant = _etat.value
        if (courant.suiteEnCours || courant.liste.enCours || !courant.aUneSuite) return
        _etat.update { it.copy(suiteEnCours = true, echec = null) }
        lecture = viewModelScope.launch {
            try {
                val suite = documents.page(courant.filtre, page + 1)
                page++
                _etat.update {
                    // Un document ajouté entre deux pages décale la suivante : le dernier lu revient une fois.
                    val lus = (it.liste.valeur.orEmpty() + suite.elements).distinctBy(DocumentDepose::id)
                    it.copy(liste = EtatLecture(lus), total = if (suite.elements.isEmpty()) lus.size else suite.total, suiteEnCours = false)
                }
                suivreLesAnalyses()
            } catch (erreur: ErreurApi) {
                _etat.update { it.copy(suiteEnCours = false, echec = erreur.enMessage()) }
            }
        }
    }

    /** Le filtre par type manquera, rien de plus : la liste se lit sans eux. */
    private suspend fun lireReglages() {
        if (_etat.value.reglages != null) return
        try {
            val lus = documents.reglages()
            _etat.update { it.copy(reglages = lus) }
        } catch (_: ErreurApi) {
            return
        }
    }

    /**
     * Relit les documents en cours d'analyse jusqu'à leur résultat. Elle dure quelques secondes : après cinq minutes,
     * le service est arrêté, et insister userait le forfait pour rien.
     */
    private fun suivreLesAnalyses() {
        suivi?.cancel()
        if (!visible) return
        suivi = viewModelScope.launch {
            repeat(RELECTURES) {
                val attendus = _etat.value.liste.valeur.orEmpty().filter { it.etat == EtatAnalyse.EnCours }
                if (attendus.isEmpty()) return@launch
                delay(ATTENTE_MS)
                attendus.forEach { attendu ->
                    val relu = try {
                        documents.document(attendu.id)
                    } catch (_: ErreurApi) {
                        return@forEach
                    }
                    _etat.update { courant ->
                        courant.copy(liste = courant.liste.copy(valeur = courant.liste.valeur?.map { if (it.id == relu.id) relu else it }))
                    }
                }
            }
        }
    }

    private companion object {
        const val FRAICHEUR_MS = 5 * 60_000L
        const val ATTENTE_MS = 5_000L
        const val RELECTURES = 60
    }
}
