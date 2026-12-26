#if DEBUG
import Foundation
import SaasKit

/// École des tests d'interface : lancée avec l'argument ci-dessous, l'application reçoit ses réponses d'ici,
/// sans réseau ni compte réel. Compilée en Debug seulement : la version publiée n'en contient rien.
struct EcoleDEssai {
    enum Compte: String { case enseignant, parent }

    static let argument = "-ecole-d-essai"

    /// Déjà connecté ; `nil` pour passer par l'écran de connexion.
    let compte: Compte?
    let preferences: Preferences

    /// `nil` quand ce n'est pas un test qui lance l'application.
    init?(arguments: [String]) {
        guard let rang = arguments.firstIndex(of: Self.argument) else { return nil }
        compte = arguments.dropFirst(rang + 1).first.flatMap(Compte.init(rawValue:))
        let suite = "rdc.saasetablissement.essai"
        let defauts = UserDefaults(suiteName: suite) ?? .standard
        // Chaque lancement repart de rien, comme un téléphone neuf.
        defauts.removePersistentDomain(forName: suite)
        preferences = Preferences(defauts)
        preferences.dejaLancee = true
    }

    @MainActor
    func services(surFermeture: @escaping @Sendable (MotifFermeture) async -> Void) throws -> Services {
        let racine = FileManager.default.temporaryDirectory.appendingPathComponent("ecole-d-essai", isDirectory: true)
        try? FileManager.default.removeItem(at: racine)
        return Services(
            configuration: try ConfigurationApi(adresse: "http://localhost", autoriserHttpLocal: true), transport: Serveur(),
            coffre: Coffre(session: compte.map(Self.session)), protecteur: SansProtection(), racine: racine, surFermeture: surFermeture
        )
    }

    private struct Coffre: CoffreSession {
        let session: SessionOuverte?
        func lire() throws -> SessionOuverte? { session }
        func enregistrer(_ session: SessionOuverte) throws {}
        func effacer() throws {}
    }

    private static func session(_ compte: Compte) -> SessionOuverte {
        let ecole = Etablissement(membershipId: uuid(1), tenantId: uuid(2), tenantName: "École Lumière")
        return SessionOuverte(
            jetonAcces: compte.rawValue, jetonRafraichissement: "essai", accesExpireLe: Date().addingTimeInterval(86_400),
            rafraichissementExpireLe: Date().addingTimeInterval(7 * 86_400), userId: uuid(3), email: compte.rawValue + "@exemple.test",
            etablissement: ecole, etablissements: [ecole]
        )
    }

    private static func id(_ rang: Int) -> String { "01900000-0000-7000-8000-" + String(format: "%012d", rang) }
    private static func uuid(_ rang: Int) -> UUID { UUID(uuidString: id(rang)) ?? UUID() }

    /// Répond selon le compte que désigne le jeton ; une route inconnue répond 404, comme un vrai serveur.
    private struct Serveur: TransportHttp {
        func envoyer(_ requete: URLRequest) async throws -> (Data, HTTPURLResponse) {
            guard let url = requete.url else { throw URLError(.badURL) }
            let parties = url.path.replacingOccurrences(of: "/api/v1/", with: "").split(separator: "/")
            let chemin = parties.map { UUID(uuidString: String($0)) == nil ? String($0) : "{id}" }.joined(separator: "/")
            let jeton = requete.value(forHTTPHeaderField: "Authorization")?.replacingOccurrences(of: "Bearer ", with: "") ?? ""
            let corps = requete.httpBody.map { String(decoding: $0, as: UTF8.self) } ?? ""
            let reponse = EcoleDEssai.reponse((requete.httpMethod ?? "") + " " + chemin, Compte(rawValue: jeton), corps)
            guard let http = HTTPURLResponse(
                url: url, statusCode: reponse == nil ? 404 : 200, httpVersion: "HTTP/1.1", headerFields: ["Content-Type": "application/json"]
            ) else { throw URLError(.badServerResponse) }
            return (Data((reponse ?? #"{"code":"NOT_FOUND","message":"m","details":[],"request_id":"essai"}"#).utf8), http)
        }
    }

    // MARK: Réponses

    private static func reponse(_ route: String, _ compte: Compte?, _ corps: String) -> String? {
        switch route {
        case "POST auth/login": return connexion(corps)
        case "POST auth/logout": return "{}"
        case "GET me": return compte.map(profil)
        case "GET notifications/count": return #"{"unread":1}"#
        case "GET notifications": return notifications
        case "GET notifications/preferences": return reglages
        case "GET timetable/me", "GET family/children/{id}/timetable": return semaine
        case "POST sync/push": return acceptees(corps)
        case "GET sync/pull":
            return #"{"cursor":"essai","has_more":false,"revoked":false,"classes":[],"students":[],"evaluations":[],"sessions":[],"attendance":[],"marks":[],"deleted":[]}"#
        default: break
        }
        return compte == .enseignant ? travail(route) : compte == .parent ? famille(route) : nil
    }

    /// Chaque saisie envoyée est acceptée.
    private static func acceptees(_ corps: String) -> String? {
        struct Envoi: Decodable {
            struct Saisie: Decodable { let clientMutationId: UUID }
            let mutations: [Saisie]
        }
        guard let envoi = try? CodageJson.decoder(Envoi.self, depuis: Data(corps.utf8)) else { return nil }
        let resultats = envoi.mutations.map { #"{"client_mutation_id":"\#($0.clientMutationId.texteApi)","status":"applied","version":1}"# }
        return #"{"results":["# + resultats.joined(separator: ",") + "]}"
    }

    private static func connexion(_ corps: String) -> String? {
        let compte: Compte = corps.contains(Compte.parent.rawValue) ? .parent : .enseignant
        return """
        {"selection_required":false,"access_token":"\(compte.rawValue)","refresh_token":"essai","token_type":"Bearer","expires_in":86400,
         "refresh_expires_in":604800,"user_id":"\(id(3))","email":"\(compte.rawValue)@exemple.test",
         "tenant":{"membership_id":"\(id(1))","tenant_id":"\(id(2))","tenant_name":"École Lumière"},
         "memberships":[{"membership_id":"\(id(1))","tenant_id":"\(id(2))","tenant_name":"École Lumière"}]}
        """
    }

    private static func profil(_ compte: Compte) -> String {
        let enseigne = compte == .enseignant
        let droits = enseigne
            ? ["academic.class.read", "student.read", "attendance.read", "attendance.create", "attendance.update", "grade.read", "grade.create",
               "timetable.read", "document.read", "document.upload"]
            : ["student.read", "attendance.read", "grade.read", "reportcard.read", "invoice.read", "payment.read", "document.read", "timetable.read"]
        return """
        {"user":{"id":"\(id(3))","email":"\(compte.rawValue)@exemple.test"},"tenant":{"id":"\(id(2))","name":"École Lumière","base_currency":"USD"},
         "is_owner":false,"roles":[{"kind":"system","code":"\(compte.rawValue.uppercased())","name":"\(enseigne ? "Enseignant" : "Parent")"}],
         "permissions":[\(droits.map { "\"\($0)\"" }.joined(separator: ","))],"modules":null,
         "person":{"id":"\(id(4))","display_name":"\(enseigne ? "Kalala Grâce" : "Kabila Marie")"},
         "profiles":{"teacher_id":\(enseigne ? "\"\(id(5))\"" : "null"),"student_id":null,"guardian_id":\(enseigne ? "null" : "\"\(id(5))\""),"employee_id":null},
         "current_year":{"id":"\(id(6))","name":"2026-2027","status":"active"},"periods":[\(periode)]}
        """
    }

    private static let classe = #"{"id":"\#(id(10))","display_name":"1re Électronique A"}"#
    private static let matiere = #"{"id":"\#(id(20))","name":"Mathématiques"}"#
    private static let periode = #"{"id":"\#(id(30))","name":"Période 1","status":"open","parent_period_id":null}"#
    private static let eleves = ["Kabila Aline", "Mukendi Jean-Baptiste", "Ngoy Ruth"]
    private static var aujourdhui: String { JourCalendaire(date: Date()).iso }

    private static func eleve(_ rang: Int) -> String {
        #"{"id":"\#(id(100 + rang))","matricule":"ELV-2026-0000\#(rang + 1)","display_name":"\#(eleves[rang])"}"#
    }

    /// Les mêmes cours chaque jour : l'accueil n'est jamais vide, quel que soit le jour du test.
    private static var semaine: String {
        let cours = (1...7).flatMap { jour in
            [("07:30", "08:20"), ("10:00", "10:50"), ("14:00", "14:50")].enumerated().map { rang, heures in
                """
                {"id":"\(id(1_000 + 10 * jour + rang))","slot_id":"\(id(70 + rang))","day_of_week":\(jour),"start_time":"\(heures.0)","end_time":"\(heures.1)",
                 "subject":\(matiere),"class":\(classe),"teacher":{"id":"\(id(5))","display_name":"Kalala Grâce"},"room":{"id":"\(id(50))","name":"Salle 4"}}
                """
            }
        }
        return #"{"status":"published","entries":["# + cours.joined(separator: ",") + "]}"
    }

    private static let notifications = """
    {"items":[
      {"id":"\(id(600))","notification_type":"announcement.published","title":"Réunion des parents","body":"Samedi à 9 h, dans la grande salle.",
       "link":null,"data":{},"read_at":null,"created_at":"2026-12-24T08:00:00Z"},
      {"id":"\(id(601))","notification_type":"announcement.published","title":"Congés","body":"Les cours reprennent lundi.",
       "link":null,"data":{},"read_at":"2026-12-23T09:00:00Z","created_at":"2026-12-23T08:00:00Z"}],
     "page":1,"page_size":25,"total":2,"unread":1}
    """

    private static let reglages = """
    {"items":[{"notification_type":"announcement.published","label":"Annonces","description":"Messages de la direction.","category":"school",
      "locked_channels":["in_app"],"in_app":true,"email":false,"push":false}],
     "categories":[{"code":"school","label":"Vie de l’école"}],"channels":{"in_app":true,"email":true,"push":false},"push_platforms":[]}
    """

    // MARK: Enseignant

    private static let evaluation = """
    {"id":"\(id(80))","title":"Interrogation 1","class_subject_id":"\(id(20))","class":\(classe),"subject":\(matiere),"period":\(periode),
     "category":{"id":"\(id(81))","name":"Travail","kind":"continuous"},"evaluation_date":"2026-10-12","max_score":"20.00","status":"open",
     "entered_count":2,"student_count":3,"missing_count":1,"editable":true,"version":1}
    """

    private static func travail(_ route: String) -> String? {
        switch route {
        case "GET attendance/today":
            return """
            {"date":"\(aujourdhui)","classes":[
              {"class":\(classe),"student_count":3,"can_record":true,"session":null,"sessions":[]},
              {"class":{"id":"\(id(11))","display_name":"2e Commerciale"},"student_count":28,"can_record":true,"session":\(quotidienne),"sessions":[\(quotidienne)]}]}
            """
        case "GET attendance/lessons":
            return """
            {"date":"\(aujourdhui)","items":[{"class":\(classe),"slot":{"id":"\(id(70))","label":"1re heure","start_time":"07:30","end_time":"08:20"},
              "subject":\(matiere),"teacher":{"id":"\(id(5))","display_name":"Kalala Grâce"},"room":{"id":"\(id(50))","name":"Salle 4"},
              "mine":true,"student_count":3,"can_record":true,"session":null}],"classes_without_timetable":[]}
            """
        case "POST attendance/sessions":
            let lignes = eleves.indices.map { rang in
                #"{"enrollment_id":"\#(id(200 + rang))","student":\#(eleve(rang)),"status":null,"minutes_late":null,"note":null,"version":null}"#
            }
            return """
            {"id":"\(id(90))","class":\(classe),"date":"\(aujourdhui)","session_type":"daily","status":"open","editable":true,"version":1,
             "records":[\(lignes.joined(separator: ","))]}
            """
        case "GET assessment/courses":
            return #"{"items":[{"class_subject_id":"\#(id(20))","class":\#(classe),"subject":\#(matiere),"coefficient":"4"}],"total":1}"#
        case "GET assessment/evaluations":
            return #"{"items":["# + evaluation + #"],"total":1}"#
        case "GET assessment/evaluations/{id}/marks":
            let notes = zip(eleves.indices, [("\"14.50\"", "\"Bon début\""), ("\"8\"", "null"), ("null", "null")]).map { rang, note in
                #"{"enrollment_id":"\#(id(200 + rang))","student":\#(eleve(rang)),"score":\#(note.0),"is_absent":false,"comment":\#(note.1),"status":"draft","version":1}"#
            }
            return #"{"evaluation":\#(evaluation),"editable":true,"lock_reason":null,"marks":["# + notes.joined(separator: ",") + "]}"
        case "GET academics/classes":
            return #"{"items":[{"id":"\#(id(10))","display_name":"1re Électronique A","student_count":3,"homeroom_teacher":null}]}"#
        case "GET students/photos": return #"{"items":[]}"#
        case "GET documents":
            return """
            {"items":[
              {"id":"\(id(700))","title":"Acte de naissance","category_label":"Dossier scolaire","original_filename":"acte.jpg","size_bytes":812000,
               "access_level":"staff","sensitive":false,"scan":{"state":"clean","message":"Fichier contrôlé, prêt à être téléchargé."},
               "owner":{"type":"student","id":"\(id(100))","label":"\(eleves[0])"},"created_at":"2026-12-24T08:00:00Z","can_download":true,"can_rescan":false},
              {"id":"\(id(701))","title":"Certificat médical","category_label":"Document médical","original_filename":"certificat.jpg","size_bytes":640000,
               "access_level":"restricted","sensitive":true,"scan":{"state":"rejected","message":"Fichier refusé : il est endommagé ou incomplet."},
               "owner":{"type":"student","id":"\(id(101))","label":"\(eleves[1])"},"created_at":"2026-12-23T08:00:00Z","can_download":false,"can_rescan":false}],
             "page":1,"page_size":25,"total":2}
            """
        case "GET documents/settings":
            return """
            {"max_size_bytes":20971520,"storage_available":true,"scanner_available":true,"categories":[
              {"code":"school_record","label":"Dossier scolaire","owner_types":["student"],"sensitive":false},
              {"code":"other","label":"Autre document","owner_types":[],"sensitive":false}]}
            """
        default: return nil
        }
    }

    private static let quotidienne = """
    {"id":"\(id(91))","status":"submitted","session_type":"daily","half_day":null,"slot_id":null,"present":26,"absent":1,"late":1,"submitted_at":null}
    """

    // MARK: Parent

    private static func famille(_ route: String) -> String? {
        let bulletin = """
        {"id":"\(id(300))","number":"BUL-2026-00001","period":{"id":"\(id(31))","name":"1er semestre"},"type":"semester","percentage":"70.50",
         "rank":3,"class_size":28,"decision":null,"published_at":"2026-12-20T10:00:00Z"}
        """
        switch route {
        case "GET family/children":
            return """
            {"items":[{"student":\(eleve(0)),"class":\(classe),"relationship_type":"mother","year":{"id":"\(id(6))","name":"2026-2027"},
              "alerts":{"absences_30d":1,"late_30d":2,"unread_report_cards":1,"overdue_invoices":1},"latest_report_card":\(bulletin),
              "balances":[{"currency":"USD","balance_minor":20000,"overdue_minor":10000}]}]}
            """
        case "GET family/children/{id}/marks":
            return """
            {"periods":[\(periode)],"subjects":[{"subject":\(matiere),"coefficient":"4","teacher":{"id":"\(id(5))","display_name":"Kalala Grâce"},
              "evaluations":[{"id":"\(id(80))","title":"Interrogation 1","category":"Travail","date":"2026-10-12","score":"14.50","max_score":"20.00",
                "is_absent":false,"comment":"Bon début"}]}]}
            """
        case "GET family/children/{id}/report-cards": return #"{"items":["# + bulletin + "]}"
        case "GET family/children/{id}/attendance":
            return """
            {"summary":{"present":40,"absent":1,"justified":1,"late":2,"rate":"95.45"},"records":[
              {"date":"2026-12-10","session_type":"daily","half_day":null,"status":"absent","minutes_late":null,"note":null,"counted":true},
              {"date":"2026-12-03","session_type":"daily","half_day":null,"status":"late","minutes_late":15,"note":null,"counted":true}]}
            """
        case "GET family/children/{id}/finance":
            return """
            {"currency_totals":[{"currency":"USD","invoiced_minor":30000,"paid_minor":10000,"balance_minor":20000,"overdue_minor":10000}],
             "invoices":[{"id":"\(id(400))","number":"FAC-2026-00001","currency":"USD","issue_date":"2026-09-10","due_date":"2027-04-15",
               "next_due_date":"2027-01-15","discount_minor":5000,"total_minor":30000,"paid_minor":10000,"balance_minor":20000,
               "status":"partially_paid","overdue":true,"installments":[
                 {"sequence":1,"label":"1re tranche","due_date":"2026-10-15","amount_minor":10000,"paid_minor":10000,"overdue":false},
                 {"sequence":2,"label":"2e tranche","due_date":"2026-12-15","amount_minor":10000,"paid_minor":0,"overdue":true},
                 {"sequence":3,"label":"3e tranche","due_date":"2027-04-15","amount_minor":10000,"paid_minor":0,"overdue":false}]}],
             "payments":[{"id":"\(id(410))","number":"PAI-2026-00001","paid_at":"2026-10-14T09:00:00Z","amount_minor":10000,"currency":"USD",
               "method":"Espèces","receipt_id":"\(id(411))","receipt_number":"REC-2026-00001"}]}
            """
        case "GET finance/discounts":
            return """
            {"items":[{"id":"\(id(420))","year":{"id":"\(id(6))","name":"2026-2027"},"fee":null,"percentage":"10","amount_minor":null,"currency":null,
              "applied":[{"currency":"USD","amount_minor":5000}],"reason":"Deuxième enfant inscrit","status":"approved",
              "decided_at":"2026-09-12T10:00:00Z","decision_note":null}]}
            """
        case "GET documents":
            return """
            {"items":[{"id":"\(id(500))","title":"Règlement intérieur","original_filename":"reglement.pdf","category_label":"Règlement",
              "can_download":true,"created_at":"2026-09-01T08:00:00Z"}],"total":1}
            """
        default: return nil
        }
    }
}
#endif
