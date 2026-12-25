package rdc.saasetablissement.app.domain

import java.time.Instant

/** Temps injecté : heure civile pour l'affichage, temps écoulé pour les durées de validité. */
interface Horloge {
    fun maintenant(): Instant

    /** Millisecondes monotones, insensibles à un réglage manuel de l'heure du téléphone. */
    fun ecoule(): Long
}
