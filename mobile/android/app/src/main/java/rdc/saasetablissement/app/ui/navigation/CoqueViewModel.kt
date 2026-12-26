package rdc.saasetablissement.app.ui.navigation

import androidx.lifecycle.ViewModel
import androidx.lifecycle.viewModelScope
import kotlinx.coroutines.flow.MutableStateFlow
import kotlinx.coroutines.flow.SharingStarted
import kotlinx.coroutines.flow.StateFlow
import kotlinx.coroutines.flow.asStateFlow
import kotlinx.coroutines.flow.collectLatest
import kotlinx.coroutines.flow.map
import kotlinx.coroutines.flow.stateIn
import kotlinx.coroutines.launch
import rdc.saasetablissement.app.Conteneur
import rdc.saasetablissement.app.data.reseau.ErreurApi
import rdc.saasetablissement.app.data.reseau.MessageErreur
import rdc.saasetablissement.app.data.reseau.enMessage
import rdc.saasetablissement.app.domain.formats.Formats
import rdc.saasetablissement.app.domain.modele.ProfilSession
import rdc.saasetablissement.app.domain.modele.Saisie
import rdc.saasetablissement.app.domain.modele.StatutSaisie

data class ResumeSaisies(val aEnvoyer: Int = 0, val aTraiter: Int = 0) {
    companion object {
        fun de(saisies: List<Saisie>) = ResumeSaisies(
            aEnvoyer = saisies.count {
                it.statut == StatutSaisie.EnAttente || it.statut == StatutSaisie.EnCours
            },
            aTraiter = saisies.count { it.statut.aTraiter },
        )
    }
}

/** État commun à tous les onglets : droits, réseau, saisies et notifications non lues. */
class CoqueViewModel(
    private val conteneur: Conteneur,
    private val profil: ProfilSession,
) : ViewModel() {
    val connecte: StateFlow<Boolean> = conteneur.reseau.connecte

    val saisies: StateFlow<ResumeSaisies> = conteneur.saisies.observer(profil)
        .map(ResumeSaisies::de)
        .stateIn(viewModelScope, SharingStarted.WhileSubscribed(5_000), ResumeSaisies())

    private val _nonLues = MutableStateFlow(0)
    val nonLues: StateFlow<Int> = _nonLues.asStateFlow()

    private val _erreurDroits = MutableStateFlow<MessageErreur?>(null)
    val erreurDroits: StateFlow<MessageErreur?> = _erreurDroits.asStateFlow()

    private var preparation = 0L
    private var prepare = false

    init {
        // Au retour du réseau, les saisies partent sans intervention.
        viewModelScope.launch {
            conteneur.reseau.connecte.collectLatest { connecte -> if (connecte) reprendre() }
        }
        viewModelScope.launch { conteneur.notificationsChangees.collect { compterNonLues() } }
    }

    /** À chaque retour au premier plan : droits, compteur, envoi, puis préparation hors ligne. */
    fun actualiser() {
        viewModelScope.launch { reprendre() }
    }

    fun compterNonLues() {
        viewModelScope.launch {
            try {
                _nonLues.value = conteneur.scolarite.nombreNonLues()
            } catch (_: ErreurApi) {
                // Le compteur est un confort : l'ancien reste affiché.
            }
        }
    }

    private suspend fun reprendre() {
        _erreurDroits.value = conteneur.scolarite.actualiserDroits()?.enMessage()
        compterNonLues()
        if (conteneur.saisies.lister(profil).any { it.statut != StatutSaisie.Envoyee }) {
            conteneur.demanderSynchro()
        }
        val actuel = conteneur.session.profil ?: return
        val maintenant = conteneur.horloge.ecoule()
        val recente = preparation > 0 && maintenant - preparation < INTERVALLE_PREPARATION_MS
        if (!actuel.saisitHorsLigne || recente || prepare) return
        prepare = true
        try {
            // Un essai sans réponse ne compte pas : le prochain retour du réseau recommence.
            val faite = conteneur.scolarite.preparerHorsLigne(Formats.aujourdhui(conteneur.horloge.maintenant()))
            if (faite) preparation = maintenant
        } finally {
            prepare = false
        }
    }

    private companion object {
        const val INTERVALLE_PREPARATION_MS = 30 * 60_000L
    }
}
