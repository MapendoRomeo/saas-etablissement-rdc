package rdc.saasetablissement.app

import android.os.Bundle
import android.view.Window
import android.view.WindowManager
import androidx.activity.compose.setContent
import androidx.activity.enableEdgeToEdge
import androidx.compose.runtime.CompositionLocalProvider
import androidx.fragment.app.FragmentActivity
import rdc.saasetablissement.app.ui.LocalConteneur
import rdc.saasetablissement.app.ui.Racine
import rdc.saasetablissement.app.ui.theme.SaasEtablissementTheme

/** `FragmentActivity` est exigée par `BiometricPrompt`. */
class MainActivity : FragmentActivity() {
    private val conteneur get() = (application as SaasApplication).conteneur

    override fun onCreate(savedInstanceState: Bundle?) {
        super.onCreate(savedInstanceState)
        protegerContenu(window)
        enableEdgeToEdge()
        setContent {
            SaasEtablissementTheme {
                CompositionLocalProvider(LocalConteneur provides conteneur) { Racine() }
            }
        }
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
