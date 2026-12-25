package rdc.saasetablissement.app

import android.app.Application
import kotlinx.coroutines.launch

class SaasApplication : Application() {
    lateinit var conteneur: Conteneur
        private set

    override fun onCreate() {
        super.onCreate()
        conteneur = Conteneur(this)
        conteneur.portee.launch { conteneur.session.demarrer() }
    }
}
