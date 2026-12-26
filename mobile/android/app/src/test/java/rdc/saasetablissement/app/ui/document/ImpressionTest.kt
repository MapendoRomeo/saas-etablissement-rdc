package rdc.saasetablissement.app.ui.document

import android.app.Application
import android.content.Context
import android.content.pm.PackageManager
import android.os.CancellationSignal
import android.os.ParcelFileDescriptor
import android.print.PageRange
import android.print.PrintAttributes
import android.print.PrintDocumentInfo
import android.print.RetourEcriture
import android.print.RetourMiseEnPage
import androidx.test.core.app.ApplicationProvider
import java.io.File
import org.junit.Assert.assertArrayEquals
import org.junit.Assert.assertEquals
import org.junit.Assert.assertNotNull
import org.junit.Assert.assertNull
import org.junit.Assert.assertTrue
import org.junit.Rule
import org.junit.Test
import org.junit.rules.TemporaryFolder
import org.junit.runner.RunWith
import org.robolectric.RobolectricTestRunner
import org.robolectric.Shadows.shadowOf
import org.robolectric.annotation.Config

/** Un reçu, une facture ou un bulletin s'impriment depuis le téléphone (UX-FIN-07). */
@RunWith(RobolectricTestRunner::class)
@Config(sdk = [34], application = Application::class)
class ImpressionTest {
    @get:Rule
    val dossier = TemporaryFolder()

    private val papier: PrintAttributes = PrintAttributes.Builder().setMediaSize(PrintAttributes.MediaSize.ISO_A4).build()

    @Test
    fun `le PDF du serveur part tel quel a l'imprimante`() {
        val recu = dossier.newFile("recu.pdf").apply { writeBytes("%PDF-1.7 reçu".toByteArray()) }
        val impression = ImpressionPdf(recu, pages = 2)

        val miseEnPage = RetourMiseEnPage()
        impression.onLayout(null, papier, CancellationSignal(), miseEnPage, null)
        assertEquals("recu.pdf", miseEnPage.document?.name)
        assertEquals(2, miseEnPage.document?.pageCount)
        assertEquals(PrintDocumentInfo.CONTENT_TYPE_DOCUMENT, miseEnPage.document?.contentType)

        val sortie = File(dossier.root, "sortie.pdf")
        val ecriture = RetourEcriture()
        val acces = ParcelFileDescriptor.MODE_CREATE or ParcelFileDescriptor.MODE_READ_WRITE
        ParcelFileDescriptor.open(sortie, acces).use {
            impression.onWrite(arrayOf(PageRange.ALL_PAGES), it, CancellationSignal(), ecriture)
        }
        assertArrayEquals(recu.readBytes(), sortie.readBytes())
        assertEquals(PageRange.ALL_PAGES, ecriture.pages?.single())
        assertNull(ecriture.erreur)
    }

    @Test
    fun `une impression annulee ou un document disparu ne plantent pas`() {
        val impression = ImpressionPdf(File(dossier.root, "absent.pdf"), pages = 1)
        val miseEnPage = RetourMiseEnPage()
        impression.onLayout(null, papier, CancellationSignal().apply { cancel() }, miseEnPage, null)
        assertTrue(miseEnPage.annulee)

        val ecriture = RetourEcriture()
        val acces = ParcelFileDescriptor.MODE_CREATE or ParcelFileDescriptor.MODE_READ_WRITE
        ParcelFileDescriptor.open(File(dossier.root, "sortie.pdf"), acces).use {
            impression.onWrite(arrayOf(PageRange.ALL_PAGES), it, null, ecriture)
        }
        assertNotNull(ecriture.erreur)
    }

    @Test
    fun `sans service d'impression, la commande ne se montre pas`() {
        val contexte = ApplicationProvider.getApplicationContext<Context>()
        shadowOf(contexte.packageManager).setSystemFeature(PackageManager.FEATURE_PRINTING, false)
        assertNull(imprimante(contexte))
    }
}
