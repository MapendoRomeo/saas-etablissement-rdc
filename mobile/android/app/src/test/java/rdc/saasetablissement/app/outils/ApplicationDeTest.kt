package rdc.saasetablissement.app.outils

import io.ktor.client.engine.mock.MockEngine
import io.ktor.client.engine.mock.respond
import io.ktor.http.HttpStatusCode
import io.ktor.http.headersOf
import java.util.concurrent.CopyOnWriteArrayList
import rdc.saasetablissement.app.Conteneur
import rdc.saasetablissement.app.SaasApplication

/**
 * L'application entière, sans Internet, sans Google et sans le Keystore d'Android. [onCreate] peut être
 * rappelée : c'est un nouveau processus, qui retrouve ce que le précédent a gardé sur l'appareil.
 */
class ApplicationDeTest : SaasApplication() {
    val push = PushDeTest()

    /** Corps des inscriptions de ce téléphone. */
    val inscriptions = CopyOnWriteArrayList<String>()

    override fun assembler() = Conteneur(
        contexte = this,
        moteurHttp = MockEngine { requete ->
            if (requete.url.encodedPath.endsWith("/notifications/devices")) inscriptions += requete.texte
            val etablissement = if (requete.url.encodedPath.endsWith("/switch-tenant")) "t2" else "t1"
            respond(sessionOuverte("a1", "r1", etablissement), HttpStatusCode.OK, headersOf("Content-Type", "application/json"))
        },
        urlApi = "https://api.test",
        horloge = HorlogeReglable(),
        chiffreurSession = ChiffreurDeTest,
        push = push,
    )
}
