package rdc.saasetablissement.app.ui.navigation

import androidx.lifecycle.viewModelScope
import io.ktor.http.HttpHeaders
import io.ktor.http.HttpMethod
import io.ktor.http.HttpStatusCode
import java.io.IOException
import kotlinx.coroutines.CoroutineScope
import kotlinx.coroutines.Dispatchers
import kotlinx.coroutines.ExperimentalCoroutinesApi
import kotlinx.coroutines.cancel
import kotlinx.coroutines.flow.MutableSharedFlow
import kotlinx.coroutines.flow.MutableStateFlow
import kotlinx.coroutines.test.StandardTestDispatcher
import kotlinx.coroutines.test.TestScope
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
import rdc.saasetablissement.app.domain.modele.EtatSession
import rdc.saasetablissement.app.domain.modele.Etablissement
import rdc.saasetablissement.app.outils.BancScolaire
import rdc.saasetablissement.app.outils.json
import rdc.saasetablissement.app.outils.refus
import rdc.saasetablissement.app.outils.sessionOuverte

/** Toucher un message : la session, l'école et le droit d'abord, la page ensuite (US-21-07). */
@OptIn(ExperimentalCoroutinesApi::class)
class OuvertureMessageTest {
    private val repartiteur = StandardTestDispatcher()
    private val touche = MutableStateFlow<String?>(null)
    private val changements = MutableSharedFlow<Unit>(extraBufferCapacity = 1)

    private var ecole = "t1"
    private var roles = """{"code":"PARENT"}"""
    private var type = "attendance.absence"
    private var lien = "/famille/$ELEVE?onglet=absences"
    private var enfants = """{"student":{"id":"$ELEVE","display_name":"Mukendi Kabeya Jean"},"class":{"id":"c1","display_name":"1re A"}}"""
    private var panne = false
    private var sessionRefusee = false

    /** Le message est encore lu, mais la session se ferme aussitôt après. */
    private var droitsRefuses = false

    /** École du message ; ailleurs, le serveur dit seulement laquelle à son destinataire. */
    private var ecoleDuMessage = "t1"
    private var introuvable = false

    private val banc = BancScolaire(repartiteur) { requete ->
        if (panne) throw IOException("coupure")
        val chemin = requete.url.encodedPath.removePrefix("/api/v1")
        when {
            chemin == "/auth/login" -> {
                sessionRefusee = false
                json(sessionOuverte("a9", "r9"))
            }
            chemin == "/auth/switch-tenant" -> {
                ecole = "t2"
                json(sessionOuverte("a2", "r3", etablissement = "t2"))
            }
            sessionRefusee || (droitsRefuses && chemin == "/me") -> refus(HttpStatusCode.Unauthorized, "SESSION_INVALID")
            chemin == "/family/children" -> json("""{"items":[$enfants]}""")
            chemin == "/me" -> json("""{"tenant":{"id":"$ecole","name":"École"},"roles":[$roles],"permissions":[]}""")
            introuvable -> refus(HttpStatusCode.NotFound, "NOT_FOUND")
            ecole != ecoleDuMessage -> json(
                """{"code":"NOTIFICATION_OTHER_SCHOOL","message":"interne","details":[],"request_id":"r",
                    "data":{"tenant_id":"t2","tenant_name":"École du Fleuve"}}""",
                HttpStatusCode.Conflict,
            )
            else -> json(
                """{"id":"$ID","notification_type":"$type","title":"Titre","body":"Corps.",
                    "link":"$lien","data":{"class_id":"c1"},"read_at":null,"created_at":"2026-10-16T06:41:00Z"}""",
            )
        }
    }

    @Before
    fun preparer() = Dispatchers.setMain(repartiteur)

    @After
    fun nettoyer() = Dispatchers.resetMain()

    private fun TestScope.ecran(): OuvertureViewModel =
        OuvertureViewModel(touche, banc.scolarite, banc.session, changements, CoroutineScope(repartiteur))
            .also { advanceUntilIdle() }

    private fun TestScope.toucher(): OuvertureViewModel {
        val modele = ecran()
        assertNull("rien n'est demandé sans message touché", modele.suite.value)
        touche.value = ID
        advanceUntilIdle()
        return modele
    }

    @Test
    fun `le message ouvre sa page apres relecture des droits, et l'ecole compte son ouverture`() = runTest(repartiteur) {
        banc.session.demarrer()
        val modele = toucher()

        assertEquals(SuiteMessage.Ouvrir(Destination(Route.AbsencesEnfant(ELEVE), ELEVE)), modele.suite.value)
        val requetes = banc.serveur.requetes.filterNot { "/auth/" in it.url.encodedPath }
        assertEquals(
            setOf(
                "GET /api/v1/notifications/$ID", "GET /api/v1/me", "GET /api/v1/family/children",
                "POST /api/v1/notifications/$ID/read?source=push",
            ),
            requetes.map { "${it.method.value} ${it.url.toString().removePrefix("https://api.test")}" }.toSet(),
        )
        assertEquals(4, requetes.size)
        assertTrue(requetes.all { it.headers[HttpHeaders.Authorization] == "Bearer a1" })

        modele.finir()
        advanceUntilIdle()
        assertNull("ouvert, il ne revient pas", touche.value)
        assertNull(modele.suite.value)
    }

    @Test
    fun `un droit perdu depuis l'envoi se dit, et le message reste lisible dans la liste`() = runTest(repartiteur) {
        banc.session.demarrer()
        roles = """{"code":"ENSEIGNANT"}"""
        val suite = toucher().suite.value as SuiteMessage.Refus
        assertEquals("Accès retiré", suite.message.titre)
        assertEquals(false, suite.reessayable)
    }

    @Test
    fun `un parent dont le lien avec l'enfant est retire n'arrive pas sur son dossier`() = runTest(repartiteur) {
        banc.session.demarrer()
        enfants = AUTRE_ENFANT
        assertEquals("Accès retiré", (toucher().suite.value as SuiteMessage.Refus).message.titre)
    }

    @Test
    fun `des notes publiees pour une classe ouvrent celles de l'enfant qui y est inscrit`() = runTest(repartiteur) {
        banc.session.demarrer()
        type = "evaluation.published"
        lien = "/famille"
        enfants = "$AUTRE_ENFANT,$enfants"
        assertEquals(SuiteMessage.Ouvrir(Destination(Route.NotesEnfant(ELEVE), ELEVE)), toucher().suite.value)
    }

    @Test
    fun `un document partage ouvre les documents de l'enfant`() = runTest(repartiteur) {
        banc.session.demarrer()
        type = "document.available"
        lien = "/documents"
        assertEquals(SuiteMessage.Ouvrir(Destination(Route.DocumentsEnfant(ELEVE), ELEVE)), toucher().suite.value)
    }

    @Test
    fun `un eleve prevenu d'un paiement lit le message, car il n'a perdu aucun droit`() = runTest(repartiteur) {
        banc.session.demarrer()
        roles = """{"code":"ELEVE"}"""
        type = "payment.recorded"
        lien = "/famille"
        assertEquals(SuiteMessage.Ouvrir(Destination(Route.Notifications)), toucher().suite.value)
    }

    @Test
    fun `un message sans page sur telephone mene a la liste`() = runTest(repartiteur) {
        banc.session.demarrer()
        lien = "/finances/depenses?status=submitted"
        assertEquals(SuiteMessage.Ouvrir(Destination(Route.Notifications)), toucher().suite.value)
    }

    @Test
    fun `un message d'une autre ecole la nomme, puis s'ouvre une fois l'ecole changee`() = runTest(repartiteur) {
        ecoleDuMessage = "t2"
        banc.session.demarrer()
        val modele = toucher()
        assertEquals(SuiteMessage.AutreEcole(Etablissement("t2", "École du Fleuve")), modele.suite.value)
        assertTrue("rien n'a changé sans son accord", banc.serveur.chemins().none { "switch-tenant" in it })

        modele.changerEcole(Etablissement("t2", "École du Fleuve"))
        advanceUntilIdle()
        // L'ancien écran disparaît avec sa session ; le message, lui, attend le suivant.
        modele.viewModelScope.cancel()
        assertEquals("t2", banc.session.profil?.etablissement?.id)
        assertEquals(ID, touche.value)
        assertEquals(SuiteMessage.Ouvrir(Destination(Route.AbsencesEnfant(ELEVE), ELEVE)), ecran().suite.value)
        assertEquals("Bearer a2", banc.serveur.requetes.last { it.method == HttpMethod.Get }.headers[HttpHeaders.Authorization])
    }

    @Test
    fun `renoncer a changer d'ecole oublie le message`() = runTest(repartiteur) {
        ecoleDuMessage = "t2"
        banc.session.demarrer()
        val modele = toucher()
        modele.finir()
        advanceUntilIdle()
        assertNull(touche.value)
        assertNull(modele.suite.value)
        assertEquals("t1", banc.session.profil?.etablissement?.id)
    }

    @Test
    fun `session fermee, le message attend la connexion puis s'ouvre`() = runTest(repartiteur) {
        banc.session.demarrer()
        sessionRefusee = true
        val modele = toucher()
        assertTrue((banc.session.etat.value as EtatSession.Fermee).interrompue)
        assertNull("l'écran de connexion prend la suite", modele.suite.value)
        assertEquals(ID, touche.value)
        modele.viewModelScope.cancel()

        banc.session.connecter("jean@ecole.cd", "mot-de-passe-de-test")
        assertEquals(SuiteMessage.Ouvrir(Destination(Route.AbsencesEnfant(ELEVE), ELEVE)), ecran().suite.value)
    }

    @Test
    fun `la session qui se ferme pendant la lecture garde le message pour la suivante`() = runTest(repartiteur) {
        banc.session.demarrer()
        droitsRefuses = true
        val modele = toucher()
        assertTrue(banc.session.etat.value is EtatSession.Fermee)
        assertNull(modele.suite.value)
        assertEquals(ID, touche.value)
    }

    @Test
    fun `sans reseau, le message se reprend d'un geste`() = runTest(repartiteur) {
        banc.session.demarrer()
        panne = true
        val modele = toucher()
        val suite = modele.suite.value as SuiteMessage.Refus
        assertEquals("Connexion impossible", suite.message.titre)
        assertTrue(suite.reessayable)

        panne = false
        modele.reessayer()
        assertEquals("l'attente se voit", SuiteMessage.EnCours, modele.suite.value)
        advanceUntilIdle()
        assertTrue(modele.suite.value is SuiteMessage.Ouvrir)
    }

    @Test
    fun `un message supprime ou d'un autre compte se dit introuvable`() = runTest(repartiteur) {
        banc.session.demarrer()
        introuvable = true
        val suite = toucher().suite.value as SuiteMessage.Refus
        assertEquals("Message introuvable", suite.message.titre)
        assertEquals(false, suite.reessayable)
    }

    private companion object {
        const val ID = "0199b2c4-6f10-7a3e-9c51-2f6f0d1b7a01"
        const val ELEVE = "11111111-1111-1111-1111-111111111111"
        const val AUTRE_ENFANT = """{"student":{"id":"22222222-2222-2222-2222-222222222222","display_name":"Mukendi Ilunga Grâce"},
            "class":{"id":"c3","display_name":"4e B"}}"""
    }
}
