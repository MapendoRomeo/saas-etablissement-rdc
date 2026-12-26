package rdc.saasetablissement.app.data.depots

import io.ktor.http.HttpMethod
import io.ktor.http.HttpStatusCode
import java.io.IOException
import kotlinx.coroutines.flow.last
import kotlinx.coroutines.test.StandardTestDispatcher
import kotlinx.coroutines.test.runTest
import org.junit.Assert.assertEquals
import org.junit.Assert.assertNull
import org.junit.Assert.assertTrue
import org.junit.Test
import rdc.saasetablissement.app.data.reseau.ErreurApi
import rdc.saasetablissement.app.outils.BancScolaire
import rdc.saasetablissement.app.outils.json
import rdc.saasetablissement.app.outils.refus

/** La direction lit les notes d'une classe : ses matières, leurs évaluations, puis chaque élève. */
class ConsultationNotesTest {
    private val repartiteur = StandardTestDispatcher()

    @Test
    fun `les matieres sont celles de la classe, les evaluations celles de la matiere`() = runTest(repartiteur) {
        val banc = BancScolaire(repartiteur) { requete ->
            when (requete.url.encodedPath) {
                "/api/v1/assessment/courses" -> json(COURS)
                "/api/v1/assessment/evaluations" -> json("""{"items":[$EVALUATION],"page":1,"page_size":100,"total":1}""")
                "/api/v1/assessment/evaluations/ev1/marks" -> json("""{"evaluation":$EVALUATION,"editable":true,"marks":[]}""")
                else -> refus(HttpStatusCode.NotFound, "NOT_FOUND")
            }
        }
        banc.session.demarrer()

        val cours = banc.scolarite.coursDeClasse("c1").last().valeur.orEmpty()
        assertEquals("c1", banc.serveur.requetes.last().url.parameters["class_id"])
        assertEquals(listOf("Mathématiques", "Physique"), cours.map { it.matiere.nom })
        assertEquals("Kalala Grâce", cours[0].enseignant)
        assertNull(cours[1].enseignant)

        val evaluations = banc.scolarite.evaluationsDuCours(cours[0].id).last().valeur.orEmpty()
        assertEquals("cs1", banc.serveur.requetes.last().url.parameters["class_subject_id"])
        assertEquals("Interrogation 2", evaluations.single().titre)

        banc.scolarite.feuilleNotes(evaluations.single().id).last()
        assertTrue("la consultation n'écrit rien", banc.serveur.requetes.none { it.method == HttpMethod.Put })
    }

    @Test
    fun `au-dela de cent evaluations, toutes les pages sont lues`() = runTest(repartiteur) {
        var coupure = false
        val banc = BancScolaire(repartiteur) { requete ->
            if (coupure) throw IOException("coupure")
            val page = requete.url.parameters["page"]?.toInt() ?: 1
            // Une évaluation créée entre deux pages décale la suite : « ev100 » revient en tête de la deuxième.
            val numeros = when (page) {
                1 -> 1..100
                2 -> 100..199
                else -> 200..230
            }
            val lignes = numeros.joinToString(",") { EVALUATION.replace("\"ev1\"", "\"ev$it\"") }
            json("""{"items":[$lignes],"page":$page,"page_size":100,"total":231}""")
        }
        banc.session.demarrer()

        val lues = banc.scolarite.evaluations().last()
        assertEquals((1..230).map { "ev$it" }, lues.valeur?.map { it.id })
        assertEquals(listOf(null, "2", "3"), banc.serveur.requetes.filter { "evaluations" in it.url.encodedPath }.map { it.url.parameters["page"] })

        // Sans réseau, les pages gardées suffisent, et la copie porte sa date.
        coupure = true
        val gardees = banc.scolarite.evaluations().last()
        assertEquals(230, gardees.valeur?.size)
        assertTrue(gardees.copieAncienne)
    }

    @Test
    fun `une page qui manque se dit comme une panne`() = runTest(repartiteur) {
        val banc = BancScolaire(repartiteur) { requete ->
            if (requete.url.parameters["page"] == "2") throw IOException("coupure")
            val lignes = (1..100).joinToString(",") { EVALUATION.replace("\"ev1\"", "\"ev$it\"") }
            json("""{"items":[$lignes],"page":1,"page_size":100,"total":140}""")
        }
        banc.session.demarrer()
        val etat = banc.scolarite.evaluationsDuCours("cs1").last()
        assertEquals(100, etat.valeur?.size)
        assertTrue("l'écran doit prévenir", etat.erreur is ErreurApi.Injoignable)
    }

    @Test
    fun `un role sans droit sur les notes n'en lit aucune`() = runTest(repartiteur) {
        val banc = BancScolaire(repartiteur) { refus(HttpStatusCode.Forbidden, "FORBIDDEN") }
        banc.session.demarrer()
        val etat = banc.scolarite.coursDeClasse("c1").last()
        assertNull(etat.valeur)
        assertEquals("FORBIDDEN", (etat.erreur as ErreurApi.Refus).code)
    }

    private companion object {
        const val COURS = """{"items":[
            {"class_subject_id":"cs1","class":{"id":"c1","display_name":"1re A"},"subject":{"id":"m1","name":"Mathématiques"},
             "coefficient":"3.00","is_optional":false,"teacher":{"id":"t1","display_name":"Kalala Grâce"},"student_count":28,"can_create":true},
            {"class_subject_id":"cs2","class":{"id":"c1","display_name":"1re A"},"subject":{"id":"m2","name":"Physique"},
             "coefficient":"2.00","is_optional":false,"teacher":null,"student_count":28,"can_create":true}],
            "page":1,"page_size":100,"total":2}"""
        const val EVALUATION = """{"id":"ev1","title":"Interrogation 2","class":{"id":"c1","display_name":"1re A"},
            "subject":{"id":"m1","name":"Mathématiques"},"period":{"id":"p1","name":"1re période","status":"open"},
            "category":{"id":"k1","name":"Interrogation"},"evaluation_date":"2026-10-12","max_score":"20.00","status":"open",
            "entered_count":4,"student_count":6}"""
    }
}
