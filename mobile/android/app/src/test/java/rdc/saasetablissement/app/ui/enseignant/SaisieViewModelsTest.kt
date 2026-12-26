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
import rdc.saasetablissement.app.domain.modele.CoursDuJour
import rdc.saasetablissement.app.domain.modele.Creneau
import rdc.saasetablissement.app.domain.modele.RefClasse
import rdc.saasetablissement.app.domain.modele.ResumeSeance
import rdc.saasetablissement.app.domain.modele.StatutPresence
import rdc.saasetablissement.app.domain.modele.StatutSaisie
import rdc.saasetablissement.app.domain.saisie.MomentAppel
import rdc.saasetablissement.app.domain.saisie.MotifCorrection
import rdc.saasetablissement.app.domain.saisie.cle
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
        visee: FeuilleVisee = FeuilleVisee(cle, "1re A"),
    ) = AppelViewModel(
        banc.profil, visee, banc.scolarite, banc.file, sauvegarde,
        demanderSynchro = { envoisDemandes++ },
    ).also { it.etat.launchIn(backgroundScope) }

    /** Serveur où l'appel du matin de cette classe est déjà fait et validé sur le site. */
    private fun bancDuMatin() = BancScolaire(repartiteur) { requete ->
        when {
            horsLigne -> throw IOException("coupure")
            requete.url.encodedPath.endsWith("/attendance/today") -> json(
                """{"date":"2026-10-16","classes":[{"class":{"id":"c1","display_name":"1re A"},"student_count":3,"session":null,
                    "sessions":[{"id":"s1","status":"submitted","session_type":"half_day","half_day":"morning","present":2,"absent":1}]}]}""",
            )
            requete.url.encodedPath.endsWith("/attendance/sessions/s1") -> json(
                """{"id":"s1","class":{"id":"c1","display_name":"1re A"},"date":"2026-10-16","status":"submitted","editable":true,
                    "records":[
                    {"enrollment_id":"i1","student":{"id":"s1","display_name":"ILUNGA Marie"},"status":"absent","version":2},
                    {"enrollment_id":"i2","student":{"id":"s2","display_name":"MUKENDI Jean"},"status":"present","version":1},
                    {"enrollment_id":"i3","student":{"id":"s3","display_name":"TSHALA Paul"},"status":"present","version":1}]}""",
            )
            else -> json(eleves)
        }
    }

    private var horsLigne = false
    private val matin = MomentAppel.Matin.cle("c1", "2026-10-16")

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
    fun `corriger un appel valide exige un motif, qui part avec la correction`() = runTest(repartiteur) {
        val banc = bancDuMatin()
        banc.session.demarrer()
        // L'écran s'ouvre sans connaître la feuille : il la retrouve par son moment.
        val modele = appel(banc, visee = FeuilleVisee(matin, "1re A", moment = "Matin"))
        advanceUntilIdle()
        assertTrue(modele.etat.value.validee)
        assertEquals(StatutPresence.Absent, modele.etat.value.choix(modele.etat.value.lignes[0])?.statut)

        modele.choisir("i1", StatutPresence.Retard)
        advanceUntilIdle()
        modele.enregistrer(null) { error("rien ne part sans motif") }
        modele.enregistrer("  ab ") { error("deux lettres n'expliquent rien") }
        advanceUntilIdle()
        assertEquals(MotifCorrection.MANQUANT, modele.etat.value.message)
        assertTrue(banc.mutations.lignes.value.isEmpty())

        var ferme = false
        modele.enregistrer(" Arrivée après l'appel ") { ferme = true }
        advanceUntilIdle()
        assertTrue(ferme)
        // Une correction ne valide pas l'appel une seconde fois, et ne touche que l'élève changé.
        val seule = banc.file.lister(banc.profil).single().contenu as ContenuSaisie.Presence
        assertEquals("Arrivée après l'appel", seule.motif)
        assertEquals("i1", seule.inscriptionId)
        assertEquals(2L, seule.versionBase)
        assertEquals("morning", seule.appel.demiJournee)
        assertEquals("Matin", seule.moment)
    }

    @Test
    fun `un premier appel ne demande aucun motif`() = runTest(repartiteur) {
        val banc = bancDuMatin()
        banc.session.demarrer()
        // L'après-midi de la même classe : une autre feuille, vide.
        val modele = appel(banc, visee = FeuilleVisee(MomentAppel.ApresMidi.cle("c1", "2026-10-16"), "1re A", "Après-midi"))
        advanceUntilIdle()
        assertFalse(modele.etat.value.validee)
        assertEquals(3, modele.etat.value.sansStatut)
        modele.basculerToutPresent()
        advanceUntilIdle()
        modele.enregistrer { }
        advanceUntilIdle()

        val saisies = banc.file.lister(banc.profil).map { it.contenu }
        assertEquals(4, saisies.size)
        assertTrue(saisies.filterIsInstance<ContenuSaisie.Presence>().all { it.motif == null && it.versionBase == null })
        assertEquals("afternoon", (saisies.last() as ContenuSaisie.ValidationAppel).appel.demiJournee)
    }

    @Test
    fun `deux appels du meme eleve le meme jour ne s'ecrasent pas`() = runTest(repartiteur) {
        val banc = BancScolaire(repartiteur) { json(eleves) }
        banc.session.demarrer()
        val deuxiemeHeure = CleAppel("c1", "2026-10-16", CleAppel.COURS, creneauId = "h2")
        listOf(
            FeuilleVisee(matin, "1re A", "Matin") to StatutPresence.Absent,
            FeuilleVisee(deuxiemeHeure, "1re A", "Maths, 08:20") to StatutPresence.Retard,
        ).forEach { (visee, statut) ->
            val modele = appel(banc, visee = visee)
            advanceUntilIdle()
            assertEquals("la feuille commence vide", 3, modele.etat.value.sansStatut)
            modele.choisir("i1", statut)
            advanceUntilIdle()
            modele.basculerToutPresent()
            advanceUntilIdle()
            modele.enregistrer { }
            advanceUntilIdle()
        }

        val duMemeEleve = banc.file.lister(banc.profil).map { it.contenu }.filterIsInstance<ContenuSaisie.Presence>()
            .filter { it.inscriptionId == "i1" }
        assertEquals(listOf(StatutPresence.Absent, StatutPresence.Retard), duMemeEleve.map { it.statut })
        assertEquals(listOf(null, "h2"), duMemeEleve.map { it.appel.creneauId })
        // Rouverte, chaque feuille montre la sienne.
        val relu = appel(banc, visee = FeuilleVisee(matin, "1re A", "Matin"))
        advanceUntilIdle()
        assertEquals(StatutPresence.Absent, relu.etat.value.lignes.first { it.inscriptionId == "i1" }.statut)
    }

    @Test
    fun `sans le detail d'un appel deja fait, on ne le refait pas a l'aveugle`() = runTest(repartiteur) {
        val banc = bancDuMatin()
        banc.session.demarrer()
        banc.scolarite.inscrits("c1").collect { }
        horsLigne = true
        val modele = appel(banc, visee = FeuilleVisee(matin, "1re A", "Matin", seanceId = "s1", validee = true))
        advanceUntilIdle()
        assertTrue(modele.etat.value.lectureSeule.orEmpty().contains("Connectez-vous à Internet"))
    }

    @Test
    fun `une copie prise avant la validation n'epargne pas le motif`() = runTest(repartiteur) {
        // À huit heures, la feuille d'un collègue est encore ouverte ; ce téléphone la garde ainsi.
        val banc = BancScolaire(repartiteur) { requete ->
            if (horsLigne) throw IOException("coupure")
            json(if (requete.url.encodedPath.endsWith("/attendance/sessions/s1")) FEUILLE_OUVERTE else eleves)
        }
        banc.session.demarrer()
        banc.scolarite.feuillePresence("s1", matin).collect { }
        horsLigne = true

        // La liste des présences, relue depuis, la dit validée.
        val modele = appel(banc, visee = FeuilleVisee(matin, "1re A", "Matin", seanceId = "s1", validee = true))
        advanceUntilIdle()
        assertTrue(modele.etat.value.validee)
        modele.choisir("i1", StatutPresence.Retard)
        advanceUntilIdle()
        modele.enregistrer(null) { error("rien ne part sans motif") }
        advanceUntilIdle()
        assertEquals(MotifCorrection.MANQUANT, modele.etat.value.message)
        assertTrue(banc.mutations.lignes.value.isEmpty())
    }

    @Test
    fun `l'appel d'un collegue ne se fait pas sans reseau`() = runTest(repartiteur) {
        val cours = CoursDuJour(
            RefClasse("c1", "1re A"), Creneau("h2", "08:20", "09:10"), saisissable = false,
            // Commencé, pas encore validé : la ligne s'ouvre, pour le lire.
            seance = ResumeSeance("s1", "open", CleAppel.COURS, creneauId = "h2"),
        )
        val route = routeAppel(cours, "2026-10-16")
        assertFalse("la liste dit qui fait cet appel", route.saisissable)
        val visee = FeuilleVisee(cours.cle("2026-10-16"), "1re A", route.moment, route.seanceId, route.validee, route.saisissable)
        val banc = BancScolaire(repartiteur) { requete ->
            when {
                horsLigne -> throw IOException("coupure")
                requete.url.encodedPath.endsWith("/sync/pull") -> json(TIRAGE_DU_COURS)
                else -> json(eleves)
            }
        }
        banc.session.demarrer()
        banc.scolarite.inscrits("c1").collect { }
        horsLigne = true
        val sansDetail = appel(banc, visee = visee)
        advanceUntilIdle()
        assertEquals(3, sansDetail.etat.value.lignes.size)
        assertTrue(sansDetail.etat.value.lectureSeule.orEmpty().contains("revient à un collègue"))

        // La feuille tirée d'avance ne dit pas qui peut y écrire : la liste, si.
        horsLigne = false
        banc.copie.actualiser(entiere = true)
        horsLigne = true
        val avecDetail = appel(banc, visee = visee)
        advanceUntilIdle()
        assertEquals(StatutPresence.Absent, avecDetail.etat.value.lignes.single().statut)
        assertTrue(avecDetail.etat.value.lectureSeule.orEmpty().contains("pas le modifier"))
    }

    @Test
    fun `sans le droit de corriger, un appel valide se lit seulement`() = runTest(repartiteur) {
        val banc = bancDuMatin()
        banc.session.demarrer()
        banc.session.mettreAJourProfil { it.copy(permissions = it.permissions - "attendance.update") }
        val modele = AppelViewModel(
            banc.session.profil!!, FeuilleVisee(matin, "1re A", "Matin"), banc.scolarite, banc.file, SavedStateHandle(),
            demanderSynchro = { },
        ).also { it.etat.launchIn(backgroundScope) }
        advanceUntilIdle()
        assertTrue(modele.etat.value.lectureSeule.orEmpty().contains("ne permet pas de le corriger"))
        assertEquals(3, modele.etat.value.lignes.size)
    }

    @Test
    fun `une note porte un commentaire, qui se corrige et se retire`() = runTest(repartiteur) {
        val banc = BancScolaire(repartiteur) { json(notes.replace("\"version\":3", "\"comment\":\"Bon début\",\"version\":3")) }
        banc.session.demarrer()
        val modele = saisie(banc)
        advanceUntilIdle()
        val premiere = modele.etat.value.lignes[0]
        assertEquals("Bon début", modele.etat.value.saisie(premiere).commentaire)

        // Reprendre le même texte ne change rien.
        modele.commenter("i1", " Bon début ")
        modele.saisir("i2", "14")
        modele.commenter("i2", " À revoir : les fractions ")
        modele.saisir("i2", "14,5")
        advanceUntilIdle()
        modele.enregistrer()
        advanceUntilIdle()
        val seule = banc.file.lister(banc.profil).single().contenu as ContenuSaisie.Note
        assertEquals("À revoir : les fractions", seule.commentaire)
        assertEquals("changer la note garde le commentaire", BigDecimal("14.5"), seule.note)

        // Un commentaire seul suffit à envoyer la ligne ; vide, il est retiré.
        modele.commenter("i1", "  ")
        advanceUntilIdle()
        assertTrue(modele.etat.value.modifie)
        modele.enregistrer()
        advanceUntilIdle()
        val retire = banc.file.lister(banc.profil).map { it.contenu as ContenuSaisie.Note }.first { it.inscriptionId == "i1" }
        assertNull(retire.commentaire)
        assertEquals("la note ne change pas", 0, BigDecimal("15").compareTo(retire.note))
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

    private companion object {
        const val FEUILLE_OUVERTE = """{"id":"s1","class":{"id":"c1","display_name":"1re A"},"date":"2026-10-16","status":"open",
            "editable":true,"records":[{"enrollment_id":"i1","student":{"id":"s1","display_name":"ILUNGA Marie"},"status":"absent","version":2}]}"""

        const val TIRAGE_DU_COURS = """{"revoked":false,"cursor":"k1","has_more":false,
            "classes":[{"id":"c1","display_name":"1re A","status":"active"}],
            "students":[{"enrollment_id":"i1","class_id":"c1","student":{"id":"s1","display_name":"ILUNGA Marie"},"active":true}],
            "sessions":[{"id":"s1","class_id":"c1","date":"2026-10-16","session_type":"course","slot_id":"h2","status":"open"}],
            "attendance":[{"class_id":"c1","date":"2026-10-16","session_type":"course","slot_id":"h2","enrollment_id":"i1",
                "status":"absent","version":1}]}"""
    }
}
