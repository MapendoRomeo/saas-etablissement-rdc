package rdc.saasetablissement.app.ui.connexion

import io.ktor.client.engine.mock.MockRequestHandleScope
import io.ktor.client.request.HttpRequestData
import io.ktor.client.request.HttpResponseData
import io.ktor.http.HttpStatusCode
import java.io.IOException
import kotlinx.coroutines.Dispatchers
import kotlinx.coroutines.ExperimentalCoroutinesApi
import kotlinx.coroutines.test.StandardTestDispatcher
import kotlinx.coroutines.test.TestScope
import kotlinx.coroutines.test.advanceUntilIdle
import kotlinx.coroutines.test.resetMain
import kotlinx.coroutines.test.runTest
import kotlinx.coroutines.test.setMain
import org.junit.After
import org.junit.Assert.assertEquals
import org.junit.Assert.assertFalse
import org.junit.Assert.assertNull
import org.junit.Assert.assertTrue
import org.junit.Before
import org.junit.Test
import rdc.saasetablissement.app.data.session.ApiAuth
import rdc.saasetablissement.app.data.session.DepotSession
import rdc.saasetablissement.app.domain.modele.EtatSession
import rdc.saasetablissement.app.outils.DonneesEnMemoire
import rdc.saasetablissement.app.outils.HorlogeReglable
import rdc.saasetablissement.app.outils.ServeurSimule
import rdc.saasetablissement.app.outils.StockageEnMemoire
import rdc.saasetablissement.app.outils.json
import rdc.saasetablissement.app.outils.refus
import rdc.saasetablissement.app.outils.sessionOuverte
import rdc.saasetablissement.app.outils.texte

@OptIn(ExperimentalCoroutinesApi::class)
class ConnexionViewModelTest {
    private val repartiteur = StandardTestDispatcher()

    @Before
    fun preparer() = Dispatchers.setMain(repartiteur)

    @After
    fun nettoyer() = Dispatchers.resetMain()

    private class Banc(val serveur: ServeurSimule, val session: DepotSession, val modele: ConnexionViewModel)

    private fun TestScope.banc(
        reponse: suspend MockRequestHandleScope.(HttpRequestData) -> HttpResponseData,
    ): Banc {
        val serveur = ServeurSimule(reponse)
        val session = DepotSession(
            ApiAuth(serveur.client), StockageEnMemoire(), DonneesEnMemoire(), HorlogeReglable(), repartiteur,
        )
        return Banc(serveur, session, ConnexionViewModel(session))
    }

    @Test
    fun `une saisie incomplete n'appelle pas le serveur`() = runTest(repartiteur) {
        val banc = banc { error("appel inattendu") }

        banc.modele.connecter("pas-une-adresse", "secret")
        assertEquals("Indiquez une adresse e-mail valide.", banc.modele.etat.value.erreur?.texte)
        banc.modele.connecter("jean@ecole.cd", "")
        assertEquals("Indiquez votre mot de passe.", banc.modele.etat.value.erreur?.texte)

        advanceUntilIdle()
        assertTrue(banc.serveur.requetes.isEmpty())
    }

    @Test
    fun `des identifiants refuses affichent le message sans quitter l'ecran`() = runTest(repartiteur) {
        val banc = banc { refus(HttpStatusCode.Unauthorized, "INVALID_CREDENTIALS") }

        banc.modele.connecter("jean@ecole.cd", "faux")
        assertTrue(banc.modele.etat.value.enCours)
        advanceUntilIdle()

        val etat = banc.modele.etat.value
        assertFalse(etat.enCours)
        assertEquals("Adresse e-mail ou mot de passe incorrect.", etat.erreur?.texte)
        assertEquals(EtapeConnexion.Identifiants, etat.etape)
    }

    @Test
    fun `le parcours complet passe par le second facteur et le choix de l'etablissement`() = runTest(repartiteur) {
        val banc = banc { requete ->
            when (requete.url.encodedPath.substringAfterLast('/')) {
                "login" -> json("""{"mfa_required":true,"mfa_ticket":"tm","user_id":"u1","email":"e"}""")
                "verify" -> json(
                    """{"selection_required":true,"selection_ticket":"ts","user_id":"u1","email":"e","memberships":[
                        {"membership_id":"m1","tenant_id":"t1","tenant_name":"A"},
                        {"membership_id":"m2","tenant_id":"t2","tenant_name":"B"}]}""",
                )
                else -> json(sessionOuverte("a1", "r1", etablissement = "t2"))
            }
        }
        val modele = banc.modele

        modele.connecter("jean@ecole.cd", "secret")
        advanceUntilIdle()
        assertEquals(EtapeConnexion.SecondFacteur("tm"), modele.etat.value.etape)

        modele.verifierCode("123 456")
        advanceUntilIdle()
        assertEquals("""{"mfa_ticket":"tm","code":"123456"}""", banc.serveur.requetes.last().texte)
        val choix = modele.etat.value.etape as EtapeConnexion.ChoixEtablissement

        modele.choisir(choix.etablissements[1])
        advanceUntilIdle()
        assertEquals("t2", (banc.session.etat.value as EtatSession.Ouverte).profil.etablissement.id)
    }

    @Test
    fun `un code de secours est envoye comme tel`() = runTest(repartiteur) {
        val banc = banc { requete ->
            if (requete.url.encodedPath.endsWith("login")) {
                json("""{"mfa_required":true,"mfa_ticket":"tm","user_id":"u1","email":"e"}""")
            } else {
                json(sessionOuverte("a1", "r1"))
            }
        }
        banc.modele.connecter("jean@ecole.cd", "secret")
        advanceUntilIdle()

        banc.modele.basculerCodeSecours()
        banc.modele.verifierCode(" ABCDE-FGHIJ ")
        advanceUntilIdle()

        assertEquals("""{"mfa_ticket":"tm","recovery_code":"ABCDE-FGHIJ"}""", banc.serveur.requetes.last().texte)
        assertTrue(banc.session.etat.value is EtatSession.Ouverte)
    }

    @Test
    fun `un ticket expire ramene a la connexion`() = runTest(repartiteur) {
        val banc = banc { requete ->
            if (requete.url.encodedPath.endsWith("login")) {
                json("""{"mfa_required":true,"mfa_ticket":"tm","user_id":"u1","email":"e"}""")
            } else {
                refus(HttpStatusCode.Unauthorized, "MFA_TICKET_INVALID")
            }
        }
        banc.modele.connecter("jean@ecole.cd", "secret")
        advanceUntilIdle()
        banc.modele.verifierCode("123456")
        advanceUntilIdle()

        assertEquals(EtapeConnexion.Identifiants, banc.modele.etat.value.etape)
        assertEquals("Votre vérification a expiré. Recommencez la connexion.", banc.modele.etat.value.erreur?.texte)
    }

    @Test
    fun `l'activation obligatoire montre les codes de secours avant d'ouvrir la session`() = runTest(repartiteur) {
        val banc = banc { requete ->
            when (requete.url.encodedPath.substringAfterLast('/')) {
                "login" -> json("""{"mfa_enrollment_required":true,"mfa_enrollment_ticket":"te","user_id":"u1","email":"e"}""")
                "enroll" -> json("""{"manual_key":"ABCD","otpauth_uri":"otpauth://totp/x","issuer":"S","account_name":"e"}""")
                else -> json(
                    sessionOuverte("a1", "r1").replaceFirst("{", """{"enabled":true,"recovery_codes":["AAAAA-BBBBB"],"""),
                )
            }
        }
        val modele = banc.modele
        modele.connecter("promoteur@ecole.cd", "secret")
        advanceUntilIdle()
        assertEquals("ABCD", (modele.etat.value.etape as EtapeConnexion.ActivationMfa).cle?.cleManuelle)

        modele.confirmerMfa("123456")
        advanceUntilIdle()
        assertEquals(listOf("AAAAA-BBBBB"), (modele.etat.value.etape as EtapeConnexion.CodesSecours).codes)
        assertFalse(banc.session.etat.value is EtatSession.Ouverte)

        modele.codesSecoursNotes()
        advanceUntilIdle()
        assertTrue(banc.session.etat.value is EtatSession.Ouverte)
    }

    @Test
    fun `le mot de passe oublie repond de la meme facon pour toute adresse`() = runTest(repartiteur) {
        val banc = banc { json("""{"message":"ok"}""", HttpStatusCode.Accepted) }
        banc.modele.ouvrirMotDePasseOublie()

        banc.modele.demanderReinitialisation(" jean@ecole.cd ")
        advanceUntilIdle()

        assertEquals("""{"email":"jean@ecole.cd"}""", banc.serveur.requetes.single().texte)
        assertEquals(EtapeConnexion.MotDePasseOublie(envoye = true), banc.modele.etat.value.etape)
        assertNull(banc.modele.etat.value.erreur)
    }

    @Test
    fun `sans reseau, l'erreur est explicite et un nouvel essai reste possible`() = runTest(repartiteur) {
        var coupure = true
        val banc = banc { if (coupure) throw IOException("coupure") else json(sessionOuverte("a1", "r1")) }

        banc.modele.connecter("jean@ecole.cd", "secret")
        advanceUntilIdle()
        assertTrue(banc.modele.etat.value.erreur?.horsLigne == true)

        coupure = false
        banc.modele.connecter("jean@ecole.cd", "secret")
        advanceUntilIdle()
        assertTrue(banc.session.etat.value is EtatSession.Ouverte)
    }
}
