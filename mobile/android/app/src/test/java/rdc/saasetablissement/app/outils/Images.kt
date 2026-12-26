package rdc.saasetablissement.app.outils

import android.graphics.Bitmap
import android.graphics.Canvas
import android.graphics.Color
import android.graphics.Paint
import java.io.ByteArrayOutputStream

/** Une image de [largeur] × [hauteur], bleue avec son coin haut gauche rouge : son sens se lit à ce coin. */
fun imageAvecCoin(largeur: Int, hauteur: Int, format: Bitmap.CompressFormat = Bitmap.CompressFormat.JPEG, fond: Int = Color.BLUE): ByteArray {
    val image = Bitmap.createBitmap(largeur, hauteur, Bitmap.Config.ARGB_8888)
    image.eraseColor(fond)
    Canvas(image).drawRect(0f, 0f, largeur / 4f, hauteur / 4f, Paint().apply { color = Color.RED })
    return ByteArrayOutputStream().also { image.compress(format, 95, it) }.toByteArray()
}

fun imageUnie(cote: Int, couleur: Int): ByteArray {
    val image = Bitmap.createBitmap(cote, cote, Bitmap.Config.ARGB_8888).apply { eraseColor(couleur) }
    return ByteArrayOutputStream().also { image.compress(Bitmap.CompressFormat.JPEG, 95, it) }.toByteArray()
}

/** Le même JPEG, avec ce qu'un appareil photo y note : le sens de l'image, et un lieu. */
fun ByteArray.avecNotes(orientation: Int, lieu: String): ByteArray {
    val tiff = ByteArrayOutputStream().apply {
        write("MM".toByteArray())
        write(byteArrayOf(0, 42, 0, 0, 0, 8, 0, 2))
        // Orientation (0x0112), puis un répertoire GPS (0x8825) qui commence après celui-ci.
        write(byteArrayOf(0x01, 0x12, 0, 3, 0, 0, 0, 1, 0, orientation.toByte(), 0, 0))
        write(byteArrayOf(0x88.toByte(), 0x25, 0, 4, 0, 0, 0, 1, 0, 0, 0, 38))
        write(byteArrayOf(0, 0, 0, 0))
        // Un repère de datum (0x0012) : du texte, comme une position.
        write(byteArrayOf(0, 1, 0, 0x12, 0, 2, 0, 0, 0, lieu.length.toByte(), 0, 0, 0, 56, 0, 0, 0, 0))
        write(lieu.toByteArray())
    }.toByteArray()
    val corps = "Exif".toByteArray() + byteArrayOf(0, 0) + tiff
    val taille = corps.size + 2
    val segment = byteArrayOf(-1, 0xE1.toByte(), (taille shr 8).toByte(), taille.toByte()) + corps
    return copyOfRange(0, 2) + segment + copyOfRange(2, size)
}

fun ByteArray.contient(texte: String): Boolean = String(this, Charsets.ISO_8859_1).contains(texte)
