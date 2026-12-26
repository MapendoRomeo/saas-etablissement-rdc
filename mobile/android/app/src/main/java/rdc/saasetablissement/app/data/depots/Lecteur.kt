package rdc.saasetablissement.app.data.depots

import io.ktor.http.HttpMethod
import io.ktor.http.encodeURLParameter
import kotlin.coroutines.CoroutineContext
import kotlinx.coroutines.Dispatchers
import kotlinx.coroutines.flow.Flow
import kotlinx.coroutines.flow.flow
import kotlinx.coroutines.flow.flowOn
import kotlinx.serialization.KSerializer
import kotlinx.serialization.serializer
import rdc.saasetablissement.app.data.local.CacheLocal
import rdc.saasetablissement.app.data.local.CopieLocale
import rdc.saasetablissement.app.data.reseau.ApiAuthentifiee
import rdc.saasetablissement.app.data.reseau.ErreurApi
import rdc.saasetablissement.app.data.reseau.RequeteApi
import rdc.saasetablissement.app.data.reseau.decoder
import rdc.saasetablissement.app.domain.modele.EtatLecture
import rdc.saasetablissement.app.domain.modele.ProfilSession

/**
 * Lecture « copie locale d'abord » : la dernière réponse connue s'affiche
 * aussitôt, puis celle du serveur la remplace. Un refus explicite du serveur
 * (droit retiré, élément supprimé) masque la copie ; une panne la conserve.
 *
 * `repli` reçoit cette dernière réponse, nulle si l'écran n'a jamais été ouvert, et rend la
 * copie à montrer : il la complète par ce que l'appareil a préparé hors ligne.
 */
class Lecteur(
    private val api: ApiAuthentifiee,
    private val cache: CacheLocal,
    private val profil: () -> ProfilSession?,
    private val io: CoroutineContext = Dispatchers.IO,
) {
    inline fun <reified T> observer(
        chemin: String,
        parametres: Map<String, String?> = emptyMap(),
        noinline repli: suspend (CopieLocale<T>?) -> CopieLocale<T>? = { it },
    ): Flow<EtatLecture<T>> = observer(serializer<T>(), chemin, parametres, repli)

    fun <T> observer(
        serialiseur: KSerializer<T>,
        chemin: String,
        parametres: Map<String, String?>,
        repli: suspend (CopieLocale<T>?) -> CopieLocale<T>? = { it },
    ): Flow<EtatLecture<T>> = flow {
        val session = profil() ?: return@flow
        val cle = cleDe(chemin, parametres)
        val recue = cache.lire(session, cle, serialiseur)
        val copie = repli(recue)
        emit(EtatLecture(copie?.valeur, copie?.recuA, enCours = true))
        val etat = try {
            // L'empreinte désigne la dernière réponse du serveur, pas ce que l'appareil a préparé.
            val reponse = api.reponse(
                RequeteApi(HttpMethod.Get, chemin, parametres, empreinte = recue?.empreinte),
            )
            // La session a pu se fermer pendant l'appel : ne rien réécrire après la purge.
            if (!session.memeContexte(profil())) return@flow
            val texte = reponse.corps
            if (texte == null) {
                EtatLecture(recue?.valeur, cache.confirmer(session, cle))
            } else {
                EtatLecture(decoder(serialiseur, texte), cache.ecrire(session, cle, texte, reponse.empreinte))
            }.also {
                // Une déconnexion survenue pendant l'écriture a déjà tout effacé : rien ne revient après elle.
                if (!session.memeContexte(profil())) {
                    cache.effacer(session, cle)
                    return@flow
                }
            }
        } catch (erreur: ErreurApi) {
            if (erreur is ErreurApi.Refus && !erreur.estTemporaire) {
                EtatLecture(erreur = erreur)
            } else {
                EtatLecture(copie?.valeur, copie?.recuA, erreur = erreur)
            }
        }
        emit(etat)
    }.flowOn(io)

    /**
     * Lecture sans copie locale, pour ce qui ne doit pas rester sur l'appareil : un salaire,
     * le motif d'une absence. Hors ligne, il n'y a donc rien à montrer.
     */
    inline fun <reified T> enLigne(
        chemin: String,
        parametres: Map<String, String?> = emptyMap(),
    ): Flow<EtatLecture<T>> = enLigne(serializer<T>(), chemin, parametres)

    fun <T> enLigne(
        serialiseur: KSerializer<T>,
        chemin: String,
        parametres: Map<String, String?>,
    ): Flow<EtatLecture<T>> = flow {
        emit(EtatLecture(enCours = true))
        val etat = try {
            EtatLecture(api.lire(serialiseur, chemin, parametres))
        } catch (erreur: ErreurApi) {
            EtatLecture(erreur = erreur)
        }
        emit(etat)
    }.flowOn(io)

    /** Copie locale seule, sans appel réseau. */
    suspend inline fun <reified T> copie(
        chemin: String,
        parametres: Map<String, String?> = emptyMap(),
    ): CopieLocale<T>? = copie(serializer<T>(), chemin, parametres)

    suspend fun <T> copie(
        serialiseur: KSerializer<T>,
        chemin: String,
        parametres: Map<String, String?>,
    ): CopieLocale<T>? = profil()?.let { cache.lire(it, cleDe(chemin, parametres), serialiseur) }

    private fun cleDe(chemin: String, parametres: Map<String, String?>): String = parametres
        .filterValues { it != null }
        .toSortedMap()
        .entries
        .joinToString("&", prefix = "$chemin?") { (nom, valeur) -> "$nom=${valeur.orEmpty().encodeURLParameter()}" }
        .removeSuffix("?")
}
