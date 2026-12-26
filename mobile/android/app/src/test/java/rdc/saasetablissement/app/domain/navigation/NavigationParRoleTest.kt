package rdc.saasetablissement.app.domain.navigation

import org.junit.Assert.assertEquals
import org.junit.Assert.assertFalse
import org.junit.Assert.assertTrue
import org.junit.Test
import rdc.saasetablissement.app.domain.modele.AccesDocument
import rdc.saasetablissement.app.domain.modele.EntiteDocument
import rdc.saasetablissement.app.domain.modele.Etablissement
import rdc.saasetablissement.app.domain.modele.ProfilSession

class NavigationParRoleTest {
    private val profil = ProfilSession("u1", "e@f.cd", Etablissement("t1", "École"))

    private val enseignant = setOf("academic.class.read", "attendance.read", "attendance.create", "grade.read", "student.read")

    @Test
    fun `l'enseignant retrouve les onglets prevus par l'UX`() {
        assertEquals(
            listOf(Onglet.Accueil, Onglet.Classes, Onglet.Presences, Onglet.Notes, Onglet.Plus),
            ongletsDe(Espace.Enseignant, enseignant),
        )
    }

    @Test
    fun `le parent retrouve les onglets prevus par l'UX`() {
        assertEquals(
            listOf(Onglet.Accueil, Onglet.Enfants, Onglet.Paiements, Onglet.Notifications, Onglet.Profil),
            ongletsDe(Espace.Parent, emptySet()),
        )
    }

    @Test
    fun `un onglet sans permission disparait`() {
        assertFalse(Onglet.Notes in ongletsDe(Espace.Enseignant, enseignant - "grade.read"))
        assertFalse(Onglet.Presences in ongletsDe(Espace.Surveillant, emptySet()))
    }

    @Test
    fun `un module non souscrit n'a pas d'onglet`() {
        val limite = setOf("school", "people", "staff", "attendance")
        assertEquals(
            listOf(Onglet.Accueil, Onglet.Classes, Onglet.Presences, Onglet.Plus),
            ongletsDe(Espace.Enseignant, enseignant, limite),
        )
        assertFalse(Onglet.Paiements in ongletsDe(Espace.Parent, emptySet(), limite))
    }

    @Test
    fun `sans le module Famille, un parent n'a pas d'espace vide`() {
        val parent = profil.copy(roles = listOf("PARENT"), tuteurId = "g")
        assertEquals(listOf(Espace.Parent), espacesDe(parent))
        assertEquals(listOf(Espace.Parent), espacesDe(parent.copy(modules = setOf("family"))))
        assertEquals(listOf(Espace.Consultation), espacesDe(parent.copy(modules = setOf("school"))))
    }

    @Test
    fun `aucun espace ne depasse cinq onglets et chacun mene au profil`() {
        val toutes = enseignant + "invoice.read"
        Espace.entries.forEach { espace ->
            val onglets = ongletsDe(espace, toutes)
            assertTrue(espace.name, onglets.size in 2..5)
            assertTrue(espace.name, Onglet.Profil in onglets || Onglet.Plus in onglets)
            assertEquals(onglets.distinct(), onglets)
        }
    }

    @Test
    fun `un compte cumule les espaces de ses roles`() {
        val cumul = profil.copy(roles = listOf("ENSEIGNANT", "PARENT"), enseignantId = "t", tuteurId = "g")
        assertEquals(listOf(Espace.Enseignant, Espace.Parent), espacesDe(cumul))
    }

    @Test
    fun `un comptable dont l'enfant est inscrit garde son espace a cote de celui des familles`() {
        val comptable = profil.copy(roles = listOf("COMPTABLE", "PARENT"), tuteurId = "g")
        assertEquals(listOf(Espace.Parent, Espace.Consultation), espacesDe(comptable))
        assertEquals("un parent seul n'en a pas", listOf(Espace.Parent), espacesDe(comptable.copy(roles = listOf("PARENT"))))
        assertEquals(listOf(Espace.Enseignant, Espace.Parent), espacesDe(comptable.copy(roles = listOf("ENSEIGNANT", "PARENT"))))
    }

    @Test
    fun `le proprietaire et les roles de direction ouvrent l'espace direction`() {
        assertEquals(listOf(Espace.Direction), espacesDe(profil.copy(proprietaire = true)))
        assertEquals(listOf(Espace.Direction), espacesDe(profil.copy(roles = listOf("PREFET_ETUDES"))))
        assertEquals(listOf(Espace.Surveillant), espacesDe(profil.copy(roles = listOf("DIRECTEUR_DISCIPLINES"))))
    }

    @Test
    fun `un role sans ecran mobile a un accueil qui le dit, et ses classes s'il les lit`() {
        assertEquals(listOf(Espace.Consultation), espacesDe(profil.copy(roles = listOf("COMPTABLE"))))
        assertEquals(
            listOf(Onglet.Accueil, Onglet.Notifications, Onglet.Profil),
            ongletsDe(Espace.Consultation, setOf("invoice.read")),
        )
        assertEquals(
            listOf(Onglet.Accueil, Onglet.Classes, Onglet.Notifications, Onglet.Profil),
            ongletsDe(Espace.Consultation, setOf("academic.class.read")),
        )
    }

    @Test
    fun `l'eleve ouvre ses notes et ses documents depuis la barre d'onglets`() {
        assertEquals(
            listOf(Onglet.Accueil, Onglet.Notes, Onglet.Documents, Onglet.Notifications, Onglet.Profil),
            ongletsDe(Espace.Eleve, emptySet()),
        )
        assertEquals(
            listOf(Onglet.Accueil, Onglet.Notifications, Onglet.Profil),
            ongletsDe(Espace.Eleve, emptySet(), setOf("family")),
        )
    }

    @Test
    fun `la direction et la surveillance consultent les horaires des autres`() {
        val lecteur = profil.copy(permissions = setOf("timetable.read"))
        assertTrue(consulteHoraires(lecteur, Espace.Direction))
        assertTrue(consulteHoraires(lecteur, Espace.Surveillant))
        assertFalse("un enseignant a sa propre semaine", consulteHoraires(lecteur, Espace.Enseignant))
        assertFalse(consulteHoraires(profil, Espace.Direction))
        assertFalse(consulteHoraires(lecteur.copy(modules = setOf("school")), Espace.Direction))
    }

    @Test
    fun `qui saisit sans reseau prepare son appareil`() {
        assertTrue(profil.copy(permissions = setOf("attendance.create")).saisitHorsLigne)
        assertTrue(profil.copy(permissions = setOf("grade.create")).saisitHorsLigne)
        assertFalse(profil.copy(permissions = setOf("attendance.read")).saisitHorsLigne)
        assertFalse(profil.copy(permissions = setOf("grade.create"), modules = setOf("attendance")).saisitHorsLigne)
    }

    @Test
    fun `les ecrans du personnel suivent le dossier, le droit et l'abonnement`() {
        val employe = profil.copy(employeId = "p1")
        assertTrue("sans permission particulière", employe.litSesFichesDePaie)
        assertFalse("un parent n'a pas de fiche de paie", profil.litSesFichesDePaie)
        assertFalse(employe.copy(modules = setOf("school")).litSesFichesDePaie)

        val traitant = profil.copy(permissions = setOf("attendance.justify"))
        assertTrue(traitant.traiteJustificatifs)
        assertFalse(profil.copy(permissions = setOf("attendance.read")).traiteJustificatifs)
        assertFalse(traitant.copy(modules = setOf("school")).traiteJustificatifs)

        // Un rôle propre à l'école, sans onglet Présences, passe par son profil.
        assertTrue(justificatifsDepuisLeProfil(traitant))
        assertFalse(justificatifsDepuisLeProfil(profil))
        val directeur = traitant.copy(roles = listOf("DIRECTEUR"), permissions = setOf("attendance.justify", "attendance.read"))
        assertFalse(justificatifsDepuisLeProfil(directeur))

        val direction = profil.copy(permissions = setOf("exam.read", "grade.read"))
        assertTrue(direction.consulteNotes)
        assertFalse(direction.copy(permissions = setOf("grade.read")).consulteNotes)
        assertFalse(direction.copy(modules = setOf("school")).consulteNotes)
    }

    @Test
    fun `les documents de l'ecole ne s'ouvrent qu'au personnel qui en a le droit`() {
        val lecture = setOf("document.read")
        val directeur = profil.copy(roles = listOf("DIRECTEUR"), permissions = lecture)
        assertTrue(directeur.litDocuments)
        assertFalse("sans dépôt", directeur.depose())
        val depositaire = directeur.copy(permissions = lecture + "document.upload")
        assertTrue(depositaire.depose())
        assertFalse("il ne lit pas les élèves", depositaire.depose(EntiteDocument.Eleve))
        assertFalse(directeur.copy(permissions = emptySet()).litDocuments)
        assertFalse(directeur.copy(modules = setOf("school")).litDocuments)
        // Un parent et un élève ont ce droit aussi, pour ce que l'école partage avec eux.
        val famille = profil.copy(permissions = lecture + "document.upload")
        for (roles in listOf(listOf("PARENT"), listOf("ELEVE"), listOf("PARENT", "ELEVE"))) {
            assertFalse("$roles", famille.copy(roles = roles).litDocuments || famille.copy(roles = roles).depose())
        }
        assertTrue("un enseignant dont l'enfant est à l'école", famille.copy(roles = listOf("ENSEIGNANT", "PARENT")).litDocuments)
    }

    @Test
    fun `chacun ne depose que la ou le serveur l'accepterait`() {
        val enseignant = profil.copy(
            roles = listOf("ENSEIGNANT"),
            permissions = setOf("document.read", "document.upload", "student.read", "academic.class.read", "employee.read"),
        )
        val partout = listOf(EntiteDocument.Eleve, EntiteDocument.Classe)
        assertEquals("l'annuaire n'ouvre pas les dossiers", partout + EntiteDocument.Etablissement, enseignant.entitesDeDepot)
        assertEquals("limité à ses classes", partout, enseignant.copy(droitsLimites = setOf("document.upload")).entitesDeDepot)

        val directeur = enseignant.copy(permissions = enseignant.permissions + setOf("contract.read", "student.update"))
        assertEquals(partout + EntiteDocument.Employe + EntiteDocument.Etablissement, directeur.entitesDeDepot)
        assertEquals(listOf(AccesDocument.Equipe, AccesDocument.Famille), enseignant.accesPossibles(EntiteDocument.Eleve))
        assertEquals(AccesDocument.entries, directeur.accesPossibles(EntiteDocument.Eleve))
        assertEquals("rien d'un collègue ne va aux familles", listOf(AccesDocument.Equipe), directeur.accesPossibles(EntiteDocument.Employe))
    }

    @Test
    fun `l'espace memorise n'est repris que s'il reste ouvert au compte`() {
        val espaces = listOf(Espace.Enseignant, Espace.Parent)
        assertEquals(Espace.Parent, espaceActif(espaces, "Parent"))
        assertEquals(Espace.Enseignant, espaceActif(espaces, "Direction"))
        assertEquals(Espace.Enseignant, espaceActif(espaces, null))
    }
}
