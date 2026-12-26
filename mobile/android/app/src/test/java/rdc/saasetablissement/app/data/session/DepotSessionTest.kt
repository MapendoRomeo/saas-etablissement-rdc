package rdc.saasetablissement.app.data.session

import io.ktor.http.HttpStatusCode
import java.io.IOException
import kotlinx.coroutines.CompletableDeferred
import kotlinx.coroutines.ExperimentalCoroutinesApi
import kotlinx.coroutines.async
import kotlinx.coroutines.awaitAll
import kotlinx.coroutines.launch
import kotlinx.coroutines.test.StandardTestDispatcher
import kotlinx.coroutines.test.TestScope
import kotlinx.coroutines.test.advanceUntilIdle
import kotlinx.coroutines.test.runTest
import org.junit.Assert.assertEquals
import org.junit.Assert.assertFalse
import org.junit.Assert.assertNull
import org.junit.Assert.assertThrows
import org.junit.Assert.assertTrue
import org.junit.Test
import rdc.saasetablissement.app.data.reseau.ApiAuthentifiee
import rdc.saasetablissement.app.data.reseau.ErreurApi
import rdc.saasetablissement.app.domain.modele.EtatSession
import rdc.saasetablissement.app.domain.modele.Etablissement
import rdc.saasetablissement.app.domain.modele.ProfilSession
import rdc.saasetablissement.app.domain.modele.SuiteConnexion
import rdc.saasetablissement.app.outils.DonneesEnMemoire
import rdc.saasetablissement.app.outils.HorlogeReglable
import rdc.saasetablissement.app.outils.ServeurSimule
import rdc.saasetablissement.app.outils.StockageEnMemoire
import rdc.saasetablissement.app.outils.json
import rdc.saasetablissement.app.outils.refus
import rdc.saasetablissement.app.outils.sessionOuverte
import rdc.saasetablissement.app.outils.texte

@OptIn(ExperimentalCoroutinesApi::class)
class DepotSessionTest {
    private val horloge = HorlogeReglable()
    private val donnees = DonneesEnMemoire()
    private val profil = ProfilSession("u1", "jean@ecole.cd", Etablissement("t1", "École Lumière"))
    private val proprietaire = ProprietaireLocal("u1", "t1", "j***@ecole.cd")

    private fun TestScope.depot(serveur: ServeurSimule, stockage: StockageSession) = DepotSession(
        ApiAuth(serveur.client), stockage, donnees, horloge, StandardTestDispatcher(testScheduler),
    )

    private fun stockageOuvert(jeton: String = "r1") =
        StockageEnMemoire(SessionEnregistree(jeton, profil), proprietaire)

    @Test
    fun `une session enregistree s'ouvre sans reseau`() = runTest {
        val serveur = ServeurSimule { throw IOException("pas de réseau") }
        val depot = depot(serveur, stockageOuvert())

        depot.demarrer()

        assertEquals(EtatSession.Ouverte(profil), depot.etat.value)
        assertTrue(serveur.requetes.isEmpty())
    }

    @Test
    fun `des appels simultanes ne provoquent qu'une rotation`() = runTest {
        val serveur = ServeurSimule { json(sessionOuverte("a2", "r2")) }
        val stockage = stockageOuvert()
        val depot = depot(serveur, stockage)
        depot.demarrer()

        val jetons = List(5) { async { depot.jetonValide() } }.awaitAll()

        assertEquals(List(5) { "a2" }, jetons)
        assertEquals(listOf("/api/v1/auth/refresh"), serveur.chemins())
        assertEquals("r2", stockage.lire()?.jetonRafraichissement)
    }

    @Test
    fun `une rotation en cours aboutit meme si l'ecran qui l'attendait disparait`() = runTest {
        val reponse = CompletableDeferred<Unit>()
        val serveur = ServeurSimule {
            reponse.await()
            json(sessionOuverte("a2", "r2"))
        }
        val stockage = stockageOuvert()
        val depot = depot(serveur, stockage)
        depot.demarrer()

        val ecran = launch { depot.jetonValide() }
        testScheduler.runCurrent()
        ecran.cancel()
        reponse.complete(Unit)
        advanceUntilIdle()

        // Sans cela, « r1 » serait présenté une seconde fois et révoquerait la session.
        assertEquals("r2", stockage.lire()?.jetonRafraichissement)
    }

    @Test
    fun `le jeton d'acces est renouvele avant son expiration`() = runTest {
        var rotation = 1
        val serveur = ServeurSimule {
            rotation++
            json(sessionOuverte("a$rotation", "r$rotation"))
        }
        val depot = depot(serveur, stockageOuvert())
        depot.demarrer()

        assertEquals("a2", depot.jetonValide())
        horloge.avancer(800)
        assertEquals("a2", depot.jetonValide())
        horloge.avancer(60)
        assertEquals("a3", depot.jetonValide())
    }

    @Test
    fun `un refus 401 declenche une rotation puis un seul nouvel essai`() = runTest {
        val serveur = ServeurSimule { requete ->
            when {
                requete.url.encodedPath.endsWith("/refresh") ->
                    json(sessionOuverte(if ("r1" in requete.texte) "a2" else "a3", if ("r1" in requete.texte) "r2" else "r3"))
                requete.headers["Authorization"] == "Bearer a3" -> json("""{"ok":true}""")
                else -> refus(HttpStatusCode.Unauthorized, "SESSION_INVALID")
            }
        }
        val depot = depot(serveur, stockageOuvert())
        depot.demarrer()
        val api = ApiAuthentifiee(serveur.client, depot)

        api.lire<Map<String, Boolean>>("/api/v1/me")

        assertEquals(
            listOf("/api/v1/auth/refresh", "/api/v1/me", "/api/v1/auth/refresh", "/api/v1/me"),
            serveur.chemins(),
        )
    }

    @Test
    fun `une session revoquee est fermee et le cache efface, les saisies restent`() = runTest {
        donnees.saisies = 3
        val serveur = ServeurSimule { refus(HttpStatusCode.Unauthorized, "SESSION_INVALID") }
        val stockage = stockageOuvert()
        val depot = depot(serveur, stockage)
        depot.demarrer()

        val erreur = runCatching { depot.jetonValide() }.exceptionOrNull()

        assertTrue(erreur is ErreurApi.SessionTerminee)
        val etat = depot.etat.value as EtatSession.Fermee
        assertTrue(etat.interrompue)
        assertEquals(3, etat.saisies?.nombre)
        assertEquals("j***@ecole.cd", etat.saisies?.courrielMasque)
        assertNull(stockage.lire())
        assertEquals(1, donnees.purgesCache)
        assertEquals(0, donnees.purgesTotales)
    }

    @Test
    fun `une panne pendant la rotation garde la session ouverte`() = runTest {
        val serveur = ServeurSimule { json("{}", HttpStatusCode.ServiceUnavailable) }
        val stockage = stockageOuvert()
        val depot = depot(serveur, stockage)
        depot.demarrer()

        val erreur = runCatching { depot.jetonValide() }.exceptionOrNull()

        assertTrue(erreur is ErreurApi.ServeurEnPanne)
        assertTrue(depot.etat.value is EtatSession.Ouverte)
        assertEquals("r1", stockage.lire()?.jetonRafraichissement)
    }

    @Test
    fun `la deconnexion efface tout et previent le serveur`() = runTest {
        donnees.saisies = 2
        val serveur = ServeurSimule { requete ->
            if (requete.url.encodedPath.endsWith("/refresh")) {
                json(sessionOuverte("a2", "r2"))
            } else {
                json("", HttpStatusCode.NoContent)
            }
        }
        val stockage = stockageOuvert()
        val depot = depot(serveur, stockage)
        depot.demarrer()

        assertTrue(depot.deconnecter())

        assertEquals("/api/v1/auth/logout", serveur.chemins().last())
        assertEquals("Bearer a2", serveur.requetes.last().headers["Authorization"])
        assertEquals(EtatSession.Fermee(), depot.etat.value)
        assertNull(stockage.lire())
        assertNull(stockage.lireProprietaire())
        assertEquals(1, donnees.purgesTotales)
    }

    @Test
    fun `hors ligne, la deconnexion efface l'appareil et signale que le serveur l'ignore`() = runTest {
        val serveur = ServeurSimule { throw IOException("pas de réseau") }
        val stockage = stockageOuvert()
        val depot = depot(serveur, stockage)
        depot.demarrer()

        assertFalse(depot.deconnecter())

        assertNull(stockage.lire())
        assertEquals(1, donnees.purgesTotales)
    }

    @Test
    fun `le meme compte retrouve ses saisies, un autre les efface`() = runTest {
        donnees.saisies = 2
        var utilisateur = "u1"
        val serveur = ServeurSimule { json(sessionOuverte("a", "r", utilisateur = utilisateur)) }
        val depot = depot(serveur, StockageEnMemoire(proprietaire = proprietaire))
        depot.demarrer()

        depot.connecter("jean@ecole.cd", "secret")
        assertEquals(0, donnees.purgesTotales)

        utilisateur = "u2"
        depot.connecter("marie@ecole.cd", "secret")
        assertEquals(1, donnees.purgesTotales)
    }

    @Test
    fun `changer d'etablissement purge les donnees de l'ancien`() = runTest {
        val serveur = ServeurSimule { requete ->
            if (requete.url.encodedPath.endsWith("/refresh")) {
                json(sessionOuverte("a2", "r2"))
            } else {
                json(sessionOuverte("b1", "s1", etablissement = "t2"))
            }
        }
        val stockage = stockageOuvert()
        val depot = depot(serveur, stockage)
        depot.demarrer()

        depot.changerEtablissement("t2")

        assertEquals("t2", depot.profil?.etablissement?.id)
        assertEquals("s1", stockage.lire()?.jetonRafraichissement)
        assertEquals(1, donnees.purgesTotales)
    }

    @Test
    fun `chaque reponse de connexion mene a la bonne etape`() = runTest {
        val reponses = ArrayDeque(
            listOf(
                """{"mfa_required":true,"mfa_ticket":"tm","mfa_expires_in":300,"user_id":"u1","email":"e"}""",
                """{"mfa_enrollment_required":true,"mfa_enrollment_ticket":"te","user_id":"u1","email":"e"}""",
                """{"selection_required":true,"selection_ticket":"ts","user_id":"u1","email":"e","memberships":[
                    {"membership_id":"m1","tenant_id":"t1","tenant_name":"A"},
                    {"membership_id":"m2","tenant_id":"t2","tenant_name":"B"}]}""",
                sessionOuverte("a1", "r1"),
            ),
        )
        val serveur = ServeurSimule { json(reponses.removeFirst()) }
        val depot = depot(serveur, StockageEnMemoire())
        depot.demarrer()

        assertEquals(SuiteConnexion.SecondFacteur("tm"), depot.connecter("e@f.cd", "x"))
        assertEquals(SuiteConnexion.ActivationMfa("te"), depot.connecter("e@f.cd", "x"))
        val choix = depot.connecter("e@f.cd", "x") as SuiteConnexion.ChoixEtablissement
        assertEquals(listOf("A", "B"), choix.etablissements.map { it.nom })
        assertTrue(depot.etat.value is EtatSession.Fermee)
        assertTrue(depot.connecter("e@f.cd", "x") is SuiteConnexion.Terminee)
        assertTrue(depot.etat.value is EtatSession.Ouverte)
    }

    @Test
    fun `une reponse sans jeton est signalee comme illisible`() {
        assertThrows(ErreurApi.ReponseIllisible::class.java) {
            runTest {
                val serveur = ServeurSimule { json("""{"selection_required":false,"user_id":"u1","email":"e"}""") }
                depot(serveur, StockageEnMemoire()).connecter("e@f.cd", "x")
            }
        }
    }
}
