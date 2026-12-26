package rdc.saasetablissement.app

import android.content.Intent
import android.os.Bundle
import android.view.Window
import android.view.WindowManager
import androidx.activity.compose.setContent
import androidx.activity.enableEdgeToEdge
import androidx.compose.runtime.CompositionLocalProvider
import androidx.fragment.app.FragmentActivity
import kotlinx.coroutines.launch
import rdc.saasetablissement.app.data.appareil.MessagesTelephone.Companion.MESSAGE
import rdc.saasetablissement.app.data.appareil.messageTouche
import rdc.saasetablissement.app.ui.LocalConteneur
import rdc.saasetablissement.app.ui.Racine
import rdc.saasetablissement.app.ui.theme.SaasEtablissementTheme

/** `FragmentActivity` est exigée par `BiometricPrompt`. */
class MainActivity : FragmentActivity() {
    private val conteneur get() = (application as SaasApplication).conteneur

    override fun onCreate(savedInstanceState: Bundle?) {
        super.onCreate(savedInstanceState)
        protegerContenu(window)
        // Recréée après une rotation, l'activité rejouerait un message déjà ouvert : elle ne reprend que celui qui attend.
        if (savedInstanceState == null) {
            retenirLeMessage(intent)
        } else {
            savedInstanceState.getString(MESSAGE)?.let { conteneur.messageTouche.value = it }
        }
        enableEdgeToEdge()
        setContent {
            SaasEtablissementTheme {
                CompositionLocalProvider(LocalConteneur provides conteneur) { Racine() }
            }
        }
    }

    override fun onNewIntent(intent: Intent) {
        super.onNewIntent(intent)
        retenirLeMessage(intent)
    }

    /** Aller chercher un code dans une autre application peut arrêter celle-ci : le message attend toujours la connexion. */
    override fun onSaveInstanceState(outState: Bundle) {
        super.onSaveInstanceState(outState)
        outState.putString(MESSAGE, conteneur.messageTouche.value)
    }

    private fun retenirLeMessage(intent: Intent) {
        messageTouche(intent)?.let { conteneur.messageTouche.value = it }
    }

    override fun onResume() {
        super.onResume()
        // L'accord a pu changer dans la question d'Android ou dans les réglages du téléphone.
        conteneur.portee.launch { conteneur.telephone.accorder() }
    }

    override fun onStart() {
        super.onStart()
        conteneur.auPremierPlan = true
        conteneur.verrou.revenirAuPremierPlan()
    }

    override fun onStop() {
        super.onStop()
        conteneur.auPremierPlan = false
        if (!isChangingConfigurations) conteneur.verrou.passerEnArrierePlan()
    }
}

/**
 * Notes et absences d'enfants, soldes, salaire : ni capture d'écran, ni aperçu dans les
 * applications récentes. Laissé libre en développement pour la recette visuelle.
 */
internal fun protegerContenu(fenetre: Window, developpement: Boolean = BuildConfig.DEBUG) {
    if (developpement) return
    fenetre.setFlags(WindowManager.LayoutParams.FLAG_SECURE, WindowManager.LayoutParams.FLAG_SECURE)
}
