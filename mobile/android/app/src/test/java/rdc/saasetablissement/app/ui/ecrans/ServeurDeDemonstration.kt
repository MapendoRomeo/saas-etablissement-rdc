package rdc.saasetablissement.app.ui.ecrans

import io.ktor.client.engine.mock.MockEngine
import io.ktor.client.engine.mock.MockRequestHandleScope
import io.ktor.client.engine.mock.respond
import io.ktor.client.request.HttpRequestData
import io.ktor.client.request.HttpResponseData
import io.ktor.http.HttpMethod
import io.ktor.http.HttpStatusCode
import io.ktor.http.headersOf
import java.io.IOException
import java.util.Base64
import java.util.concurrent.CopyOnWriteArrayList
import rdc.saasetablissement.app.outils.EcoleDeDocuments
import rdc.saasetablissement.app.outils.sessionOuverte
import rdc.saasetablissement.app.outils.texte

/**
 * Réponses fictives, limitées aux tests, qui suivent les formes de
 * docs/architecture/contrats-modules.md. Une route absente échoue comme une panne réseau.
 */
class ServeurDeDemonstration(
    private val role: String,
    /** Modules souscrits par l'école ; nul, comme un serveur plus ancien : il n'en dit rien. */
    private val modules: List<String>? = null,
    private val tuteur: Boolean = false,
) {
    @Volatile
    var enLigne = true

    /** Réponses propres à un test, servies avant celles-ci. */
    @Volatile
    var supplement: suspend MockRequestHandleScope.(HttpRequestData) -> HttpResponseData? = { null }

    /** Décisions et réglages reçus, « MÉTHODE chemin corps ». */
    val ecritures = CopyOnWriteArrayList<String>()

    /** Lots de saisies reçus par `POST /sync/push`. */
    val lots = CopyOnWriteArrayList<String>()

    /** Adresses lues, paramètres compris. */
    val lectures = CopyOnWriteArrayList<String>()

    /** Le compte a un second facteur : changer son mot de passe demande un code. */
    @Volatile
    var secondFacteur = false

    @Volatile
    private var justificatifTraite = false

    @Volatile
    private var applicationAbsence = true

    @Volatile
    private var courrielAbsence = true

    /** PDF demandés par un lien signé ; le serveur les refuse tous, comme après un droit retiré. */
    val lecturesSignees = CopyOnWriteArrayList<HttpRequestData>()

    /** Lectures faites hors de l'API, à une adresse signée. */
    val lecturesStockage = CopyOnWriteArrayList<HttpRequestData>()

    val moteur = MockEngine { requete ->
        if (!enLigne) throw IOException("hors ligne")
        supplement(requete)?.let { return@MockEngine it }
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
        if (requete.method == HttpMethod.Get) lectures += requete.url.encodedPathAndQuery.removePrefix("/api/v1")
        if (chemin == "/sync/push") {
            lots += requete.texte
            return@MockEngine respond(accepter(requete.texte), HttpStatusCode.OK, headersOf("Content-Type", "application/json"))
        }
        if (chemin == "/auth/change-password" && secondFacteur && requete.headers["X-Step-Up-Token"] == null) {
            return@MockEngine respond(
                """{"code":"STEP_UP_REQUIRED","message":"","details":[],"request_id":"req_1"}""", HttpStatusCode.Unauthorized,
            )
        }
        if (chemin.startsWith("/downloads/")) {
            lecturesSignees += requete
            return@MockEngine respond(
                """{"code":"FORBIDDEN","message":"","details":[],"request_id":"req_1"}""", HttpStatusCode.Forbidden,
            )
        }
        if (requete.method == HttpMethod.Put || chemin.endsWith("/review") || chemin == "/downloads" || chemin == "/auth/change-password") {
            ecritures += "${requete.method.value} $chemin ${requete.texte}"
            if (chemin.endsWith("/review")) justificatifTraite = true
            if ("\"in_app\":false" in requete.texte) applicationAbsence = false
            if ("\"email\":false" in requete.texte) courrielAbsence = false
        }
        val corps = if (chemin == "/notifications" && requete.url.parameters["unread"] == "true") NON_LUES else reponse(chemin)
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
        chemin == "/timetable/overview" -> HORAIRES
        chemin == "/timetable/me" || chemin.endsWith("/timetable") || chemin.startsWith("/timetable/") -> EMPLOI
        chemin == "/attendance/lessons" -> COURS_DU_JOUR
        chemin == "/attendance/sessions" -> """{"id":"s9","status":"submitted"}"""
        chemin.startsWith("/attendance/sessions/") -> FEUILLE_DU_MATIN
        chemin.endsWith("/history") -> ABSENCES
        chemin == "/sync/pull" -> TIRAGE
        chemin == "/students" -> FICHES_ELEVES
        chemin == "/auth/step-up" -> """{"step_up_token":"preuve"}"""
        chemin == "/auth/change-password" -> """{"changed":true,"sessions_revoked":1}"""
        chemin == "/attendance/today" -> JOURNEE
        chemin == "/academics/classes" -> CLASSES
        chemin.endsWith("/students") -> ELEVES
        chemin == "/assessment/evaluations" -> """{"items":[$EVALUATION]}"""
        chemin.endsWith("/marks") && chemin.startsWith("/assessment") -> NOTES
        // Un élève ne reçoit pas les soldes de sa famille.
        chemin == "/family/children" -> if (role == "ELEVE") ENFANTS.replace(Regex(""",\s*"balances":\[[^]]*]"""), "") else ENFANTS
        chemin.endsWith("/marks") -> NOTES_ENFANT
        chemin.endsWith("/report-cards") -> BULLETINS
        chemin.endsWith("/attendance") -> ABSENCES
        chemin.endsWith("/finance") -> FINANCES
        chemin == "/auth/sessions" -> APPAREILS
        chemin == "/payroll/me/payslips" -> FICHES_DE_PAIE
        chemin == "/notifications/preferences" -> preferences(applicationAbsence, courrielAbsence)
        chemin == "/attendance/justifications" -> if (justificatifTraite) """{"items":[],"page":1,"total":0}""" else JUSTIFICATIFS
        chemin.endsWith("/review") -> """{"id":"j1","status":"accepted","justified_records":2,"locked_records":0}"""
        chemin == "/downloads" -> """{"url":"/api/v1/downloads/jeton","expires_at":"2026-10-16T06:46:00Z"}"""
        chemin == "/finance/discounts" -> REMISES
        chemin == "/assessment/courses" -> COURS
        chemin == "/students/photos" -> """{"items":[]}"""
        chemin == "/staff/employees" -> EMPLOYES
        chemin == "/documents" -> DOCUMENTS
        chemin == "/documents/settings" -> EcoleDeDocuments.REGLAGES
        chemin.startsWith("/documents/") -> lienDocument(chemin.split('/')[2])
        else -> null
    }

    private fun moi() = """{"user":{"id":"u1","email":"jean@ecole.cd"},
        "tenant":{"id":"t1","name":"École Lumière","status":"active","base_currency":"USD","timezone":"Africa/Kinshasa"},
        "membership_id":"m1","is_owner":false,"roles":[{"kind":"system","code":"$role","name":"${NOMS[role]}"}],
        "permissions":[${permissions().joinToString(",") { "\"$it\"" }}],
        "person":{"id":"p1","display_name":"Jean Mukendi"},
        "profiles":{"teacher_id":null,"student_id":${if (role == "ELEVE") "\"11111111-1111-1111-1111-111111111111\"" else "null"},"guardian_id":${if (tuteur) "\"g1\"" else "null"},
            "employee_id":${if (role in FAMILLE) "null" else "\"p1\""}},
        "current_year":{"id":"y1","name":"2026-2027","status":"active"},"periods":[]${abonnement()}}"""

    private fun abonnement() = modules?.joinToString(",", prefix = ",\"modules\":[", postfix = "]") { "\"$it\"" }.orEmpty()

    /** Droits des rôles livrés avec le produit (migrations 0012 et suivantes), limités à ce que le téléphone lit. */
    private fun permissions(): List<String> = when (role) {
        in FAMILLE -> listOf("academic.class.read", "attendance.read", "document.read", "grade.read", "student.read", "timetable.read")
        "COMPTABLE" -> listOf("academic.class.read", "document.read", "document.upload", "student.read", "invoice.read")
        else -> listOf(
            "academic.class.read", "attendance.read", "attendance.create", "attendance.update", "grade.read", "grade.create",
            "student.read", "timetable.read",
        ) + if (role == "DIRECTEUR") DROITS_DU_DIRECTEUR else emptyList()
    }

    /** Chaque saisie du lot est acceptée, sous l'identifiant que le téléphone lui a donné. */
    private fun accepter(lot: String): String = Regex(""""client_mutation_id":"([^"]+)"""").findAll(lot)
        .joinToString(",", """{"results":[""", "]}") { """{"client_mutation_id":"${it.groupValues[1]}","status":"applied","version":5}""" }

    private fun lienDocument(id: String) = """{"url":"https://stockage.test/$id?signature=x","expires_in":60,
        "original_filename":"${if (id == "d2") "photo.png" else "fournitures.docx"}",
        "mime_type":"${if (id == "d2") "image/png" else "application/msword"}"}"""

    private companion object {
        val FAMILLE = setOf("PARENT", "ELEVE")

        val DROITS_DU_DIRECTEUR = listOf(
            "attendance.justify", "exam.read", "document.read", "document.upload", "student.update", "employee.read", "contract.read",
        )

        const val EMPLOYES = """{"items":[{"id":"em1","employee_number":"EMP-0001","display_name":"KALALA Grâce"}],"page":1,"page_size":100,"total":1}"""

        /** Un point, en PNG. */
        const val IMAGE =
            "iVBORw0KGgoAAAANSUhEUgAAAAEAAAABCAYAAAAfFcSJAAAADUlEQVR42mNkYPhfDwAChwGA60e6kgAAAABJRU5ErkJggg=="

        const val DOCUMENTS = """{"items":[
            {"id":"d1","title":"Règlement intérieur","category_label":"Administratif","original_filename":"reglement.pdf",
             "mime_type":"application/pdf","can_download":false,"created_at":"2026-09-02T08:00:00Z","access_level":"staff",
             "sensitive":false,"scan":{"state":"rejected","message":"Fichier refusé : il est endommagé ou incomplet."},
             "owner":{"type":"school","id":null,"label":null,"year_id":null}},
            {"id":"d2","title":"Photo de classe","category_label":"Autre","original_filename":"photo.png",
             "mime_type":"image/png","can_download":true,"created_at":"2026-10-09T08:00:00Z","access_level":"family",
             "sensitive":false,"scan":{"state":"clean","message":"Fichier contrôlé, prêt à être téléchargé."},
             "owner":{"type":"class","id":"c1","label":"1re Électronique A","year_id":null}},
            {"id":"d3","title":"Liste des fournitures","category_label":"Administratif","original_filename":"fournitures.docx",
             "mime_type":"application/msword","can_download":true,"created_at":"2026-09-01T08:00:00Z","access_level":"restricted",
             "sensitive":true,"scan":{"state":"clean","message":"Fichier contrôlé, prêt à être téléchargé."},
             "owner":{"type":"employee","id":"em1","label":"KALALA Grâce","year_id":null}}],"page":1,"page_size":25,"total":3}"""

        val NOMS = mapOf(
            "ENSEIGNANT" to "Enseignant", "PARENT" to "Parent / Tuteur", "SURVEILLANT" to "Surveillant",
            "DIRECTEUR" to "Directeur", "ELEVE" to "Élève", "COMPTABLE" to "Comptable",
        )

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

        /** La 3e Latin a fait l'appel du matin sur le site : pas d'appel de la journée, une feuille de demi-journée. */
        const val JOURNEE = """{"date":"2026-10-16","today":"2026-10-16","classes":[
            {"class":{"id":"c1","display_name":"1re Électronique A"},"student_count":28,"can_record":true,"session":null,"sessions":[]},
            {"class":{"id":"c2","display_name":"2e Commerciale et gestion B"},"student_count":41,"can_record":true,
             "session":{"id":"s2","status":"submitted","present":38,"absent":2,"late":1,"submitted_at":"2026-10-16T07:10:00Z"},
             "sessions":[{"id":"s2","status":"submitted","session_type":"daily","present":38,"absent":2,"late":1}]},
            {"class":{"id":"c3","display_name":"3e Latin"},"student_count":6,"can_record":true,"session":null,
             "sessions":[{"id":"s3","status":"submitted","session_type":"half_day","half_day":"morning","present":5,"absent":1,"late":0}]}]}"""

        /** Feuille de `GET /attendance/sessions/s3` : l'appel du matin de la 3e Latin, déjà validé. */
        val FEUILLE_DU_MATIN = """{"id":"s3","class":{"id":"c3","display_name":"3e Latin"},"date":"2026-10-16","session_type":"half_day",
            "half_day":"morning","status":"submitted","editable":true,"records":[${
            NOMS_ELEVES.mapIndexed { i, nom ->
                """{"enrollment_id":"i${i + 1}","student":{"id":"s${i + 1}","matricule":"E$i","display_name":"$nom"},
                    "status":"${if (i == 0) "absent" else "present"}","minutes_late":null,"note":null,"version":2}"""
            }.joinToString(",")
        }]}"""

        /** Deux cours de l'enseignant, puis celui d'un collègue dans la même classe, déjà appelé. */
        const val COURS_DU_JOUR = """{"date":"2026-10-16","today":"2026-10-16","items":[
            {"class":{"id":"c1","display_name":"1re Électronique A"},"slot":{"id":"h-a","label":"1re heure","start_time":"08:00","end_time":"09:40"},
             "subject":{"id":"m-a","name":"Mathématiques"},"teacher":{"id":"t1","display_name":"Kalala Grâce"},
             "room":{"id":"r","name":"Salle 12"},"mine":true,"student_count":6,"can_record":true,"session":null},
            {"class":{"id":"c2","display_name":"2e Commerciale et gestion B"},"slot":{"id":"h-a","label":"1re heure","start_time":"08:00","end_time":"09:40"},
             "subject":{"id":"m-g","name":"Géographie"},"teacher":{"id":"t2","display_name":"Ngoy Henri"},"room":null,"mine":false,
             "student_count":41,"can_record":false,"session":{"id":"s3","status":"submitted","session_type":"course","half_day":null,
              "slot_id":"h-a","present":40,"absent":1,"justified":0,"late":0}},
            {"class":{"id":"c1","display_name":"1re Électronique A"},"slot":{"id":"h-b","label":"2e heure","start_time":"10:00","end_time":"10:50"},
             "subject":{"id":"m-b","name":"Physique"},"teacher":{"id":"t1","display_name":"Kalala Grâce"},"room":null,"mine":true,
             "student_count":6,"can_record":true,"session":null},
            {"class":{"id":"c1","display_name":"1re Électronique A"},"slot":{"id":"h-c","label":"3e heure","start_time":"11:00","end_time":"11:50"},
             "subject":{"id":"m-c","name":"Chimie"},"teacher":{"id":"t2","display_name":"Ngoy Henri"},"room":null,"mine":false,
             "student_count":6,"can_record":false,"session":null}],
            "classes_without_timetable":[{"id":"c3","display_name":"3e Latin"}]}"""

        const val HORAIRES = """{"teachers":[{"id":"t1","display_name":"Kalala Grâce"},{"id":"t2","display_name":"Ngoy Henri"}],
            "rooms":[{"id":"r1","name":"Salle 12"},{"id":"r2","name":"Laboratoire"}]}"""

        /** `GET /sync/pull` : les listes des classes, dont une que l'écran n'a jamais ouverte. */
        val TIRAGE = """{"revoked":false,"cursor":"k1","has_more":false,
            "classes":[{"id":"c1","display_name":"1re Électronique A","status":"active"},{"id":"c3","display_name":"3e Latin","status":"active"}],
            "students":[${NOMS_ELEVES.mapIndexed { i, nom ->
            """{"enrollment_id":"i${i + 1}","class_id":"${if (i < 4) "c1" else "c3"}","active":true,
                "student":{"id":"s${i + 1}","matricule":"E$i","display_name":"$nom"}}"""
        }.joinToString(",")}],"evaluations":[],"sessions":[],"attendance":[],"marks":[],"deleted":[]}"""

        const val FICHES_ELEVES = """{"items":[
            {"id":"s1","display_name":"ILUNGA MUTOMBO Marie","matricule":"ELV-2026-00001","class":{"id":"c1","display_name":"1re Électronique A"}},
            {"id":"s9","display_name":"KABASELE Aline","matricule":"ELV-2026-00009","class":null}],"page":1,"page_size":100,"total":2}"""

        const val NON_LUES = """{"items":[
            {"id":"n1","notification_type":"reportcard.published","title":"Bulletin publié","body":"Le bulletin de Jean est disponible.",
             "link":"/famille","data":{"report_card_id":"b1","student_id":"11111111-1111-1111-1111-111111111111"},
             "read_at":null,"created_at":"2026-10-15T15:20:00Z"}],"page":1,"page_size":50,"total":1,"unread":1}"""

        const val EVALUATION = """{"id":"ev1","title":"Interrogation 2","class_subject_id":"cs1",
            "class":{"id":"c1","display_name":"1re Électronique A"},"subject":{"id":"m1","name":"Mathématiques"},
            "period":{"id":"p1","name":"1re période","status":"open"},"category":{"id":"k1","name":"Travaux journaliers","kind":"continuous"},
            "evaluation_date":"2026-10-12","max_score":"20.00","weight":"1.00","status":"open","entered_count":4,"student_count":6,"version":1}"""

        val NOTES = """{"evaluation":$EVALUATION,"editable":true,"marks":[${
            NOMS_ELEVES.mapIndexed { i, nom ->
                val note = listOf("\"15.50\"", "\"9.00\"", "null", "\"18.00\"", "null", "null")[i]
                """{"enrollment_id":"i${i + 1}","student":{"id":"s${i + 1}","matricule":"E$i","display_name":"$nom"},
                    "mark_id":null,"score":$note,"is_absent":${i == 5},"comment":${if (i == 3) "\"Travail soigné\"" else null},
                    "status":"draft","version":1}"""
            }.joinToString(",")
        }]}"""

        fun cours(id: String, jour: Int, debut: String, fin: String, matiere: String, salle: String?) =
            """{"id":"$id","slot_id":"h-$id","day_of_week":$jour,"start_time":"$debut","end_time":"$fin",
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
             "link":null,"data":{},"read_at":"2026-10-14T10:00:00Z","created_at":"2026-10-14T09:00:00Z"},
            {"id":"n3","notification_type":"invoice.overdue","title":"Facture à consulter","body":"Une échéance est dépassée.",
             "link":"/famille/11111111-1111-1111-1111-111111111111?onglet=paiements","data":{"student_id":"11111111-1111-1111-1111-111111111111"},
             "read_at":"2026-10-13T10:00:00Z","created_at":"2026-10-13T09:00:00Z"}],
            "page":1,"page_size":50,"total":3,"unread":1}"""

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
            {"date":"2026-10-05","session_type":"course","start_time":"07:30","subject_name":"Mathématiques","counted":false,
             "status":"absent","minutes_late":null,"note":null},
            {"date":"2026-10-08","session_type":"daily","status":"late","minutes_late":15,"note":null},
            {"date":"2026-10-12","session_type":"daily","status":"absent_justified","minutes_late":null,"note":null}]}"""

        const val FINANCES = """{"currency_totals":[{"currency":"USD","invoiced_minor":120000,"credited_minor":20000,"paid_minor":40000,"balance_minor":60000,"overdue_minor":20000,"credit_minor":1500},
            {"currency":"CDF","invoiced_minor":215000,"paid_minor":125000,"balance_minor":90000,"overdue_minor":0}],
            "invoices":[{"id":"f1","number":"FAC-2026-00031","issue_date":"2026-09-01","due_date":"2026-10-01","currency":"USD",
             "discount_minor":15000,"total_minor":120000,"credited_minor":20000,"paid_minor":40000,"balance_minor":60000,"status":"partially_paid","overdue":true,
             "next_due_date":"2026-10-10","payment_plan":{"amount_minor":60000,"reason":"Perte d'emploi du père","granted_at":"2026-09-20T09:00:00Z"},
             "installments":[
              {"sequence":1,"label":"Échéance 1","due_date":"2026-10-10","amount_minor":20000,"paid_minor":0,"overdue":true},
              {"sequence":2,"label":"Échéance 2","due_date":"2026-11-10","amount_minor":40000,"paid_minor":0,"overdue":false}]},
             {"id":"f2","number":"FAC-2026-00032","issue_date":"2026-09-01","due_date":"2026-10-01","currency":"CDF",
             "total_minor":125000,"paid_minor":125000,"balance_minor":0,"status":"paid","overdue":false},
             {"id":"f3","number":"FAC-2026-00033","issue_date":"2026-10-01","due_date":"2027-01-10","currency":"CDF",
             "total_minor":90000,"paid_minor":0,"balance_minor":90000,"status":"issued","overdue":false,"next_due_date":"2026-11-10",
             "payment_plan":null,"installments":[
              {"sequence":1,"label":"Premier trimestre","due_date":"2026-11-10","amount_minor":45000,"paid_minor":0,"overdue":false},
              {"sequence":2,"label":"Deuxième trimestre","due_date":"2027-01-10","amount_minor":45000,"paid_minor":0,"overdue":false}]}],
            "payments":[{"id":"p1","number":"PAI-2026-00020","paid_at":"2026-09-15T08:00:00Z","amount_minor":40000,"currency":"USD",
             "method":{"id":"x","name":"Espèces"},"receipt_id":"r1","receipt_number":"REC-2026-00020"}]}"""

        const val FICHES_DE_PAIE = """{"items":[
            {"id":"fp2","number":"FDP-2026-00021","period_label":"Septembre 2026","period_start":"2026-09-01","currency":"CDF",
             "net_minor":1250000,"payment_date":"2026-09-28"},
            {"id":"fp1","number":"FDP-2025-00010","period_label":"Décembre 2025","period_start":"2025-12-01","currency":"USD",
             "net_minor":45050,"payment_date":null}]}"""

        fun preferences(applicationAbsence: Boolean, courrielAbsence: Boolean) = """{"items":[
            {"notification_type":"account.security","label":"Sécurité du compte","description":"Connexion inhabituelle, mot de passe ou double authentification modifiés.",
             "category":"account","locked_channels":["in_app","email"],"in_app":true,"email":true,"push":true},
            {"notification_type":"attendance.absence","label":"Absence d'un élève","description":"Une absence est enregistrée à l'appel.",
             "category":"attendance","locked_channels":[],"in_app":$applicationAbsence,"email":$courrielAbsence,"push":true}],
            "categories":[{"code":"account","label":"Compte et sécurité"},{"code":"attendance","label":"Présences"}],
            "channels":{"in_app":true,"email":true,"push":false}}"""

        const val JUSTIFICATIFS = """{"items":[{"id":"j1","student":{"id":"s1","matricule":"ELV-1","display_name":"ILUNGA MUTOMBO Marie"},
            "class":{"id":"c1","display_name":"1re Électronique A"},"start_date":"2026-10-12","end_date":"2026-10-14",
            "reason":"Certificat médical de trois jours","document_id":"d2","status":"pending",
            "submitted_by":{"user_id":"u9","label":"Kalala Grâce"},"created_at":"2026-10-15T07:12:00Z","unjustified_count":2}],
            "page":1,"page_size":100,"total":1}"""

        const val REMISES = """{"items":[
            {"id":"re0","year":{"id":"y1","name":"2026-2027"},"fee":null,"discount_type":"percentage","percentage":"50",
             "amount_minor":null,"currency":null,"reason":"Bourse demandée","status":"pending","decided_at":null,"decision_note":null},
            {"id":"re1","year":{"id":"y1","name":"2026-2027"},"fee":{"id":"fr1","name":"Minerval"},"discount_type":"percentage",
             "percentage":"25","amount_minor":null,"currency":null,"reason":"Deuxième enfant inscrit","status":"approved",
             "applied":[{"currency":"USD","amount_minor":15000,"invoice_count":1}],
             "decided_at":"2026-09-25T10:12:00Z","decision_note":"Valable toute l'année."},
            {"id":"re2","year":{"id":"y1","name":"2026-2027"},"fee":null,"discount_type":"fixed","percentage":null,
             "amount_minor":5000,"currency":"USD","reason":"Demande tardive","status":"rejected",
             "decided_at":"2026-10-01T10:12:00Z","decision_note":null}],"page":1,"page_size":100,"total":2}"""

        const val COURS = """{"items":[
            {"class_subject_id":"cs1","subject":{"id":"m1","name":"Mathématiques"},"teacher":{"id":"t1","display_name":"Kalala Grâce"}},
            {"class_subject_id":"cs2","subject":{"id":"m2","name":"Physique"},"teacher":null}],"page":1,"page_size":100,"total":2}"""

        const val APPAREILS = """{"sessions":[{"id":"1","current":true,"device":"Navigateur · Android","ip_address":"192.0.2.10",
            "last_activity_at":"2026-10-16T06:30:00Z","tenant":{"membership_id":"m1","tenant_id":"t1","tenant_name":"École Lumière"}},
            {"id":"2","current":false,"device":"Chrome · Windows","ip_address":"192.0.2.11","last_activity_at":"2026-10-15T16:00:00Z",
            "tenant":{"membership_id":"m1","tenant_id":"t1","tenant_name":"École Lumière"}}]}"""
    }
}
