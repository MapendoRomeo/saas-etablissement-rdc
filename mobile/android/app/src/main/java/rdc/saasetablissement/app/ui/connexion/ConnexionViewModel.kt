package rdc.saasetablissement.app.ui.connexion

import androidx.lifecycle.ViewModel
import androidx.lifecycle.viewModelScope
import kotlinx.coroutines.flow.MutableStateFlow
import kotlinx.coroutines.flow.StateFlow
import kotlinx.coroutines.flow.asStateFlow
import kotlinx.coroutines.flow.update
import kotlinx.coroutines.launch
import rdc.saasetablissement.app.data.reseau.ErreurApi
import rdc.saasetablissement.app.data.reseau.MessageErreur
import rdc.saasetablissement.app.data.reseau.enMessage
import rdc.saasetablissement.app.data.session.DepotSession
import rdc.saasetablissement.app.data.session.ReponseConnexion
import rdc.saasetablissement.app.domain.modele.CleMfa
import rdc.saasetablissement.app.domain.modele.Etablissement
import rdc.saasetablissement.app.domain.modele.SuiteConnexion

sealed interface EtapeConnexion {
    data object Identifiants : EtapeConnexion

    data class SecondFacteur(val ticket: String, val codeSecours: Boolean = false) : EtapeConnexion

    /** [cle] est nulle tant que le serveur ne l'a pas fournie. */
    data class ActivationMfa(val ticket: String, val cle: CleMfa? = null) : EtapeConnexion

    data class CodesSecours(val codes: List<String>, val suite: ReponseConnexion) : EtapeConnexion

    data class ChoixEtablissement(
        val ticket: String,
        val etablissements: List<Etablissement>,
    ) : EtapeConnexion

    data class MotDePasseOublie(val envoye: Boolean = false) : EtapeConnexion
}

data class EtatConnexion(
    val etape: EtapeConnexion = EtapeConnexion.Identifiants,
    val enCours: Boolean = false,
    val erreur: MessageErreur? = null,
)

class ConnexionViewModel(private val session: DepotSession) : ViewModel() {
    private val _etat = MutableStateFlow(EtatConnexion())
    val etat: StateFlow<EtatConnexion> = _etat.asStateFlow()

    fun connecter(courriel: String, motDePasse: String) {
        val manque = when {
            !courrielPlausible(courriel) -> "Indiquez une adresse e-mail valide."
            motDePasse.isEmpty() -> "Indiquez votre mot de passe."
            else -> null
        }
        if (manque != null) {
            _etat.update { it.copy(erreur = MessageErreur("Saisie incomplète", manque)) }
            return
        }
        executer { avancer(session.connecter(courriel, motDePasse)) }
    }

    fun verifierCode(code: String) {
        val etape = _etat.value.etape as? EtapeConnexion.SecondFacteur ?: return
        executer {
            avancer(
                if (etape.codeSecours) {
                    session.verifierCodeSecours(etape.ticket, code.trim())
                } else {
                    session.verifierCode(etape.ticket, code.filter(Char::isDigit))
                },
            )
        }
    }

    fun basculerCodeSecours() = _etat.update {
        val etape = it.etape as? EtapeConnexion.SecondFacteur ?: return@update it
        it.copy(etape = etape.copy(codeSecours = !etape.codeSecours), erreur = null)
    }

    fun chargerCleMfa() {
        val etape = _etat.value.etape as? EtapeConnexion.ActivationMfa ?: return
        executer { obtenirCle(etape) }
    }

    private suspend fun obtenirCle(etape: EtapeConnexion.ActivationMfa) {
        val cle = session.preparerMfa(etape.ticket)
        _etat.update { it.copy(etape = etape.copy(cle = cle)) }
    }

    fun confirmerMfa(code: String) {
        val etape = _etat.value.etape as? EtapeConnexion.ActivationMfa ?: return
        executer {
            val (codes, reponse) = session.confirmerMfa(etape.ticket, code.filter(Char::isDigit))
            _etat.update { it.copy(etape = EtapeConnexion.CodesSecours(codes, reponse)) }
        }
    }

    fun codesSecoursNotes() {
        val etape = _etat.value.etape as? EtapeConnexion.CodesSecours ?: return
        executer { avancer(session.terminer(etape.suite)) }
    }

    fun choisir(etablissement: Etablissement) {
        val etape = _etat.value.etape as? EtapeConnexion.ChoixEtablissement ?: return
        executer { avancer(session.choisirEtablissement(etape.ticket, etablissement.id)) }
    }

    fun ouvrirMotDePasseOublie() =
        _etat.update { EtatConnexion(etape = EtapeConnexion.MotDePasseOublie()) }

    fun demanderReinitialisation(courriel: String) {
        if (!courrielPlausible(courriel)) {
            _etat.update {
                it.copy(erreur = MessageErreur("Saisie incomplète", "Indiquez une adresse e-mail valide."))
            }
            return
        }
        executer {
            session.demanderReinitialisation(courriel)
            _etat.update { it.copy(etape = EtapeConnexion.MotDePasseOublie(envoye = true)) }
        }
    }

    fun recommencer() = _etat.update { EtatConnexion() }

    private suspend fun avancer(suite: SuiteConnexion) {
        val etape = when (suite) {
            is SuiteConnexion.SecondFacteur -> EtapeConnexion.SecondFacteur(suite.ticket)
            is SuiteConnexion.ActivationMfa -> EtapeConnexion.ActivationMfa(suite.ticket)
            is SuiteConnexion.ChoixEtablissement ->
                EtapeConnexion.ChoixEtablissement(suite.ticket, suite.etablissements)
            is SuiteConnexion.Terminee -> EtapeConnexion.Identifiants
        }
        _etat.update { it.copy(etape = etape) }
        // Dans la même action : une seconde, demandée ici, serait refusée tant que celle-ci n'est pas finie.
        if (etape is EtapeConnexion.ActivationMfa) obtenirCle(etape)
    }

    private fun executer(action: suspend () -> Unit) {
        if (_etat.value.enCours) return
        _etat.update { it.copy(enCours = true, erreur = null) }
        viewModelScope.launch {
            try {
                action()
                _etat.update { it.copy(enCours = false) }
            } catch (erreur: ErreurApi) {
                _etat.update { etat ->
                    // Un ticket expiré n'est plus utilisable : retour à la première étape.
                    val expire = (erreur as? ErreurApi.Refus)?.code in TICKETS_EXPIRES
                    etat.copy(
                        etape = if (expire) EtapeConnexion.Identifiants else etat.etape,
                        enCours = false,
                        erreur = erreur.enMessage(),
                    )
                }
            }
        }
    }

    private companion object {
        val TICKETS_EXPIRES = setOf(
            "MFA_TICKET_INVALID",
            "MFA_ENROLLMENT_TICKET_INVALID",
            "SELECTION_TICKET_INVALID",
        )
    }
}

/** Contrôle de saisie minimal ; la validation complète appartient au serveur. */
internal fun courrielPlausible(courriel: String): Boolean =
    Regex("""^[^\s@]+@[^\s@]+\.[^\s@]+$""").matches(courriel.trim())
