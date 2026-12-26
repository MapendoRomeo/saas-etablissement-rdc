package rdc.saasetablissement.app.data.appareil

import android.app.Application
import android.content.Context
import android.graphics.Bitmap
import android.graphics.BitmapFactory
import android.graphics.Color
import android.net.Uri
import androidx.test.core.app.ApplicationProvider
import java.io.File
import java.io.IOException
import org.junit.Assert.assertArrayEquals
import org.junit.Assert.assertEquals
import org.junit.Assert.assertFalse
import org.junit.Assert.assertNull
import org.junit.Assert.assertTrue
import org.junit.Test
import org.junit.runner.RunWith
import org.robolectric.RobolectricTestRunner
import org.robolectric.annotation.Config
import org.robolectric.annotation.GraphicsMode
import rdc.saasetablissement.app.outils.FournisseurDeFichiers
import rdc.saasetablissement.app.outils.avecNotes
import rdc.saasetablissement.app.outils.contient
import rdc.saasetablissement.app.outils.imageAvecCoin

/** Ce qui part à l'école : jamais un lieu, jamais un autre genre de fichier, jamais plus lourd qu'elle ne l'accepte. */
@RunWith(RobolectricTestRunner::class)
@GraphicsMode(GraphicsMode.Mode.NATIVE)
@Config(sdk = [34], application = Application::class)
class FichierADeposerTest {
    private val maximum = 20L * 1024 * 1024

    private fun FichierADeposer.image(): Bitmap = BitmapFactory.decodeByteArray(octets, 0, octets.size)

    private fun Bitmap.rougeEn(x: Int, y: Int) = getPixel(x, y).let { Color.red(it) > 180 && Color.blue(it) < 80 }

    private fun refus(geste: () -> Unit): String = try {
        geste()
        throw AssertionError("refus attendu")
    } catch (refus: FichierRefuse) {
        refus.message
    }

    @Test
    fun `une photo part droite, sans le lieu ni l'appareil`() {
        val brute = imageAvecCoin(800, 600).avecNotes(orientation = 6, lieu = "KINSHASA-GPS")
        assertTrue(brute.contient("KINSHASA-GPS"))

        val photo = FichierADeposer.preparer(brute, nom = null, maximum)

        assertEquals(GenreFichier.Jpeg, photo.genre)
        assertNull(photo.nom)
        assertFalse("le lieu est parti", photo.octets.contient("KINSHASA-GPS"))
        assertFalse("des notes sont parties", photo.octets.contient("Exif"))
        // Tournée d'un quart de tour à droite : le coin haut gauche passe en haut à droite.
        val image = photo.image()
        assertEquals(listOf(600, 800), listOf(image.width, image.height))
        assertTrue(image.rougeEn(590, 10))
        assertFalse(image.rougeEn(10, 10))
    }

    @Test
    fun `chaque sens note par l'appareil photo est redresse`() {
        val coins = mapOf(1 to (5 to 5), 3 to (794 to 594), 6 to (594 to 5), 8 to (5 to 794))
        for ((orientation, coin) in coins) {
            val image = FichierADeposer.preparer(imageAvecCoin(800, 600).avecNotes(orientation, "x"), null, maximum).image()
            assertTrue("sens $orientation", image.rougeEn(coin.first, coin.second))
        }
    }

    @Test
    fun `une grande photo s'allege sans se deformer`() {
        val image = FichierADeposer.preparer(imageAvecCoin(4000, 3000), "IMG_1.jpg", maximum).image()
        assertEquals(listOf(2400, 1800), listOf(image.width, image.height))
        assertTrue(image.rougeEn(20, 20))
    }

    @Test
    fun `une image transparente arrive sur fond blanc, en JPEG`() {
        val png = imageAvecCoin(400, 300, Bitmap.CompressFormat.PNG, fond = Color.TRANSPARENT)
        val fichier = FichierADeposer.preparer(png, "capture.ecran.png", maximum)
        assertEquals(GenreFichier.Jpeg, fichier.genre)
        assertEquals("capture.ecran", fichier.nom)
        val pixel = fichier.image().getPixel(390, 290)
        assertTrue("fond ${Integer.toHexString(pixel)}", Color.red(pixel) > 240 && Color.green(pixel) > 240 && Color.blue(pixel) > 240)
    }

    @Test
    fun `un PDF part tel quel, un autre fichier ne part pas`() {
        val pdf = "%PDF-1.7 contenu".toByteArray()
        val fichier = FichierADeposer.preparer(pdf, "Acte de naissance.PDF", maximum)
        assertEquals(GenreFichier.Pdf, fichier.genre)
        assertEquals("Acte de naissance", fichier.nom)
        assertArrayEquals(pdf, fichier.octets)

        assertEquals("Ce fichier est vide. Choisissez-en un autre.", refus { FichierADeposer.preparer(ByteArray(0), null, maximum) })
        assertTrue(refus { FichierADeposer.preparer("PK bulletin.docx".toByteArray(), null, maximum) }.startsWith("Ce fichier n'est ni un PDF, ni une image"))
        assertEquals(
            "Ce fichier pèse 3 Ko : 2 Ko au plus.",
            refus { FichierADeposer.preparer(pdf + ByteArray(3 * 1024 - pdf.size), null, 2 * 1024) }.replace('\u00A0', ' '),
        )
    }

    @Test
    fun `un fichier choisi dans une autre application garde son nom, et se lit sans rien ecrire`() {
        val contexte = ApplicationProvider.getApplicationContext<Context>()
        val prete = FournisseurDeFichiers.preter("Diplôme d'État.pdf", "%PDF-1.4".toByteArray())
        val avant = contexte.cacheDir.walk().count()

        val lu = FichierADeposer.lire(contexte, prete, maximum)
        assertArrayEquals("%PDF-1.4".toByteArray(), lu.octets)
        assertEquals("Diplôme d'État", lu.nom)

        assertEquals("rien d'écrit dans le cache", avant, contexte.cacheDir.walk().count())
        try {
            FichierADeposer.lire(contexte, Uri.fromFile(File("/absent.pdf")), maximum)
            throw AssertionError("fichier absent accepté")
        } catch (_: IOException) {
            // Attendu : l'écran dit que le fichier n'a pas pu être lu.
        }
    }
}
