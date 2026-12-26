package rdc.saasetablissement.app.data.depots

import io.ktor.http.HttpMethod
import kotlin.coroutines.CoroutineContext
import kotlinx.coroutines.Dispatchers
import kotlinx.coroutines.flow.Flow
import kotlinx.coroutines.flow.flow
import kotlinx.coroutines.withContext
import rdc.saasetablissement.app.data.local.CacheLocal
import rdc.saasetablissement.app.data.reseau.ApiAuthentifiee
import rdc.saasetablissement.app.data.reseau.ErreurApi
import rdc.saasetablissement.app.data.reseau.RequeteApi
import rdc.saasetablissement.app.domain.modele.Elements
import rdc.saasetablissement.app.domain.modele.EtatLecture
import rdc.saasetablissement.app.domain.modele.ProfilSession
import rdc.saasetablissement.app.domain.modele.VersionPhoto

/**
 * Photos des élèves (FR-STD-001), facultatives. Gardées avec les lectures de l'appareil et chiffrées comme elles : la
 * déconnexion, un changement d'école ou un accès retiré les effacent. Sans réseau, seules celles déjà vues se montrent.
 */
class DepotPhotos(
    private val api: ApiAuthentifiee,
    private val lecteur: Lecteur,
    private val cache: CacheLocal,
    private val profil: () -> ProfilSession?,
    private val io: CoroutineContext = Dispatchers.IO,
) {
    /** Version de la photo de chaque élève de la classe qui en a une. Une photo que l'école a retirée quitte l'appareil. */
    fun deLaClasse(classeId: String): Flow<EtatLecture<Map<String, String>>> = flow {
        var connues = emptyMap<String, String>()
        lecteur.observer<Elements<VersionPhoto>>("$RACINE/photos", mapOf("class_id" to classeId)).collect { etat ->
            val lues = etat.valeur?.elements?.associate { it.eleveId to it.version }
            if (lues != null) {
                if (!etat.enCours && etat.erreur == null) (connues.keys - lues.keys).forEach { oublier(it) }
                connues = lues
            }
            emit(EtatLecture(lues, etat.recuA, etat.enCours, etat.erreur))
        }
    }

    /** Image de cette [version], lue sur l'appareil si elle y est ; nulle si elle manque : les initiales la remplacent. */
    suspend fun image(eleveId: String, version: String): ByteArray? = withContext(io) {
        val session = profil() ?: return@withContext null
        val cle = cleDe(eleveId)
        cache.lireOctets(session, cle)?.takeIf { it.empreinte == version }?.let { return@withContext it.valeur }
        try {
            val octets = api.octets(RequeteApi(HttpMethod.Get, cle))
            // La session a pu se fermer pendant l'appel : ne rien réécrire après la purge.
            if (octets.isEmpty() || !session.memeContexte(profil())) return@withContext null
            cache.ecrireOctets(session, cle, octets, version)
            if (!session.memeContexte(profil())) cache.effacer(session, cle)
            octets
        } catch (erreur: ErreurApi) {
            // Droit perdu ou élève parti : sa photo ne reste pas sur l'appareil.
            if (erreur is ErreurApi.Refus && !erreur.estTemporaire) cache.effacer(session, cle)
            null
        }
    }

    private suspend fun oublier(eleveId: String) = profil()?.let { cache.effacer(it, cleDe(eleveId)) }

    private fun cleDe(eleveId: String) = "$RACINE/$eleveId/photo"

    private companion object {
        const val RACINE = "/api/v1/students"
    }
}
