package rdc.saasetablissement.app.data.depots

import io.ktor.http.HttpStatusCode
import java.io.IOException
import java.time.LocalDate
import kotlinx.coroutines.flow.last
import kotlinx.coroutines.flow.toList
import kotlinx.coroutines.test.StandardTestDispatcher
import kotlinx.coroutines.test.runTest
import org.junit.Assert.assertEquals
import org.junit.Assert.assertFalse
import org.junit.Assert.assertNull
import org.junit.Assert.assertTrue
import org.junit.Test
import rdc.saasetablissement.app.data.reseau.ErreurApi
import rdc.saasetablissement.app.outils.BancScolaire
import rdc.saasetablissement.app.outils.json
import rdc.saasetablissement.app.outils.refus

class LecteurTest {
    private val repartiteur = StandardTestDispatcher()
    private val classes = """{"items":[{"id":"c1","display_name":"1re A","student_count":28}]}"""

    @Test
    fun `la copie locale s'affiche d'abord, puis la reponse du serveur`() = runTest(repartiteur) {
        var effectif = 28
        val banc = BancScolaire(repartiteur) {
            json("""{"items":[{"id":"c1","display_name":"1re A","student_count":$effectif}]}""")
        }
        banc.session.demarrer()
        banc.scolarite.classes().last()
        effectif = 29

        val etats = banc.scolarite.classes().toList()

        assertEquals(listOf(28, 29), etats.map { it.valeur?.single()?.effectif })
        assertEquals(listOf(true, false), etats.map { it.enCours })
    }

    @Test
    fun `sans reseau, la copie reste affichee avec sa date`() = runTest(repartiteur) {
        var coupure = false
        val banc = BancScolaire(repartiteur) { if (coupure) throw IOException("coupure") else json(classes) }
        banc.session.demarrer()
        banc.scolarite.classes().last()
        val recuA = banc.horloge.maintenant()
        coupure = true
        banc.horloge.avancer(3600)

        val etat = banc.scolarite.classes().last()

        assertEquals("1re A", etat.valeur?.single()?.nom)
        assertEquals(recuA, etat.recuA)
        assertTrue(etat.copieAncienne)
    }

    @Test
    fun `sans reseau ni copie, seule l'erreur est rendue`() = runTest(repartiteur) {
        val banc = BancScolaire(repartiteur) { throw IOException("coupure") }
        banc.session.demarrer()

        val etat = banc.scolarite.classes().last()

        assertTrue(etat.enEchecSansCopie)
        assertTrue(etat.erreur is ErreurApi.Injoignable)
    }

    @Test
    fun `un droit retire masque la copie locale`() = runTest(repartiteur) {
        var retire = false
        val banc = BancScolaire(repartiteur) {
            if (retire) refus(HttpStatusCode.Forbidden, "FORBIDDEN") else json(classes)
        }
        banc.session.demarrer()
        banc.scolarite.classes().last()
        retire = true

        val etat = banc.scolarite.classes().last()

        assertNull(etat.valeur)
        assertFalse(etat.enCours)
    }

    @Test
    fun `une reponse arrivee apres la deconnexion n'est pas conservee`() = runTest(repartiteur) {
        lateinit var banc: BancScolaire
        banc = BancScolaire(repartiteur) { requete ->
            if (requete.url.encodedPath.endsWith("/classes")) {
                banc.session.deconnecter()
                json(classes)
            } else {
                json("{}")
            }
        }
        banc.session.demarrer()

        banc.scolarite.classes().toList()

        assertTrue(banc.documents.lignes.value.isEmpty())
    }

    @Test
    fun `une deconnexion pendant l'ecriture d'une copie ne la laisse pas revenir`() = runTest(repartiteur) {
        val banc = BancScolaire(repartiteur) { json(classes) }
        banc.session.demarrer()
        banc.documents.pendantEcriture = {
            banc.session.deconnecter()
            banc.documents.toutEffacer()
        }
        banc.scolarite.classes().toList()
        assertTrue(banc.documents.lignes.value.isEmpty())
    }

    @Test
    fun `une copie a jour n'est pas retelechargee`() = runTest(repartiteur) {
        val banc = BancScolaire(repartiteur) { requete ->
            if (requete.headers["If-None-Match"] == "\"v1\"") {
                json("", HttpStatusCode.NotModified)
            } else {
                json(classes, HttpStatusCode.OK, "ETag" to "\"v1\"")
            }
        }
        banc.session.demarrer()
        banc.scolarite.classes().last()
        banc.horloge.avancer(600)

        val etat = banc.scolarite.classes().last()

        assertEquals("1re A", etat.valeur?.single()?.nom)
        assertEquals(banc.horloge.maintenant(), etat.recuA)
        assertNull(etat.erreur)
    }

    @Test
    fun `les copies sont chiffrees`() = runTest(repartiteur) {
        val banc = BancScolaire(repartiteur) { json(classes) }
        banc.session.demarrer()
        banc.scolarite.classes().last()

        assertFalse(String(banc.documents.lignes.value.single().contenu).contains("1re A"))
    }

    @Test
    fun `sans tirage possible, la preparation lit la journee, les listes et les evaluations ouvertes`() = runTest(repartiteur) {
        val banc = BancScolaire(repartiteur) { requete ->
            when (requete.url.encodedPath.removePrefix("/api/v1")) {
                // Un serveur plus ancien n'a pas cette route : l'essentiel du jour se lit alors écran par écran.
                "/sync/pull" -> refus(HttpStatusCode.NotFound, "NOT_FOUND")
                "/academics/classes" -> json(classes)
                "/attendance/lessons" -> json("""{"date":"2026-10-16","items":[]}""")
                "/timetable/me" -> json("""{"entries":[]}""")
                "/attendance/today" -> json(
                    """{"date":"2026-10-16","classes":[{"class":{"id":"c1","display_name":"1re A"},"student_count":2,
                        "session":{"id":"s1","status":"open"}}]}""",
                )
                "/attendance/sessions/s1" -> json("""{"id":"s1","class":{"id":"c1","display_name":"1re A"},"date":"2026-10-16"}""")
                "/academics/classes/c1/students" -> json("""{"items":[]}""")
                "/assessment/evaluations" -> json("""{"items":[${evaluation("e1", "open")},${evaluation("e2", "published")}]}""")
                "/assessment/evaluations/e1/marks" -> json("""{"evaluation":${evaluation("e1", "open")},"editable":true,"marks":[]}""")
                else -> error("appel inattendu : ${requete.url}")
            }
        }
        banc.session.demarrer()

        assertTrue(banc.scolarite.preparerHorsLigne(LocalDate.of(2026, 10, 16)))

        val gardees = banc.documents.lignes.value.map { it.cle.removePrefix("/api/v1") }.sorted()
        assertEquals(
            listOf(
                "/academics/classes", "/academics/classes/c1/students", "/assessment/evaluations/e1/marks",
                "/assessment/evaluations?page_size=100", "/attendance/lessons?date=2026-10-16",
                "/attendance/lessons?date=2026-10-17", "/attendance/sessions/s1", "/attendance/today?date=2026-10-16",
                "/timetable/me",
            ),
            gardees,
        )
    }

    private fun evaluation(id: String, statut: String) =
        """{"id":"$id","title":"Interro","class":{"id":"c1","display_name":"1re A"},"subject":{"id":"m1","name":"Maths"},
            "period":{"id":"p1","name":"P1","status":"open"},"category":null,"evaluation_date":"2026-10-10",
            "max_score":"20","status":"$statut","entered_count":0,"student_count":2}"""
}
