package rdc.saasetablissement.app.data.session

import android.content.SharedPreferences
import android.util.Base64
import java.security.GeneralSecurityException
import kotlinx.serialization.Serializable
import kotlinx.serialization.SerializationException
import rdc.saasetablissement.app.data.reseau.JsonApi
import rdc.saasetablissement.app.domain.modele.ProfilSession

/** Seul le jeton de rafraîchissement est conservé ; le jeton d'accès reste en mémoire. */
@Serializable
data class SessionEnregistree(
    val jetonRafraichissement: String,
    val profil: ProfilSession,
)

/** Propriétaire des données locales : elles sont effacées dès qu'un autre compte se connecte. */
@Serializable
data class ProprietaireLocal(
    val utilisateurId: String,
    val etablissementId: String,
    val courrielMasque: String,
)

interface StockageSession {
    fun lire(): SessionEnregistree?
    fun ecrire(session: SessionEnregistree)
    fun effacer()
    fun lireProprietaire(): ProprietaireLocal?
    fun ecrireProprietaire(proprietaire: ProprietaireLocal?)
}

class StockageSessionChiffre(
    private val chiffreur: Chiffreur,
    private val preferences: SharedPreferences,
) : StockageSession {

    override fun lire(): SessionEnregistree? = lireChamp(SESSION) {
        JsonApi.decodeFromString(SessionEnregistree.serializer(), it)
    }

    // commit() et non apply() : un jeton déjà tourné côté serveur et perdu ici
    // serait rejoué au prochain lancement et révoquerait toute la session.
    override fun ecrire(session: SessionEnregistree) =
        ecrireChamp(SESSION, JsonApi.encodeToString(SessionEnregistree.serializer(), session))

    override fun effacer() {
        preferences.edit().remove(SESSION).commit()
    }

    override fun lireProprietaire(): ProprietaireLocal? = lireChamp(PROPRIETAIRE) {
        JsonApi.decodeFromString(ProprietaireLocal.serializer(), it)
    }

    override fun ecrireProprietaire(proprietaire: ProprietaireLocal?) {
        if (proprietaire == null) {
            preferences.edit().remove(PROPRIETAIRE).commit()
        } else {
            ecrireChamp(
                PROPRIETAIRE,
                JsonApi.encodeToString(ProprietaireLocal.serializer(), proprietaire),
            )
        }
    }

    private fun ecrireChamp(champ: String, texte: String) {
        val chiffre = chiffreur.chiffrer(texte.toByteArray())
        preferences.edit().putString(champ, Base64.encodeToString(chiffre, Base64.NO_WRAP)).commit()
    }

    /** Un contenu indéchiffrable (clé Keystore perdue, fichier altéré) équivaut à une absence. */
    private fun <T> lireChamp(champ: String, decoder: (String) -> T): T? {
        val texte = preferences.getString(champ, null) ?: return null
        return try {
            decoder(String(chiffreur.dechiffrer(Base64.decode(texte, Base64.NO_WRAP))))
        } catch (_: GeneralSecurityException) {
            null
        } catch (_: SerializationException) {
            null
        } catch (_: IllegalArgumentException) {
            null
        }
    }

    private companion object {
        const val SESSION = "session"
        const val PROPRIETAIRE = "proprietaire"
    }
}
