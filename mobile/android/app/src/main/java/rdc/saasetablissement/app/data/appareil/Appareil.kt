package rdc.saasetablissement.app.data.appareil

import android.content.Context
import android.content.SharedPreferences
import android.net.ConnectivityManager
import android.net.Network
import android.net.NetworkCapabilities
import android.os.Build
import android.os.SystemClock
import java.time.Instant
import kotlinx.coroutines.flow.MutableStateFlow
import kotlinx.coroutines.flow.StateFlow
import kotlinx.coroutines.flow.asStateFlow
import rdc.saasetablissement.app.BuildConfig
import rdc.saasetablissement.app.domain.Horloge

object HorlogeSysteme : Horloge {
    override fun maintenant(): Instant = Instant.now()
    override fun ecoule(): Long = SystemClock.elapsedRealtime()
}

/** « samsung SM-A155F » : le modèle, jamais le nom que la personne a donné à son téléphone. */
fun modeleAppareil(): String = "${Build.MANUFACTURER} ${Build.MODEL}".filter { it.code in 32..126 }.take(100)

/** Identifie l'application dans la liste des appareils connectés (US-02-06). */
fun agentUtilisateur(): String =
    "SaasEtablissement/${BuildConfig.VERSION_NAME} (Android ${Build.VERSION.RELEASE}; ${modeleAppareil()})"

/** Présence d'un réseau, pour le bandeau hors ligne ; le serveur peut rester injoignable. */
class EtatReseau(contexte: Context) {
    private val _connecte = MutableStateFlow(true)
    val connecte: StateFlow<Boolean> = _connecte.asStateFlow()

    init {
        val gestionnaire = contexte.getSystemService(ConnectivityManager::class.java)
        val actuel = gestionnaire.getNetworkCapabilities(gestionnaire.activeNetwork)
        _connecte.value = actuel?.hasCapability(NetworkCapabilities.NET_CAPABILITY_INTERNET) == true
        gestionnaire.registerDefaultNetworkCallback(
            object : ConnectivityManager.NetworkCallback() {
                override fun onCapabilitiesChanged(reseau: Network, capacites: NetworkCapabilities) {
                    _connecte.value =
                        capacites.hasCapability(NetworkCapabilities.NET_CAPABILITY_INTERNET)
                }

                override fun onLost(reseau: Network) {
                    _connecte.value = false
                }
            },
        )
    }
}

/**
 * Verrou local facultatif : il masque l'application au retour de l'arrière-plan.
 * Il ne remplace ni ne prolonge la session du serveur (architecture § 10.5).
 */
class VerrouLocal(
    private val preferences: SharedPreferences,
    private val horloge: Horloge,
) {
    private val _active = MutableStateFlow(preferences.getBoolean(CHAMP, false))
    val active: StateFlow<Boolean> = _active.asStateFlow()

    private val _verrouille = MutableStateFlow(_active.value)
    val verrouille: StateFlow<Boolean> = _verrouille.asStateFlow()

    private var masqueA: Long? = null

    fun activer(actif: Boolean) {
        preferences.edit().putBoolean(CHAMP, actif).apply()
        _active.value = actif
        if (!actif) _verrouille.value = false
    }

    fun passerEnArrierePlan() {
        masqueA = horloge.ecoule()
    }

    fun revenirAuPremierPlan() {
        val depuis = masqueA ?: return
        masqueA = null
        if (_active.value && horloge.ecoule() - depuis >= DELAI_MS) _verrouille.value = true
    }

    fun deverrouiller() {
        _verrouille.value = false
    }

    companion object {
        private const val CHAMP = "verrou_local"

        /** Laisse le temps de répondre à un appel ou de lire un code. */
        const val DELAI_MS = 60_000L
    }
}

/** Dernier espace choisi par un compte qui en a plusieurs (enseignant et parent, par exemple). */
class ChoixEspace(private val preferences: SharedPreferences) {
    private val _nom = MutableStateFlow(preferences.getString(CHAMP, null))
    val nom: StateFlow<String?> = _nom.asStateFlow()

    fun retenir(nom: String) {
        preferences.edit().putString(CHAMP, nom).apply()
        _nom.value = nom
    }

    private companion object {
        const val CHAMP = "espace"
    }
}
