package rdc.saasetablissement.app.ui.documents

import io.ktor.client.request.HttpRequestData
import io.ktor.http.HttpStatusCode
import java.io.IOException
import kotlinx.coroutines.Dispatchers
import kotlinx.coroutines.ExperimentalCoroutinesApi
import kotlinx.coroutines.flow.MutableSharedFlow
import kotlinx.coroutines.test.StandardTestDispatcher
import kotlinx.coroutines.test.TestScope
import kotlinx.coroutines.test.advanceTimeBy
import kotlinx.coroutines.test.resetMain
import kotlinx.coroutines.test.runCurrent
import kotlinx.coroutines.test.runTest
import kotlinx.coroutines.test.setMain
import org.junit.After
import org.junit.Assert.assertEquals
import org.junit.Assert.assertFalse
import org.junit.Assert.assertNull
import org.junit.Assert.assertTrue
import org.junit.Before
import org.junit.Test
import rdc.saasetablissement.app.domain.modele.EntiteDocument
import rdc.saasetablissement.app.domain.modele.EtatAnalyse
import rdc.saasetablissement.app.domain.modele.FiltreDocuments
import rdc.saasetablissement.app.outils.BancScolaire
import rdc.saasetablissement.app.outils.EcoleDeDocuments
import rdc.saasetablissement.app.outils.json
import rdc.saasetablissement.app.outils.refus

/** Chercher et lire les documents de l'école, sans que rien n'en reste sur l'appareil (UX-DOC-01). */
@OptIn(ExperimentalCoroutinesApi::class)
class DocumentsViewModelTest {
    private val repartiteur = StandardTestDispatcher()
    private val changements = MutableSharedFlow<Unit>(extraBufferCapacity = 1)
    private var enLigne = true
    private var statut = HttpStatusCode.OK

    /** Titre et état d'analyse de chaque document, du plus récent au plus ancien. */
    private var documents = (1..60).associate { "d$it" to "clean" }

    private val banc = BancScolaire(repartiteur) { requete ->
        if (!enLigne) throw IOException("hors ligne")
        val chemin = requete.url.encodedPath.removePrefix("/api/v1/documents").removePrefix("/")
        when {
            statut != HttpStatusCode.OK -> refus(statut, "FORBIDDEN")
            chemin == "settings" -> json(EcoleDeDocuments.REGLAGES)
            chemin.isEmpty() -> json(page(requete))
            else -> json(document(chemin))
        }
    }

    @Before
    fun preparer() = Dispatchers.setMain(repartiteur)

    @After
    fun nettoyer() = Dispatchers.resetMain()

    private fun page(requete: HttpRequestData): String {
        val numero = requete.url.parameters["page"]!!.toInt()
        val lignes = documents.keys.toList().drop((numero - 1) * 25).take(25)
        return """{"items":[${lignes.joinToString(",", transform = ::document)}],"page":$numero,"page_size":25,"total":${documents.size}}"""
    }

    private fun document(id: String) = """{"id":"$id","title":"Papier $id","category":"identity","category_label":"Pièce d'identité",
        "original_filename":"$id.pdf","mime_type":"application/pdf","size_bytes":10,"access_level":"restricted","sensitive":true,
        "status":"x","scan":{"state":"${documents[id]}","message":"${if (documents[id] == "clean") "Prêt." else "Analyse antivirus en cours."}"},
        "owner":{"type":"student","id":"s1","label":"ILUNGA MUTOMBO Marie","year_id":null},"uploaded_by":null,
        "created_at":"2026-10-09T08:00:00Z","scanned_at":null,"can_download":${documents[id] == "clean"},"can_delete":false,"can_rescan":false}"""

    private fun TestScope.ouvrir(filtre: FiltreDocuments = FiltreDocuments()): DocumentsViewModel {
        val modele = DocumentsViewModel(banc.depotDocuments, banc.horloge, changements, filtre)
        modele.revenir()
        runCurrent()
        return modele
    }

    private fun derniereListe() = banc.serveur.requetes.last { it.url.encodedPath == "/api/v1/documents" }.url.parameters

    private val DocumentsViewModel.lus get() = etat.value.liste.valeur.orEmpty()

    @Test
    fun `toutes les pages se lisent, et rien n'en reste sur l'appareil`() = runTest(repartiteur) {
        val modele = ouvrir()
        assertEquals(25, modele.lus.size)
        assertEquals(60, modele.etat.value.total)
        val premier = modele.lus.first()
        assertEquals("Élève : ILUNGA MUTOMBO Marie", premier.rattachement.libelle)
        assertTrue(premier.reserve && premier.telechargeable && premier.etat == EtatAnalyse.Disponible)
        assertNull("un document disponible n'a rien à expliquer", premier.motif)

        // Un document ajouté entre deux pages décale la suivante : pas de doublon.
        documents = mapOf("neuf" to "clean") + documents
        modele.chargerLaSuite()
        runCurrent()
        assertEquals("2", derniereListe()["page"])
        assertEquals(49, modele.lus.size)
        modele.chargerLaSuite()
        runCurrent()
        assertEquals(60, modele.lus.size)
        modele.chargerLaSuite()
        runCurrent()
        assertFalse("la dernière page arrête la lecture", modele.etat.value.aUneSuite)

        assertTrue("un titre gardé dans la base", banc.documents.lignes.value.isEmpty())
    }

    @Test
    fun `la recherche et les filtres partent au serveur`() = runTest(repartiteur) {
        val modele = ouvrir()
        assertEquals(setOf("page", "page_size"), derniereListe().names())
        modele.filtrer(FiltreDocuments(" acte ", "identity", EntiteDocument.Employe))
        assertTrue("l'ancienne liste ne reste pas sous le nouveau filtre", modele.lus.isEmpty())
        runCurrent()
        assertEquals(listOf("acte", "identity", "employee"), listOf("q", "category", "owner_type").map { derniereListe()[it] })

        val dossier = ouvrir(FiltreDocuments(entite = EntiteDocument.Eleve, sujetId = "s1"))
        assertEquals(listOf("student", "s1"), listOf("owner_type", "owner_id").map { derniereListe()[it] })
        assertEquals("Pièce d'identité", dossier.etat.value.reglages?.categories?.first()?.libelle)
    }

    @Test
    fun `une analyse en cours se relit jusqu'a son resultat, puis plus rien`() = runTest(repartiteur) {
        documents = mapOf("d1" to "pending", "d2" to "clean")
        val modele = ouvrir()
        assertEquals("Analyse antivirus en cours.", modele.lus.first().motif)
        advanceTimeBy(5_001)
        assertEquals("/api/v1/documents/d1", banc.serveur.requetes.last().url.encodedPath)

        documents = mapOf("d1" to "clean", "d2" to "clean")
        advanceTimeBy(5_001)
        assertEquals(EtatAnalyse.Disponible, modele.lus.first().etat)
        val lectures = banc.serveur.requetes.size
        advanceTimeBy(60_000)
        assertEquals(lectures, banc.serveur.requetes.size)
    }

    @Test
    fun `l'ecran quitte ne relit plus rien`() = runTest(repartiteur) {
        documents = mapOf("d1" to "pending")
        val modele = ouvrir()
        modele.quitter()
        val lectures = banc.serveur.requetes.size
        advanceTimeBy(60_000)
        assertEquals(lectures, banc.serveur.requetes.size)
        // De retour aussitôt : la liste reste, seule l'analyse se relit.
        modele.revenir()
        advanceTimeBy(5_001)
        assertEquals("/api/v1/documents/d1", banc.serveur.requetes.last().url.encodedPath)
        // De retour longtemps après : tout se relit.
        modele.quitter()
        banc.horloge.avancer(600)
        modele.revenir()
        runCurrent()
        assertEquals("1", derniereListe()["page"])
    }

    @Test
    fun `un document ajoute ailleurs apparait dans la liste restee ouverte`() = runTest(repartiteur) {
        val modele = ouvrir()
        documents = mapOf("neuf" to "pending") + documents
        changements.tryEmit(Unit)
        runCurrent()
        assertEquals("neuf", modele.lus.first().id)
    }

    @Test
    fun `une panne garde la liste et le dit, un droit perdu l'efface`() = runTest(repartiteur) {
        val modele = ouvrir()
        enLigne = false
        modele.charger()
        runCurrent()
        assertEquals(25, modele.lus.size)
        assertEquals("Connexion impossible", modele.etat.value.echec?.titre)

        enLigne = true
        statut = HttpStatusCode.Forbidden
        modele.charger()
        runCurrent()
        assertTrue(modele.lus.isEmpty())
        assertTrue(modele.etat.value.liste.enEchecSansCopie)
    }
}
