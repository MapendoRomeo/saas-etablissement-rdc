package rdc.saasetablissement.app.ui.document

import android.content.Context
import android.content.pm.PackageManager
import android.os.Bundle
import android.os.CancellationSignal
import android.os.ParcelFileDescriptor
import android.print.PageRange
import android.print.PrintAttributes
import android.print.PrintDocumentAdapter
import android.print.PrintDocumentInfo
import android.print.PrintManager
import java.io.File
import java.io.FileOutputStream
import java.io.IOException

/** Le PDF du serveur part tel quel au service d'impression, qui choisit pages, copies et imprimante. */
internal class ImpressionPdf(private val fichier: File, private val pages: Int) : PrintDocumentAdapter() {
    override fun onLayout(
        anciens: PrintAttributes?,
        nouveaux: PrintAttributes?,
        annulation: CancellationSignal?,
        retour: LayoutResultCallback,
        details: Bundle?,
    ) {
        if (annulation?.isCanceled == true) return retour.onLayoutCancelled()
        val document = PrintDocumentInfo.Builder(fichier.name)
            .setContentType(PrintDocumentInfo.CONTENT_TYPE_DOCUMENT)
            .setPageCount(pages)
            .build()
        // La mise en page est celle du document : changer de papier ne la refait pas.
        retour.onLayoutFinished(document, false)
    }

    override fun onWrite(
        demandees: Array<out PageRange>?,
        destination: ParcelFileDescriptor,
        annulation: CancellationSignal?,
        retour: WriteResultCallback,
    ) = try {
        fichier.inputStream().use { lecture ->
            FileOutputStream(destination.fileDescriptor).use { ecriture -> lecture.copyTo(ecriture) }
        }
        retour.onWriteFinished(arrayOf(PageRange.ALL_PAGES))
    } catch (_: IOException) {
        retour.onWriteFailed("Le document n'a pas pu être préparé pour l'impression.")
    }
}

/** Nul sur un appareil sans service d'impression : la commande ne s'y montre pas. */
internal fun imprimante(contexte: Context): PrintManager? =
    if (contexte.packageManager.hasSystemFeature(PackageManager.FEATURE_PRINTING)) {
        contexte.getSystemService(PrintManager::class.java)
    } else {
        null
    }
