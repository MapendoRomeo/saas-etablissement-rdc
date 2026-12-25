package rdc.saasetablissement.app.domain.navigation

import org.junit.Assert.assertEquals
import org.junit.Assert.assertFalse
import org.junit.Assert.assertTrue
import org.junit.Test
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
    fun `le proprietaire et les roles de direction ouvrent l'espace direction`() {
        assertEquals(listOf(Espace.Direction), espacesDe(profil.copy(proprietaire = true)))
        assertEquals(listOf(Espace.Direction), espacesDe(profil.copy(roles = listOf("PREFET_ETUDES"))))
        assertEquals(listOf(Espace.Surveillant), espacesDe(profil.copy(roles = listOf("DIRECTEUR_DISCIPLINES"))))
    }

    @Test
    fun `un role sans ecran mobile garde un acces minimal`() {
        assertEquals(listOf(Espace.Consultation), espacesDe(profil.copy(roles = listOf("COMPTABLE"))))
        assertEquals(listOf(Onglet.Notifications, Onglet.Profil), ongletsDe(Espace.Consultation, emptySet()))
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
    fun `l'espace memorise n'est repris que s'il reste ouvert au compte`() {
        val espaces = listOf(Espace.Enseignant, Espace.Parent)
        assertEquals(Espace.Parent, espaceActif(espaces, "Parent"))
        assertEquals(Espace.Enseignant, espaceActif(espaces, "Direction"))
        assertEquals(Espace.Enseignant, espaceActif(espaces, null))
    }
}
