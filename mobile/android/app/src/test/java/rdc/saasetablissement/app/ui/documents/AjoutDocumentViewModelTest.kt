package rdc.saasetablissement.app.ui.documents

import android.app.Application
import android.net.Uri
import androidx.lifecycle.SavedStateHandle
import androidx.lifecycle.ViewModelStore
import io.ktor.http.HttpMethod
import io.ktor.http.HttpStatusCode
import kotlinx.coroutines.CompletableDeferred
import kotlinx.coroutines.CoroutineScope
import kotlinx.coroutines.Dispatchers
import kotlinx.coroutines.ExperimentalCoroutinesApi
import kotlinx.coroutines.flow.MutableStateFlow
import kotlinx.coroutines.flow.first
import kotlinx.coroutines.test.StandardTestDispatcher
import kotlinx.coroutines.test.TestScope
import kotlinx.coroutines.test.advanceUntilIdle
import kotlinx.coroutines.test.resetMain
import kotlinx.coroutines.test.runCurrent
import kotlinx.coroutines.test.runTest
import kotlinx.coroutines.test.setMain
import org.junit.After
import org.junit.Assert.assertEquals
import org.junit.Assert.assertNotNull
import org.junit.Assert.assertNull
import org.junit.Assert.assertTrue
import org.junit.Before
import org.junit.Test
import org.junit.runner.RunWith
import org.robolectric.RobolectricTestRunner
import org.robolectric.annotation.Config
import org.robolectric.annotation.GraphicsMode
import rdc.saasetablissement.app.data.appareil.FichierADeposer
import rdc.saasetablissement.app.domain.modele.AccesDocument
import rdc.saasetablissement.app.domain.modele.EntiteDocument
import rdc.saasetablissement.app.domain.modele.EtatAnalyse
import rdc.saasetablissement.app.domain.modele.SujetDocument
import rdc.saasetablissement.app.outils.BancScolaire
import rdc.saasetablissement.app.outils.EcoleDeDocuments
import rdc.saasetablissement.app.outils.EcoleDeDocuments.Moment
import rdc.saasetablissement.app.outils.imageAvecCoin
import rdc.saasetablissement.app.outils.refus
import rdc.saasetablissement.app.outils.versLeStockage

/** Un papier photographié jusqu'au dossier d'un élève, et ce qui peut mal se passer en route (UX-DOC-02). */
@OptIn(ExperimentalCoroutinesApi::class)
@RunWith(RobolectricTestRunner::class)
@GraphicsMode(GraphicsMode.Mode.NATIVE)
@Config(sdk = [34], application = Application::class)
class AjoutDocumentViewModelTest {
    private val repartiteur = StandardTestDispatcher()
    private val ecole = EcoleDeDocuments()
    private val marie = SujetDocument(EntiteDocument.Eleve, "s1", "ILUNGA MUTOMBO Marie")
    private val droits = setOf("document.read", "document.upload", "student.read", "student.update", "academic.class.read")
    private var annonces = 0
    private val connecte = MutableStateFlow(true)
    private val banc = BancScolaire(repartiteur, permissions = droits, roles = listOf("DIRECTEUR")) { requete ->
        ecole.repondre(this, requete) ?: refus(HttpStatusCode.NotFound, "NOT_FOUND")
    }

    @Before
    fun preparer() = Dispatchers.setMain(repartiteur)

    @After
    fun nettoyer() = Dispatchers.resetMain()

    private fun TestScope.ouvrir(impose: SujetDocument? = marie, sauvegarde: SavedStateHandle = SavedStateHandle()) = AjoutDocumentViewModel(
        banc.depotDocuments, banc.profil, impose, sauvegarde,
        lire = { adresse, maximum -> FichierADeposer.preparer("%PDF-1.7".toByteArray(), adresse.lastPathSegment, maximum) },
        portee = CoroutineScope(repartiteur),
        connecte = connecte,
        annoncer = { annonces++ },
        calcul = repartiteur,
    ).also { runCurrent() }

    /** Le fichier part sur un autre fil que celui du test : seul l'état dit où en est l'envoi. */
    private suspend inline fun <reified E : EtapeAjout> AjoutDocumentViewModel.atteindre(): E =
        etat.first { it.etape is E }.etape as E

    private fun TestScope.photographier(modele: AjoutDocumentViewModel) {
        modele.recevoirPhoto(imageAvecCoin(800, 600))
        runCurrent()
    }

    @Test
    fun `une photo prend le nom du type et de l'eleve, puis arrive dans son dossier`() = runTest(repartiteur) {
        val modele = ouvrir()
        assertEquals("rien à proposer sans type", "", modele.etat.value.nom)
        photographier(modele)
        modele.choisirCategorie("school_record")
        assertEquals("Dossier scolaire - ILUNGA MUTOMBO Marie", modele.etat.value.nom)
        assertNotNull(modele.etat.value.apercu)

        modele.envoyer()

        assertEquals(EtatAnalyse.EnCours, modele.atteindre<EtapeAjout.Recu>().document.etat)
        assertNull("la photo ne reste pas en mémoire", modele.etat.value.fichier)
        assertNull(modele.etat.value.apercu)
        val fiche = ecole.fiches.single()
        assertEquals("Dossier scolaire - ILUNGA MUTOMBO Marie", fiche.champ("title"))
        assertEquals("Dossier scolaire - ILUNGA MUTOMBO Marie.jpg", fiche.champ("original_filename"))
        assertEquals("staff", fiche.champ("access_level"))
        assertEquals(1, annonces)

        ecole.analyser("clean", "Fichier contrôlé, prêt à être téléchargé.")
        advanceUntilIdle()
        assertEquals(EtatAnalyse.Disponible, modele.atteindre<EtapeAjout.Recu>().document.etat)
        assertEquals("la liste ouverte derrière se relit", 2, annonces)
    }

    @Test
    fun `un document refuse dit pourquoi et laisse choisir un autre fichier`() = runTest(repartiteur) {
        val modele = ouvrir()
        photographier(modele)
        modele.choisirCategorie("school_record")
        modele.envoyer()
        modele.atteindre<EtapeAjout.Recu>()
        ecole.analyser("rejected", "Fichier refusé : il est endommagé ou incomplet.")
        advanceUntilIdle()

        val recu = modele.atteindre<EtapeAjout.Recu>().document
        assertEquals(EtatAnalyse.Refuse, recu.etat)
        assertEquals("Fichier refusé : il est endommagé ou incomplet.", recu.motif)
        modele.changerDeFichier()
        assertEquals(EtapeAjout.Saisie, modele.etat.value.etape)
        assertEquals("le type reste choisi", "school_record", modele.etat.value.brouillon.categorie)
    }

    @Test
    fun `une analyse abandonnee par le serveur se relance`() = runTest(repartiteur) {
        val modele = ouvrir()
        photographier(modele)
        modele.choisirCategorie("school_record")
        modele.envoyer()
        modele.atteindre<EtapeAjout.Recu>()
        ecole.analyser("failed", "L'analyse antivirus n'a pas abouti. Le document reste bloqué.")
        advanceUntilIdle()
        assertTrue(modele.atteindre<EtapeAjout.Recu>().document.relancable)

        modele.relancerAnalyse()
        runCurrent()
        assertEquals("/api/v1/documents/d1/scan", banc.serveur.requetes.last().url.encodedPath)
        assertEquals(EtatAnalyse.EnCours, modele.atteindre<EtapeAjout.Recu>().document.etat)
    }

    @Test
    fun `coupe par le reseau, l'envoi garde la photo et reprend d'un geste`() = runTest(repartiteur) {
        val modele = ouvrir()
        photographier(modele)
        modele.choisirCategorie("school_record")
        ecole.couper(Moment.AvantTraitement) { it.versLeStockage }
        modele.envoyer()
        modele.atteindre<EtapeAjout.Interrompu>()

        assertTrue(modele.etat.value.envoiEnJeu)
        assertNotNull(modele.etat.value.fichier)
        modele.reprendre()
        modele.atteindre<EtapeAjout.Recu>()
        assertEquals("un seul document", 1, ecole.fiches.size)
    }

    @Test
    fun `le reseau parti en route s'annonce aussitot, sans attendre le silence du serveur`() = runTest(repartiteur) {
        val modele = ouvrir()
        photographier(modele)
        modele.choisirCategorie("school_record")
        ecole.envoiRetenu = CompletableDeferred()
        modele.envoyer()
        runCurrent()
        assertTrue(modele.etat.value.etape is EtapeAjout.Envoi)

        connecte.value = false
        modele.atteindre<EtapeAjout.Interrompu>()
        assertNotNull(modele.etat.value.fichier)

        // Reparti avant que le téléphone se dise de nouveau en ligne : l'envoi a sa chance.
        ecole.envoiRetenu = null
        modele.reprendre()
        modele.atteindre<EtapeAjout.Recu>()
        assertEquals("un seul document", 1, ecole.fiches.size)
    }

    @Test
    fun `un refus de l'ecole ramene au formulaire et retire la place reservee`() = runTest(repartiteur) {
        val modele = ouvrir()
        photographier(modele)
        modele.choisirCategorie("school_record")
        ecole.refuser(HttpStatusCode.Forbidden) { it.method == HttpMethod.Post }
        modele.envoyer()
        runCurrent()

        assertEquals(EtapeAjout.Saisie, modele.etat.value.etape)
        assertEquals("Votre rôle ne permet pas cette action. Contactez la direction.", modele.etat.value.erreur)
        assertNotNull("la photo reste, pour corriger puis renvoyer", modele.etat.value.fichier)
        assertTrue(ecole.fiches.isEmpty())
    }

    @Test
    fun `quitter pendant un envoi coupe retire du serveur ce qu'il y a laisse`() = runTest(repartiteur) {
        val magasin = ViewModelStore()
        val modele = ouvrir()
        magasin.put("ajout", modele)
        photographier(modele)
        modele.choisirCategorie("school_record")
        ecole.couper(Moment.AvantTraitement) { it.versLeStockage }
        modele.envoyer()
        runCurrent()
        assertEquals(1, ecole.fiches.size)

        magasin.clear()
        advanceUntilIdle()
        assertTrue(ecole.fiches.isEmpty())
    }

    @Test
    fun `ce qui manque se dit, sans rien envoyer`() = runTest(repartiteur) {
        val modele = ouvrir(impose = null)
        modele.envoyer()
        assertEquals("Prenez une photo, ou choisissez une image ou un PDF.", modele.etat.value.erreur)
        photographier(modele)
        modele.envoyer()
        assertEquals("Choisissez l'élève concerné.", modele.etat.value.erreur)
        modele.choisirEntite(EntiteDocument.Classe)
        modele.envoyer()
        assertEquals("Choisissez la classe concernée.", modele.etat.value.erreur)
        modele.choisirEntite(EntiteDocument.Etablissement)
        modele.envoyer()
        assertEquals("Choisissez le type de document.", modele.etat.value.erreur)
        assertTrue(ecole.fiches.isEmpty())
    }

    @Test
    fun `changer de dossier efface ce qui en dependait`() = runTest(repartiteur) {
        val modele = ouvrir(impose = null)
        modele.choisirSujet(marie)
        modele.choisirCategorie("identity")
        modele.choisirAcces(AccesDocument.Famille)
        assertEquals(listOf("identity", "school_record", "other"), modele.etat.value.categories.map { it.code })

        modele.choisirEntite(EntiteDocument.Classe)

        assertEquals(BrouillonDocument(EntiteDocument.Classe), modele.etat.value.brouillon)
        assertEquals(listOf("regulation", "other"), modele.etat.value.categories.map { it.code })
    }

    @Test
    fun `un type toujours reserve part sans niveau d'acces, un PDF garde son nom`() = runTest(repartiteur) {
        val modele = ouvrir()
        modele.recevoirPdf(Uri.parse("content://fichiers/Acte de naissance.pdf"))
        runCurrent()
        modele.choisirAcces(AccesDocument.Famille)
        modele.choisirCategorie("identity")
        assertEquals("Acte de naissance", modele.etat.value.nom)
        modele.envoyer()
        runCurrent()
        val fiche = ecole.fiches.single()
        assertEquals("Acte de naissance.pdf", fiche.champ("original_filename"))
        assertNull("le serveur impose « Réservé »", fiche.champ("access_level"))
    }

    @Test
    fun `une image choisie ne propose pas son numero pour nom`() = runTest(repartiteur) {
        val modele = ouvrir()
        modele.recevoirImage(Uri.parse("content://images/1000012345.jpg"))
        runCurrent()
        modele.choisirCategorie("other")
        assertEquals("Autre document - ILUNGA MUTOMBO Marie", modele.etat.value.nom)
        modele.nommer("Reçu de l'an dernier")
        modele.choisirCategorie("school_record")
        assertEquals("ce que la personne a écrit reste", "Reçu de l'an dernier", modele.etat.value.nom)
    }

    @Test
    fun `ce qui etait choisi survit a un arret de l'application par Android`() = runTest(repartiteur) {
        val sauvegarde = SavedStateHandle()
        ouvrir(impose = null, sauvegarde).run {
            choisirSujet(marie)
            choisirCategorie("school_record")
            nommer("Bulletin de l'an dernier")
        }
        val rouvert = ouvrir(impose = null, SavedStateHandle(mapOf("brouillon" to sauvegarde.get<String>("brouillon")))).etat.value
        assertEquals(marie, rouvert.brouillon.sujet)
        assertEquals("Bulletin de l'an dernier", rouvert.nom)
        assertNull("la photo, elle, n'est écrite nulle part", rouvert.fichier)
    }
}
