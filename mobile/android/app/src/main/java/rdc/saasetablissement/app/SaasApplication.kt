package rdc.saasetablissement.app

import android.app.Application
import kotlinx.coroutines.launch

open class SaasApplication : Application() {
    lateinit var conteneur: Conteneur
        private set

    override fun onCreate() {
        super.onCreate()
        conteneur = assembler()
        conteneur.portee.launch { conteneur.session.demarrer() }
    }

    /** Les tests y mettent un faux réseau et leur propre chiffrement : la JVM n'a pas le Keystore d'Android. */
    protected open fun assembler(): Conteneur = Conteneur(this)
}
