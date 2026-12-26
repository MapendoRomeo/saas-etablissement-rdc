package android.print

/**
 * Retours que le système passe à un adaptateur d'impression. Leur constructeur est réservé à ce
 * paquet : c'est la seule raison de ce fichier.
 */
class RetourMiseEnPage : PrintDocumentAdapter.LayoutResultCallback() {
    var document: PrintDocumentInfo? = null
    var annulee = false

    override fun onLayoutFinished(info: PrintDocumentInfo, changed: Boolean) {
        document = info
    }

    override fun onLayoutCancelled() {
        annulee = true
    }
}

class RetourEcriture : PrintDocumentAdapter.WriteResultCallback() {
    var pages: Array<PageRange>? = null
    var erreur: CharSequence? = null

    override fun onWriteFinished(pages: Array<PageRange>) {
        this.pages = pages
    }

    override fun onWriteFailed(error: CharSequence?) {
        erreur = error
    }
}
