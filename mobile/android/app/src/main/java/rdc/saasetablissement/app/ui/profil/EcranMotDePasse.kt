package rdc.saasetablissement.app.ui.profil

import androidx.compose.foundation.layout.Arrangement
import androidx.compose.foundation.layout.Column
import androidx.compose.foundation.layout.fillMaxSize
import androidx.compose.foundation.layout.padding
import androidx.compose.foundation.layout.widthIn
import androidx.compose.foundation.rememberScrollState
import androidx.compose.foundation.verticalScroll
import androidx.compose.runtime.Composable
import androidx.compose.runtime.LaunchedEffect
import androidx.compose.runtime.getValue
import androidx.compose.runtime.mutableStateOf
import androidx.compose.runtime.remember
import androidx.compose.runtime.setValue
import androidx.compose.ui.Modifier
import androidx.compose.ui.autofill.ContentType
import androidx.compose.ui.text.input.ImeAction
import androidx.compose.ui.text.input.KeyboardType
import androidx.compose.ui.unit.dp
import androidx.lifecycle.ViewModel
import androidx.lifecycle.compose.collectAsStateWithLifecycle
import androidx.lifecycle.viewModelScope
import kotlinx.coroutines.flow.MutableStateFlow
import kotlinx.coroutines.flow.StateFlow
import kotlinx.coroutines.flow.asStateFlow
import kotlinx.coroutines.flow.update
import kotlinx.coroutines.launch
import rdc.saasetablissement.app.data.reseau.ErreurApi
import rdc.saasetablissement.app.data.reseau.enMessage
import rdc.saasetablissement.app.data.session.DepotSession
import rdc.saasetablissement.app.domain.saisie.PolitiqueMotDePasse
import rdc.saasetablissement.app.ui.composants.Bandeau
import rdc.saasetablissement.app.ui.composants.BoutonPrincipal
import rdc.saasetablissement.app.ui.composants.Champ
import rdc.saasetablissement.app.ui.composants.Explication
import rdc.saasetablissement.app.ui.composants.MessageFormulaire
import rdc.saasetablissement.app.ui.composants.Page
import rdc.saasetablissement.app.ui.composants.Ton
import rdc.saasetablissement.app.ui.modele
import rdc.saasetablissement.app.ui.theme.Espace

data class EtatMotDePasse(
    val erreurActuel: String? = null,
    val erreurNouveau: String? = null,
    val erreurCode: String? = null,
    val erreur: String? = null,
    /** Le compte a un second facteur : le serveur exige aussi un code. */
    val codeDemande: Boolean = false,
    val enCours: Boolean = false,
    /** Changement fait : autres appareils que le serveur vient de déconnecter. */
    val deconnectes: Int? = null,
)

/** Change le mot de passe du compte (FR-AUTH-005). Aucun mot de passe n'est gardé ici ni sur l'appareil. */
class MotDePasseViewModel(private val session: DepotSession) : ViewModel() {
    private val _etat = MutableStateFlow(EtatMotDePasse())
    val etat: StateFlow<EtatMotDePasse> = _etat.asStateFlow()

    /** Un code ne sert qu'une fois : sa preuve est gardée tant que l'on corrige un mot de passe. */
    private var preuve: String? = null

    fun changer(actuel: String, nouveau: String, code: String) {
        val avant = _etat.value
        if (avant.enCours) return
        val controle = avant.copy(
            erreurActuel = "Indiquez votre mot de passe actuel.".takeIf { actuel.isEmpty() },
            erreurNouveau = PolitiqueMotDePasse.defaut(nouveau)
                ?: "Choisissez un mot de passe différent de l'actuel.".takeIf { nouveau == actuel },
            erreurCode = "Indiquez le code.".takeIf { avant.codeDemande && preuve == null && code.isBlank() },
            erreur = null,
        )
        val complet = controle.erreurActuel == null && controle.erreurNouveau == null && controle.erreurCode == null
        _etat.value = controle.copy(enCours = complet)
        if (!complet) return
        viewModelScope.launch {
            try {
                if (avant.codeDemande && preuve == null) preuve = session.confirmerIdentite(code, ACTION)
                val deconnectes = session.changerMotDePasse(actuel, nouveau, preuve)
                preuve = null
                _etat.value = EtatMotDePasse(deconnectes = deconnectes)
            } catch (erreur: ErreurApi) {
                _etat.update { it.apres(erreur) }
            }
        }
    }

    private fun EtatMotDePasse.apres(echec: ErreurApi): EtatMotDePasse {
        val repos = copy(enCours = false)
        val texte = echec.enMessage().texte
        return when ((echec as? ErreurApi.Refus)?.code) {
            "STEP_UP_REQUIRED" -> {
                // Premier essai, ou preuve expirée pendant que la personne corrigeait sa saisie.
                val expiree = preuve != null
                preuve = null
                repos.copy(codeDemande = true, erreurCode = "Ce code a expiré. Donnez-en un nouveau.".takeIf { expiree })
            }
            "STEP_UP_FAILED" -> repos.copy(erreurCode = "Ce code est incorrect ou a déjà servi.")
            "CURRENT_PASSWORD_INVALID" -> repos.copy(erreurActuel = texte)
            "PASSWORD_UNCHANGED", "PASSWORD_POLICY_VIOLATION" -> repos.copy(erreurNouveau = texte)
            else -> repos.copy(erreur = texte)
        }
    }

    private companion object {
        const val ACTION = "password.change"
    }
}

@Composable
fun EcranMotDePasse(onRetour: () -> Unit) {
    val modele = modele("mot-de-passe") { MotDePasseViewModel(it.session) }
    val etat by modele.etat.collectAsStateWithLifecycle()
    // Jamais sauvegardés : tourner l'écran les efface, comme à la connexion.
    var actuel by remember { mutableStateOf("") }
    var nouveau by remember { mutableStateOf("") }
    var code by remember { mutableStateOf("") }
    val valider = { modele.changer(actuel, nouveau, code) }
    LaunchedEffect(etat.deconnectes) {
        if (etat.deconnectes != null) {
            actuel = ""
            nouveau = ""
            code = ""
        }
    }
    Page(titre = "Mot de passe", onRetour = onRetour) { marges ->
        Column(
            Modifier
                .padding(marges)
                .fillMaxSize()
                .verticalScroll(rememberScrollState())
                .padding(Espace.l)
                .widthIn(max = 440.dp),
            verticalArrangement = Arrangement.spacedBy(Espace.l),
        ) {
            val deconnectes = etat.deconnectes
            if (deconnectes != null) {
                Bandeau("Votre mot de passe est changé. ${autresAppareils(deconnectes)}", Ton.Succes)
            } else {
                Explication("Vos autres appareils seront déconnectés. Celui-ci reste ouvert.")
                etat.erreur?.let { MessageFormulaire(it) }
                Champ(
                    libelle = "Mot de passe actuel",
                    valeur = actuel,
                    onChange = { actuel = it },
                    secret = true,
                    erreur = etat.erreurActuel,
                    remplissage = ContentType.Password,
                    actif = !etat.enCours,
                )
                Champ(
                    libelle = "Nouveau mot de passe",
                    valeur = nouveau,
                    onChange = { nouveau = it },
                    secret = true,
                    aide = PolitiqueMotDePasse.REGLE,
                    erreur = etat.erreurNouveau,
                    remplissage = ContentType.NewPassword,
                    action = if (etat.codeDemande) ImeAction.Next else ImeAction.Done,
                    onAction = valider,
                    actif = !etat.enCours,
                )
                if (etat.codeDemande) {
                    Champ(
                        libelle = "Code de vérification",
                        valeur = code,
                        onChange = { code = it.take(LONGUEUR_CODE) },
                        clavier = KeyboardType.Ascii,
                        aide = "Votre compte a un second facteur : donnez le code affiché par votre application " +
                            "d'authentification, ou un code de secours.",
                        erreur = etat.erreurCode,
                        remplissage = ContentType.SmsOtpCode,
                        action = ImeAction.Done,
                        onAction = valider,
                        actif = !etat.enCours,
                    )
                }
                BoutonPrincipal("Changer mon mot de passe", valider, enCours = etat.enCours, texteEnCours = "Changement…")
            }
        }
    }
}

internal fun autresAppareils(nombre: Int): String = when (nombre) {
    0 -> "Aucun autre appareil n'était connecté."
    1 -> "Votre autre appareil est déconnecté."
    else -> "Vos $nombre autres appareils sont déconnectés."
}

private const val LONGUEUR_CODE = 24
