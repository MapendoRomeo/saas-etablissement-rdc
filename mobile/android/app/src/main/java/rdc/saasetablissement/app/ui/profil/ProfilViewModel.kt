package rdc.saasetablissement.app.ui.profil

import androidx.lifecycle.ViewModel
import androidx.lifecycle.viewModelScope
import kotlinx.coroutines.CoroutineScope
import kotlinx.coroutines.flow.MutableStateFlow
import kotlinx.coroutines.flow.StateFlow
import kotlinx.coroutines.flow.asStateFlow
import kotlinx.coroutines.flow.update
import kotlinx.coroutines.launch
import rdc.saasetablissement.app.data.reseau.ErreurApi
import rdc.saasetablissement.app.data.reseau.MessageErreur
import rdc.saasetablissement.app.data.reseau.enMessage
import rdc.saasetablissement.app.data.session.DepotSession
import rdc.saasetablissement.app.domain.modele.AppareilConnecte
import rdc.saasetablissement.app.domain.modele.EtatLecture

data class EtatProfil(
    val appareils: EtatLecture<List<AppareilConnecte>> = EtatLecture(),
    /** Identifiant de l'appareil ou de l'établissement en cours de traitement. */
    val enCours: String? = null,
    val erreur: MessageErreur? = null,
)

/** [portee] survit à la fermeture de la session, que ces actions provoquent. */
class ProfilViewModel(
    private val session: DepotSession,
    private val portee: CoroutineScope,
) : ViewModel() {
    private val _etat = MutableStateFlow(EtatProfil())
    val etat: StateFlow<EtatProfil> = _etat.asStateFlow()

    fun chargerAppareils() {
        _etat.update { it.copy(appareils = it.appareils.copy(enCours = true, erreur = null)) }
        viewModelScope.launch {
            val lecture = try {
                EtatLecture(session.appareils())
            } catch (erreur: ErreurApi) {
                _etat.value.appareils.copy(enCours = false, erreur = erreur)
            }
            _etat.update { it.copy(appareils = lecture) }
        }
    }

    fun revoquer(appareil: AppareilConnecte) = agir(appareil.id) {
        session.revoquerAppareil(appareil.id)
        chargerAppareils()
    }

    fun revoquerAutres() = agir(AUTRES_APPAREILS) {
        session.revoquerAutresAppareils()
        chargerAppareils()
    }

    fun changerEtablissement(id: String) = agir(id) { session.changerEtablissement(id) }

    fun deconnecter() {
        portee.launch { session.deconnecter() }
    }

    fun effacerErreur() = _etat.update { it.copy(erreur = null) }

    private fun agir(cle: String, action: suspend () -> Unit) {
        if (_etat.value.enCours != null) return
        _etat.update { it.copy(enCours = cle, erreur = null) }
        portee.launch {
            val erreur = try {
                action()
                null
            } catch (erreur: ErreurApi) {
                erreur.enMessage()
            }
            _etat.update { it.copy(enCours = null, erreur = erreur) }
        }
    }

    companion object {
        const val AUTRES_APPAREILS = "autres"
    }
}
