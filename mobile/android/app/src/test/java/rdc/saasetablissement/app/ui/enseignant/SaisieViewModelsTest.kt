package rdc.saasetablissement.app.ui.enseignant

import androidx.lifecycle.SavedStateHandle
import java.io.IOException
import java.math.BigDecimal
import kotlinx.coroutines.Dispatchers
import kotlinx.coroutines.ExperimentalCoroutinesApi
import kotlinx.coroutines.flow.launchIn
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
import rdc.saasetablissement.app.domain.modele.CleAppel
import rdc.saasetablissement.app.domain.modele.ContenuSaisie
import rdc.saasetablissement.app.domain.modele.StatutPresence
import rdc.saasetablissement.app.domain.modele.StatutSaisie
import rdc.saasetablissement.app.outils.BancScolaire
import rdc.saasetablissement.app.outils.json

@OptIn(ExperimentalCoroutinesApi::class)
class SaisieViewModelsTest {
    private val repartiteur = StandardTestDispatcher()
    private val cle = CleAppel("c1", "2026-10-16")
    private val eleves = """{"items":[
        {"enrollment_id":"i1","student":{"id":"s1","matricule":"ELV-1","display_name":"ILUNGA Marie"}},
        {"enrollment_id":"i2","student":{"id":"s2","matricule":"ELV-2","display_name":"MUKENDI Jean"}},
        {"enrollment_id":"i3","student":{"id":"s3","matricule":"ELV-3","display_name":"TSHALA Paul"}}]}"""
    private val notes = """{"evaluation":{"id":"ev1","title":"Interro 1","class":{"id":"c1","display_name":"1re A"},
        "subject":{"id":"m1","name":"Maths"},"period":{"id":"p1","name":"P1","status":"open"},"category":"Interrogation",
        "evaluation_date":"2026-10-10","max_score":"20.00","status":"open","entered_count":1,"student_count":2},
        "editable":true,"marks":[
        {"enrollment_id":"i1","student":{"id":"s1","display_name":"ILUNGA Marie"},"score":"15.00","is_absent":false,"version":3},
        {"enrollment_id":"i2","student":{"id":"s2","display_name":"MUKENDI Jean"},"score":null,"is_absent":false,"version":null}]}"""

    @Before
    fun preparer() = Dispatchers.setMain(repartiteur)

    @After
    fun nettoyer() = Dispatchers.resetMain()

    private var envoisDemandes = 0

    private fun TestScope.appel(
        banc: BancScolaire,
        sauvegarde: SavedStateHandle = SavedStateHandle(),
    ) = AppelViewModel(
        banc.profil, cle, "1re A", null, banc.scolarite, banc.file, sauvegarde,
        demanderSynchro = { envoisDemandes++ },
    ).also { it.etat.launchIn(backgroundScope) }

    private fun TestScope.saisie(banc: BancScolaire) = NotesViewModel(
        banc.profil, "ev1", banc.scolarite, banc.file, banc.horloge, SavedStateHandle(),
        demanderSynchro = { envoisDemandes++ },
    ).also { it.etat.launchIn(backgroundScope) }

    @Test
    fun `aucun statut n'est preselectionne et l'appel incomplet est refuse`() = runTest(repartiteur) {
        val banc = BancScolaire(repartiteur) { json(eleves) }
        banc.session.demarrer()
        val modele = appel(banc)
        advanceUntilIdle()
        assertEquals(3, modele.etat.value.sansStatut)

        modele.choisir("i1", StatutPresence.Absent)
        modele.enregistrer { error("l'écran ne doit pas se fermer") }
        advanceUntilIdle()

        assertTrue(modele.etat.value.message.orEmpty().contains("sans statut"))
        assertTrue(banc.mutations.lignes.value.isEmpty())
    }

    @Test
    fun `tout present respecte les choix deja faits et s'annule`() = runTest(repartiteur) {
        val banc = BancScolaire(repartiteur) { json(eleves) }
        banc.session.demarrer()
        val modele = appel(banc)
        advanceUntilIdle()
        modele.choisir("i1", StatutPresence.Absent)
        advanceUntilIdle()

        modele.basculerToutPresent()
        advanceUntilIdle()
        assertEquals(mapOf(StatutPresence.Absent to 1, StatutPresence.Present to 2), modele.etat.value.comptes)
        assertTrue(modele.toutPresentAnnulable)

        modele.basculerToutPresent()
        advanceUntilIdle()
        assertEquals(2, modele.etat.value.sansStatut)
    }

    @Test
    fun `l'appel s'enregistre hors ligne et se relit aussitot`() = runTest(repartiteur) {
        var coupure = false
        val banc = BancScolaire(repartiteur) { if (coupure) throw IOException("coupure") else json(eleves) }
        banc.session.demarrer()
        banc.scolarite.inscrits("c1").collect { }
        coupure = true

        val modele = appel(banc)
        advanceUntilIdle()
        assertEquals(3, modele.etat.value.lignes.size)
        modele.choisir("i2", StatutPresence.Retard)
        advanceUntilIdle()
        modele.preciser("i2", 10, " Transport ")
        advanceUntilIdle()
        modele.basculerToutPresent()
        advanceUntilIdle()
        var ferme = false
        modele.enregistrer { ferme = true }
        advanceUntilIdle()

        assertTrue(ferme)
        assertEquals(1, envoisDemandes)
        val saisies = banc.file.lister(banc.profil)
        assertEquals(4, saisies.size)
        assertTrue(saisies.last().contenu is ContenuSaisie.ValidationAppel)
        assertTrue(saisies.all { it.statut == StatutSaisie.EnAttente })

        val relu = appel(banc)
        advanceUntilIdle()
        val ligne = relu.etat.value.lignes.first { it.inscriptionId == "i2" }
        assertEquals(StatutPresence.Retard, ligne.statut)
        assertEquals("Transport", ligne.note)
        assertFalse(relu.etat.value.modifie)
    }

    @Test
    fun `les choix non enregistres survivent a l'arret du processus`() = runTest(repartiteur) {
        val banc = BancScolaire(repartiteur) { json(eleves) }
        banc.session.demarrer()
        val sauvegarde = SavedStateHandle()
        val modele = appel(banc, sauvegarde)
        advanceUntilIdle()
        modele.choisir("i1", StatutPresence.Justifie)

        val recree = appel(banc, SavedStateHandle(sauvegarde.keys().associateWith { sauvegarde.get<Any>(it) }))
        advanceUntilIdle()

        assertEquals(1, recree.etat.value.comptes[StatutPresence.Justifie])
        assertTrue(recree.etat.value.modifie)
    }

    @Test
    fun `une note hors bareme bloque l'enregistrement sans etre effacee`() = runTest(repartiteur) {
        val banc = BancScolaire(repartiteur) { json(notes) }
        banc.session.demarrer()
        val modele = saisie(banc)
        advanceUntilIdle()

        modele.saisir("i2", "25")
        advanceUntilIdle()
        val ligne = modele.etat.value.lignes[1]
        assertEquals("La note doit être comprise entre 0 et 20.", modele.etat.value.erreur(ligne))
        modele.enregistrer()
        advanceUntilIdle()

        assertEquals("25", modele.etat.value.saisie(ligne).texte)
        assertTrue(banc.mutations.lignes.value.isEmpty())
    }

    @Test
    fun `seules les notes modifiees sont transmises, avec leur version`() = runTest(repartiteur) {
        val banc = BancScolaire(repartiteur) { json(notes) }
        banc.session.demarrer()
        val modele = saisie(banc)
        advanceUntilIdle()
        assertEquals("15", modele.etat.value.saisie(modele.etat.value.lignes[0]).texte)

        modele.saisir("i1", "15,0")
        modele.saisir("i2", "14,5")
        advanceUntilIdle()
        modele.enregistrer()
        advanceUntilIdle()

        val seule = banc.file.lister(banc.profil).single().contenu as ContenuSaisie.Note
        assertEquals("i2", seule.inscriptionId)
        assertEquals(BigDecimal("14.5"), seule.note)
        assertNull(seule.versionBase)
        assertFalse(modele.etat.value.modifie)
        assertEquals(2, modele.etat.value.renseignees)
    }

    @Test
    fun `un eleve absent n'a pas de note`() = runTest(repartiteur) {
        val banc = BancScolaire(repartiteur) { json(notes) }
        banc.session.demarrer()
        val modele = saisie(banc)
        advanceUntilIdle()

        modele.basculerAbsent("i1")
        advanceUntilIdle()
        modele.enregistrer()
        advanceUntilIdle()

        val contenu = banc.file.lister(banc.profil).single().contenu as ContenuSaisie.Note
        assertTrue(contenu.absent)
        assertNull(contenu.note)
        assertEquals(3L, contenu.versionBase)
    }
}
