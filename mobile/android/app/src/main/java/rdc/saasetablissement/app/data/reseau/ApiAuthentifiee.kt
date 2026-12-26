package rdc.saasetablissement.app.data.reseau

import io.ktor.http.HttpMethod
import kotlinx.serialization.KSerializer
import kotlinx.serialization.serializer
import rdc.saasetablissement.app.domain.modele.AdresseEnvoi

/** Source du jeton d'accès ; implémentée par le dépôt de session. */
interface FournisseurJeton {
    /** Jeton utilisable immédiatement, rafraîchi au besoin. */
    suspend fun jetonValide(): String

    /** Nouveau jeton après un refus de [jetonRefuse] ; un seul rafraîchissement à la fois. */
    suspend fun renouveler(jetonRefuse: String): String

    /** Le serveur refuse la session même après renouvellement. */
    suspend fun sessionRefusee()
}

/** Appels authentifiés : renouvelle une fois la session refusée, puis abandonne. */
class ApiAuthentifiee(
    private val client: ClientApi,
    private val jetons: FournisseurJeton,
) {
    suspend fun texte(requete: RequeteApi): String = avecSession { client.texte(requete, it) }

    suspend fun reponse(requete: RequeteApi): ReponseApi = avecSession { client.reponse(requete, it) }

    suspend fun octets(requete: RequeteApi): ByteArray = avecSession { client.octets(requete, it) }

    /** Sans session : l'adresse signée se suffit à elle-même. */
    suspend fun fichierSigne(adresse: String): FichierRecu = client.fichierSigne(adresse)

    suspend fun deposerSigne(envoi: AdresseEnvoi, octets: ByteArray, type: String, progression: (Float) -> Unit) =
        client.deposerSigne(envoi, octets, type, progression)

    /** Même chose à un lien signé par notre API, relatif à sa racine. */
    suspend fun octetsSignes(chemin: String): ByteArray = client.octets(RequeteApi(HttpMethod.Get, chemin))

    suspend fun <T> lire(
        serialiseur: KSerializer<T>,
        chemin: String,
        parametres: Map<String, String?> = emptyMap(),
    ): T = decoder(serialiseur, texte(RequeteApi(HttpMethod.Get, chemin, parametres)))

    suspend inline fun <reified T> lire(
        chemin: String,
        parametres: Map<String, String?> = emptyMap(),
    ): T = lire(serializer<T>(), chemin, parametres)

    suspend inline fun <reified C, reified R> envoyer(
        chemin: String,
        corps: C,
        methode: HttpMethod = HttpMethod.Post,
        cleIdempotence: String? = null,
    ): R = decoder(
        serializer<R>(),
        texte(
            RequeteApi(
                methode = methode,
                chemin = chemin,
                corps = JsonApi.encodeToString(serializer<C>(), corps),
                cleIdempotence = cleIdempotence,
            ),
        ),
    )

    private suspend fun <T> avecSession(appel: suspend (String) -> T): T {
        val jeton = jetons.jetonValide()
        try {
            return appel(jeton)
        } catch (erreur: ErreurApi.Refus) {
            if (!erreur.sessionRefusee) throw erreur
        }
        val nouveau = jetons.renouveler(jeton)
        try {
            return appel(nouveau)
        } catch (erreur: ErreurApi.Refus) {
            if (!erreur.sessionRefusee) throw erreur
            jetons.sessionRefusee()
            throw ErreurApi.SessionTerminee()
        }
    }
}

internal val ErreurApi.Refus.sessionRefusee: Boolean
    get() = statut == 401 && code == "SESSION_INVALID"
