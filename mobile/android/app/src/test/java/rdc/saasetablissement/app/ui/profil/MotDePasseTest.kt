package rdc.saasetablissement.app.ui.profil

import io.ktor.client.engine.mock.MockRequestHandleScope
import io.ktor.client.request.HttpRequestData
import io.ktor.client.request.HttpResponseData
import io.ktor.http.HttpStatusCode
import java.io.IOException
import kotlinx.coroutines.Dispatchers
import kotlinx.coroutines.ExperimentalCoroutinesApi
import kotlinx.coroutines.test.StandardTestDispatcher
import kotlinx.coroutines.test.advanceUntilIdle
import kotlinx.coroutines.test.resetMain
import kotlinx.coroutines.test.runTest
import kotlinx.coroutines.test.setMain
import org.junit.After
import org.junit.Assert.assertEquals
import org.junit.Assert.assertNull
import org.junit.Assert.assertTrue
import org.junit.Before
import org.junit.Test
import rdc.saasetablissement.app.domain.saisie.PolitiqueMotDePasse
import rdc.saasetablissement.app.outils.BancScolaire
import rdc.saasetablissement.app.outils.json
import rdc.saasetablissement.app.outils.refus
import rdc.saasetablissement.app.outils.texte

/** Changer son mot de passe depuis le téléphone (FR-AUTH-005). */
@OptIn(ExperimentalCoroutinesApi::class)
class MotDePasseTest {
    private val repartiteur = StandardTestDispatcher()

    @Before
    fun preparer() = Dispatchers.setMain(repartiteur)

    @After
    fun nettoyer() = Dispatchers.resetMain()

    private fun banc(reponse: suspend MockRequestHandleScope.(HttpRequestData) -> HttpResponseData) =
        BancScolaire(repartiteur, reponse = reponse)

    private fun BancScolaire.envois(chemin: String) = serveur.requetes.filter { it.url.encodedPath.endsWith(chemin) }

    @Test
    fun `l'actuel et le nouveau partent, et les autres appareils sont deconnectes`() = runTest(repartiteur) {
        val banc = banc { json("""{"changed":true,"sessions_revoked":2}""") }
        banc.session.demarrer()
        val modele = MotDePasseViewModel(banc.session)
        modele.changer("ancien-mot-1234", "nouveau-mot-5678", "")
        advanceUntilIdle()

        val requete = banc.envois("/auth/change-password").single()
        assertEquals("""{"current_password":"ancien-mot-1234","new_password":"nouveau-mot-5678"}""", requete.texte)
        assertNull("aucune preuve sans second facteur", requete.headers["X-Step-Up-Token"])
        assertEquals(EtatMotDePasse(deconnectes = 2), modele.etat.value)
        assertEquals("Vos 2 autres appareils sont déconnectés.", autresAppareils(2))
        assertEquals("Aucun autre appareil n'était connecté.", autresAppareils(0))
    }

    @Test
    fun `un compte a second facteur donne un code, une seule fois`() = runTest(repartiteur) {
        var actuelJuste = false
        val banc = banc { requete ->
            when {
                requete.url.encodedPath.endsWith("/auth/step-up") ->
                    if ("000000" in requete.texte) refus(HttpStatusCode.Unauthorized, "STEP_UP_FAILED") else json("""{"step_up_token":"preuve"}""")
                requete.headers["X-Step-Up-Token"] == null -> refus(HttpStatusCode.Unauthorized, "STEP_UP_REQUIRED")
                !actuelJuste -> refus(HttpStatusCode.UnprocessableEntity, "CURRENT_PASSWORD_INVALID")
                else -> json("""{"changed":true,"sessions_revoked":0}""")
            }
        }
        banc.session.demarrer()
        val modele = MotDePasseViewModel(banc.session)
        modele.changer("ancien-faux-1234", "nouveau-mot-5678", "")
        advanceUntilIdle()
        assertTrue("le champ du code apparaît", modele.etat.value.codeDemande)
        assertNull(modele.etat.value.erreurCode)
        assertEquals("un code demandé n'est pas une session perdue", 1, banc.envois("/auth/change-password").size)

        modele.changer("ancien-faux-1234", "nouveau-mot-5678", " ")
        assertEquals("Indiquez le code.", modele.etat.value.erreurCode)
        modele.changer("ancien-faux-1234", "nouveau-mot-5678", "000 000")
        advanceUntilIdle()
        assertEquals("Ce code est incorrect ou a déjà servi.", modele.etat.value.erreurCode)
        assertEquals("le code refusé n'est pas redonné", 1, banc.envois("/auth/step-up").size)

        modele.changer("ancien-faux-1234", "nouveau-mot-5678", "123 456")
        advanceUntilIdle()
        assertEquals("Ce n'est pas votre mot de passe actuel.", modele.etat.value.erreurActuel)
        assertEquals("""{"action":"password.change","code":"123456"}""", banc.envois("/auth/step-up").last().texte)

        actuelJuste = true
        modele.changer("ancien-mot-1234", "nouveau-mot-5678", "123 456")
        advanceUntilIdle()
        assertEquals(0, modele.etat.value.deconnectes)
        assertEquals("la preuve obtenue sert encore", 2, banc.envois("/auth/step-up").size)
        assertEquals("preuve", banc.envois("/auth/change-password").last().headers["X-Step-Up-Token"])
    }

    @Test
    fun `un code de secours remplace le code affiche`() = runTest(repartiteur) {
        val banc = banc { requete ->
            when {
                requete.url.encodedPath.endsWith("/auth/step-up") -> json("""{"step_up_token":"preuve"}""")
                requete.headers["X-Step-Up-Token"] == null -> refus(HttpStatusCode.Unauthorized, "STEP_UP_REQUIRED")
                else -> json("""{"changed":true,"sessions_revoked":1}""")
            }
        }
        banc.session.demarrer()
        val modele = MotDePasseViewModel(banc.session)
        modele.changer("ancien-mot-1234", "nouveau-mot-5678", "")
        advanceUntilIdle()
        modele.changer("ancien-mot-1234", "nouveau-mot-5678", " ABCDE-FGHIJ ")
        advanceUntilIdle()
        assertEquals("""{"action":"password.change","recovery_code":"ABCDE-FGHIJ"}""", banc.envois("/auth/step-up").single().texte)
        assertEquals(1, modele.etat.value.deconnectes)
    }

    @Test
    fun `rien ne part tant que la saisie est incomplete`() = runTest(repartiteur) {
        val banc = banc { error("aucun envoi attendu") }
        banc.session.demarrer()
        val modele = MotDePasseViewModel(banc.session)
        modele.changer("", "court", "")
        assertEquals("Indiquez votre mot de passe actuel.", modele.etat.value.erreurActuel)
        assertEquals("Il doit contenir au moins 12 caractères.", modele.etat.value.erreurNouveau)
        modele.changer("meme-mot-12345", "meme-mot-12345", "")
        assertEquals("Choisissez un mot de passe différent de l'actuel.", modele.etat.value.erreurNouveau)
        advanceUntilIdle()
        assertTrue(banc.serveur.requetes.isEmpty())
    }

    @Test
    fun `sans reseau, l'ecran le dit et garde la saisie possible`() = runTest(repartiteur) {
        val banc = banc { throw IOException("coupure") }
        banc.session.demarrer()
        val modele = MotDePasseViewModel(banc.session)
        modele.changer("ancien-mot-1234", "nouveau-mot-5678", "")
        advanceUntilIdle()
        assertTrue(modele.etat.value.erreur.orEmpty().contains("injoignable"))
        assertEquals(false, modele.etat.value.enCours)
        assertNull(modele.etat.value.deconnectes)
    }

    @Test
    fun `les regles sont celles du serveur`() {
        assertNull(PolitiqueMotDePasse.defaut("motdepasse12"))
        assertEquals("Il doit contenir au moins une lettre.", PolitiqueMotDePasse.defaut("123456789012"))
        assertEquals("Il doit contenir au moins un chiffre.", PolitiqueMotDePasse.defaut("motdepassesans"))
        assertEquals("Il ne doit pas dépasser 128 caractères.", PolitiqueMotDePasse.defaut("a1".repeat(65)))
        assertNull("une lettre accentuée est une lettre", PolitiqueMotDePasse.defaut("éééééééééééé1"))
    }
}
