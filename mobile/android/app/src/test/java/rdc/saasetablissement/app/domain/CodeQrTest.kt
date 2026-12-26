package rdc.saasetablissement.app.domain

import java.security.MessageDigest
import org.junit.Assert.assertEquals
import org.junit.Assert.assertNotNull
import org.junit.Assert.assertNull
import org.junit.Assert.assertTrue
import org.junit.Test

/**
 * Module pour module, le code est celui de `qrcode-generator`, la bibliothèque du site, à texte,
 * correction et masque égaux. Empreintes relevées avec elle le 26 décembre 2026.
 */
class CodeQrTest {
    private fun CodeQr.lignes() = (0 until taille).map { y -> (0 until taille).joinToString("") { x -> if (noir(x, y)) "1" else "0" } }

    private fun empreinte(texte: String, masque: Int): Pair<Int, String> {
        val code = CodeQr.dessiner(texte, masque)!!
        val octets = MessageDigest.getInstance("SHA-256").digest(code.lignes().joinToString("\n").toByteArray())
        return code.taille to octets.joinToString("") { "%02x".format(it) }
    }

    @Test
    fun `le code est celui que dessine le site`() {
        assertEquals(21 to "cc6bf438f7bcc40fdb8e2f5d0ea2be0f242f40a740fc67576b298daa0f34e18b", empreinte("SaaS", 2))
        assertEquals(53 to "905b42118c3d32f0ba7808c0b6b0a3f856539380444dab57eaee2838f40adf2e", empreinte(ADRESSE, 3))
        assertEquals(69 to "0dde90aaf0e932eefc8d91efa3758f9fbfd0185edfc7308242c467729ab52406", empreinte("x".repeat(300), 2))
    }

    @Test
    fun `ses trois coins le font reconnaitre`() {
        val lignes = CodeQr.de(ADRESSE)!!.lignes()
        assertTrue(lignes.first().startsWith("11111110") && lignes.first().endsWith("01111111"))
        assertTrue(lignes.last().startsWith("11111110"))
        assertEquals(53, lignes.size)
    }

    @Test
    fun `un texte trop long ne donne pas de code illisible`() {
        assertNotNull(CodeQr.de("x".repeat(412)))
        assertNull(CodeQr.de("x".repeat(413)))
    }

    private companion object {
        const val ADRESSE = "otpauth://totp/SaaS%20%C3%89tablissement:jean%40ecole.cd?secret=JBSWY3DPEHPK3PXPJBSWY3DPEHPK3PXP" +
            "&issuer=SaaS%20%C3%89tablissement&algorithm=SHA1&digits=6&period=30"
    }
}
