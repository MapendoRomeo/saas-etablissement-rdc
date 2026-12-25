package rdc.saasetablissement.app.ui.ecrans

import io.ktor.client.engine.mock.MockEngine
import io.ktor.client.engine.mock.respond
import io.ktor.client.request.HttpRequestData
import io.ktor.http.HttpStatusCode
import io.ktor.http.headersOf
import java.io.IOException
import java.util.Base64
import java.util.concurrent.CopyOnWriteArrayList
import rdc.saasetablissement.app.outils.sessionOuverte

/**
 * Réponses fictives, limitées aux tests, qui suivent les formes de
 * docs/architecture/contrats-modules.md. Une route absente échoue comme une panne réseau.
 */
class ServeurDeDemonstration(private val role: String) {
    @Volatile
    var enLigne = true

    /** Lectures faites hors de l'API, à une adresse signée. */
    val lecturesStockage = CopyOnWriteArrayList<HttpRequestData>()

    val moteur = MockEngine { requete ->
        if (!enLigne) throw IOException("hors ligne")
        if (requete.url.host == "stockage.test") {
            lecturesStockage += requete
            val image = requete.url.encodedPath == "/d2"
            return@MockEngine respond(
                if (image) Base64.getDecoder().decode(IMAGE) else "contenu".toByteArray(),
                HttpStatusCode.OK,
                headersOf("Content-Type", "application/octet-stream"),
            )
        }
        val chemin = requete.url.encodedPath.removePrefix("/api/v1")
        val corps = reponse(chemin)
        if (corps == null) {
            respond("""{"code":"NOT_FOUND","message":"","details":[],"request_id":"req_$chemin"}""", HttpStatusCode.NotFound)
        } else {
            respond(corps, HttpStatusCode.OK, headersOf("Content-Type", "application/json"))
        }
    }

    private fun reponse(chemin: String): String? = when {
        chemin == "/auth/login" || chemin == "/auth/refresh" -> sessionOuverte("a1", "r1")
        chemin == "/me" -> moi()
        chemin == "/notifications/count" -> """{"unread":2}"""
        chemin == "/notifications" -> NOTIFICATIONS
        chemin == "/timetable/me" || chemin.endsWith("/timetable") || chemin.startsWith("/timetable/classes") -> EMPLOI
        chemin == "/attendance/today" -> JOURNEE
        chemin == "/academics/classes" -> CLASSES
        chemin.endsWith("/students") -> ELEVES
        chemin == "/assessment/evaluations" -> """{"items":[$EVALUATION]}"""
        chemin.endsWith("/marks") && chemin.startsWith("/assessment") -> NOTES
        chemin == "/family/children" -> ENFANTS
        chemin.endsWith("/marks") -> NOTES_ENFANT
        chemin.endsWith("/report-cards") -> BULLETINS
        chemin.endsWith("/attendance") -> ABSENCES
        chemin.endsWith("/finance") -> FINANCES
        chemin == "/auth/sessions" -> APPAREILS
        chemin == "/documents" -> DOCUMENTS
        chemin.startsWith("/documents/") -> lienDocument(chemin.split('/')[2])
        else -> null
    }

    private fun moi() = """{"user":{"id":"u1","email":"jean@ecole.cd"},
        "tenant":{"id":"t1","name":"École Lumière","status":"active","base_currency":"USD","timezone":"Africa/Kinshasa"},
        "membership_id":"m1","is_owner":false,"roles":[{"kind":"system","code":"$role","name":"${NOMS[role]}"}],
        "permissions":["academic.class.read","attendance.read","attendance.create","grade.read","grade.create","student.read"],
        "person":{"id":"p1","display_name":"Jean Mukendi"},
        "profiles":{"teacher_id":null,"student_id":null,"guardian_id":null,"employee_id":null},
        "current_year":{"id":"y1","name":"2026-2027","status":"active"},"periods":[]}"""

    private fun lienDocument(id: String) = """{"url":"https://stockage.test/$id?signature=x","expires_in":60,
        "original_filename":"${if (id == "d2") "photo.png" else "fournitures.docx"}",
        "mime_type":"${if (id == "d2") "image/png" else "application/msword"}"}"""

    private companion object {
        /** Un point, en PNG. */
        const val IMAGE =
            "iVBORw0KGgoAAAANSUhEUgAAAAEAAAABCAYAAAAfFcSJAAAADUlEQVR42mNkYPhfDwAChwGA60e6kgAAAABJRU5ErkJggg=="

        const val DOCUMENTS = """{"items":[
            {"id":"d1","title":"Règlement intérieur","category_label":"Administratif","original_filename":"reglement.pdf",
             "mime_type":"application/pdf","can_download":false,"created_at":"2026-09-02T08:00:00Z"},
            {"id":"d2","title":"Photo de classe","category_label":"Autre","original_filename":"photo.png",
             "mime_type":"image/png","can_download":true,"created_at":"2026-10-09T08:00:00Z"},
            {"id":"d3","title":"Liste des fournitures","category_label":"Administratif","original_filename":"fournitures.docx",
             "mime_type":"application/msword","can_download":true,"created_at":"2026-09-01T08:00:00Z"}]}"""

        val NOMS = mapOf("ENSEIGNANT" to "Enseignant", "PARENT" to "Parent / Tuteur", "SURVEILLANT" to "Surveillant")

        fun eleve(numero: Int, nom: String) =
            """{"enrollment_id":"i$numero","student":{"id":"s$numero","matricule":"ELV-2026-0000$numero","display_name":"$nom"},"gender":"F"}"""

        val NOMS_ELEVES = listOf(
            "ILUNGA MUTOMBO Marie", "KABEYA NGOY Esther", "KABONGO TSHIMANGA Paul", "MUKENDI KABEYA Jean",
            "NGALULA WA NGALULA Marie-Chantal", "TSHILOMBO KALALA Dieudonné",
        )
        val ELEVES = NOMS_ELEVES.mapIndexed { i, nom -> eleve(i + 1, nom) }.joinToString(",", """{"items":[""", "]}")

        const val CLASSES = """{"items":[
            {"id":"c1","display_name":"1re Électronique A","student_count":28,"homeroom_teacher":{"id":"t","display_name":"Kalala Grâce"}},
            {"id":"c2","display_name":"2e Commerciale et gestion B","student_count":41,"homeroom_teacher":null}]}"""

        const val JOURNEE = """{"date":"2026-10-16","today":"2026-10-16","classes":[
            {"class":{"id":"c1","display_name":"1re Électronique A"},"student_count":28,"can_record":true,"session":null},
            {"class":{"id":"c2","display_name":"2e Commerciale et gestion B"},"student_count":41,"can_record":true,
             "session":{"id":"s2","status":"submitted","present":38,"absent":2,"late":1,"submitted_at":"2026-10-16T07:10:00Z"}}]}"""

        const val EVALUATION = """{"id":"ev1","title":"Interrogation 2","class_subject_id":"cs1",
            "class":{"id":"c1","display_name":"1re Électronique A"},"subject":{"id":"m1","name":"Mathématiques"},
            "period":{"id":"p1","name":"1re période","status":"open"},"category":{"id":"k1","name":"Travaux journaliers","kind":"continuous"},
            "evaluation_date":"2026-10-12","max_score":"20.00","weight":"1.00","status":"open","entered_count":4,"student_count":6,"version":1}"""

        val NOTES = """{"evaluation":$EVALUATION,"editable":true,"marks":[${
            NOMS_ELEVES.mapIndexed { i, nom ->
                val note = listOf("\"15.50\"", "\"9.00\"", "null", "\"18.00\"", "null", "null")[i]
                """{"enrollment_id":"i${i + 1}","student":{"id":"s${i + 1}","matricule":"E$i","display_name":"$nom"},
                    "mark_id":null,"score":$note,"is_absent":${i == 5},"comment":null,"status":"draft","version":1}"""
            }.joinToString(",")
        }]}"""

        fun cours(id: String, jour: Int, debut: String, fin: String, matiere: String, salle: String?) =
            """{"id":"$id","slot_id":"x","day_of_week":$jour,"start_time":"$debut","end_time":"$fin",
                "subject":{"id":"m-$id","name":"$matiere"},"class":{"id":"c1","display_name":"1re Électronique A"},
                "teacher":{"id":"t1","display_name":"Kalala Grâce"},"room":${salle?.let { """{"id":"r","name":"$it"}""" }}}"""

        val EMPLOI = """{"slots":[],"status":"published","published_at":"2026-09-01T08:00:00Z","entries":[${
            listOf(
                cours("a", 5, "08:00", "09:40", "Mathématiques", "Salle 12"),
                cours("b", 5, "10:00", "10:50", "Physique", null),
                cours("c", 1, "07:30", "09:10", "Français", "Salle 4"),
            ).joinToString(",")
        }]}"""

        const val NOTIFICATIONS = """{"items":[
            {"id":"n1","notification_type":"reportcard.published","title":"Bulletin publié","body":"Le bulletin de Jean est disponible.",
             "link":"/famille","data":{"report_card_id":"b1","student_id":"11111111-1111-1111-1111-111111111111"},
             "read_at":null,"created_at":"2026-10-15T15:20:00Z"},
            {"id":"n2","notification_type":"announcement.published","title":"Réunion des parents","body":"Samedi 24 octobre à 9 h dans la grande salle.",
             "link":null,"data":{},"read_at":"2026-10-14T10:00:00Z","created_at":"2026-10-14T09:00:00Z"}],
            "page":1,"page_size":50,"total":2,"unread":1}"""

        const val ENFANTS = """{"items":[
            {"student":{"id":"11111111-1111-1111-1111-111111111111","matricule":"ELV-2026-00004","display_name":"Mukendi Kabeya Jean"},
             "class":{"id":"c1","display_name":"1re Électronique A"},"relationship_type":"mother","year":{"id":"y1","name":"2026-2027"},
             "alerts":{"absences_30d":2,"late_30d":1,"unread_report_cards":1,"overdue_invoices":0},
             "latest_report_card":{"id":"b1","type":"periodic","period":{"id":"p1","name":"1re période"},"percentage":"70.45","rank":3,"class_size":28,"published_at":"2026-10-15T15:20:00Z"},
             "balances":[{"currency":"USD","balance_minor":60000,"overdue_minor":20000}]},
            {"student":{"id":"22222222-2222-2222-2222-222222222222","matricule":"ELV-2026-00011","display_name":"Mukendi Ilunga Grâce"},
             "class":{"id":"c3","display_name":"4e Primaire"},"relationship_type":"mother","year":{"id":"y1","name":"2026-2027"},
             "alerts":{"absences_30d":0,"unread_report_cards":0,"overdue_invoices":1}}]}"""

        const val NOTES_ENFANT = """{"periods":[{"id":"p1","name":"1re période","status":"open"},{"id":"p2","name":"2e période","status":"open"}],
            "subjects":[{"subject":{"id":"m1","name":"Mathématiques"},"coefficient":"3.00","teacher":{"id":"t","display_name":"Kalala Grâce"},
             "evaluations":[{"id":"e1","title":"Interrogation 1","category":{"id":"k","name":"Travaux journaliers"},"date":"2026-10-02",
              "score":"14.50","max_score":"20.00","is_absent":false,"comment":"Bon raisonnement"},
              {"id":"e2","title":"Devoir","category":"Travaux journaliers","date":"2026-10-09","score":null,"max_score":"10.00","is_absent":true,"comment":null}]}]}"""

        const val BULLETINS = """{"items":[{"id":"b1","number":"BUL-2026-00012","period":{"id":"p1","name":"1re période"},"type":"periodic",
            "percentage":"70.45","rank":3,"class_size":28,"decision":null,"published_at":"2026-10-15T15:20:00Z","unread":true}]}"""

        const val ABSENCES = """{"summary":{"present":31,"absent":1,"justified":1,"late":1,"rate":"94.1"},"records":[
            {"date":"2026-10-05","session_type":"daily","status":"absent","minutes_late":null,"note":null},
            {"date":"2026-10-08","session_type":"daily","status":"late","minutes_late":15,"note":null},
            {"date":"2026-10-12","session_type":"daily","status":"absent_justified","minutes_late":null,"note":null}]}"""

        const val FINANCES = """{"currency_totals":[{"currency":"USD","invoiced_minor":120000,"credited_minor":20000,"paid_minor":40000,"balance_minor":60000,"overdue_minor":20000},
            {"currency":"CDF","invoiced_minor":125000,"paid_minor":125000,"balance_minor":0,"overdue_minor":0}],
            "invoices":[{"id":"f1","number":"FAC-2026-00031","issue_date":"2026-09-01","due_date":"2026-10-01","currency":"USD",
             "discount_minor":15000,"total_minor":120000,"credited_minor":20000,"paid_minor":40000,"balance_minor":60000,"status":"partially_paid","overdue":true},
             {"id":"f2","number":"FAC-2026-00032","issue_date":"2026-09-01","due_date":"2026-10-01","currency":"CDF",
             "total_minor":125000,"paid_minor":125000,"balance_minor":0,"status":"paid","overdue":false}],
            "payments":[{"id":"p1","number":"PAI-2026-00020","paid_at":"2026-09-15T08:00:00Z","amount_minor":40000,"currency":"USD",
             "method":{"id":"x","name":"Espèces"},"receipt_id":"r1","receipt_number":"REC-2026-00020"}]}"""

        const val APPAREILS = """{"sessions":[{"id":"1","current":true,"device":"Navigateur · Android","ip_address":"192.0.2.10",
            "last_activity_at":"2026-10-16T06:30:00Z","tenant":{"membership_id":"m1","tenant_id":"t1","tenant_name":"École Lumière"}},
            {"id":"2","current":false,"device":"Chrome · Windows","ip_address":"192.0.2.11","last_activity_at":"2026-10-15T16:00:00Z",
            "tenant":{"membership_id":"m1","tenant_id":"t1","tenant_name":"École Lumière"}}]}"""
    }
}
