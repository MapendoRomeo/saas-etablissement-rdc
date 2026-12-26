package rdc.saasetablissement.app.ui.justificatifs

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
import org.junit.Assert.assertNotNull
import org.junit.Assert.assertNull
import org.junit.Assert.assertTrue
import org.junit.Before
import org.junit.Test
import rdc.saasetablissement.app.domain.modele.EffetDecision
import rdc.saasetablissement.app.outils.BancScolaire
import rdc.saasetablissement.app.outils.json
import rdc.saasetablissement.app.outils.refus
import rdc.saasetablissement.app.outils.texte

/** Traiter un justificatif d'absence depuis le téléphone (US-10-04). */
@OptIn(ExperimentalCoroutinesApi::class)
class JustificatifsTest {
    private val repartiteur = StandardTestDispatcher()

    @Before
    fun preparer() = Dispatchers.setMain(repartiteur)

    @After
    fun nettoyer() = Dispatchers.resetMain()

    private fun TestScope.ouvrir(banc: BancScolaire): JustificatifsViewModel {
        val modele = JustificatifsViewModel(banc.scolarite, CoroutineScope(repartiteur))
        modele.charger()
        advanceUntilIdle()
        return modele
    }

    private fun BancScolaire.decisions() = serveur.requetes.filter { it.method == HttpMethod.Post && "/review" in it.url.encodedPath }

    @Test
    fun `seules les demandes en attente sont lues, et rien n'en reste sur l'appareil`() = runTest(repartiteur) {
        val banc = BancScolaire(repartiteur) { json(LISTE) }
        banc.session.demarrer()
        val demande = ouvrir(banc).etat.value.liste.valeur?.elements.orEmpty().single()

        val requete = banc.serveur.requetes.last()
        assertEquals("/api/v1/attendance/justifications", requete.url.encodedPath)
        assertEquals("pending", requete.url.parameters["status"])
        assertEquals("100", requete.url.parameters["page_size"])
        assertEquals("Certificat médical de trois jours", demande.motif)
        assertEquals("piece-1", demande.pieceId)
        assertEquals("Kalala Grâce", demande.auteur)
        assertEquals("12/10/2026 au 14/10/2026", plage(demande))
        assertEquals("12/10/2026", plage(demande.copy(fin = demande.debut)))
        assertTrue("motif gardé dans la base", banc.documents.lignes.value.isEmpty())
    }

    @Test
    fun `accepter envoie la decision et annonce son effet`() = runTest(repartiteur) {
        var traite = false
        val banc = BancScolaire(repartiteur) { requete ->
            when {
                requete.method == HttpMethod.Post -> json("""{"id":"j1","status":"accepted","justified_records":2,"locked_records":1}""")
                    .also { traite = true }
                traite -> json("""{"items":[],"page":1,"total":0}""")
                else -> json(LISTE)
            }
        }
        banc.session.demarrer()
        val modele = ouvrir(banc)
        modele.ouvrir(modele.etat.value.liste.valeur!!.elements.single())

        modele.decider(accepte = true)
        // Un second toucher pendant l'envoi ne décide pas deux fois.
        modele.decider(accepte = true)
        advanceUntilIdle()

        val decision = banc.decisions().single()
        assertEquals("/api/v1/attendance/justifications/j1/review", decision.url.encodedPath)
        assertEquals("""{"status":"accepted"}""", decision.texte)
        val etat = modele.etat.value
        assertNull(etat.ouvert)
        assertEquals("2\u00A0jours d'absence justifiés. 1\u00A0feuille verrouillée n'a pas changé.", etat.resultat)
        assertEquals(0, etat.liste.valeur?.total)
    }

    @Test
    fun `refuser exige un commentaire`() = runTest(repartiteur) {
        val banc = BancScolaire(repartiteur) { requete ->
            if (requete.method == HttpMethod.Post) json("""{"id":"j1","status":"rejected"}""") else json(LISTE)
        }
        banc.session.demarrer()
        val modele = ouvrir(banc)
        modele.ouvrir(modele.etat.value.liste.valeur!!.elements.single())

        modele.noter("   ")
        modele.decider(accepte = false)
        advanceUntilIdle()
        assertTrue(modele.etat.value.noteManquante)
        assertTrue(banc.decisions().isEmpty())

        modele.noter(" Certificat illisible ")
        modele.decider(accepte = false)
        advanceUntilIdle()
        assertEquals("""{"status":"rejected","note":"Certificat illisible"}""", banc.decisions().single().texte)
        assertEquals("Justificatif refusé.", modele.etat.value.resultat)
    }

    @Test
    fun `accepter apres un refus sans raison ne reclame plus de commentaire`() = runTest(repartiteur) {
        val banc = BancScolaire(repartiteur) { requete ->
            if (requete.method == HttpMethod.Post) throw IOException("coupure") else json(LISTE)
        }
        banc.session.demarrer()
        val modele = ouvrir(banc)
        modele.ouvrir(modele.etat.value.liste.valeur!!.elements.single())
        modele.decider(accepte = false)
        assertTrue(modele.etat.value.noteManquante)

        modele.decider(accepte = true)
        advanceUntilIdle()

        assertEquals("Connexion impossible", modele.etat.value.erreur?.titre)
        assertFalse("la raison d'un refus reste demandée", modele.etat.value.noteManquante)
    }

    @Test
    fun `une decision deja prise ou une coupure laisse la demande et le commentaire`() = runTest(repartiteur) {
        var coupure = false
        val banc = BancScolaire(repartiteur) { requete ->
            when {
                requete.method != HttpMethod.Post -> json(LISTE)
                coupure -> throw IOException("coupure")
                else -> refus(HttpStatusCode.Conflict, "JUSTIFICATION_ALREADY_REVIEWED")
            }
        }
        banc.session.demarrer()
        val modele = ouvrir(banc)
        modele.ouvrir(modele.etat.value.liste.valeur!!.elements.single())
        modele.noter("Vu avec la famille")

        for ((panne, titre) in listOf(false to "Déjà traité", true to "Connexion impossible")) {
            coupure = panne
            modele.decider(accepte = true)
            advanceUntilIdle()
            val etat = modele.etat.value
            assertEquals(titre, etat.erreur?.titre)
            assertNotNull(etat.ouvert)
            assertEquals("Vu avec la famille", etat.note)
            assertNull(etat.envoi)
        }
    }

    @Test
    fun `apres une reponse perdue, le second essai n'accuse personne d'autre`() = runTest(repartiteur) {
        var decidee = false
        val banc = BancScolaire(repartiteur) { requete ->
            when {
                requete.method != HttpMethod.Post -> json(LISTE)
                decidee -> refus(HttpStatusCode.Conflict, "JUSTIFICATION_ALREADY_REVIEWED")
                // Le serveur a enregistré la décision ; sa réponse se perd en chemin.
                else -> throw IOException("coupure").also { decidee = true }
            }
        }
        banc.session.demarrer()
        val modele = ouvrir(banc)
        modele.ouvrir(modele.etat.value.liste.valeur!!.elements.single())
        repeat(2) {
            modele.decider(accepte = true)
            advanceUntilIdle()
        }
        val message = modele.etat.value.erreur!!
        assertEquals("Déjà traité", message.titre)
        assertFalse(message.texte, "autre personne" in message.texte)
    }

    @Test
    fun `une reponse tardive ne touche pas la demande ouverte entre-temps`() = runTest(repartiteur) {
        for (acceptee in listOf(true, false)) {
            val reponse = CompletableDeferred<Unit>()
            val banc = BancScolaire(repartiteur) { requete ->
                if (requete.method == HttpMethod.Post) {
                    reponse.await()
                    if (acceptee) json("""{"id":"j1","status":"accepted"}""") else throw IOException("coupure")
                } else {
                    json(LISTE)
                }
            }
            banc.session.demarrer()
            val modele = ouvrir(banc)
            val premiere = modele.etat.value.liste.valeur!!.elements.single()
            modele.ouvrir(premiere)
            modele.decider(accepte = true)
            advanceUntilIdle()

            modele.fermer()
            modele.ouvrir(premiere.copy(id = "j2"))
            modele.noter("Certificat illisible")
            reponse.complete(Unit)
            advanceUntilIdle()

            val etat = modele.etat.value
            assertEquals("la demande en cours de lecture se ferme", "j2", etat.ouvert?.id)
            assertEquals("Certificat illisible", etat.note)
            assertNull("l'échec d'une autre demande s'affiche ici", etat.erreur)
            // La liste, elle, dira ce qu'est devenue la première.
            if (acceptee) assertEquals("Justificatif accepté.", etat.resultat)
            else assertTrue(etat.echec, etat.echec.orEmpty().startsWith("ILUNGA MUTOMBO Marie : décision non confirmée."))
        }
    }

    @Test
    fun `l'effet d'une decision se dit simplement`() {
        assertEquals("Justificatif accepté.", resumeDecision(true, EffetDecision()))
        assertEquals("1\u00A0jour d'absence justifié.", resumeDecision(true, EffetDecision(justifiees = 1)))
        assertEquals(
            "Justificatif accepté. 3\u00A0feuilles verrouillées n'ont pas changé.",
            resumeDecision(true, EffetDecision(verrouillees = 3)),
        )
        assertEquals("Justificatif refusé.", resumeDecision(false, EffetDecision()))
    }

    private companion object {
        const val LISTE = """{"items":[{"id":"j1","enrollment_id":"i1",
            "student":{"id":"s1","matricule":"ELV-1","display_name":"ILUNGA MUTOMBO Marie"},
            "class":{"id":"c1","display_name":"1re A"},"start_date":"2026-10-12","end_date":"2026-10-14",
            "reason":"Certificat médical de trois jours","document_id":"piece-1","status":"pending",
            "submitted_by":{"user_id":"u9","label":"Kalala Grâce"},"created_at":"2026-10-15T07:12:00Z",
            "reviewed_by":null,"reviewed_at":null,"review_note":null,"unjustified_count":2}],"page":1,"page_size":100,"total":1}"""
    }
}
