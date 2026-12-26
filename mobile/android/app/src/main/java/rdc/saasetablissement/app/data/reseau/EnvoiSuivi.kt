package rdc.saasetablissement.app.data.reseau

import io.ktor.client.engine.HttpClientEngine
import io.ktor.client.engine.okhttp.OkHttp
import io.ktor.http.ContentType
import io.ktor.http.content.OutgoingContent
import io.ktor.utils.io.ByteReadChannel
import io.ktor.utils.io.jvm.javaio.toByteReadChannel
import java.io.ByteArrayInputStream
import java.net.InetAddress
import java.net.Socket
import javax.net.SocketFactory

// Une barre d'avancement ne vaut que si elle suit le réseau. Deux réserves la rempliraient avant que rien ne soit
// parti : celle de Ktor, un mégaoctet pour `onUpload`, et celle d'Android, un demi à deux mégaoctets par connexion.

fun moteurOkHttp(): HttpClientEngine = OkHttp.create { config { socketFactory(PetiteReserve) } }

/** Fichier lu à mesure que le réseau le prend ; [progression] reçoit la part prise, de 0 à 1. */
internal class CorpsSuivi(
    private val octets: ByteArray,
    override val contentType: ContentType,
    private val progression: (Float) -> Unit,
) : OutgoingContent.ReadChannelContent() {
    override val contentLength = octets.size.toLong()

    override fun readFrom(): ByteReadChannel = object : ByteArrayInputStream(octets) {
        override fun read(tampon: ByteArray, debut: Int, longueur: Int): Int =
            super.read(tampon, debut, longueur).also { progression(pos.toFloat() / count) }
    }.toByteReadChannel()
}

private object PetiteReserve : SocketFactory() {
    private const val TAILLE = 128 * 1024
    private val ordinaire = getDefault()

    override fun createSocket(): Socket = ordinaire.createSocket().apply { sendBufferSize = TAILLE }

    // OkHttp ouvre une prise vide, puis la relie lui-même : celles-ci ne servent qu'à remplir le contrat.
    override fun createSocket(hote: String, port: Int): Socket = ordinaire.createSocket(hote, port)
    override fun createSocket(hote: String, port: Int, local: InetAddress, portLocal: Int): Socket =
        ordinaire.createSocket(hote, port, local, portLocal)
    override fun createSocket(hote: InetAddress, port: Int): Socket = ordinaire.createSocket(hote, port)
    override fun createSocket(hote: InetAddress, port: Int, local: InetAddress, portLocal: Int): Socket =
        ordinaire.createSocket(hote, port, local, portLocal)
}
