package rdc.saasetablissement.app.domain.modele

import kotlinx.serialization.SerialName
import kotlinx.serialization.Serializable

@Serializable
data class Etablissement(
    @SerialName("tenant_id") val id: String,
    @SerialName("tenant_name") val nom: String,
    @SerialName("membership_id") val appartenanceId: String = "",
)

/** Identité et contexte de la session, conservés chiffrés pour ouvrir l'application hors ligne. */
@Serializable
data class ProfilSession(
    val utilisateurId: String,
    val courriel: String,
    val etablissement: Etablissement,
    val appartenances: List<Etablissement> = emptyList(),
    val nomAffiche: String? = null,
    val roles: List<String> = emptyList(),
    val nomsRoles: List<String> = emptyList(),
    val permissions: Set<String> = emptySet(),
    /** Modules souscrits par l'école ; nul dans un profil gardé par une version antérieure. */
    val modules: Set<String>? = null,
    val proprietaire: Boolean = false,
    val enseignantId: String? = null,
    val tuteurId: String? = null,
    val eleveId: String? = null,
    val employeId: String? = null,
    val annee: String? = null,
    /** Faux tant que `GET /me` n'a pas répondu une première fois : les droits sont inconnus. */
    val droitsConnus: Boolean = false,
) {
    val peutChangerEtablissement: Boolean
        get() = appartenances.any { it.id != etablissement.id }

    /** Un abonnement encore inconnu ne masque rien : le serveur tranche à chaque appel. */
    fun souscrit(module: String): Boolean = modules?.contains(module) ?: true

    /** Chacun lit ses propres fiches, sans permission particulière. */
    val litSesFichesDePaie: Boolean get() = employeId != null && souscrit("payroll")

    val traiteJustificatifs: Boolean get() = "attendance.justify" in permissions && souscrit("attendance")

    val consulteNotes: Boolean
        get() = "exam.read" in permissions && "grade.read" in permissions && souscrit("assessment")

    fun memeContexte(autre: ProfilSession?): Boolean =
        autre != null && utilisateurId == autre.utilisateurId && etablissement.id == autre.etablissement.id
}

/** Compte dont des saisies non envoyées restent sur l'appareil après une fin de session. */
data class SaisiesConservees(val courrielMasque: String, val nombre: Int)

sealed interface EtatSession {
    data object Chargement : EtatSession

    /** [interrompue] : la session a été refusée par le serveur, pas fermée par l'utilisateur. */
    data class Fermee(
        val interrompue: Boolean = false,
        val saisies: SaisiesConservees? = null,
    ) : EtatSession

    data class Ouverte(val profil: ProfilSession) : EtatSession
}

/** Étape qui suit une authentification acceptée par le serveur. */
sealed interface SuiteConnexion {
    data class SecondFacteur(val ticket: String) : SuiteConnexion
    data class ActivationMfa(val ticket: String) : SuiteConnexion
    data class ChoixEtablissement(
        val ticket: String,
        val etablissements: List<Etablissement>,
    ) : SuiteConnexion

    data class Terminee(val profil: ProfilSession) : SuiteConnexion
}

/** Clé à enregistrer dans une application d'authentification (RFC 6238). */
data class CleMfa(val cleManuelle: String, val uri: String)

data class AppareilConnecte(
    val id: String,
    val actuel: Boolean,
    val libelle: String,
    val adresseIp: String?,
    val etablissement: String,
    val derniereActivite: String?,
)

/** « jean.mukendi@ecole.cd » devient « j***@ecole.cd » : assez pour se reconnaître. */
fun masquerCourriel(courriel: String): String {
    val arobase = courriel.indexOf('@')
    return if (arobase <= 0) "***" else "${courriel.first()}***${courriel.substring(arobase)}"
}
