package rdc.saasetablissement.app.ui.navigation

import androidx.compose.runtime.Composable
import androidx.compose.runtime.LaunchedEffect
import androidx.compose.runtime.getValue
import androidx.compose.runtime.mutableStateOf
import androidx.compose.runtime.remember
import androidx.compose.runtime.setValue
import androidx.compose.ui.Modifier
import androidx.lifecycle.ViewModel
import androidx.lifecycle.compose.collectAsStateWithLifecycle
import androidx.lifecycle.viewModelScope
import kotlinx.coroutines.CoroutineScope
import kotlinx.coroutines.Job
import kotlinx.coroutines.async
import kotlinx.coroutines.coroutineScope
import kotlinx.coroutines.delay
import kotlinx.coroutines.flow.MutableSharedFlow
import kotlinx.coroutines.flow.MutableStateFlow
import kotlinx.coroutines.flow.StateFlow
import kotlinx.coroutines.flow.asStateFlow
import kotlinx.coroutines.flow.lastOrNull
import kotlinx.coroutines.launch
import kotlinx.serialization.SerialName
import kotlinx.serialization.Serializable
import rdc.saasetablissement.app.R
import rdc.saasetablissement.app.data.depots.DepotScolarite
import rdc.saasetablissement.app.data.reseau.ErreurApi
import rdc.saasetablissement.app.data.reseau.MessageErreur
import rdc.saasetablissement.app.data.reseau.decoder
import rdc.saasetablissement.app.data.reseau.enMessage
import rdc.saasetablissement.app.data.session.DepotSession
import rdc.saasetablissement.app.domain.modele.Etablissement
import rdc.saasetablissement.app.domain.modele.NotificationRecue
import rdc.saasetablissement.app.domain.modele.ProfilSession
import rdc.saasetablissement.app.domain.navigation.Espace
import rdc.saasetablissement.app.domain.navigation.espacesDe
import rdc.saasetablissement.app.ui.LocalConteneur
import rdc.saasetablissement.app.ui.composants.Bandeau
import rdc.saasetablissement.app.ui.composants.Confirmation
import rdc.saasetablissement.app.ui.composants.Ton
import rdc.saasetablissement.app.ui.modele
import rdc.saasetablissement.app.ui.profil.ConfirmationEtablissement

/** Ce que devient un message touché hors de l'application, une fois relu avec la session. */
sealed interface SuiteMessage {
    data object EnCours : SuiteMessage

    data class Ouvrir(val destination: Destination) : SuiteMessage

    /** Le message est bien à cette personne, dans une autre de ses écoles. */
    data class AutreEcole(val ecole: Etablissement) : SuiteMessage

    data class Refus(val message: MessageErreur, val reessayable: Boolean) : SuiteMessage
}

/**
 * Le message du téléphone n'apporte qu'un identifiant : le serveur dit s'il est à ce compte et à cette
 * école, puis où il mène. [touche] le garde tant qu'il n'est ni ouvert ni abandonné : une connexion ou
 * un changement d'école passe entre-temps.
 */
class OuvertureViewModel(
    private val touche: MutableStateFlow<String?>,
    private val scolarite: DepotScolarite,
    private val session: DepotSession,
    private val notificationsChangees: MutableSharedFlow<Unit>,
    /** Mène à leur terme la lecture et le changement d'école, qui ferme la session de cet écran. */
    private val portee: CoroutineScope,
) : ViewModel() {
    private val _suite = MutableStateFlow<SuiteMessage?>(null)
    val suite: StateFlow<SuiteMessage?> = _suite.asStateFlow()
    private var travail: Job? = null

    init {
        viewModelScope.launch { touche.collect(::chercher) }
    }

    fun reessayer() = chercher(touche.value)

    fun changerEcole(ecole: Etablissement) {
        _suite.value = SuiteMessage.EnCours
        portee.launch {
            try {
                session.changerEtablissement(ecole.id)
            } catch (erreur: ErreurApi) {
                _suite.value = refus(erreur)
            }
        }
    }

    /** Ouvert ou abandonné, le message ne revient pas. */
    fun finir() {
        touche.value = null
    }

    private fun chercher(id: String?) {
        travail?.cancel()
        _suite.value = id?.let { SuiteMessage.EnCours }
        if (id != null) travail = viewModelScope.launch { _suite.value = suiteDe(id) }
    }

    private suspend fun suiteDe(id: String): SuiteMessage? = try {
        val notification = coroutineScope {
            // Un droit a pu être donné ou retiré depuis la dernière ouverture.
            val droits = async { scolarite.actualiserDroits() }
            scolarite.notification(id).also { droits.await() }
        }
        marquerLue(id)
        ouvertureDe(notification)
    } catch (erreur: ErreurApi) {
        ecoleDe(erreur)?.let(SuiteMessage::AutreEcole) ?: refus(erreur)
    }

    private fun marquerLue(id: String) = portee.launch {
        try {
            scolarite.marquerLue(id, depuisUnMessage = true)
        } catch (_: ErreurApi) {
            // Elle reste non lue : ce n'est pas une raison de ne pas l'ouvrir.
        }
        notificationsChangees.tryEmit(Unit)
    }

    /** Nul si la session s'est fermée pendant la lecture : le message attend la connexion suivante. */
    private suspend fun ouvertureDe(notification: NotificationRecue): SuiteMessage? {
        val profil = session.profil ?: return null
        // Rien à ouvrir sur un téléphone : le message se lit en entier dans la liste.
        val liste = SuiteMessage.Ouvrir(Destination(Route.Notifications))
        val directe = destinationDe(notification) ?: return liste
        val perdu = SuiteMessage.Refus(DROIT_PERDU, reessayable = false)
        if (!peutOuvrir(directe.route, profil)) {
            // L'école prévient aussi l'élève d'un paiement fait pour lui ; cette page n'a jamais été la sienne.
            return if (directe.route == Route.Paiements && Espace.Eleve in espacesDe(profil)) liste else perdu
        }
        if (!notification.versUneFamille) return SuiteMessage.Ouvrir(directe)
        // Le lien avec l'enfant a pu être retiré, et un message adressé à une classe ne nomme pas l'élève.
        val lecture = scolarite.enfants().lastOrNull() ?: return null
        val enfants = lecture.valeur.takeIf { lecture.erreur == null } ?: return SuiteMessage.Ouvrir(directe)
        val destination = destinationDe(notification, enfants) ?: directe
        val lie = destination.eleveId == null || enfants.any { it.eleve.id == destination.eleveId }
        return if (lie) SuiteMessage.Ouvrir(destination) else perdu
    }

    /** Nul quand la session vient de se fermer : l'écran de connexion prend la suite. */
    private fun refus(erreur: ErreurApi): SuiteMessage? = when {
        erreur is ErreurApi.SessionTerminee -> null
        erreur is ErreurApi.Refus && erreur.statut == 404 -> SuiteMessage.Refus(INTROUVABLE, reessayable = false)
        else -> SuiteMessage.Refus(erreur.enMessage(), erreur.estTemporaire)
    }

    private fun ecoleDe(erreur: ErreurApi): Etablissement? {
        if (erreur !is ErreurApi.Refus || erreur.code != "NOTIFICATION_OTHER_SCHOOL") return null
        return try {
            decoder(MessageDAilleurs.serializer(), erreur.corps.orEmpty()).ecole
        } catch (_: ErreurApi) {
            null
        }
    }

    private companion object {
        val DROIT_PERDU = MessageErreur(
            "Accès retiré",
            "Votre compte n'ouvre plus la page de ce message. Si c'est une erreur, contactez l'établissement.",
        )
        val INTROUVABLE = MessageErreur(
            "Message introuvable",
            "Il n'existe plus, ou il s'adresse à un autre compte.",
        )
    }
}

@Serializable
private class MessageDAilleurs(@SerialName("data") val ecole: Etablissement)

/** Sur un réseau lent, le toucher semblerait sans effet ; sur un bon, ce bandeau ne ferait que clignoter. */
@Composable
private fun Attente(modifier: Modifier) {
    var longue by remember { mutableStateOf(false) }
    LaunchedEffect(Unit) {
        delay(ATTENTE_VISIBLE_MS)
        longue = true
    }
    if (longue) Bandeau("Ouverture de votre message…", Ton.Info, modifier, icone = R.drawable.ic_notifications)
}

private const val ATTENTE_VISIBLE_MS = 300L

/** Mène à la page d'un message touché sur le téléphone, ou dit pourquoi elle ne s'ouvre pas. */
@Composable
fun OuvertureMessage(profil: ProfilSession, ouvrir: (Route) -> Unit, modifier: Modifier = Modifier) {
    val conteneur = LocalConteneur.current
    val modele = modele("message-touche") {
        OuvertureViewModel(it.messageTouche, it.scolarite, it.session, it.notificationsChangees, it.portee)
    }
    val suite by modele.suite.collectAsStateWithLifecycle()
    LaunchedEffect(suite) {
        val destination = (suite as? SuiteMessage.Ouvrir)?.destination ?: return@LaunchedEffect
        destination.eleveId?.let { conteneur.enfantChoisi.value = it }
        ouvrir(destination.route)
        modele.finir()
    }
    when (val etat = suite) {
        SuiteMessage.EnCours -> Attente(modifier)
        is SuiteMessage.AutreEcole -> ConfirmationEtablissement(
            profil = profil,
            etablissement = etat.ecole,
            raison = "Ce message vient de « ${etat.ecole.nom} ».",
            onConfirmer = { modele.changerEcole(etat.ecole) },
            onAnnuler = modele::finir,
        )
        is SuiteMessage.Refus -> Confirmation(
            titre = etat.message.titre,
            texte = etat.message.texte,
            action = if (etat.reessayable) "Réessayer" else "Voir mes notifications",
            annuler = "Fermer",
            destructif = false,
            onConfirmer = {
                if (etat.reessayable) {
                    modele.reessayer()
                } else {
                    ouvrir(Route.Notifications)
                    modele.finir()
                }
            },
            onAnnuler = modele::finir,
        )
        is SuiteMessage.Ouvrir, null -> Unit
    }
}
