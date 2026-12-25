package rdc.saasetablissement.app.data.session

import android.content.SharedPreferences
import android.security.keystore.KeyGenParameterSpec
import android.security.keystore.KeyProperties
import android.util.Base64
import java.security.GeneralSecurityException
import java.security.KeyStore
import java.security.SecureRandom
import javax.crypto.Cipher
import javax.crypto.KeyGenerator
import javax.crypto.SecretKey
import javax.crypto.spec.GCMParameterSpec
import javax.crypto.spec.SecretKeySpec

interface Chiffreur {
    fun chiffrer(clair: ByteArray): ByteArray

    @Throws(GeneralSecurityException::class)
    fun dechiffrer(chiffre: ByteArray): ByteArray
}

/** AES-256-GCM ; le vecteur d'initialisation, tiré par le fournisseur, précède le chiffré. */
class ChiffreurAesGcm(private val cle: () -> SecretKey) : Chiffreur {
    override fun chiffrer(clair: ByteArray): ByteArray {
        val chiffreur = Cipher.getInstance(TRANSFORMATION)
        chiffreur.init(Cipher.ENCRYPT_MODE, cle())
        return chiffreur.iv + chiffreur.doFinal(clair)
    }

    override fun dechiffrer(chiffre: ByteArray): ByteArray {
        if (chiffre.size <= TAILLE_IV) throw GeneralSecurityException("Contenu chiffré tronqué")
        val chiffreur = Cipher.getInstance(TRANSFORMATION)
        chiffreur.init(
            Cipher.DECRYPT_MODE,
            cle(),
            GCMParameterSpec(TAILLE_ETIQUETTE_BITS, chiffre, 0, TAILLE_IV),
        )
        return chiffreur.doFinal(chiffre, TAILLE_IV, chiffre.size - TAILLE_IV)
    }

    private companion object {
        const val TRANSFORMATION = "AES/GCM/NoPadding"
        const val TAILLE_IV = 12
        const val TAILLE_ETIQUETTE_BITS = 128
    }
}

/** Clé AES-256 non exportable, gardée par Android Keystore (matériel lorsqu'il est disponible). */
class CleKeystore(private val alias: String) {
    private val magasin: KeyStore = KeyStore.getInstance(FOURNISSEUR).apply { load(null) }

    @Synchronized
    fun obtenir(): SecretKey =
        (magasin.getKey(alias, null) as? SecretKey) ?: KeyGenerator
            .getInstance(KeyProperties.KEY_ALGORITHM_AES, FOURNISSEUR)
            .apply {
                init(
                    KeyGenParameterSpec.Builder(
                        alias,
                        KeyProperties.PURPOSE_ENCRYPT or KeyProperties.PURPOSE_DECRYPT,
                    )
                        .setBlockModes(KeyProperties.BLOCK_MODE_GCM)
                        .setEncryptionPaddings(KeyProperties.ENCRYPTION_PADDING_NONE)
                        .setKeySize(256)
                        .build(),
                )
            }
            .generateKey()

    private companion object {
        const val FOURNISSEUR = "AndroidKeyStore"
    }
}

/**
 * Clé de chiffrement de la base locale, elle-même chiffrée par Keystore.
 *
 * Une clé intermédiaire évite un aller-retour matériel par ligne (coûteux sur
 * les appareils d'entrée de gamme) ; la détruire rend toute donnée oubliée illisible.
 */
class CleDonneesLocales(
    private val maitre: Chiffreur,
    private val preferences: SharedPreferences,
) {
    private var enMemoire: SecretKey? = null

    @Synchronized
    fun obtenir(): SecretKey = enMemoire ?: (relire() ?: creer()).also { enMemoire = it }

    @Synchronized
    fun detruire() {
        enMemoire = null
        preferences.edit().remove(CHAMP).commit()
    }

    private fun relire(): SecretKey? = preferences.getString(CHAMP, null)?.let { texte ->
        try {
            SecretKeySpec(maitre.dechiffrer(Base64.decode(texte, Base64.NO_WRAP)), "AES")
        } catch (_: GeneralSecurityException) {
            null
        }
    }

    private fun creer(): SecretKey {
        val octets = ByteArray(32).also(SecureRandom()::nextBytes)
        preferences.edit()
            .putString(CHAMP, Base64.encodeToString(maitre.chiffrer(octets), Base64.NO_WRAP))
            .commit()
        return SecretKeySpec(octets, "AES")
    }

    private companion object {
        const val CHAMP = "cle_donnees"
    }
}
