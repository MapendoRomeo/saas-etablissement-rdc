package rdc.saasetablissement.app.data.local

import java.security.GeneralSecurityException
import java.time.Instant
import kotlinx.serialization.KSerializer
import rdc.saasetablissement.app.data.reseau.ErreurApi
import rdc.saasetablissement.app.data.reseau.decoder
import rdc.saasetablissement.app.data.session.Chiffreur
import rdc.saasetablissement.app.domain.Horloge
import rdc.saasetablissement.app.domain.modele.ProfilSession

class CopieLocale<T>(val valeur: T, val recuA: Instant, val empreinte: String? = null)

/** Copies chiffrées des réponses de l'API, étiquetées par établissement et utilisateur. */
class CacheLocal(
    private val dao: DocumentDao,
    private val chiffreur: Chiffreur,
    private val horloge: Horloge,
) {
    /** Une copie illisible (ancienne version, clé perdue) est ignorée, pas signalée. */
    suspend fun <T> lire(profil: ProfilSession, cle: String, serialiseur: KSerializer<T>): CopieLocale<T>? {
        val copie = lireOctets(profil, cle) ?: return null
        return try {
            CopieLocale(decoder(serialiseur, String(copie.valeur)), copie.recuA, copie.empreinte)
        } catch (_: ErreurApi.ReponseIllisible) {
            null
        }
    }

    /** Une image se garde telle quelle, sans passer par du texte. */
    suspend fun lireOctets(profil: ProfilSession, cle: String): CopieLocale<ByteArray>? {
        val document = dao.lire(profil.etablissement.id, profil.utilisateurId, cle) ?: return null
        return try {
            CopieLocale(chiffreur.dechiffrer(document.contenu), Instant.ofEpochMilli(document.recuA), document.empreinte)
        } catch (_: GeneralSecurityException) {
            null
        }
    }

    suspend fun ecrire(profil: ProfilSession, cle: String, texte: String, empreinte: String?): Instant =
        ecrireOctets(profil, cle, texte.toByteArray(), empreinte)

    suspend fun ecrireOctets(profil: ProfilSession, cle: String, octets: ByteArray, empreinte: String?): Instant {
        val recuA = horloge.maintenant()
        dao.ecrire(
            DocumentEntite(
                etablissementId = profil.etablissement.id,
                utilisateurId = profil.utilisateurId,
                cle = cle,
                contenu = chiffreur.chiffrer(octets),
                recuA = recuA.toEpochMilli(),
                empreinte = empreinte,
            ),
        )
        return recuA
    }

    /** Le serveur confirme que la copie est à jour : seule sa date change. */
    suspend fun confirmer(profil: ProfilSession, cle: String): Instant {
        val recuA = horloge.maintenant()
        dao.confirmer(profil.etablissement.id, profil.utilisateurId, cle, recuA.toEpochMilli())
        return recuA
    }

    /** De [debut] compris à [fin] exclue ; à défaut de fin, toutes les clés qui commencent par [debut]. */
    suspend fun effacer(profil: ProfilSession, debut: String, fin: String = debut + '\uFFFF') =
        dao.effacerEntre(profil.etablissement.id, profil.utilisateurId, debut, fin)

    suspend fun toutEffacer() = dao.toutEffacer()
}
