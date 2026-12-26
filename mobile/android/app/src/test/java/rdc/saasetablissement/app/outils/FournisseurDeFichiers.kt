package rdc.saasetablissement.app.outils

import android.content.ContentProvider
import android.content.ContentValues
import android.content.Context
import android.database.Cursor
import android.database.MatrixCursor
import android.net.Uri
import android.os.ParcelFileDescriptor
import android.provider.OpenableColumns
import androidx.test.core.app.ApplicationProvider
import java.io.File
import org.robolectric.Robolectric

/** Une autre application, galerie ou gestionnaire de fichiers, qui prête un fichier à la personne. */
class FournisseurDeFichiers : ContentProvider() {
    private fun fichier(adresse: Uri) = File(dossier(requireNotNull(context)), requireNotNull(adresse.lastPathSegment))

    override fun onCreate() = true

    override fun query(adresse: Uri, colonnes: Array<String>?, filtre: String?, valeurs: Array<String>?, ordre: String?): Cursor =
        MatrixCursor(arrayOf(OpenableColumns.DISPLAY_NAME, OpenableColumns.SIZE)).apply {
            addRow(arrayOf(adresse.lastPathSegment, fichier(adresse).length()))
        }

    override fun openFile(adresse: Uri, mode: String): ParcelFileDescriptor =
        ParcelFileDescriptor.open(fichier(adresse), ParcelFileDescriptor.MODE_READ_ONLY)

    override fun getType(adresse: Uri): String? = null
    override fun insert(adresse: Uri, valeurs: ContentValues?): Uri? = null
    override fun delete(adresse: Uri, filtre: String?, valeurs: Array<String>?) = 0
    override fun update(adresse: Uri, valeurs: ContentValues?, filtre: String?, arguments: Array<String>?) = 0

    companion object {
        private const val AUTORITE = "fichiers.test"

        private fun dossier(contexte: Context) = File(contexte.dataDir, "ailleurs").apply { mkdirs() }

        fun preter(nom: String, octets: ByteArray): Uri {
            Robolectric.setupContentProvider(FournisseurDeFichiers::class.java, AUTORITE)
            File(dossier(ApplicationProvider.getApplicationContext()), nom).writeBytes(octets)
            return Uri.Builder().scheme("content").authority(AUTORITE).appendPath(nom).build()
        }
    }
}
