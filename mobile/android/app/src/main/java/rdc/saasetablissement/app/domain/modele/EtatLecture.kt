package rdc.saasetablissement.app.domain.modele

import java.time.Instant
import rdc.saasetablissement.app.data.reseau.ErreurApi

/**
 * État d'une lecture : une copie locale peut rester affichée pendant une
 * actualisation, ou après un échec. L'écran indique alors sa date.
 */
data class EtatLecture<out T>(
    val valeur: T? = null,
    val recuA: Instant? = null,
    val enCours: Boolean = false,
    val erreur: ErreurApi? = null,
) {
    /** Rien à montrer et rien en route : seul un message d'erreur a du sens. */
    val enEchecSansCopie: Boolean get() = valeur == null && !enCours && erreur != null

    /** Une copie locale est affichée alors que le serveur n'a pas pu répondre. */
    val copieAncienne: Boolean get() = valeur != null && erreur != null
}
