package rdc.saasetablissement.app.data.session

import io.ktor.http.HttpMethod
import kotlinx.serialization.KSerializer
import kotlinx.serialization.SerialName
import kotlinx.serialization.Serializable
import kotlinx.serialization.serializer
import rdc.saasetablissement.app.data.reseau.ClientApi
import rdc.saasetablissement.app.data.reseau.ErreurApi
import rdc.saasetablissement.app.data.reseau.JsonApi
import rdc.saasetablissement.app.data.reseau.RequeteApi
import rdc.saasetablissement.app.data.reseau.decoder
import rdc.saasetablissement.app.domain.modele.AppareilConnecte
import rdc.saasetablissement.app.domain.modele.CleMfa
import rdc.saasetablissement.app.domain.modele.Etablissement

/**
 * Réponse commune à `login`, `mfa/verify`, `mfa/confirm`, `select-tenant`,
 * `switch-tenant` et `refresh` (docs/runbooks/iam-auth.md § 4.3 à 4.20).
 */
@Serializable
data class ReponseConnexion(
    @SerialName("selection_required") val selectionRequise: Boolean = false,
    @SerialName("selection_ticket") val ticketSelection: String? = null,
    @SerialName("mfa_required") val mfaRequis: Boolean = false,
    @SerialName("mfa_ticket") val ticketMfa: String? = null,
    @SerialName("mfa_enrollment_required") val activationMfaRequise: Boolean = false,
    @SerialName("mfa_enrollment_ticket") val ticketActivationMfa: String? = null,
    @SerialName("recovery_codes") val codesSecours: List<String> = emptyList(),
    @SerialName("access_token") val jetonAcces: String? = null,
    @SerialName("refresh_token") val jetonRafraichissement: String? = null,
    @SerialName("expires_in") val dureeAcces: Long = 0,
    @SerialName("refresh_expires_in") val dureeRafraichissement: Long = 0,
    @SerialName("user_id") val utilisateurId: String = "",
    @SerialName("email") val courriel: String = "",
    @SerialName("tenant") val etablissement: Etablissement? = null,
    @SerialName("memberships") val appartenances: List<Etablissement> = emptyList(),
)

@Serializable
private data class CorpsConnexion(val email: String, val password: String)

@Serializable
private data class CorpsVerificationMfa(
    @SerialName("mfa_ticket") val ticket: String,
    val code: String? = null,
    @SerialName("recovery_code") val codeSecours: String? = null,
)

@Serializable
private data class CorpsActivationMfa(
    @SerialName("enrollment_ticket") val ticket: String,
    val code: String? = null,
)

@Serializable
private data class CorpsSelection(
    @SerialName("selection_ticket") val ticket: String,
    @SerialName("tenant_id") val etablissementId: String,
)

@Serializable
private data class CorpsBascule(@SerialName("tenant_id") val etablissementId: String)

@Serializable
private data class CorpsRafraichissement(@SerialName("refresh_token") val jeton: String)

@Serializable
private data class CorpsCourriel(val email: String)

@Serializable
private data class CorpsConfirmation(
    val action: String,
    val code: String? = null,
    @SerialName("recovery_code") val codeSecours: String? = null,
)

@Serializable
private data class IdentiteConfirmee(@SerialName("step_up_token") val preuve: String)

@Serializable
private data class CorpsMotDePasse(
    @SerialName("current_password") val actuel: String,
    @SerialName("new_password") val nouveau: String,
)

@Serializable
private data class MotDePasseChange(@SerialName("sessions_revoked") val sessionsFermees: Int = 0)

@Serializable
private data class ReponseCleMfa(
    @SerialName("manual_key") val cle: String,
    @SerialName("otpauth_uri") val uri: String,
)

@Serializable
private data class ReponseSessions(val sessions: List<SessionServeur> = emptyList())

@Serializable
private data class SessionServeur(
    val id: String,
    @SerialName("current") val actuelle: Boolean = false,
    @SerialName("device") val appareil: String = "Appareil inconnu",
    @SerialName("ip_address") val adresseIp: String? = null,
    @SerialName("last_activity_at") val derniereActivite: String? = null,
    @SerialName("tenant") val etablissement: Etablissement? = null,
)

/** Points d'accès `/api/v1/auth`. */
class ApiAuth(private val client: ClientApi) {

    suspend fun connecter(courriel: String, motDePasse: String): ReponseConnexion =
        poster("login", CorpsConnexion(courriel, motDePasse))

    suspend fun verifierCode(ticket: String, code: String): ReponseConnexion =
        poster("mfa/verify", CorpsVerificationMfa(ticket, code = code))

    suspend fun verifierCodeSecours(ticket: String, code: String): ReponseConnexion =
        poster("mfa/verify", CorpsVerificationMfa(ticket, codeSecours = code))

    suspend fun preparerMfa(ticket: String): CleMfa =
        poster<_, ReponseCleMfa>("mfa/enroll", CorpsActivationMfa(ticket)).let { CleMfa(it.cle, it.uri) }

    suspend fun confirmerMfa(ticket: String, code: String): ReponseConnexion =
        poster("mfa/confirm", CorpsActivationMfa(ticket, code))

    suspend fun choisirEtablissement(ticket: String, etablissementId: String): ReponseConnexion =
        poster("select-tenant", CorpsSelection(ticket, etablissementId))

    suspend fun changerEtablissement(jeton: String, etablissementId: String): ReponseConnexion =
        poster("switch-tenant", CorpsBascule(etablissementId), jeton)

    suspend fun rafraichir(jeton: String): ReponseConnexion =
        poster("refresh", CorpsRafraichissement(jeton))

    suspend fun demanderReinitialisation(courriel: String) {
        client.texte(requete("request-password-reset", CorpsCourriel(courriel), serializer()))
    }

    suspend fun deconnecter(jeton: String) {
        client.texte(RequeteApi(HttpMethod.Post, "$RACINE/logout"), jeton)
    }

    suspend fun appareils(jeton: String): List<AppareilConnecte> =
        decoder(
            serializer<ReponseSessions>(),
            client.texte(RequeteApi(HttpMethod.Get, "$RACINE/sessions"), jeton),
        ).sessions.map {
            AppareilConnecte(
                id = it.id,
                actuel = it.actuelle,
                libelle = it.appareil,
                adresseIp = it.adresseIp,
                etablissement = it.etablissement?.nom.orEmpty(),
                derniereActivite = it.derniereActivite,
            )
        }

    suspend fun revoquerAppareil(jeton: String, id: String) {
        client.texte(RequeteApi(HttpMethod.Delete, "$RACINE/sessions/$id"), jeton)
    }

    suspend fun revoquerAutresAppareils(jeton: String) {
        client.texte(RequeteApi(HttpMethod.Post, "$RACINE/sessions/revoke-others"), jeton)
    }

    /** Preuve d'identité, valable quelques minutes, contre le code affiché ou un code de secours. */
    suspend fun confirmerIdentite(jeton: String, code: String, action: String): String {
        val chiffres = code.filterNot(Char::isWhitespace)
        val temporaire = chiffres.takeIf { it.length == 6 && it.all(Char::isDigit) }
        val corps = CorpsConfirmation(action, temporaire, code.trim().takeIf { temporaire == null })
        return poster<_, IdentiteConfirmee>("step-up", corps, jeton).preuve
    }

    /** Ferme les autres sessions du compte et rend leur nombre ; celle-ci continue. */
    suspend fun changerMotDePasse(jeton: String, actuel: String, nouveau: String, preuve: String?): Int {
        val requete = requete("change-password", CorpsMotDePasse(actuel, nouveau), serializer())
        return decoder(
            serializer<MotDePasseChange>(),
            client.texte(requete.copy(confirmation = preuve), jeton),
        ).sessionsFermees
    }

    private suspend inline fun <reified C, reified R> poster(
        action: String,
        corps: C,
        jeton: String? = null,
    ): R = decoder(serializer<R>(), client.texte(requete(action, corps, serializer()), jeton))

    private fun <C> requete(action: String, corps: C, serialiseur: KSerializer<C>) = RequeteApi(
        methode = HttpMethod.Post,
        chemin = "$RACINE/$action",
        corps = JsonApi.encodeToString(serialiseur, corps),
    )

    private companion object {
        const val RACINE = "/api/v1/auth"
    }
}

/** Champ que le contrat garantit dans ce cas ; son absence révèle une version incompatible. */
internal fun <T : Any> T?.attendu(): T = this ?: throw ErreurApi.ReponseIllisible()
