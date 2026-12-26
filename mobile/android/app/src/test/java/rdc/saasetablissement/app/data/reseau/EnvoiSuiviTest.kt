package rdc.saasetablissement.app.data.reseau

import java.io.DataInputStream
import java.net.InetAddress
import java.net.InetSocketAddress
import java.net.ServerSocket
import java.util.concurrent.CopyOnWriteArrayList
import java.util.concurrent.CountDownLatch
import kotlin.concurrent.thread
import kotlinx.coroutines.runBlocking
import org.junit.Assert.assertArrayEquals
import org.junit.Assert.assertEquals
import org.junit.Assert.assertTrue
import org.junit.Test
import rdc.saasetablissement.app.domain.modele.AdresseEnvoi

/** Le vrai client devant un serveur qui tarde à lire : la barre d'avancement suit le réseau, pas la mémoire du téléphone. */
class EnvoiSuiviTest {
    @Test(timeout = 60_000)
    fun `la part annoncee attend que le reseau la prenne`() {
        val fichier = ByteArray(2 * 1024 * 1024) { it.toByte() }
        val parts = CopyOnWriteArrayList<Float>()
        val lire = CountDownLatch(1)
        lateinit var recu: ByteArray
        ServerSocket().use { serveur ->
            serveur.receiveBufferSize = 64 * 1024
            serveur.bind(InetSocketAddress(InetAddress.getLoopbackAddress(), 0))
            val stockage = thread {
                serveur.accept().use { prise ->
                    val entree = DataInputStream(prise.getInputStream())
                    val entetes = StringBuilder()
                    while (!entetes.endsWith("\r\n\r\n")) entetes.append(entree.readByte().toInt().toChar())
                    lire.await()
                    val longueur = Regex("Content-Length: (\\d+)", RegexOption.IGNORE_CASE).find(entetes)!!.groupValues[1].toInt()
                    recu = ByteArray(longueur).also(entree::readFully)
                    prise.getOutputStream().write("HTTP/1.1 200 OK\r\nContent-Length: 0\r\n\r\n".toByteArray())
                }
            }
            val adresse = "http://127.0.0.1:${serveur.localPort}"
            val envoi = thread {
                runBlocking { ClientApi(adresse, moteurOkHttp(), "test").deposerSigne(AdresseEnvoi("$adresse/depot"), fichier, "image/jpeg", parts::add) }
            }

            do {
                val avant = parts.size
                Thread.sleep(500)
            } while (parts.isEmpty() || parts.size != avant)
            assertTrue("${parts.last()} annoncé alors que le serveur n'a rien lu", parts.last() < 0.4f)

            lire.countDown()
            envoi.join()
            stockage.join()
        }
        assertArrayEquals(fichier, recu)
        assertEquals("croissante", parts.sorted(), parts.toList())
        assertEquals(1f, parts.last())
    }
}
