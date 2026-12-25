package rdc.saasetablissement.app.data.appareil

/**
 * Source des notifications push. L'application n'en livre aucune : Firebase
 * Cloud Messaging exige un projet Firebase et l'API n'enregistre pas encore de
 * jeton d'appareil. Les étapes restantes sont décrites dans mobile/android/README.md.
 */
interface ServicePush {
    val disponible: Boolean

    /** Jeton de cet appareil pour le compte connecté ; `null` si le service est absent. */
    suspend fun jeton(): String?
}

object PushAbsent : ServicePush {
    override val disponible = false
    override suspend fun jeton(): String? = null
}
