package rdc.saasetablissement.app.data.depots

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
import rdc.saasetablissement.app.outils.BancScolaire
import rdc.saasetablissement.app.outils.json
import rdc.saasetablissement.app.outils.refus

/** Un jour commencé sans réseau : les classes et les cours sont là, et l'appel se fait (FR-ATT-001, FR-OFF-001). */
class AppelHorsLigneTest {
    private val repartiteur = StandardTestDispatcher()
    private val vendredi = LocalDate.of(2026, 10, 16)

    private var coupure = false

    private fun serveur(emploi: String = EMPLOI) = BancScolaire(repartiteur) { requete ->
        if (coupure) throw IOException("coupure")
        when (requete.url.encodedPath.removePrefix("/api/v1")) {
            "/academics/classes" -> json("""{"items":[{"id":"c1","display_name":"1re A","student_count":1}]}""")
            "/timetable/me" -> json(emploi)
            "/attendance/today" -> json("""{"date":"${requete.url.parameters["date"]}","classes":[]}""")
            "/attendance/lessons" -> json(COURS)
            "/sync/pull" -> json(TIRAGE)
            else -> refus(HttpStatusCode.NotFound, "NOT_FOUND")
        }
    }

    @Test
    fun `les cours du jour se demandent pour une date et gardent leur appel`() = runTest(repartiteur) {
        val banc = serveur()
        banc.session.demarrer()

        val journee = banc.scolarite.coursDuJour(vendredi).last().valeur!!

        val requete = banc.serveur.requetes.last().url
        assertEquals("/api/v1/attendance/lessons", requete.encodedPath)
        assertEquals("2026-10-16", requete.parameters["date"])
        val (mien, autre) = journee.cours
        assertTrue(mien.mien)
        assertNull(mien.seance)
        assertEquals("Salle 4", mien.salle?.nom)
        assertEquals("Ngoy Henri", autre.enseignant)
        assertEquals("un horaire décalé garde la case de sa feuille", "h-ancien", autre.creneauDeFeuille)
        assertEquals(1, autre.seance?.absents)
    }

    @Test
    fun `un jour jamais ouvert se commence sans reseau`() = runTest(repartiteur) {
        val banc = serveur()
        banc.session.demarrer()
        assertTrue(banc.scolarite.preparerHorsLigne(vendredi))
        coupure = true

        // Trois jours plus tard, un lundi que l'appareil n'a jamais demandé.
        banc.horloge.avancer(3 * 86_400)
        val lundi = vendredi.plusDays(3)
        val journee = banc.scolarite.presencesDuJour(lundi).last()
        assertEquals("1re A", journee.valeur?.classes?.single()?.classe?.nom)
        assertTrue("l'appel se fait", journee.valeur?.classes?.single()?.saisissable == true)
        assertEquals(1, banc.scolarite.inscrits("c1").last().valeur?.size)

        val cours = banc.scolarite.coursDuJour(lundi).last()
        assertEquals(listOf("Français"), cours.valeur?.cours?.map { it.matiere?.nom })
        assertEquals("h0", cours.valeur?.cours?.single()?.creneauDeFeuille)
        assertTrue(cours.valeur?.cours?.single()?.saisissable == true)
    }

    @Test
    fun `les cours prepares la veille se font le jour meme`() = runTest(repartiteur) {
        // La veille, le serveur refuse la saisie d'un jour qui n'est pas venu.
        val banc = BancScolaire(repartiteur) {
            if (coupure) throw IOException("coupure") else json(COURS.replace("\"can_record\":true", "\"can_record\":false"))
        }
        banc.session.demarrer()
        val demain = vendredi.plusDays(1)
        assertFalse(banc.scolarite.coursDuJour(demain).last().valeur!!.cours.first().saisissable)
        coupure = true
        banc.horloge.avancer(86_400)

        val (mien, duCollegue) = banc.scolarite.coursDuJour(demain).last().valeur!!.cours
        assertTrue(mien.saisissable)
        assertFalse("le serveur refuserait l'appel du cours d'un collègue", duCollegue.saisissable)

        // Le surveillant, lui, fait l'appel de tous les cours de l'école.
        banc.session.mettreAJourProfil { it.copy(roles = listOf("SURVEILLANT")) }
        assertTrue(banc.scolarite.coursDuJour(demain).last().valeur!!.cours.all { it.saisissable })
    }

    @Test
    fun `un surveillant prepare aussi son appareil`() = runTest(repartiteur) {
        val droits = setOf("academic.class.read", "attendance.read", "attendance.create", "timetable.read")
        val banc = BancScolaire(repartiteur, droits, listOf("SURVEILLANT")) { requete ->
            if (coupure) throw IOException("coupure")
            when (requete.url.encodedPath.removePrefix("/api/v1")) {
                "/academics/classes" -> json("""{"items":[{"id":"c1","display_name":"1re A","student_count":1}]}""")
                "/timetable/me" -> json("""{"entries":[]}""")
                "/sync/pull" -> json(TIRAGE)
                else -> json("""{"date":"2026-10-16","classes":[],"items":[]}""")
            }
        }
        banc.session.demarrer()
        assertTrue(banc.session.profil!!.saisitHorsLigne)
        assertTrue(banc.scolarite.preparerHorsLigne(vendredi))
        assertTrue("ses notes ne le regardent pas", banc.cheminsMetier().none { "/assessment/" in it })
        coupure = true

        val lendemain = vendredi.plusDays(1)
        banc.horloge.avancer(86_400)
        val classe = banc.scolarite.presencesDuJour(lendemain).last().valeur?.classes?.single()
        assertEquals("1re A", classe?.classe?.nom)
        assertTrue(classe?.saisissable == true)
        assertEquals(1, banc.scolarite.inscrits("c1").last().valeur?.size)
        // Sans cours à lui, « Cours » dit qu'il manque la liste au lieu d'affirmer qu'il n'y a rien.
        assertNull(banc.scolarite.coursDuJour(lendemain.plusDays(5)).last().valeur)
    }

    @Test
    fun `une preparation sans reponse du serveur sera reprise`() = runTest(repartiteur) {
        val banc = serveur()
        banc.session.demarrer()
        coupure = true
        assertFalse(banc.scolarite.preparerHorsLigne(vendredi))
    }

    @Test
    fun `une session fermee en pleine preparation l'arrete sans arreter l'application`() = runTest(repartiteur) {
        lateinit var banc: BancScolaire
        banc = BancScolaire(repartiteur) { requete ->
            // Déconnexion demandée pendant que la liste des classes arrive.
            if (requete.url.encodedPath.endsWith("/academics/classes")) banc.session.sessionRefusee()
            json("{}")
        }
        banc.session.demarrer()
        banc.scolarite.preparerHorsLigne(vendredi)
        assertNull(banc.session.profil)
        assertTrue("rien n'est gardé après elle", banc.documents.lignes.value.isEmpty())
    }

    @Test
    fun `un role qui ne saisit rien ne prepare rien`() = runTest(repartiteur) {
        val banc = BancScolaire(repartiteur, setOf("invoice.read"), listOf("COMPTABLE")) { json("{}") }
        banc.session.demarrer()
        assertFalse(banc.session.profil!!.saisitHorsLigne)
    }

    @Test
    fun `une feuille se relit dans la copie du telephone`() = runTest(repartiteur) {
        val banc = serveur()
        banc.session.demarrer()
        banc.scolarite.preparerHorsLigne(vendredi)
        coupure = true
        val cle = CleAppel("c1", "2026-10-16", CleAppel.COURS, creneauId = "h1")
        val feuille = banc.scolarite.feuillePresence("s1", cle).last().valeur
        assertEquals(3L, feuille?.lignes?.single()?.version)
        assertTrue(feuille?.validee == true)
    }

    private companion object {
        const val EMPLOI = """{"slots":[],"status":"published","published_at":"2026-09-01T08:00:00Z","entries":[
            {"id":"p1","slot_id":"h1","day_of_week":5,"start_time":"08:00","end_time":"09:40","subject":{"id":"m1","name":"Maths"},
             "class":{"id":"c1","display_name":"1re A"},"teacher":{"id":"t1","display_name":"Kalala Grâce"},"room":null},
            {"id":"p0","slot_id":"h0","day_of_week":1,"start_time":"07:30","end_time":"09:10","subject":{"id":"m2","name":"Français"},
             "class":{"id":"c1","display_name":"1re A"},"teacher":{"id":"t1","display_name":"Kalala Grâce"},"room":null}]}"""

        /** Forme de `GET /attendance/lessons` (contrats-modules.md § 4.6). */
        const val COURS = """{"date":"2026-10-16","today":"2026-10-16","items":[
            {"class":{"id":"c1","display_name":"1re A"},"slot":{"id":"h1","label":"1re heure","start_time":"07:30","end_time":"08:20"},
             "subject":{"id":"m1","name":"Mathématiques"},"teacher":{"id":"t1","display_name":"Kalala Grâce"},
             "room":{"id":"r1","name":"Salle 4"},"mine":true,"student_count":4,"can_record":true,"session":null},
            {"class":{"id":"c1","display_name":"1re A"},"slot":{"id":"h2","label":"2e heure","start_time":"08:20","end_time":"09:10"},
             "subject":{"id":"m3","name":"Informatique"},"teacher":{"id":"t2","display_name":"Ngoy Henri"},"room":null,"mine":false,
             "student_count":4,"can_record":true,"session":{"id":"f1","status":"submitted","session_type":"course","half_day":null,
              "slot_id":"h-ancien","slot_label":"2e heure","start_time":"08:10","end_time":"09:00","subject_name":"Informatique",
              "present":3,"absent":1,"justified":0,"late":0,"submitted_at":"2026-10-16T07:31:12Z"}}],
            "classes_without_timetable":[]}"""

        const val TIRAGE = """{"revoked":false,"cursor":"k1","has_more":false,
            "classes":[{"id":"c1","display_name":"1re A","status":"active"}],
            "students":[{"enrollment_id":"i1","class_id":"c1","student":{"id":"s1","matricule":"E1","display_name":"ILUNGA Marie"},"active":true}],
            "evaluations":[],"sessions":[{"id":"s1","class_id":"c1","date":"2026-10-16","session_type":"course","half_day":null,
              "slot_id":"h1","status":"submitted","version":1}],
            "attendance":[{"session_id":"s1","class_id":"c1","date":"2026-10-16","session_type":"course","half_day":null,"slot_id":"h1",
              "enrollment_id":"i1","status":"present","minutes_late":null,"note":null,"version":3}],"marks":[],"deleted":[]}"""
    }
}
