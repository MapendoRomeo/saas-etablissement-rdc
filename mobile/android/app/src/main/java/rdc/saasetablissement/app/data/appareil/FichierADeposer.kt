package rdc.saasetablissement.app.data.appareil

import android.content.Context
import android.database.Cursor
import android.graphics.Bitmap
import android.graphics.BitmapFactory
import android.graphics.Canvas
import android.graphics.Color
import android.graphics.Matrix
import android.graphics.Paint
import android.graphics.RectF
import android.media.ExifInterface
import android.net.Uri
import android.provider.OpenableColumns
import androidx.core.graphics.createBitmap
import java.io.ByteArrayOutputStream
import java.io.IOException
import java.io.InputStream
import kotlin.math.roundToInt
import rdc.saasetablissement.app.domain.formats.Formats

/** Ce qui part à l'école : une image, quelle qu'elle soit, devient un JPEG que tout le monde sait lire. */
enum class GenreFichier(val mime: String, val extension: String) {
    Pdf("application/pdf", "pdf"),
    Jpeg("image/jpeg", "jpg"),
}

/** Fichier que l'application n'envoie pas ; [message] dit pourquoi et quoi faire. */
class FichierRefuse(override val message: String) : IOException(message)

/**
 * Fichier prêt à partir, en mémoire seulement. Une image y est toujours redessinée : ni le lieu, ni l'appareil de la
 * prise de vue ne peuvent s'y trouver. [nom] est celui d'origine, sans son extension ; une photo n'en a pas.
 */
class FichierADeposer private constructor(val octets: ByteArray, val genre: GenreFichier, val nom: String?) {
    fun sansNom() = FichierADeposer(octets, genre, nom = null)

    companion object {
        /** [maximum] : taille admise par l'école, une fois l'image allégée. */
        fun preparer(brut: ByteArray, nom: String?, maximum: Long): FichierADeposer {
            if (brut.isEmpty()) throw FichierRefuse("Ce fichier est vide. Choisissez-en un autre.")
            val pdf = brut.size > PDF.size && PDF.indices.all { brut[it] == PDF[it] }
            val octets = if (pdf) brut else redessiner(brut)
            if (octets.size > maximum) throw tropLourd(octets.size.toLong(), maximum)
            return FichierADeposer(
                octets,
                if (pdf) GenreFichier.Pdf else GenreFichier.Jpeg,
                nom?.substringBeforeLast('.')?.trim()?.takeIf(String::isNotEmpty),
            )
        }

        /** Lit le fichier choisi dans une autre application, et rien au-delà de ce qu'il est raisonnable de recevoir. */
        fun lire(contexte: Context, adresse: Uri, maximum: Long): FichierADeposer {
            val (nom, taille) = contexte.contentResolver
                .query(adresse, arrayOf(OpenableColumns.DISPLAY_NAME, OpenableColumns.SIZE), null, null, null)
                ?.use { if (it.moveToFirst()) it.texte(0) to it.texte(1)?.toLongOrNull() else null }
                ?: (null to null)
            if (taille != null && taille > LECTURE_MAX) throw tropLourd(taille, maximum)
            val brut = contexte.contentResolver.openInputStream(adresse)?.use { it.lireAuPlus(LECTURE_MAX, maximum) }
                ?: throw IOException("Fichier inaccessible")
            return preparer(brut, nom, maximum)
        }
    }
}

private fun Cursor.texte(colonne: Int): String? = if (isNull(colonne)) null else getString(colonne)

private fun InputStream.lireAuPlus(limite: Int, maximum: Long): ByteArray {
    val lus = ByteArrayOutputStream()
    val tampon = ByteArray(64 * 1024)
    while (true) {
        val nombre = read(tampon)
        if (nombre < 0) return lus.toByteArray()
        lus.write(tampon, 0, nombre)
        if (lus.size() > limite) throw tropLourd(lus.size().toLong(), maximum)
    }
}

private fun tropLourd(taille: Long, maximum: Long) =
    FichierRefuse("Ce fichier pèse ${Formats.taille(taille)} : ${Formats.taille(maximum)} au plus.")

/**
 * Image droite, sur fond blanc, ramenée à [COTE_MAX_PX] : une feuille A4 y reste lisible et part dix fois plus vite sur
 * un réseau lent. L'orientation que l'appareil photo note à part est appliquée ; le reste de ses notes disparaît.
 */
private fun redessiner(brut: ByteArray): ByteArray {
    val mesure = BitmapFactory.Options().apply { inJustDecodeBounds = true }
    BitmapFactory.decodeByteArray(brut, 0, brut.size, mesure)
    val cote = maxOf(mesure.outWidth, mesure.outHeight)
    if (cote <= 0) throw FichierRefuse("Ce fichier n'est ni un PDF, ni une image. Choisissez-en un autre.")
    var reduction = 1
    while (cote / (reduction * 2) >= COTE_MAX_PX) reduction *= 2
    val source = BitmapFactory.decodeByteArray(brut, 0, brut.size, BitmapFactory.Options().apply { inSampleSize = reduction })
        ?: throw FichierRefuse("Cette image est abîmée ou incomplète. Reprenez la photo, ou choisissez-en une autre.")

    val pose = redressement(brut)
    val echelle = minOf(1f, COTE_MAX_PX.toFloat() / maxOf(source.width, source.height))
    pose.postScale(echelle, echelle)
    val cadre = RectF(0f, 0f, source.width.toFloat(), source.height.toFloat())
    pose.mapRect(cadre)
    pose.postTranslate(-cadre.left, -cadre.top)
    val droite = createBitmap(cadre.width().roundToInt().coerceAtLeast(1), cadre.height().roundToInt().coerceAtLeast(1))
    Canvas(droite).apply {
        // Un JPEG n'a pas de transparence : elle sortirait noire.
        drawColor(Color.WHITE)
        drawBitmap(source, pose, Paint(Paint.FILTER_BITMAP_FLAG))
    }
    source.recycle()
    return ByteArrayOutputStream().also {
        droite.compress(Bitmap.CompressFormat.JPEG, QUALITE, it)
        droite.recycle()
    }.toByteArray()
}

private fun redressement(brut: ByteArray): Matrix = Matrix().apply {
    val note = try {
        ExifInterface(brut.inputStream()).getAttributeInt(ExifInterface.TAG_ORIENTATION, ExifInterface.ORIENTATION_NORMAL)
    } catch (_: IOException) {
        ExifInterface.ORIENTATION_NORMAL
    }
    when (note) {
        ExifInterface.ORIENTATION_FLIP_HORIZONTAL -> postScale(-1f, 1f)
        ExifInterface.ORIENTATION_ROTATE_180 -> postRotate(180f)
        ExifInterface.ORIENTATION_FLIP_VERTICAL -> postScale(1f, -1f)
        ExifInterface.ORIENTATION_TRANSPOSE -> {
            postRotate(90f)
            postScale(-1f, 1f)
        }
        ExifInterface.ORIENTATION_ROTATE_90 -> postRotate(90f)
        ExifInterface.ORIENTATION_TRANSVERSE -> {
            postRotate(-90f)
            postScale(-1f, 1f)
        }
        ExifInterface.ORIENTATION_ROTATE_270 -> postRotate(-90f)
    }
}

private val PDF = "%PDF-".toByteArray()
private const val COTE_MAX_PX = 2400
private const val QUALITE = 85

/** Au-delà, la lecture seule épuiserait la mémoire d'un petit téléphone. */
private const val LECTURE_MAX = 40 * 1024 * 1024
