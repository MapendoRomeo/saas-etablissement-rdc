package rdc.saasetablissement.app.ui.document

import org.junit.Assert.assertEquals
import org.junit.Test

class FichiersTest {
    private val pdf = "%PDF-1.7".toByteArray()

    @Test
    fun `le contenu prime sur le type annonce`() {
        assertEquals("application/pdf", typeDe(pdf, "application/octet-stream"))
        assertEquals("image/jpeg", typeDe(byteArrayOf(-1, -40, -1, 0), null))
        assertEquals("image/png", typeDe(byteArrayOf(-119, 0x50, 0x4E, 0x47), "application/pdf"))
        assertEquals("text/plain", typeDe("bonjour".toByteArray(), "text/plain; charset=utf-8"))
        assertEquals("annoncé PDF sans l'être", "application/octet-stream", typeDe("bonjour".toByteArray(), "application/pdf"))
        assertEquals("application/octet-stream", typeDe(ByteArray(0), null))
    }

    @Test
    fun `le nom du fichier ne sort jamais de son dossier`() {
        assertEquals("reglement.pdf", nomDeFichier("reglement.pdf", "application/pdf"))
        assertEquals("Règlement intérieur.pdf", nomDeFichier("Règlement intérieur", "application/pdf"))
        assertEquals("etc-passwd.pdf", nomDeFichier("../../etc/passwd", "application/pdf"))
        assertEquals("photo.JPEG", nomDeFichier("photo.JPEG", "image/jpeg"))
        assertEquals("document.png", nomDeFichier("..", "image/png"))
        assertEquals("liste.docx", nomDeFichier("liste.docx", "application/vnd.openxmlformats"))
    }
}
