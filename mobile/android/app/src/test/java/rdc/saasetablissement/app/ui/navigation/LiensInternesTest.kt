package rdc.saasetablissement.app.ui.navigation

import kotlinx.serialization.json.JsonObject
import kotlinx.serialization.json.JsonPrimitive
import org.junit.Assert.assertEquals
import org.junit.Assert.assertFalse
import org.junit.Assert.assertNull
import org.junit.Assert.assertTrue
import org.junit.Test
import rdc.saasetablissement.app.domain.modele.Enfant
import rdc.saasetablissement.app.domain.modele.Etablissement
import rdc.saasetablissement.app.domain.modele.NotificationRecue
import rdc.saasetablissement.app.domain.modele.ProfilSession
import rdc.saasetablissement.app.domain.modele.RefClasse
import rdc.saasetablissement.app.domain.modele.RefEleve

class LiensInternesTest {
    private val id = "8bda5eca-5839-8f39-ad0f-6ba5dd50febf"
    private val autre = "0ca2c504-56b2-8046-a875-4bedafd2e385"

    private fun destination(lien: String?, type: String = "", eleve: String? = null) = destinationDe(
        NotificationRecue(
            id = "n1",
            type = type,
            titre = "Titre",
            corps = "Corps",
            lien = lien,
            donnees = JsonObject(eleve?.let { mapOf("student_id" to JsonPrimitive(it)) }.orEmpty()),
            creeA = "2026-10-16T06:41:00Z",
        ),
    )

    @Test
    fun `l'onglet du lien choisit la rubrique de l'enfant`() {
        assertEquals(Destination(Route.AbsencesEnfant(id), id), destination("/famille/$id?onglet=absences"))
        assertEquals(Destination(Route.BulletinsEnfant(id), id), destination("/famille/$id?onglet=bulletins"))
        assertEquals(Destination(Route.EmploiDuTempsEnfant(id), id), destination("/famille/$id?onglet=horaires"))
        assertEquals(Destination(Route.Enfant(id), id), destination("/famille/$id"))
    }

    @Test
    fun `une facture designe l'enfant qu'elle concerne`() {
        assertEquals(
            Destination(Route.Paiements, id),
            destination("/famille/$id?onglet=paiements", "invoice.issued", id),
        )
        assertEquals(Destination(Route.Paiements, autre), destination("/famille", "payment.recorded", autre))
    }

    @Test
    fun `un lien general s'appuie sur le type et l'eleve des donnees`() {
        assertEquals(Destination(Route.BulletinsEnfant(id), id), destination("/famille", "reportcard.published", id))
        assertEquals(Destination(Route.NotesEnfant(id), id), destination("/famille", "mark.corrected", id))
        assertEquals(Destination(Route.Enfants), destination("/famille", "evaluation.published"))
    }

    @Test
    fun `les liens du personnel menent a leur ecran`() {
        assertEquals(
            Destination(Route.FichesDePaie),
            destination("/compte/fiches-de-paie", "payroll.payslip_available"),
        )
        assertEquals(
            Destination(Route.Justificatifs),
            destination("/scolarite/presences?onglet=justificatifs&status=pending", "attendance.justification_submitted"),
        )
        assertNull(destination("/scolarite/presences", "attendance.justification_submitted"))
        assertEquals(Destination(Route.Appareils), destination("/compte/sessions", "account.security"))
        assertEquals(Destination(Route.MaSemaine), destination("/scolarite/emploi-du-temps", "timetable.published"))
        listOf("/enseignement/evaluations/$id", "/enseignement/notes-manquantes").forEach {
            assertEquals(it, Destination(Route.Notes), destination(it, "evaluation.marks_missing"))
        }
    }

    @Test
    fun `un document partage concerne la famille, un document refuse son auteur`() {
        assertEquals(Destination(Route.DocumentsEnfant(id), id), destination("/documents", "document.available", id))
        assertEquals("aucun enfant connu", Destination(Route.Enfants), destination("/documents", "document.available"))
        assertEquals(Destination(Route.DocumentsEcole()), destination("/documents", "document.rejected"))
    }

    @Test
    fun `un message qui ne nomme pas l'eleve n'en ouvre un que s'il est certain`() {
        fun enfant(id: String, classe: String) = Enfant(RefEleve(id = id, nom = "Élève"), RefClasse(classe, "Classe"))
        val notes = NotificationRecue(
            id = "n1", type = "evaluation.published", titre = "Notes publiées", corps = "Corps", lien = "/famille",
            donnees = JsonObject(mapOf("class_id" to JsonPrimitive("c1"))), creeA = "2026-10-16T06:41:00Z",
        )
        assertEquals("aucun enfant connu", Destination(Route.Enfants), destinationDe(notes))
        assertEquals("unique enfant", Destination(Route.NotesEnfant(id), id), destinationDe(notes, listOf(enfant(id, "c9"))))
        val deux = listOf(enfant(id, "c1"), enfant(autre, "c2"))
        assertEquals("seul de la classe", Destination(Route.NotesEnfant(id), id), destinationDe(notes, deux))
        val jumeaux = listOf(enfant(id, "c1"), enfant(autre, "c1"))
        assertEquals("deux dans la classe : la personne choisit", Destination(Route.Enfants), destinationDe(notes, jumeaux))
        val nomme = notes.copy(lien = "/famille/$autre?onglet=notes")
        assertEquals("l'élève nommé prime", Destination(Route.NotesEnfant(autre), autre), destinationDe(nomme, deux))
    }

    @Test
    fun `un eleve ouvre son propre dossier, un parent choisit l'enfant`() {
        val eleve = ProfilSession("u2", "e@f.cd", Etablissement("t1", "École"), roles = listOf("ELEVE"), eleveId = id)
        val notes = NotificationRecue(
            id = "n1", type = "evaluation.published", titre = "Notes publiées", corps = "Corps", lien = "/famille",
            creeA = "2026-10-16T06:41:00Z",
        )
        assertEquals(Destination(Route.NotesEnfant(id), id), destinationDe(notes, dossierDeSoi(eleve)))
        assertTrue(dossierDeSoi(eleve.copy(roles = listOf("PARENT"), tuteurId = "g")).isEmpty())
        assertTrue(dossierDeSoi(eleve.copy(roles = listOf("PARENT"), eleveId = null)).isEmpty())
    }

    @Test
    fun `une notification s'ouvre selon le droit, pas selon l'espace affiche`() {
        val enseignant = ProfilSession("u1", "e@f.cd", Etablissement("t1", "École"), roles = listOf("ENSEIGNANT"), enseignantId = "t")
        assertFalse(peutOuvrir(Route.AbsencesEnfant(id), enseignant))
        assertTrue("chacun voit ses appareils", peutOuvrir(Route.Appareils, enseignant))
        assertTrue(peutOuvrir(Route.MaSemaine, enseignant))
        assertFalse(peutOuvrir(Route.MaSemaine, enseignant.copy(roles = listOf("SURVEILLANT"), enseignantId = null)))
        assertFalse(peutOuvrir(Route.FichesDePaie, enseignant))
        assertTrue(peutOuvrir(Route.FichesDePaie, enseignant.copy(employeId = "p")))
        assertFalse(peutOuvrir(Route.Justificatifs, enseignant))
        assertTrue(peutOuvrir(Route.Justificatifs, enseignant.copy(permissions = setOf("attendance.justify"))))
        assertFalse(peutOuvrir(Route.Notes, enseignant))
        assertTrue(peutOuvrir(Route.Notes, enseignant.copy(permissions = setOf("grade.read"))))
        assertFalse(peutOuvrir(Route.DocumentsEcole(), enseignant))
        assertTrue(peutOuvrir(Route.DocumentsEcole(), enseignant.copy(permissions = setOf("document.read"))))

        // Son espace d'ouverture est celui de l'enseignant ; l'absence de son enfant s'ouvre quand même.
        val aussiParent = enseignant.copy(roles = listOf("ENSEIGNANT", "PARENT"), tuteurId = "g")
        assertTrue(peutOuvrir(Route.AbsencesEnfant(id), aussiParent))
        assertTrue(peutOuvrir(Route.Paiements, aussiParent))
        assertFalse(peutOuvrir(Route.Paiements, aussiParent.copy(modules = setOf("family"))))
        assertFalse(peutOuvrir(Route.AbsencesEnfant(id), aussiParent.copy(modules = setOf("attendance"))))

        val eleve = ProfilSession("u2", "e@f.cd", Etablissement("t1", "École"), roles = listOf("ELEVE"), eleveId = id)
        assertTrue(peutOuvrir(Route.BulletinsEnfant(id), eleve))
        assertFalse("les finances ne le regardent pas", peutOuvrir(Route.Paiements, eleve))
        assertFalse("ni les documents de l'équipe", peutOuvrir(Route.DocumentsEcole(), eleve.copy(permissions = setOf("document.read"))))
    }

    @Test
    fun `un lien inconnu, externe ou mal forme n'ouvre rien`() {
        listOf(null, "", "/", "/finances/depenses", "/personnel/paie/$id", "https://exemple.invalid/famille")
            .forEach { assertNull(it, destination(it, "invoice.issued", id)) }
    }

    @Test
    fun `un identifiant mal forme ramene a la liste des enfants`() {
        assertEquals(Destination(Route.Enfants), destination("/famille/pas-un-identifiant?onglet=notes"))
        assertEquals(Destination(Route.Enfants), destination("/famille", "reportcard.published", "../autre"))
    }
}
