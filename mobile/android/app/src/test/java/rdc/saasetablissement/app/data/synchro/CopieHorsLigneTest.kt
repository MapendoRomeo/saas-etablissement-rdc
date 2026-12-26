package rdc.saasetablissement.app.data.synchro

import io.ktor.http.HttpStatusCode
import java.io.IOException
import java.time.LocalDate
import kotlinx.coroutines.flow.last
import kotlinx.coroutines.test.StandardTestDispatcher
import kotlinx.coroutines.test.runTest
import org.junit.Assert.assertEquals
import org.junit.Assert.assertFalse
import org.junit.Assert.assertNull
import org.junit.Assert.assertTrue
import org.junit.Test
import rdc.saasetablissement.app.domain.modele.CleAppel
import rdc.saasetablissement.app.domain.modele.Etablissement
import rdc.saasetablissement.app.domain.modele.StatutPresence
import rdc.saasetablissement.app.outils.BancScolaire
import rdc.saasetablissement.app.outils.json
import rdc.saasetablissement.app.outils.refus

/** Ce que le téléphone tire de `GET /sync/pull` pour travailler sans réseau (FR-OFF-001). */
class CopieHorsLigneTest {
    private val repartiteur = StandardTestDispatcher()
    private val jour = LocalDate.of(2026, 10, 16)
    private val matin = CleAppel("c1", "2026-10-16", CleAppel.DEMI_JOURNEE, "morning")

    @Test
    fun `une classe jamais ouverte est la quand le reseau tombe`() = runTest(repartiteur) {
        var coupure = false
        val banc = BancScolaire(repartiteur) { if (coupure) throw IOException("coupure") else json(page(TOUT)) }
        banc.session.demarrer()
        assertFalse("rien n'a été retiré", banc.copie.actualiser(entiere = true))
        assertTrue(banc.copie.estEntiere())
        coupure = true

        assertEquals(listOf("1re A", "2e B"), banc.scolarite.classes().last().valeur?.map { it.nom })
        // L'ordre du serveur : alphabétique, sans tenir compte des accents ni de la casse.
        assertEquals(
            listOf("ébène Paul", "ILUNGA Marie", "MUKENDI Jean"),
            banc.scolarite.inscrits("c1").last().valeur?.map { it.eleve.nom },
        )
        val journee = banc.scolarite.presencesDuJour(jour).last()
        assertTrue("la copie dit de quand elle date", journee.copieAncienne)
        val classe = journee.valeur?.classes.orEmpty().first { it.classe.id == "c1" }
        assertTrue(classe.saisissable)
        assertEquals(3, classe.effectif)
        assertNull("aucun appel de la journée", classe.seance)
        assertEquals(1, classe.seances.single().absents)
        val feuille = banc.scolarite.feuillePresence("s1", matin).last().valeur
        assertEquals(StatutPresence.Absent, feuille?.lignes?.first { it.inscriptionId == "i1" }?.status)
        assertEquals(4L, feuille?.lignes?.first { it.inscriptionId == "i1" }?.version)
        assertEquals("Interro 1", banc.scolarite.evaluations().last().valeur?.single()?.titre)
        val notes = banc.scolarite.feuilleNotes("ev1").last().valeur
        assertTrue("les notes se saisissent sans réseau", notes?.modifiable == true)
        assertEquals("Bon travail", notes?.lignes?.first { it.inscriptionId == "i2" }?.commentaire)
    }

    @Test
    fun `chaque tirage reprend au curseur, garde pour son ecole seulement`() = runTest(repartiteur) {
        var numero = 0
        val banc = BancScolaire(repartiteur) {
            numero++
            json(page(if (numero == 1) ELEVES else "\"classes\":[]", curseur = "k$numero", suite = numero == 1))
        }
        banc.session.demarrer()
        banc.copie.actualiser(entiere = true)
        banc.copie.actualiser(entiere = true)

        val curseurs = { banc.serveur.requetes.filter { it.url.encodedPath.endsWith("/sync/pull") }.map { it.url.parameters["cursor"] } }
        assertEquals(listOf(null, "k1", "k2"), curseurs())

        banc.session.mettreAJourProfil { it.copy(etablissement = Etablissement("t2", "Autre école")) }
        assertNull("rien de la première école", banc.copie.classes())
        banc.copie.actualiser(entiere = true)
        assertNull("une autre école repart du début", curseurs().last())
    }

    @Test
    fun `un acces retire efface ce que le telephone gardait`() = runTest(repartiteur) {
        var tirage = 0
        val banc = BancScolaire(repartiteur) { requete ->
            if (!requete.url.encodedPath.endsWith("/sync/pull")) {
                json("""{"items":[{"id":"c1","display_name":"1re A","student_count":3}]}""")
            } else {
                when (++tirage) {
                    1 -> json(page(TOUT))
                    2 -> json("""{"cursor":null,"has_more":true,"revoked":true,"classes":[],"students":[]}""")
                    else -> json(page(""""classes":[{"id":"c2","display_name":"2e B","status":"active"}]"""))
                }
            }
        }
        banc.session.demarrer()
        banc.scolarite.classes().last()
        banc.copie.actualiser(entiere = true)
        assertTrue(banc.documents.lignes.value.any { "/academics/classes" in it.cle })

        assertTrue("l'appelant doit relire sa journée", banc.copie.actualiser(entiere = true))

        assertTrue("les réponses gardées aussi", banc.documents.lignes.value.none { "/academics/classes" in it.cle })
        assertEquals(listOf("2e B"), banc.copie.classes()?.valeur?.map { it.nom })
        assertNull("plus aucune trace de l'ancienne classe", banc.copie.inscrits("c1"))
        assertNull("reprise sans curseur", banc.serveur.requetes.last().url.parameters["cursor"])
    }

    @Test
    fun `une deconnexion pendant le rangement d'une page ne laisse rien derriere elle`() = runTest(repartiteur) {
        val banc = BancScolaire(repartiteur) { json(page(TOUT)) }
        banc.session.demarrer()
        var ecritures = 0
        banc.documents.pendantEcriture = {
            if (++ecritures == 2) {
                banc.session.deconnecter()
                banc.documents.toutEffacer()
            }
        }
        banc.copie.actualiser(entiere = true)
        assertTrue("la page se rangeait encore", ecritures > 2)
        assertEquals(emptyList<String>(), banc.documents.lignes.value.map { it.cle })
    }

    @Test
    fun `un eleve qui change de classe quitte l'ancienne liste`() = runTest(repartiteur) {
        val reponses = ArrayDeque(
            listOf(
                page(ELEVES),
                page("\"students\":[${eleve("i1", "c2", "ILUNGA Marie")},${eleve("i2", "c1", "MUKENDI Jean", actif = false)}]"),
            ),
        )
        val banc = BancScolaire(repartiteur) { json(reponses.removeFirst()) }
        banc.session.demarrer()
        banc.copie.actualiser(entiere = true)
        banc.copie.actualiser(entiere = true)

        assertEquals(listOf("i3"), banc.copie.inscrits("c1")?.valeur?.map { it.inscriptionId })
        assertEquals(listOf("i1"), banc.copie.inscrits("c2")?.valeur?.map { it.inscriptionId })
    }

    @Test
    fun `un curseur que le serveur ne comprend plus fait repartir d'une copie vide`() = runTest(repartiteur) {
        var tirage = 0
        val banc = BancScolaire(repartiteur) {
            if (++tirage == 2) refus(HttpStatusCode.UnprocessableEntity, "SYNC_CURSOR_INVALID") else json(page(ELEVES, "k$tirage"))
        }
        banc.session.demarrer()
        banc.copie.actualiser(entiere = true)
        banc.copie.actualiser(entiere = true)

        assertEquals(listOf(null, "k1", null), banc.serveur.requetes.filter { "sync" in it.url.encodedPath }.map { it.url.parameters["cursor"] })
        assertEquals(3, banc.copie.inscrits("c1")?.valeur?.size)
    }

    @Test
    fun `un surveillant ne tire que les listes de son ecole`() = runTest(repartiteur) {
        val banc = BancScolaire(repartiteur, setOf("attendance.read", "attendance.create"), listOf("SURVEILLANT")) {
            json(page(TOUT, suite = true))
        }
        banc.session.demarrer()
        banc.copie.actualiser(entiere = false)

        assertEquals("arrêt dès les pointages", 1, banc.serveur.requetes.count { "sync" in it.url.encodedPath })
        assertFalse(banc.copie.estEntiere())
        assertEquals(2, banc.copie.classes()?.valeur?.size)
        assertNull("le détail d'un appel se lit en ligne", banc.copie.feuille(matin))
        assertEquals(1, banc.copie.journee(jour)?.valeur?.classes?.first()?.seances?.size)
    }

    private fun page(contenu: String, curseur: String = "k1", suite: Boolean = false) =
        """{"year":{"id":"y1","name":"2026-2027"},"revoked":false,"cursor":"$curseur","has_more":$suite,$contenu}"""

    private companion object {
        fun eleve(id: String, classe: String, nom: String, actif: Boolean = true) =
            """{"enrollment_id":"$id","class_id":"$classe","student":{"id":"s-$id","matricule":"ELV-$id","display_name":"$nom"},
                "gender":"F","active":$actif}"""

        val ELEVES = """"classes":[{"id":"c1","display_name":"1re A","status":"active","courses":[]},
            {"id":"c2","display_name":"2e B","status":"active","courses":[]}],
            "students":[${eleve("i1", "c1", "ILUNGA Marie")},${eleve("i2", "c1", "MUKENDI Jean")},${eleve("i3", "c1", "ébène Paul")}]"""

        val TOUT = ELEVES + ""","evaluations":[{"id":"ev1","title":"Interro 1","class":{"id":"c1","display_name":"1re A"},
            "subject":{"id":"m1","name":"Maths"},"period":{"id":"p1","name":"P1","status":"open"},
            "category":{"id":"k1","name":"Travaux","kind":"continuous"},"evaluation_date":"2026-10-10","max_score":"20.00",
            "status":"open","entered_count":1,"student_count":3}],
            "sessions":[{"id":"s1","class_id":"c1","date":"2026-10-16","session_type":"half_day","half_day":"morning",
                "slot_id":null,"status":"submitted","version":2}],
            "attendance":[{"session_id":"s1","class_id":"c1","date":"2026-10-16","session_type":"half_day","half_day":"morning",
                "slot_id":null,"enrollment_id":"i1","status":"absent","minutes_late":null,"note":null,"version":4}],
            "marks":[{"mark_id":"n1","evaluation_id":"ev1","enrollment_id":"i2","score":"15.50","is_absent":false,
                "comment":"Bon travail","status":"draft","version":3}],"deleted":[]"""
    }
}
