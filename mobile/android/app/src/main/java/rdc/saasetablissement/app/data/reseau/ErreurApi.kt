package rdc.saasetablissement.app.data.reseau

import java.io.IOException

/**
 * Échec d'un appel à l'API, classé selon la réaction attendue : réessayer plus
 * tard, corriger la saisie, se reconnecter ou contacter le support.
 *
 * Hérite d'[IOException] pour rester propagée telle quelle par le client HTTP.
 */
sealed class ErreurApi(message: String, cause: Throwable? = null) : IOException(message, cause) {

    /** Le serveur n'a pas pu être joint (pas de réseau, DNS, connexion refusée, délai). */
    class Injoignable(cause: Throwable? = null) : ErreurApi("Serveur injoignable", cause)

    /** Le serveur a compris la requête et l'a refusée avec un code stable. */
    class Refus(
        val statut: Int,
        val code: String,
        val details: List<String> = emptyList(),
        val reference: String? = null,
        val attendreSecondes: Int? = null,
        val corps: String? = null,
    ) : ErreurApi("Refus $statut $code")

    /** Le serveur a échoué (5xx) : la même requête pourra aboutir plus tard. */
    class ServeurEnPanne(val statut: Int, val reference: String? = null) :
        ErreurApi("Erreur serveur $statut")

    /** Réponse illisible : contrat différent de celui attendu par cette version. */
    class ReponseIllisible(cause: Throwable? = null) : ErreurApi("Réponse inattendue", cause)

    /** La session n'est plus acceptée : seule une reconnexion peut la rétablir. */
    class SessionTerminee : ErreurApi("Session terminée")

    /** Un nouvel essai, sans rien changer, a une chance d'aboutir. */
    val estTemporaire: Boolean
        get() = when (this) {
            is Injoignable, is ServeurEnPanne -> true
            is Refus -> statut == 408 || statut == 425 || statut == 429
            is ReponseIllisible, is SessionTerminee -> false
        }
}
