package rdc.saasetablissement.app.data.synchro

import io.ktor.client.request.HttpRequestData
import io.ktor.http.HttpStatusCode
import java.io.IOException
import java.math.BigDecimal
import kotlin.random.Random
import kotlinx.coroutines.test.StandardTestDispatcher
import kotlinx.coroutines.test.TestScope
import kotlinx.coroutines.test.runTest
import kotlinx.serialization.json.JsonNull
import kotlinx.serialization.json.JsonObject
import kotlinx.serialization.json.jsonArray
import kotlinx.serialization.json.jsonObject
import kotlinx.serialization.json.jsonPrimitive
import org.junit.Assert.assertEquals
import org.junit.Assert.assertFalse
import org.junit.Assert.assertNull
import org.junit.Assert.assertTrue
import org.junit.Test
import rdc.saasetablissement.app.data.reseau.ApiAuthentifiee
import rdc.saasetablissement.app.data.reseau.ErreurApi
import rdc.saasetablissement.app.data.reseau.FournisseurJeton
import rdc.saasetablissement.app.data.reseau.JsonApi
import rdc.saasetablissement.app.domain.modele.CleAppel
import rdc.saasetablissement.app.domain.modele.ContenuSaisie
import rdc.saasetablissement.app.domain.modele.Etablissement
import rdc.saasetablissement.app.domain.modele.ProfilSession
import rdc.saasetablissement.app.domain.modele.StatutPresence
import rdc.saasetablissement.app.domain.modele.StatutSaisie
import rdc.saasetablissement.app.outils.ChiffreurDeTest
import rdc.saasetablissement.app.outils.HorlogeReglable
import rdc.saasetablissement.app.outils.MutationsEnMemoire
import rdc.saasetablissement.app.outils.ServeurSimule
import rdc.saasetablissement.app.outils.json
import rdc.saasetablissement.app.outils.refus
import rdc.saasetablissement.app.outils.texte

class MoteurSynchroTest {
    private val horloge = HorlogeReglable()
    private val dao = MutationsEnMemoire()
    private var numero = 0
    private val profil = ProfilSession("u1", "e@f.cd", Etablissement("t1", "École"))
    private val appel = CleAppel("c1", "2026-10-16")

    private object JetonFixe : FournisseurJeton {
        override suspend fun jetonValide() = "a1"
        override suspend fun renouveler(jetonRefuse: String): String = throw ErreurApi.SessionTerminee()
        override suspend fun sessionRefusee() = Unit
    }

    private fun TestScope.file() =
        FileSaisies(dao, ChiffreurDeTest, horloge, { "id-${++numero}" }, StandardTestDispatcher(testScheduler))

    private fun moteur(file: FileSaisies, serveur: ServeurSimule) =
        MoteurSynchro(file, ApiAuthentifiee(serveur.client, JetonFixe), { profil }, horloge, Random(1))

    private fun note(eleve: String, valeur: String?, version: Long? = null) = ContenuSaisie.Note(
        "ev1", "Interrogation 1", eleve, "Élève $eleve", valeur?.let(::BigDecimal), versionBase = version,
    )

    private fun presence(eleve: String, statut: StatutPresence = StatutPresence.Present) =
        ContenuSaisie.Presence(appel, "1re A", eleve, "Élève $eleve", statut)

    private fun HttpRequestData.mutations(): List<JsonObject> =
        JsonApi.parseToJsonElement(texte).jsonObject.getValue("mutations").jsonArray.map { it.jsonObject }

    private fun JsonObject.valeur(cle: String) = getValue(cle).jsonPrimitive.content

    private fun reponse(requete: HttpRequestData, resultat: (JsonObject) -> String) =
        requete.mutations().joinToString(",", """{"results":[""", "]}") {
            """{"client_mutation_id":"${it.valeur("client_mutation_id")}",${resultat(it)}}"""
        }

    private fun accepte(version: Long = 1) = ServeurSimule { requete ->
        json(reponse(requete) { """"status":"applied","version":$version""" })
    }

    @Test
    fun `le lot suit le contrat de synchronisation`() = runTest {
        val file = file()
        val serveur = accepte()
        file.ajouter(profil, listOf(note("e1", "14.50", version = 3), presence("e2", StatutPresence.Justifie)))

        assertEquals(Bilan.Termine, moteur(file, serveur).synchroniser())

        assertEquals(listOf("/api/v1/sync/push"), serveur.chemins())
        val (premiere, seconde) = serveur.requetes.single().mutations()
        assertEquals("mark.record", premiere.valeur("type"))
        assertEquals("3", premiere.valeur("base_version"))
        assertEquals("2026-10-16T06:41:00Z", premiere.valeur("recorded_at"))
        val charge = premiere.getValue("payload").jsonObject
        assertEquals("14.50", charge.valeur("score"))
        assertTrue(charge.getValue("score").jsonPrimitive.isString)
        assertEquals("false", charge.valeur("is_absent"))
        assertEquals("attendance.record", seconde.valeur("type"))
        val presence = seconde.getValue("payload").jsonObject
        assertEquals("absent_justified", presence.valeur("status"))
        assertEquals("daily", presence.valeur("session_type"))
        assertEquals("2026-10-16", presence.valeur("date"))
    }

    @Test
    fun `l'appel d'un cours part avec son creneau, une correction avec son motif`() = runTest {
        val file = file()
        val serveur = accepte()
        val cours = CleAppel("c1", "2026-10-16", CleAppel.COURS, creneauId = "h2")
        val matin = CleAppel("c1", "2026-10-16", CleAppel.DEMI_JOURNEE, "morning")
        file.ajouter(
            profil,
            listOf(
                presence("e1").copy(appel = cours, moment = "Maths, 08:20"),
                presence("e1", StatutPresence.Absent).copy(appel = matin, moment = "Matin", versionBase = 4, motif = "Erreur de ligne"),
            ),
        )

        moteur(file, serveur).synchroniser()

        // Le même élève, le même jour : deux feuilles, donc deux saisies dans le même lot.
        val (premiere, seconde) = serveur.requetes.single().mutations().map { it.getValue("payload").jsonObject }
        assertEquals("course", premiere.valeur("session_type"))
        assertEquals("h2", premiere.valeur("slot_id"))
        assertFalse("un cours n'a pas de demi-journée", "half_day" in premiere)
        assertFalse("un premier appel n'a pas de motif", "reason" in premiere)
        assertEquals("half_day", seconde.valeur("session_type"))
        assertEquals("morning", seconde.valeur("half_day"))
        assertEquals("Erreur de ligne", seconde.valeur("reason"))
        // Le libellé du moment sert à l'écran : le serveur n'en a que faire.
        assertFalse("moment" in seconde)
        assertTrue(file.lister(profil).all { it.statut == StatutSaisie.Envoyee })
    }

    @Test
    fun `un appel de cours se valide sur la feuille de son creneau`() = runTest {
        val file = file()
        val cours = CleAppel("c1", "2026-10-16", CleAppel.COURS, creneauId = "h2")
        val serveur = ServeurSimule { requete ->
            when (requete.url.encodedPath) {
                "/api/v1/attendance/sessions" -> json("""{"id":"f2","status":"open"}""", HttpStatusCode.Created)
                else -> json("", HttpStatusCode.NoContent)
            }
        }
        file.ajouter(profil, listOf(ContenuSaisie.ValidationAppel(cours, "1re A", "Maths, 08:20")))

        assertEquals(Bilan.Termine, moteur(file, serveur).synchroniser())

        assertEquals(
            """{"class_id":"c1","date":"2026-10-16","session_type":"course","slot_id":"h2"}""",
            serveur.requetes.first().texte,
        )
        assertEquals("/api/v1/attendance/sessions/f2/submit", serveur.chemins().last())
    }

    @Test
    fun `un conflit sur le matin n'arrete pas l'appel du cours suivant`() = runTest {
        val file = file()
        val cours = CleAppel("c1", "2026-10-16", CleAppel.COURS, creneauId = "h2")
        val matin = CleAppel("c1", "2026-10-16", CleAppel.DEMI_JOURNEE, "morning")
        val serveur = ServeurSimule { requete ->
            when (requete.url.encodedPath) {
                "/api/v1/sync/push" -> json(
                    reponse(requete) {
                        val charge = it.getValue("payload").jsonObject
                        if ("half_day" in charge && "reason" !in charge) {
                            """"status":"conflict","server":{"status":"absent","version":2}"""
                        } else {
                            """"status":"applied","version":3"""
                        }
                    },
                )
                "/api/v1/attendance/sessions" -> json("""{"id":"s1","status":"submitted"}""")
                else -> error("appel inattendu")
            }
        }
        file.ajouter(
            profil,
            listOf(
                presence("e1").copy(appel = matin), ContenuSaisie.ValidationAppel(matin, "1re A"),
                presence("e1").copy(appel = cours), ContenuSaisie.ValidationAppel(cours, "1re A"),
            ),
        )
        val moteur = moteur(file, serveur)
        moteur.synchroniser()

        val etats = file.lister(profil).associate { it.contenu.cible to it.statut }
        assertEquals(StatutSaisie.Conflit, etats["${matin.cle}/e1"])
        assertEquals(StatutSaisie.EnAttente, etats["${matin.cle}/validation"])
        assertEquals(StatutSaisie.Envoyee, etats["${cours.cle}/e1"])
        assertEquals(StatutSaisie.Envoyee, etats["${cours.cle}/validation"])

        // Maintenir sa valeur devant celle d'un collègue s'explique.
        file.renvoyer(profil, file.lister(profil).first { it.statut == StatutSaisie.Conflit }, "L'élève était à l'infirmerie")
        moteur.synchroniser()
        val renvoi = serveur.requetes.last { it.url.encodedPath.endsWith("/push") }.mutations().single()
        assertEquals("L'élève était à l'infirmerie", renvoi.getValue("payload").jsonObject.valeur("reason"))
        assertEquals("2", renvoi.valeur("base_version"))
        assertTrue(file.lister(profil).all { it.statut == StatutSaisie.Envoyee })
    }

    @Test
    fun `le commentaire d'une note part avec elle, et son retrait aussi`() = runTest {
        val file = file()
        val serveur = accepte()
        file.ajouter(profil, listOf(note("e1", "12").copy(commentaire = "Bon début"), note("e2", "13")))

        moteur(file, serveur).synchroniser()

        val (premiere, seconde) = serveur.requetes.single().mutations().map { it.getValue("payload").jsonObject }
        assertEquals("Bon début", premiere.valeur("comment"))
        assertEquals("omis, le serveur garderait l'ancien", JsonNull, seconde["comment"])
    }

    @Test
    fun `une note effacee est transmise comme nulle, pas omise`() = runTest {
        val file = file()
        val serveur = accepte()
        file.ajouter(profil, listOf(note("e1", null)))

        moteur(file, serveur).synchroniser()

        assertEquals(JsonNull, serveur.requetes.single().mutations().single().getValue("payload").jsonObject["score"])
    }

    @Test
    fun `chaque saisie recoit son propre verdict`() = runTest {
        val file = file()
        val serveur = ServeurSimule { requete ->
            json(
                reponse(requete) {
                    when (it.getValue("payload").jsonObject.valeur("enrollment_id")) {
                        "e1" -> """"status":"applied","version":4"""
                        "e2" -> """"status":"duplicate","version":7"""
                        "e3" -> """"status":"conflict","code":"VERSION_CONFLICT",
                            "server":{"score":"15.00","is_absent":false,"version":9,
                                "updated_at":"2026-10-16T06:35:00Z","entered_by":{"label":"M. Kalala"}}"""
                        else -> """"status":"rejected","code":"GRADE_PERIOD_LOCKED""""
                    }
                },
            )
        }
        file.ajouter(profil, listOf("e1", "e2", "e3", "e4").map { note(it, "12") })

        assertEquals(Bilan.Termine, moteur(file, serveur).synchroniser())

        val saisies = file.lister(profil)
        assertEquals(
            listOf(StatutSaisie.Envoyee, StatutSaisie.Envoyee, StatutSaisie.Conflit, StatutSaisie.Refusee),
            saisies.map { it.statut },
        )
        assertEquals(4L, saisies[0].versionServeur)
        val serveurConflit = saisies[2].serveur
        assertEquals(BigDecimal("15.00"), serveurConflit?.note)
        assertEquals(9L, serveurConflit?.version)
        assertEquals("M. Kalala", serveurConflit?.auteur)
        assertEquals("GRADE_PERIOD_LOCKED", saisies[3].erreur)
    }

    @Test
    fun `apres une coupure, la saisie repart avec le meme identifiant`() = runTest {
        val file = file()
        var coupure = true
        val serveur = ServeurSimule { requete ->
            if (coupure) throw IOException("coupure")
            json(reponse(requete) { """"status":"duplicate","version":1""" })
        }
        val moteur = moteur(file, serveur)
        file.ajouter(profil, listOf(note("e1", "12")))

        assertEquals(Bilan.AReprendre, moteur.synchroniser())
        val attente = file.lister(profil).single()
        assertEquals(StatutSaisie.EnAttente, attente.statut)
        assertEquals(1, attente.tentatives)
        assertTrue(moteur.etat.value.erreur is ErreurApi.Injoignable)

        // Trop tôt : le délai de reprise n'est pas écoulé.
        coupure = false
        assertEquals(Bilan.AReprendre, moteur.synchroniser())
        assertEquals(1, serveur.requetes.size)

        horloge.avancer(30)
        assertEquals(Bilan.Termine, moteur.synchroniser())
        val identifiants = serveur.requetes.map { it.mutations().single().valeur("client_mutation_id") }
        assertEquals(1, identifiants.distinct().size)
        assertEquals(StatutSaisie.Envoyee, file.lister(profil).single().statut)
        assertNull(moteur.etat.value.erreur)
    }

    @Test
    fun `une demande explicite ignore le delai de reprise`() = runTest {
        val file = file()
        var coupure = true
        val serveur = ServeurSimule { requete ->
            if (coupure) throw IOException("coupure")
            json(reponse(requete) { """"status":"applied","version":1""" })
        }
        val moteur = moteur(file, serveur)
        file.ajouter(profil, listOf(note("e1", "12")))
        moteur.synchroniser()
        coupure = false

        assertEquals(Bilan.Termine, moteur.synchroniser(tout = true))
    }

    @Test
    fun `un envoi coupe par l'arret de l'application est repris`() = runTest {
        val file = file()
        file.ajouter(profil, listOf(note("e1", "12")))
        val saisie = file.lister(profil).single()
        file.enregistrer(profil, listOf(saisie.copy(statut = StatutSaisie.EnCours, tentatives = 1)))

        assertEquals(Bilan.Termine, moteur(file, accepte()).synchroniser())

        assertEquals(StatutSaisie.Envoyee, file.lister(profil).single().statut)
    }

    @Test
    fun `deux saisies de la meme note partent dans l'ordre et s'enchainent`() = runTest {
        val file = file()
        val versions = mutableListOf<String>()
        val serveur = ServeurSimule { requete ->
            versions += requete.mutations().single().getValue("base_version").toString()
            json(reponse(requete) { """"status":"applied","version":${versions.size + 4}""" })
        }
        file.ajouter(profil, listOf(note("e1", "12", version = 4)))
        // La première a déjà été tentée : le serveur l'a peut-être reçue, on ne la remplace pas.
        val premiere = file.lister(profil).single()
        file.enregistrer(profil, listOf(premiere.copy(tentatives = 1)))
        file.ajouter(profil, listOf(note("e1", "13", version = 4)))

        assertEquals(Bilan.Termine, moteur(file, serveur).synchroniser())

        assertEquals(listOf("4", "5"), versions)
        assertEquals(listOf(5L, 6L), file.lister(profil).map { it.versionServeur })
    }

    @Test
    fun `une saisie jamais envoyee est simplement remplacee`() = runTest {
        val file = file()
        file.ajouter(profil, listOf(note("e1", "12")))
        file.ajouter(profil, listOf(note("e1", "13")))

        val saisie = file.lister(profil).single()

        assertEquals(BigDecimal("13"), (saisie.contenu as ContenuSaisie.Note).note)
    }

    @Test
    fun `l'appel n'est valide qu'une fois toutes ses lignes acceptees`() = runTest {
        val file = file()
        val serveur = ServeurSimule { requete ->
            when (requete.url.encodedPath) {
                "/api/v1/sync/push" -> json(reponse(requete) { """"status":"applied","version":1""" })
                "/api/v1/attendance/sessions" -> json("""{"id":"s1","status":"open"}""", HttpStatusCode.Created)
                else -> json("", HttpStatusCode.NoContent)
            }
        }
        file.ajouter(
            profil,
            listOf(presence("e1"), presence("e2"), ContenuSaisie.ValidationAppel(appel, "1re A")),
        )

        assertEquals(Bilan.Termine, moteur(file, serveur).synchroniser())

        assertEquals(
            listOf("/api/v1/sync/push", "/api/v1/attendance/sessions", "/api/v1/attendance/sessions/s1/submit"),
            serveur.chemins(),
        )
        assertTrue(file.lister(profil).all { it.statut == StatutSaisie.Envoyee })
    }

    @Test
    fun `un conflit retient la validation de l'appel jusqu'a sa resolution`() = runTest {
        val file = file()
        var conflit = true
        val serveur = ServeurSimule { requete ->
            when (requete.url.encodedPath) {
                "/api/v1/sync/push" -> json(
                    reponse(requete) {
                        if (conflit) {
                            """"status":"conflict","server":{"status":"absent","version":2}"""
                        } else {
                            """"status":"applied","version":3"""
                        }
                    },
                )
                "/api/v1/attendance/sessions" -> json("""{"id":"s1","status":"submitted"}""")
                else -> error("appel inattendu")
            }
        }
        val moteur = moteur(file, serveur)
        file.ajouter(profil, listOf(presence("e1"), ContenuSaisie.ValidationAppel(appel, "1re A")))

        // Rien à reprendre automatiquement : la suite dépend de l'utilisateur.
        assertEquals(Bilan.Termine, moteur.synchroniser())
        val enConflit = file.lister(profil).first()
        assertEquals(StatutPresence.Absent, enConflit.serveur?.statut)

        conflit = false
        file.renvoyer(profil, enConflit)
        assertEquals(Bilan.Termine, moteur.synchroniser())

        val renvoi = serveur.requetes.filter { it.url.encodedPath == "/api/v1/sync/push" }.last().mutations().single()
        assertEquals("2", renvoi.valeur("base_version"))
        assertFalse(renvoi.valeur("client_mutation_id") == enConflit.id)
        assertTrue(file.lister(profil).all { it.statut == StatutSaisie.Envoyee })
    }

    @Test
    fun `garder la valeur du serveur la lui confirme pour le journal`() = runTest {
        val file = file()
        var conflit = true
        val serveur = ServeurSimule { requete ->
            json(
                reponse(requete) {
                    if (conflit) {
                        """"status":"conflict","server":{"status":"late","minutes_late":10,"note":"Bus","version":2}"""
                    } else {
                        """"status":"duplicate","version":2"""
                    }
                },
            )
        }
        file.ajouter(profil, listOf(presence("e1")))
        val moteur = moteur(file, serveur)
        moteur.synchroniser()
        val enConflit = file.lister(profil).single()

        conflit = false
        file.accepterServeur(profil, enConflit)
        val decision = file.lister(profil).single()
        val contenu = decision.contenu as ContenuSaisie.Presence
        assertEquals(StatutPresence.Retard, contenu.statut)
        assertEquals(10, contenu.minutesRetard)
        assertEquals("Bus", contenu.note)
        assertFalse(decision.id == enConflit.id)

        moteur.synchroniser()
        assertEquals("2", serveur.requetes.last().mutations().single().valeur("base_version"))
        assertEquals(StatutSaisie.Envoyee, file.lister(profil).single().statut)
    }

    @Test
    fun `garder une note vide du serveur la lui confirme aussi`() = runTest {
        val file = file()
        var conflit = true
        val serveur = ServeurSimule { requete ->
            json(
                reponse(requete) {
                    if (conflit) {
                        """"status":"conflict","server":{"score":null,"is_absent":false,"version":4}"""
                    } else {
                        """"status":"duplicate","version":4"""
                    }
                },
            )
        }
        file.ajouter(profil, listOf(note("e1", "12")))
        val moteur = moteur(file, serveur)
        moteur.synchroniser()

        conflit = false
        file.accepterServeur(profil, file.lister(profil).single())
        moteur.synchroniser()

        val decision = serveur.requetes.last().mutations().single()
        assertEquals("4", decision.valeur("base_version"))
        assertEquals(JsonNull, decision.getValue("payload").jsonObject["score"])
        assertEquals(StatutSaisie.Envoyee, file.lister(profil).single().statut)
    }

    @Test
    fun `retirer une saisie refusee n'envoie rien`() = runTest {
        val file = file()
        val serveur = ServeurSimule { requete ->
            json(reponse(requete) { """"status":"rejected","code":"GRADE_PERIOD_LOCKED"""" })
        }
        file.ajouter(profil, listOf(note("e1", "12")))
        moteur(file, serveur).synchroniser()

        file.accepterServeur(profil, file.lister(profil).single())

        assertTrue(file.lister(profil).isEmpty())
    }

    @Test
    fun `un refus global marque les saisies sans boucler`() = runTest {
        val file = file()
        val serveur = ServeurSimule { refus(HttpStatusCode.Forbidden, "FORBIDDEN") }
        file.ajouter(profil, listOf(note("e1", "12"), note("e2", "13")))

        assertEquals(Bilan.Termine, moteur(file, serveur).synchroniser(tout = true))

        assertEquals(1, serveur.requetes.size)
        assertTrue(file.lister(profil).all { it.statut == StatutSaisie.Refusee && it.erreur == "FORBIDDEN" })
    }

    @Test
    fun `une session fermee laisse les saisies en attente`() = runTest {
        val file = file()
        val serveur = ServeurSimule { refus(HttpStatusCode.Unauthorized, "SESSION_INVALID") }
        file.ajouter(profil, listOf(note("e1", "12")))

        assertEquals(Bilan.SessionFermee, moteur(file, serveur).synchroniser())

        assertEquals(StatutSaisie.EnAttente, file.lister(profil).single().statut)
    }

    @Test
    fun `une reponse incomplete ne fait pas perdre de saisie`() = runTest {
        val file = file()
        val serveur = ServeurSimule { json("""{"results":[]}""") }
        file.ajouter(profil, listOf(note("e1", "12")))

        assertEquals(Bilan.AReprendre, moteur(file, serveur).synchroniser(tout = true))

        assertEquals(1, serveur.requetes.size)
        assertEquals(StatutSaisie.EnAttente, file.lister(profil).single().statut)
    }

    @Test
    fun `un grand appel part par lots de cent`() = runTest {
        val file = file()
        val serveur = accepte()
        file.ajouter(profil, List(230) { note("e$it", "10") })

        moteur(file, serveur).synchroniser()

        assertEquals(listOf(100, 100, 30), serveur.requetes.map { it.mutations().size })
    }

    @Test
    fun `les saisies d'un autre compte ne partent jamais`() = runTest {
        val file = file()
        val serveur = accepte()
        file.ajouter(profil.copy(utilisateurId = "u2"), listOf(note("e1", "12")))
        file.ajouter(profil.copy(etablissement = Etablissement("t2", "Autre")), listOf(note("e1", "12")))

        assertEquals(Bilan.Termine, moteur(file, serveur).synchroniser())

        assertTrue(serveur.requetes.isEmpty())
    }

    @Test
    fun `rien n'est stocke en clair`() = runTest {
        file().ajouter(profil, listOf(note("e1", "12")))

        val ligne = dao.lignes.value.single()

        assertFalse(String(ligne.charge).contains("Interrogation"))
        assertEquals("mark.record", ligne.type)
    }

    @Test
    fun `les delais de reprise croissent, plafonnent et varient`() {
        val delais = (1..12).map { MoteurSynchro.delaiAvantReprise(it, Random(it)) }
        assertTrue(delais[0] in 12_000..18_000)
        assertTrue(delais[3] in 96_000..144_000)
        assertTrue(delais.all { it <= 4_320_000 })
        assertTrue(delais.last() >= 2_880_000)
    }
}
