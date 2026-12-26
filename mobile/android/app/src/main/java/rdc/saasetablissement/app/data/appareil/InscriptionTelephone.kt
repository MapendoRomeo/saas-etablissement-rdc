package rdc.saasetablissement.app.data.appareil

import io.ktor.http.HttpMethod
import kotlinx.coroutines.flow.MutableStateFlow
import kotlinx.coroutines.flow.StateFlow
import kotlinx.coroutines.flow.asStateFlow
import kotlinx.coroutines.sync.Mutex
import kotlinx.coroutines.sync.withLock
import kotlinx.serialization.SerialName
import kotlinx.serialization.Serializable
import rdc.saasetablissement.app.data.reseau.ApiAuthentifiee
import rdc.saasetablissement.app.data.reseau.ErreurApi
import rdc.saasetablissement.app.data.reseau.JsonApi
import rdc.saasetablissement.app.data.reseau.RequeteApi
import rdc.saasetablissement.app.data.session.DepotSession
import rdc.saasetablissement.app.domain.modele.EtatSession

@Serializable
private class DemandeInscription(
    @SerialName("platform") val plateforme: String,
    @SerialName("token") val jeton: String,
    @SerialName("device_name") val modele: String,
)

/**
 * Inscrit ce téléphone aux notifications de l'école ouverte, ou l'en retire. [accorder] part de l'état
 * du moment, jamais d'un événement : l'appeler deux fois, ou dans le désordre, est sans effet.
 *
 * Le serveur lie le jeton à la session et le retire quand elle se ferme, changement d'école compris ;
 * l'application réinscrit donc le sien à chaque ouverture.
 */
class InscriptionTelephone(
    private val push: ServicePush,
    private val api: ApiAuthentifiee,
    private val session: DepotSession,
    private val autorisee: () -> Boolean,
    private val modele: String,
) {
    private val verrou = Mutex()

    /** Ouverture de session et jeton que le serveur connaît ; oublié avec le processus, donc redit au lancement. */
    private var connu: Pair<Int, String>? = null

    private val _echec = MutableStateFlow(false)

    /** Les notifications sont permises, mais ce téléphone n'a pas pu être inscrit : il ne reçoit rien. */
    val echec: StateFlow<Boolean> = _echec.asStateFlow()

    suspend fun accorder() {
        if (!push.disponible) return
        verrou.withLock {
            _echec.value = when {
                session.etat.value == EtatSession.Chargement -> return
                session.profil != null && autorisee() -> !inscrire()
                else -> {
                    // Déconnecté sans réseau, le serveur l'ignore encore : sans jeton, il ne joint plus ce téléphone.
                    connu = null
                    push.oublier()
                    false
                }
            }
        }
    }

    /** Un échec est repris au retour du réseau, ou de l'application au premier plan. */
    private suspend fun inscrire(): Boolean {
        val ouverture = session.ouvertures
        val jeton = push.jeton() ?: return false
        if (connu == ouverture to jeton) return true
        val demande = DemandeInscription("android", jeton, modele)
        return try {
            api.texte(
                RequeteApi(
                    HttpMethod.Post,
                    "/api/v1/notifications/devices",
                    corps = JsonApi.encodeToString(DemandeInscription.serializer(), demande),
                ),
            )
            connu = ouverture to jeton
            true
        } catch (_: ErreurApi) {
            false
        }
    }
}
