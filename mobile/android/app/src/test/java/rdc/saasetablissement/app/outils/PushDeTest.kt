package rdc.saasetablissement.app.outils

import rdc.saasetablissement.app.data.appareil.ServicePush

/** Tient la place de Google : rend [valeur], nulle s'il est injoignable, et compte ce qu'on lui demande. */
class PushDeTest(@Volatile var valeur: String? = "jeton-1") : ServicePush {
    override val disponible = true

    @Volatile
    var demandes = 0
        private set

    @Volatile
    var oublis = 0
        private set

    override suspend fun jeton(): String? {
        demandes++
        return valeur
    }

    override suspend fun oublier() {
        oublis++
    }
}
