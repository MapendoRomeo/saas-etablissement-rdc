package rdc.saasetablissement.app.ui.notifications

import io.ktor.http.HttpMethod
import io.ktor.http.HttpStatusCode
import java.io.IOException
import kotlinx.coroutines.CompletableDeferred
import kotlinx.coroutines.CoroutineScope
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
import org.junit.Assert.assertTrue
import org.junit.Before
import org.junit.Test
import rdc.saasetablissement.app.domain.modele.CanalNotification
import rdc.saasetablissement.app.outils.BancScolaire
import rdc.saasetablissement.app.outils.json
import rdc.saasetablissement.app.outils.refus
import rdc.saasetablissement.app.outils.texte

/** Choisir ce que l'on reçoit, type par type et canal par canal (US-16-03). */
@OptIn(ExperimentalCoroutinesApi::class)
class PreferencesTest {
    private val repartiteur = StandardTestDispatcher()

    @Before
    fun preparer() = Dispatchers.setMain(repartiteur)

    @After
    fun nettoyer() = Dispatchers.resetMain()

    private fun TestScope.ouvrir(banc: BancScolaire): PreferencesViewModel {
        val modele = PreferencesViewModel(banc.scolarite, CoroutineScope(repartiteur))
        modele.charger()
        advanceUntilIdle()
        return modele
    }

    private fun PreferencesViewModel.type(code: String) =
        etat.value.lecture.valeur!!.types.single { it.type == code }

    private fun BancScolaire.envois() = serveur.requetes.filter { it.method == HttpMethod.Put }

    @Test
    fun `les canaux hors service ne se proposent pas et les reglages imposes se reconnaissent`() = runTest(repartiteur) {
        val banc = BancScolaire(repartiteur) { json(vue()) }
        banc.session.demarrer()
        val modele = ouvrir(banc)

        assertEquals("/api/v1/notifications/preferences", banc.serveur.requetes.last().url.encodedPath)
        val preferences = modele.etat.value.lecture.valeur!!
        assertEquals(listOf(CanalNotification.Application, CanalNotification.Courriel), preferences.enService)
        assertEquals(listOf("in_app", "email"), modele.type("account.security").imposes)
        assertTrue(modele.type(ABSENCE).recoit(CanalNotification.Courriel))

        val avecPush = preferences.copy(canaux = preferences.canaux + ("push" to true))
        assertTrue(CanalNotification.Telephone in avecPush.enService)
        assertTrue(CanalNotification.Telephone in avecPush.copy(telephones = listOf("android", "ios")).enService)
        assertFalse(CanalNotification.Telephone in avecPush.copy(telephones = listOf("ios")).enService)
    }

    @Test
    fun `un reglage s'affiche aussitot, puis tel que le serveur l'a retenu`() = runTest(repartiteur) {
        val banc = BancScolaire(repartiteur) { requete ->
            json(vue(courrielAbsence = requete.method != HttpMethod.Put))
        }
        banc.session.demarrer()
        val modele = ouvrir(banc)

        modele.regler(ABSENCE, CanalNotification.Courriel, false)
        assertEquals(ReglageDemande(CanalNotification.Courriel, false), modele.etat.value.envois[ABSENCE])
        // Un second toucher pendant l'envoi est ignoré.
        modele.regler(ABSENCE, CanalNotification.Courriel, true)
        advanceUntilIdle()

        val envoi = banc.envois().single()
        assertEquals("/api/v1/notifications/preferences", envoi.url.encodedPath)
        assertEquals("""{"items":[{"notification_type":"attendance.absence","email":false}]}""", envoi.texte)
        assertTrue(modele.etat.value.envois.isEmpty())
        assertFalse(modele.type(ABSENCE).recoit(CanalNotification.Courriel))
    }

    @Test
    fun `un echec rend le reglage precedent et le dit`() = runTest(repartiteur) {
        var coupure = false
        val banc = BancScolaire(repartiteur) { requete ->
            when {
                requete.method != HttpMethod.Put -> json(vue())
                coupure -> throw IOException("coupure")
                else -> refus(HttpStatusCode.UnprocessableEntity, "NOTIFICATION_MANDATORY")
            }
        }
        banc.session.demarrer()
        val modele = ouvrir(banc)
        for ((panne, titre) in listOf(false to "Réglage imposé", true to "Connexion impossible")) {
            coupure = panne
            modele.regler(ABSENCE, CanalNotification.Application, false)
            advanceUntilIdle()
            assertEquals(titre, modele.etat.value.erreur?.titre)
            assertTrue(modele.type(ABSENCE).recoit(CanalNotification.Application))
            assertTrue(modele.etat.value.envois.isEmpty())
        }
    }

    @Test
    fun `un message coupe dans l'application ne part par aucun autre canal`() = runTest(repartiteur) {
        val banc = BancScolaire(repartiteur) { requete -> json(vue(appAbsence = requete.method != HttpMethod.Put)) }
        banc.session.demarrer()
        val modele = ouvrir(banc)
        assertFalse(modele.type(ABSENCE).muet(CanalNotification.Courriel))

        modele.regler(ABSENCE, CanalNotification.Application, false)
        advanceUntilIdle()

        assertTrue(modele.type(ABSENCE).muet(CanalNotification.Courriel))
        assertTrue(modele.type(ABSENCE).muet(CanalNotification.Telephone))
        assertFalse("l'application se rallume", modele.type(ABSENCE).muet(CanalNotification.Application))
    }

    @Test
    fun `une reponse en retard ne defait pas un autre reglage`() = runTest(repartiteur) {
        val premiere = CompletableDeferred<Unit>()
        val banc = BancScolaire(repartiteur) { requete ->
            when {
                requete.method != HttpMethod.Put -> json(vue())
                ABSENCE in requete.texte -> {
                    premiere.await()
                    // Écrite avant l'autre réglage, cette réponse montre encore son ancienne valeur.
                    json(vue(courrielAbsence = false, courrielBulletin = true))
                }
                else -> json(vue(courrielBulletin = false))
            }
        }
        banc.session.demarrer()
        val modele = ouvrir(banc)
        modele.regler(ABSENCE, CanalNotification.Courriel, false)
        modele.regler(BULLETIN, CanalNotification.Courriel, false)
        advanceUntilIdle()
        premiere.complete(Unit)
        advanceUntilIdle()

        assertFalse(modele.type(ABSENCE).recoit(CanalNotification.Courriel))
        assertFalse(modele.type(BULLETIN).recoit(CanalNotification.Courriel))
    }

    private companion object {
        const val ABSENCE = "attendance.absence"
        const val BULLETIN = "reportcard.published"

        fun vue(courrielAbsence: Boolean = true, courrielBulletin: Boolean = true, appAbsence: Boolean = true) = """{"items":[
            {"notification_type":"account.security","label":"Sécurité du compte","description":"Connexion inhabituelle.",
             "category":"account","mandatory":true,"locked_channels":["in_app","email"],"in_app":true,"email":true,"push":true},
            {"notification_type":"$ABSENCE","label":"Absence d'un élève","description":"Une absence est enregistrée à l'appel.",
             "category":"attendance","mandatory":false,"locked_channels":[],"in_app":$appAbsence,"email":$courrielAbsence,"push":true},
            {"notification_type":"$BULLETIN","label":"Bulletin publié","description":"Un bulletin est disponible.",
             "category":"grades","mandatory":false,"locked_channels":[],"in_app":true,"email":$courrielBulletin,"push":true}],
            "categories":[{"code":"account","label":"Compte et sécurité"},{"code":"attendance","label":"Présences"},
             {"code":"grades","label":"Notes et bulletins"}],
            "channels":{"in_app":true,"email":true,"push":false}}"""
    }
}
