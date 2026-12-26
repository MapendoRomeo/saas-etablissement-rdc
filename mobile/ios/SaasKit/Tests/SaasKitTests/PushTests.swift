import XCTest
#if canImport(FoundationNetworking)
import FoundationNetworking
#endif
@testable import SaasKit

/// Notifications sur l'écran du téléphone (US-22-07) : message reçu, inscription, retrait, liens, refus.
final class PushTests: XCTestCase {
    private let a = "01900000-0000-7000-8000-0000000000aa"
    private let b = "01900000-0000-7000-8000-0000000000bb"

    private func client(_ serveur: ServeurSimule) async throws -> ClientAuthentifie {
        let sessions = GestionnaireSession(client: Exemple.client(serveur), coffre: CoffreMemoire())
        try await sessions.ouvrir(Exemple.session(accesExpireLe: Date().addingTimeInterval(900)))
        return ClientAuthentifie(client: Exemple.client(serveur), jetons: sessions)
    }

    private func notifications(_ serveur: ServeurSimule) async throws -> ServiceNotifications {
        let client = try await client(serveur)
        let cache = CacheLecture(stockage: StockageMemoire())
        return ServiceNotifications(client: client, lecteur: LecteurApi(client: client, cache: cache))
    }

    // MARK: Message reçu

    /// Forme envoyée par `module-notification/src/push/apple.rs`.
    private func charge(_ suite: String) throws -> [AnyHashable: Any] {
        let json = #"{"aps":{"alert":{"title":"Nouveau bulletin"},"sound":"default","thread-id":"grades"}"# + suite + "}"
        return try XCTUnwrap(JSONSerialization.jsonObject(with: Data(json.utf8)) as? [String: Any])
    }

    func testUnMessageNeDonneQueLaNotificationAOuvrir() throws {
        let id = try XCTUnwrap(UUID(uuidString: a))
        XCTAssertEqual(MessagePush.notification(try charge(#","notification_id":"\#(a)","link":"/famille/\#(b)""#)), id)
        XCTAssertEqual(MessagePush.notification(try charge(#","notification_id":"\#(a)""#)), id, "Toutes n'ont pas de lien.")
    }

    func testUnMessageQuiNEstPasLeNotreEstIgnore() throws {
        XCTAssertNil(MessagePush.notification([:]))
        for suite in ["", #","notification_id":"pas-un-identifiant""#, #","notification_id":12"#, #","notification_id":null"#] {
            XCTAssertNil(MessagePush.notification(try charge(suite)), suite)
        }
    }

    // MARK: Inscription et retrait

    private func inscrit(_ id: String) -> ServeurSimule.Reponse {
        .json(#"{"id":"\#(id)","platform":"ios","device_name":"iPhone","registered_at":"2026-12-25T10:00:00Z"}"#)
    }

    func testLAppareilSInscritAvecSonJetonEtSonEnvironnement() async throws {
        let reponse = inscrit(a)
        let serveur = ServeurSimule { _, _ in reponse }
        let jeton = Data([0x00, 0x0F, 0xA0, 0xFF])
        for (environnement, attendu) in [(EnvironnementPush.essai, "sandbox"), (.production, "production")] {
            let service = EnregistrementApi(client: try await client(serveur), modele: "iPhone", environnement: environnement)
            let id = try await service.enregistrer(jetonAppareil: jeton)
            XCTAssertEqual(id, UUID(uuidString: a))
            let requete = try XCTUnwrap(serveur.requetes.last)
            XCTAssertEqual(requete.httpMethod, "POST")
            XCTAssertEqual(requete.url?.absoluteString, "https://api.test/api/v1/notifications/devices", "Jamais le jeton dans l'adresse.")
            XCTAssertEqual(requete.value(forHTTPHeaderField: "Authorization"), "Bearer acces-1")
            XCTAssertEqual(requete.corpsJson as? [String: String], [
                "platform": "ios", "token": "000fa0ff", "device_name": "iPhone", "environment": attendu,
            ])
        }
    }

    func testLEnvironnementSuitLeDroitDeLaConstruction() {
        XCTAssertEqual(EnvironnementPush(droit: "development"), .essai)
        XCTAssertEqual(EnvironnementPush(droit: "production"), .production)
        XCTAssertEqual(EnvironnementPush(droit: nil), .production)
    }

    func testLAppareilSeRetireParSonIdentifiant() async throws {
        let serveur = ServeurSimule { _, _ in .init(statut: 204) }
        let service = EnregistrementApi(client: try await client(serveur), modele: "iPhone", environnement: .production)
        try await service.retirer(try XCTUnwrap(UUID(uuidString: b)))
        XCTAssertEqual(serveur.requetes.map(\.httpMethod), ["DELETE"])
        XCTAssertEqual(serveur.requetes.first?.url?.path, "/api/v1/notifications/devices/\(b)")
        XCTAssertNil(serveur.requetes.first?.httpBody)
    }

    /// Un jeton refusé, un appareil déjà parti : l'erreur se comprend sans jamais citer le jeton.
    func testUnRefusNeMontreJamaisLeJeton() async throws {
        let serveur = ServeurSimule { _, _ in .erreur(422, "VALIDATION_ERROR") }
        let service = EnregistrementApi(client: try await client(serveur), modele: "iPhone", environnement: .production)
        do {
            _ = try await service.enregistrer(jetonAppareil: Data([0xAB, 0xCD]))
            XCTFail("Le serveur a refusé.")
        } catch {
            XCTAssertFalse("\(error)".contains("abcd"))
            XCTAssertFalse(MessagesErreur.texte(error).contains("abcd"))
        }
    }

    // MARK: Ouverture

    private func notification(_ type: String, lien: String?, donnees: String = "{}") throws -> NotificationRecue {
        try CodageJson.decoder(NotificationRecue.self, depuis: Data(json(type, lien: lien, donnees: donnees).utf8))
    }

    private func json(_ type: String, lien: String?, donnees: String = "{}") -> String {
        """
        {"id":"\(a)","notification_type":"\(type)","type_label":"T","category":"school","title":"T","body":"C",
         "link":\(lien.map { "\"\($0)\"" } ?? "null"),"data":\(donnees),"read_at":null,"created_at":"2026-12-25T08:00:00Z"}
        """
    }

    func testLaNotificationToucheeSeRelitPuisSeCompte() async throws {
        let corps = json("reportcard.published", lien: "/famille/\(b)")
        let serveur = ServeurSimule { _, _ in .json(corps) }
        let service = try await notifications(serveur)
        let id = try XCTUnwrap(UUID(uuidString: a))
        let lue = try await service.notification(id)
        XCTAssertEqual(lue.link, "/famille/\(b)")
        try await service.marquerLue(id, depuisPush: true)
        try await service.marquerLue(id)
        XCTAssertEqual(serveur.requetes.map { "\($0.httpMethod ?? "") \($0.url?.absoluteString ?? "")" }, [
            "GET https://api.test/api/v1/notifications/\(a)",
            "POST https://api.test/api/v1/notifications/\(a)/read?source=push",
            "POST https://api.test/api/v1/notifications/\(a)/read",
        ])
    }

    /// Réponse réelle du serveur (`boite.rs`, `absente`).
    func testUneAutreEcoleEstNommeeParLeServeur() async throws {
        let serveur = ServeurSimule { _, _ in
            .json(#"""
            {"code":"NOTIFICATION_OTHER_SCHOOL","message":"texte du serveur","details":[],"request_id":"req_1","trace_id":"t",
             "data":{"tenant_id":"01900000-0000-7000-8000-0000000000b2","tenant_name":"Institut Saint-Joseph"}}
            """#, statut: 409)
        }
        do {
            _ = try await notifications(serveur).notification(UUID())
            XCTFail("Elle appartient à une autre école.")
        } catch {
            let refus = try XCTUnwrap(ErreurApi.depuis(error).refus)
            XCTAssertEqual(refus.code, .notificationDAilleurs)
            XCTAssertEqual(refus.donnees["tenant_id"]?.identifiant, Exemple.saintJoseph.tenantId)
            XCTAssertEqual(refus.donnees["tenant_name"]?.texte, "Institut Saint-Joseph")
            XCTAssertEqual(MessagesErreur.texte(error), "Cette notification vient d’un autre de vos établissements.")
        }
    }

    /// D'autres refus portent des listes ou des objets : le code doit rester lisible.
    func testUnRefusGardeSonCodeQuelleQueSoitLaFormeDeSesDonnees() async throws {
        for donnees in [#"{"class":{"id":"x"},"n":2}"#, "[1,2]", "null", #""texte""#] {
            let serveur = ServeurSimule { _, _ in .json(#"{"code":"VERSION_CONFLICT","message":"m","data":\#(donnees)}"#, statut: 409) }
            let service = try await notifications(serveur)
            do {
                _ = try await service.notification(UUID())
                XCTFail("Refus attendu.")
            } catch {
                XCTAssertEqual(ErreurApi.depuis(error).code, "VERSION_CONFLICT", donnees)
            }
        }
    }

    func testUneNotificationOuvreCeQueLeCompteALeDroitDeLire() throws {
        let enfant = try XCTUnwrap(UUID(uuidString: b))
        let parent = try ContratsTests.profil(roles: ["PARENT"], tuteur: true)
        let absence = try notification("attendance.absence", lien: "/famille/\(b)?onglet=absences")
        guard case .famille(let destination, let espace) = NavigationParRole.ouverture(absence, parent) else {
            return XCTFail("Le parent lit les absences de son enfant.")
        }
        XCTAssertEqual(destination.rubrique, .presences)
        XCTAssertEqual(destination.enfant, enfant)
        XCTAssertEqual(espace, .parent)

        // Un enseignant qui est aussi parent change d'espace ; un élève lit son propre dossier.
        let enseignantParent = try ContratsTests.profil(roles: ["ENSEIGNANT", "PARENT"], enseignant: true, tuteur: true)
        XCTAssertEqual(NavigationParRole.ouverture(absence, enseignantParent), .famille(destination, .parent))
        let eleve = try ContratsTests.profil(roles: ["ELEVE"], eleve: true)
        XCTAssertEqual(NavigationParRole.ouverture(absence, eleve), .famille(destination, .eleve))

        let inscription = try notification("enrollment.created", lien: "/famille/\(b)")
        guard case .famille(let dossier, _) = NavigationParRole.ouverture(inscription, parent) else {
            return XCTFail("L'inscription ouvre le dossier de l'enfant.")
        }
        XCTAssertEqual(dossier.rubrique, .dossier)
        XCTAssertEqual(dossier.enfant, enfant)
    }

    private func enfants(_ liste: [(id: String, classe: String?)]) throws -> [Enfant] {
        let items = liste.map { enfant in
            let classe = enfant.classe.map { #"{"id":"\#($0)","display_name":"1re A"}"# } ?? "null"
            return #"{"student":{"id":"\#(enfant.id)","matricule":null,"display_name":"Aline"},"class":\#(classe)}"#
        }
        return try CodageJson.decoder([Enfant].self, depuis: Data("[\(items.joined(separator: ","))]".utf8))
    }

    /// Le serveur n'écrit qu'une fois au parent de deux élèves : la classe dit lequel, sinon il choisit.
    func testUneNotificationSansNomNeMontreJamaisLeMauvaisEnfant() throws {
        let (premiere, seconde) = ("01900000-0000-7000-8000-0000000000c1", "01900000-0000-7000-8000-0000000000c2")
        func visee(_ type: String, _ donnees: String, lien: String = "/famille") throws -> DestinationNotification {
            try XCTUnwrap(DestinationNotification(try notification(type, lien: lien, donnees: donnees)))
        }
        let fratrie = try enfants([(a, premiere), (b, seconde)])
        let notes = try visee("evaluation.published", #"{"evaluation_id":"\#(a)","class_id":"\#(seconde)","period_id":"\#(a)"}"#)
        XCTAssertEqual(notes.enfant(parmi: fratrie), UUID(uuidString: b), "Celui de cette classe, pas celui qui est affiché.")
        let horaires = try visee("timetable.published", #"{"class_id":"\#(premiere)","timetable_id":"\#(b)","revision":2}"#)
        XCTAssertEqual(horaires.enfant(parmi: fratrie), UUID(uuidString: a))

        let correction = try visee("mark.corrected", #"{"evaluation_id":"\#(a)","mark_id":"\#(b)"}"#)
        XCTAssertNil(correction.enfant(parmi: fratrie), "Rien ne dit lequel.")
        XCTAssertNil(notes.enfant(parmi: try enfants([(a, seconde), (b, seconde)])), "Ils sont dans la même classe.")
        XCTAssertNil(notes.enfant(parmi: try enfants([(a, premiere), (b, nil)])), "Il a changé de classe depuis.")
        XCTAssertNil(notes.enfant(parmi: []))
        XCTAssertEqual(correction.enfant(parmi: try enfants([(a, nil)])), UUID(uuidString: a), "Il n'y en a qu'un.")

        let bulletin = try visee("reportcard.published", #"{"report_card_id":"\#(a)","student_id":"\#(b)"}"#)
        XCTAssertEqual(bulletin.enfant(parmi: fratrie), UUID(uuidString: b))
    }

    func testUnEnseignantOuvreSaSemaineTantQuIlEnseigne() throws {
        let publie = try notification("timetable.published", lien: "/scolarite/emploi-du-temps", donnees: #"{"class_id":"\#(a)"}"#)
        let droits = ["timetable.read"]
        let enseignant = try ContratsTests.profil(roles: ["ENSEIGNANT"], permissions: droits, enseignant: true)
        XCTAssertEqual(NavigationParRole.ouverture(publie, enseignant), .ecran(.maSemaine))
        for (cas, profil) in [
            ("n'enseigne plus", try ContratsTests.profil(roles: ["PERSONNEL"], permissions: droits)),
            ("droit retiré", try ContratsTests.profil(roles: ["ENSEIGNANT"], enseignant: true)),
            ("module non souscrit", try ContratsTests.profil(
                roles: ["ENSEIGNANT"], permissions: droits, modules: ["school"], enseignant: true
            )),
        ] {
            XCTAssertEqual(NavigationParRole.ouverture(publie, profil), .refusee, cas)
        }
    }

    func testUnDroitPerduEstDitAuLieuDOuvrir() throws {
        let employe = try ContratsTests.profil(roles: ["ENSEIGNANT"], enseignant: true, employe: true)
        let ancienParent = try ContratsTests.profil(roles: ["ENSEIGNANT"], enseignant: true)
        let sansFamille = try ContratsTests.profil(roles: ["PARENT"], modules: ["school"], tuteur: true)
        let facture = try notification("invoice.issued", lien: "/famille/\(b)?onglet=paiements")
        XCTAssertEqual(NavigationParRole.ouverture(facture, ancienParent), .refusee, "Le lien avec l'enfant est rompu.")
        XCTAssertEqual(NavigationParRole.ouverture(facture, sansFamille), .refusee, "Rubrique hors de l'abonnement.")

        let fiche = try notification("payroll.payslip_available", lien: "/compte/fiches-de-paie")
        XCTAssertEqual(NavigationParRole.ouverture(fiche, employe), .ecran(.fichesDePaie))
        XCTAssertEqual(NavigationParRole.ouverture(fiche, ancienParent), .refusee, "Il ne fait plus partie du personnel.")
        let justificatif = try notification(
            "attendance.justification_submitted", lien: "/scolarite/presences?onglet=justificatifs&status=pending"
        )
        XCTAssertEqual(NavigationParRole.ouverture(justificatif, employe), .refusee, "Il ne traite plus les justificatifs.")
    }

    /// Le serveur prévient aussi l'élève d'un paiement reçu pour lui (`encaissement.rs`). Il n'a rien perdu :
    /// lui dire « n'a plus accès » l'enverrait se plaindre à l'école.
    func testUnElevePrevenuDUnPaiementLitLeMessage() throws {
        let paiement = try notification("payment.recorded", lien: "/famille", donnees: #"{"student_id":"\#(b)","payment_id":"\#(a)"}"#)
        let eleve = try ContratsTests.profil(roles: ["ELEVE"], eleve: true)
        XCTAssertEqual(NavigationParRole.ouverture(paiement, eleve), .message)
        for roles in [["PARENT"], ["PARENT", "ELEVE"]] {
            let parent = try ContratsTests.profil(roles: roles, tuteur: true, eleve: roles.count == 2)
            guard case .famille(let destination, .parent) = NavigationParRole.ouverture(paiement, parent) else {
                return XCTFail("Un parent lit ses paiements.")
            }
            XCTAssertEqual(destination.rubrique, .finances)
            XCTAssertEqual(destination.enfant, UUID(uuidString: b))
        }
    }

    /// Le document partagé avec une famille (`analyse.rs`) ne nomme pas l'élève : son dossier s'ouvre s'il est seul.
    func testUnDocumentPartageOuvreLesDocumentsDeLEnfant() throws {
        let partage = try notification("document.available", lien: "/documents", donnees: #"{"document_id":"\#(a)"}"#)
        for (profil, espace) in [
            (try ContratsTests.profil(roles: ["PARENT"], tuteur: true), Espace.parent),
            (try ContratsTests.profil(roles: ["ELEVE"], eleve: true), .eleve),
        ] {
            guard case .famille(let destination, let ouvert) = NavigationParRole.ouverture(partage, profil) else {
                return XCTFail("« Documents » existe sur le téléphone : \(espace)")
            }
            XCTAssertEqual(destination.rubrique, .documents)
            XCTAssertEqual(ouvert, espace)
            XCTAssertEqual(destination.enfant(parmi: try enfants([(b, nil)])), UUID(uuidString: b))
            XCTAssertNil(destination.enfant(parmi: try enfants([(a, nil), (b, nil)])), "Rien ne dit lequel.")
        }
        // Refusé à l'analyse : qui l'a déposé en lit la raison dans ses documents, s'il y a encore accès.
        let refuse = try notification("document.rejected", lien: "/documents", donnees: #"{"document_id":"\#(a)"}"#)
        let depose = try ContratsTests.profil(roles: ["COMPTABLE"], permissions: ["document.read", "document.upload"])
        XCTAssertEqual(NavigationParRole.ouverture(refuse, depose), .ecran(.documents))
        XCTAssertEqual(NavigationParRole.ouverture(refuse, try ContratsTests.profil(roles: ["PERSONNEL"])), .refusee)
    }

    /// La direction rappelle des notes manquantes, une évaluation ou plusieurs (`manquantes.rs`).
    func testLeRappelDesNotesManquantesOuvreLesNotesACompleter() throws {
        let droits = ["grade.read", "grade.create"]
        let enseignant = try ContratsTests.profil(roles: ["ENSEIGNANT"], permissions: droits, enseignant: true)
        let ancien = try ContratsTests.profil(roles: ["PERSONNEL"])
        for lien in ["/enseignement/evaluations/\(b)", "/enseignement/notes-manquantes"] {
            let rappel = try notification("evaluation.marks_missing", lien: lien, donnees: #"{"evaluation_ids":["\#(b)"]}"#)
            XCTAssertEqual(NavigationParRole.ouverture(rappel, enseignant), .ecran(.notesACompleter), lien)
            XCTAssertEqual(NavigationParRole.ouverture(rappel, ancien), .refusee, "Il ne saisit plus de notes.")
        }
    }

    /// La direction rappelle aussi une évaluation déjà publiée : dire « il ne manque plus rien » serait faux.
    func testLesNotesRappeleesComptentUneEvaluationPubliee() async throws {
        func evaluation(_ rang: Int, _ etat: String, _ date: String, manquantes: Int) -> String {
            """
            {"id":"01900000-0000-7000-8000-00000000000\(rang)","title":"Évaluation \(rang)","class_subject_id":"\(b)",
             "class":{"id":"\(a)","display_name":"1re A"},"subject":{"id":"\(b)","name":"Mathématiques"},
             "period":{"id":"\(b)","name":"Période 1","status":"open"},"category":null,"evaluation_date":"\(date)","max_score":"20.00",
             "status":"\(etat)","entered_count":3,"student_count":28,"missing_count":\(manquantes),"editable":false,"version":1}
            """
        }
        let items = [
            evaluation(1, "published", "2026-10-12", manquantes: 2), evaluation(2, "open", "2026-10-13", manquantes: 1),
            evaluation(3, "open", "2026-10-12", manquantes: 0), evaluation(4, "draft", "2026-10-12", manquantes: 28),
            evaluation(5, "open", "2026-10-14", manquantes: 28),
        ].joined(separator: ",")
        let serveur = ServeurSimule { _, _ in .json("{\"items\":[\(items)],\"page\":1,\"page_size\":100,\"total\":5}") }
        let client = try await client(serveur)
        let cache = CacheLecture(stockage: StockageMemoire())
        let notes = ServiceNotes(
            lecteur: LecteurApi(client: client, cache: cache), copie: CopieHorsLigne(client: client, stockage: StockageMemoire())
        )
        let rappelees = try await notes.rappelees(le: JourCalendaire("2026-10-13")!).charger().valeur
        XCTAssertEqual(rappelees.map(\.title), ["Évaluation 1", "Évaluation 2"], "Ni complète, ni brouillon, ni à venir.")
    }

    func testCeQuiNAPasDEcranSeLitDansLaListe() throws {
        let personnel = try ContratsTests.profil(roles: ["PERSONNEL"])
        for (type, lien) in [
            ("announcement.published", "/famille"), ("announcement.published", nil), ("expense.submitted", "/finances/depenses"),
            ("account.roles_changed", "/espace"), ("assignment.changed", "/scolarite/classes/\(b)"),
        ] {
            XCTAssertEqual(NavigationParRole.ouverture(try notification(type, lien: lien), personnel), .message, type)
        }
        let securite = try notification("account.security", lien: "/compte/sessions")
        XCTAssertEqual(NavigationParRole.ouverture(securite, personnel), .ecran(.appareils), "Chacun ferme ses propres sessions.")
    }
}
