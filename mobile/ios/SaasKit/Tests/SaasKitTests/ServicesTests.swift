import XCTest
#if canImport(FoundationNetworking)
import FoundationNetworking
#endif
@testable import SaasKit

/// Requête exacte, réponse réelle du serveur et erreurs des écrans ajoutés à l'iPhone.
final class ServicesTests: XCTestCase {
    private var racine: URL!
    private let a = "01900000-0000-7000-8000-0000000000aa"
    private let b = "01900000-0000-7000-8000-0000000000bb"

    override func setUpWithError() throws {
        racine = FileManager.default.temporaryDirectory.appendingPathComponent("saaskit-" + UUID().uuidString)
    }

    override func tearDownWithError() throws {
        try? FileManager.default.removeItem(at: racine)
    }

    private func acces(_ serveur: ServeurSimule) async throws -> (client: ClientAuthentifie, lecteur: LecteurApi) {
        let sessions = GestionnaireSession(client: Exemple.client(serveur), coffre: CoffreMemoire())
        try await sessions.ouvrir(Exemple.session(accesExpireLe: Date().addingTimeInterval(900)))
        let client = ClientAuthentifie(client: Exemple.client(serveur), jetons: sessions)
        return (client, LecteurApi(client: client, cache: CacheLecture(stockage: EspaceLocal(racine: racine).cache)))
    }

    private func parametres(_ requete: URLRequest?) -> [String: String] {
        guard let url = requete?.url, let composants = URLComponents(url: url, resolvingAgainstBaseURL: false) else { return [:] }
        return Dictionary(uniqueKeysWithValues: (composants.queryItems ?? []).map { ($0.name, $0.value ?? "") })
    }

    private func message<T>(_ operation: () async throws -> T) async -> String? {
        do {
            _ = try await operation()
            return nil
        } catch {
            return MessagesErreur.texte(error)
        }
    }

    // MARK: Cours

    private func cours(_ rangs: ClosedRange<Int>, total: Int?) -> String {
        let items = rangs.map { rang in
            """
            {"class_subject_id":"01900000-0000-7000-8000-\(String(format: "%012d", rang))",
             "class":{"id":"\(a)","display_name":"1re A"},"subject":{"id":"\(b)","name":"Cours \(rang)"},"coefficient":"1"}
            """
        }
        let suite = total.map { ",\"page\":1,\"page_size\":100,\"total\":\($0)" } ?? ""
        return "{\"items\":[" + items.joined(separator: ",") + "]" + suite + "}"
    }

    private func notes(_ serveur: ServeurSimule) async throws -> ServiceNotes {
        let (client, lecteur) = try await acces(serveur)
        return ServiceNotes(lecteur: lecteur, copie: CopieHorsLigne(client: client, stockage: StockageMemoire()))
    }

    func testLesCoursAuDelaDuCentiemeSontTousLus() async throws {
        // Un cours ajouté pendant la lecture décale la seconde page : le centième y revient.
        let (premiere, seconde) = (cours(1...100, total: 102), cours(100...103, total: 103))
        let serveur = ServeurSimule { requete, _ in
            .json(requete.url?.query?.contains("page=2") == true ? seconde : premiere)
        }
        let notes = try await notes(serveur)
        let lus = try await notes.cours().charger()
        XCTAssertFalse(lus.provientDuCache)
        XCTAssertEqual(lus.valeur.map(\.subject.name), (1...103).map { "Cours \($0)" })
        XCTAssertEqual(serveur.requetes.map { $0.url?.path }, Array(repeating: "/api/v1/assessment/courses", count: 2))
        XCTAssertEqual(serveur.requetes.map { parametres($0)["page"] }, ["1", "2"])
        XCTAssertEqual(Set(serveur.requetes.map { parametres($0)["page_size"] }), ["100"])

        // Sans réseau, la liste relue est entière elle aussi.
        serveur.repondre { _, _ in throw URLError(.notConnectedToInternet) }
        let horsLigne = try await notes.cours().charger()
        XCTAssertTrue(horsLigne.provientDuCache)
        XCTAssertEqual(horsLigne.valeur.count, 103)
    }

    func testUneListeDeCoursCoupeeNEstJamaisMontree() async throws {
        let premiere = cours(1...100, total: 101)
        let serveur = ServeurSimule { requete, _ in
            guard requete.url?.query?.contains("page=2") == true else { return .json(premiere) }
            throw URLError(.notConnectedToInternet)
        }
        let notes = try await notes(serveur)
        do {
            _ = try await notes.cours().charger()
            XCTFail("Cent cours sur cent un passeraient pour la liste entière.")
        } catch {
            XCTAssertTrue(ErreurApi.depuis(error).estReseau)
        }
        let copie = await notes.cours().enCache()
        XCTAssertNil(copie)
    }

    func testUnServeurQuiRendTousLesCoursDUnCoupResteLu() async throws {
        let corps = cours(1...130, total: nil)
        let serveur = ServeurSimule { _, _ in .json(corps) }
        let lus = try await notes(serveur).cours().charger()
        XCTAssertEqual(lus.valeur.count, 130)
        XCTAssertEqual(serveur.requetes.count, 1)
    }

    // MARK: Évaluations

    private func evaluations(_ rangs: ClosedRange<Int>, total: Int) -> String {
        let items = rangs.map { rang in
            """
            {"id":"01900000-0000-7000-8000-\(String(format: "%012d", rang))","title":"Évaluation \(rang)","class_subject_id":"\(b)",
             "class":{"id":"\(a)","display_name":"1re A"},"subject":{"id":"\(b)","name":"Mathématiques"},
             "period":{"id":"\(b)","name":"Période 1","status":"open"},"category":null,"evaluation_date":"2026-10-12","max_score":"20.00",
             "status":"open","entered_count":3,"student_count":28,"missing_count":25,"editable":true,"version":1}
            """
        }
        return "{\"items\":[" + items.joined(separator: ",") + "],\"page\":1,\"page_size\":100,\"total\":\(total)}"
    }

    /// Au-delà de cent, les plus anciennes disparaissaient sans un mot.
    func testLesEvaluationsAuDelaDeLaCentiemeSontToutesLues() async throws {
        let (premiere, seconde) = (evaluations(1...100, total: 130), evaluations(101...130, total: 130))
        let serveur = ServeurSimule { requete, _ in .json(requete.url?.query?.contains("page=2") == true ? seconde : premiere) }
        let notes = try await notes(serveur)
        let duCours = try await notes.evaluations(cours: try XCTUnwrap(UUID(uuidString: b))).charger().valeur
        XCTAssertEqual(duCours.count, 130)
        XCTAssertEqual(serveur.requetes.map { $0.url?.path }, Array(repeating: "/api/v1/assessment/evaluations", count: 2))
        XCTAssertEqual(serveur.requetes.map(parametres), ["1", "2"].map { ["class_subject_id": b, "page": $0, "page_size": "100"] })

        let aCompleter = try await notes.aCompleter().charger().valeur
        XCTAssertEqual(aCompleter.count, 130)
        XCTAssertEqual(serveur.requetes.suffix(2).map(parametres), ["1", "2"].map { ["status": "open", "page": $0, "page_size": "100"] })

        serveur.repondre { _, _ in throw URLError(.notConnectedToInternet) }
        let horsLigne = try await notes.aCompleter().charger()
        XCTAssertTrue(horsLigne.provientDuCache)
        XCTAssertEqual(horsLigne.valeur.count, 130, "Sans réseau, la liste relue est entière elle aussi.")
    }

    // MARK: Fiches de paie

    private var fiches: String {
        """
        {"items":[
          {"id":"\(a)","number":"PAI-2027-00001","period_label":"Janvier 2027","period_start":"2027-01-01","period_end":"2027-01-31",
           "currency":"CDF","gross_minor":900000,"net_minor":850000,"payment_status":"pending","payment_date":null,"correction":false,
           "generated_at":"2027-01-30T10:00:00.123456Z"},
          {"id":"\(b)","number":"PAI-2026-00009","period_label":"Décembre 2026","period_start":"2026-12-01","period_end":"2026-12-31",
           "currency":"USD","gross_minor":45000,"net_minor":41250,"payment_status":"paid","payment_date":"2026-12-28","correction":false,
           "generated_at":"2026-12-28T10:00:00Z"}]}
        """
    }

    func testLesFichesDePaieDisentLeNetEtOuEnEstLeVersement() async throws {
        let corps = fiches
        let serveur = ServeurSimule { _, _ in .json(corps) }
        let (client, lecteur) = try await acces(serveur)
        let recues = try await ServiceCompte(client: client, lecteur: lecteur).fichesDePaie().charger().valeur
        XCTAssertEqual(serveur.requetes.map { $0.url?.path }, ["/api/v1/payroll/me/payslips"])
        XCTAssertEqual(serveur.requetes.first?.httpMethod, "GET")
        XCTAssertEqual(recues.map(\.net.texte), ["850\u{00A0}000\u{00A0}CDF", "412,50\u{00A0}USD"])
        XCTAssertEqual(recues.map(\.etat), ["En attente de versement", "Versée le 28/12/2026"])
        XCTAssertEqual(FicheDePaie.parAnnee(recues).map(\.annee), [2027, 2026])
        XCTAssertEqual(FicheDePaie.parAnnee(recues).first?.fiches.map(\.periodLabel), ["Janvier 2027"])
    }

    func testUneFicheAnnuleeOuDUnServeurPlusAncienSeLit() throws {
        func fiche(_ suite: String) throws -> FicheDePaie {
            try CodageJson.decoder(FicheDePaie.self, depuis: Data("""
            {"id":"\(a)","number":"PAI-2026-00001","period_label":"Octobre 2026","period_start":"2026-10-01",
             "currency":"USD","net_minor":41250,\(suite)}
            """.utf8))
        }
        XCTAssertEqual(try fiche(#""payment_status":"cancelled","payment_date":"2026-10-30""#).etat, "Annulée")
        XCTAssertEqual(try fiche(#""payment_status":"cancelled","payment_date":null"#).etat, "Annulée")
        XCTAssertEqual(try fiche(#""payment_date":"2026-10-30""#).etat, "Versée le 30/10/2026")
        XCTAssertEqual(try fiche(#""payment_status":"etat_futur","payment_date":null"#).etat, "En attente de versement")
    }

    func testUnSalaireNEstJamaisGardeSurLAppareil() async throws {
        let corps = fiches
        let serveur = ServeurSimule { _, _ in .json(corps, entetes: ["ETag": "\"v1\""]) }
        let (client, lecteur) = try await acces(serveur)
        let ressource = ServiceCompte(client: client, lecteur: lecteur).fichesDePaie()
        _ = try await ressource.charger()
        let copie = await ressource.enCache()
        XCTAssertNil(copie)
        XCTAssertFalse(FileManager.default.fileExists(atPath: racine.path), "Aucun fichier ne doit être écrit.")

        serveur.repondre { _, _ in throw URLError(.notConnectedToInternet) }
        await assertEchec(try await ressource.charger(), .horsLigne)
    }

    // MARK: Justificatifs d'absence

    private var justificatifs: String {
        """
        {"items":[
          {"id":"\(a)","enrollment_id":"\(b)","student":{"id":"\(b)","matricule":"ELV-2026-00001","display_name":"Kabila Aline"},
           "class":{"id":"\(a)","display_name":"1re A"},"start_date":"2026-10-12","end_date":"2026-10-14","reason":"Rendez-vous médical",
           "document_id":"\(b)","status":"pending","submitted_by":{"user_id":"\(a)","label":"Grâce Kalala"},
           "created_at":"2026-10-15T08:00:00Z","reviewed_by":null,"reviewed_at":null,"review_note":null,"unjustified_count":2},
          {"id":"\(b)","enrollment_id":"\(a)","student":{"id":"\(a)","matricule":"ELV-2026-00002","display_name":"Ilunga Marie"},
           "class":{"id":"\(a)","display_name":"1re A"},"start_date":"2026-10-16","end_date":"2026-10-16","reason":"Deuil",
           "document_id":null,"status":"pending","submitted_by":null,"created_at":"2026-10-15T09:00:00Z","reviewed_by":null,
           "reviewed_at":null,"review_note":null,"unjustified_count":0}],
         "page":1,"page_size":100,"total":2}
        """
    }

    private func presences(_ serveur: ServeurSimule) async throws -> ServicePresences {
        let (client, lecteur) = try await acces(serveur)
        let cache = CacheLecture(stockage: EspaceLocal(racine: racine).cache)
        return ServicePresences(
            client: client, lecteur: lecteur, cache: cache,
            copie: CopieHorsLigne(client: client, stockage: EspaceLocal(racine: racine).copie)
        )
    }

    func testLesJustificatifsEnAttenteSeLisentSansEtreGardes() async throws {
        let corps = justificatifs
        let serveur = ServeurSimule { _, _ in .json(corps) }
        let ressource = try await presences(serveur).justificatifsATraiter()
        let page = try await ressource.charger().valeur
        XCTAssertEqual(serveur.requetes.first?.url?.path, "/api/v1/attendance/justifications")
        XCTAssertEqual(parametres(serveur.requetes.first), ["status": "pending", "page_size": "100"])
        XCTAssertEqual(page.items.map(\.dates), ["12/10/2026 au 14/10/2026", "16/10/2026"])
        XCTAssertEqual(page.items[0].reason, "Rendez-vous médical")
        XCTAssertEqual(page.items[0].submittedBy?.texte, "Grâce Kalala")
        XCTAssertEqual(page.items[0].documentId, UUID(uuidString: b))
        XCTAssertNil(page.items[1].documentId)
        XCTAssertEqual(page.items[0].effetAttendu, "2 jours d’absence seront justifiés.")
        XCTAssertFalse(page.items[1].effetAttendu.contains("relevée"), "Une feuille verrouillée a pu relever une absence.")
        XCTAssertFalse(page.aUneSuite)
        let copie = await ressource.enCache()
        XCTAssertNil(copie, "Un motif peut toucher à la santé : il ne reste pas sur l'appareil.")
    }

    func testUneDecisionEnvoieLeStatutEtLaNoteAttendus() async throws {
        let serveur = ServeurSimule { _, _ in .json(#"{"status":"accepted","justified_records":2,"locked_records":1}"#) }
        let service = try await presences(serveur)
        let demande = try XCTUnwrap(UUID(uuidString: a))

        let effet = try await service.traiter(demande, .accepter, note: "  ")
        XCTAssertEqual(serveur.requetes[0].httpMethod, "POST")
        XCTAssertEqual(serveur.requetes[0].url?.path, "/api/v1/attendance/justifications/\(a)/review")
        XCTAssertEqual(serveur.requetes[0].corpsJson as? [String: String], ["status": "accepted"])
        XCTAssertEqual(effet.resume(.accepter), "2 jours d’absence justifiés. 1 feuille verrouillée n’a pas changé.")

        _ = try await service.traiter(demande, .refuser, note: " Certificat illisible \n")
        XCTAssertEqual(
            serveur.requetes[1].corpsJson as? [String: String], ["status": "rejected", "note": "Certificat illisible"]
        )
    }

    func testLeResumeDUneDecisionDitCeQuiAChange() {
        XCTAssertEqual(EffetDecision(justifiedRecords: 0, lockedRecords: 0).resume(.accepter), "Justificatif accepté.")
        XCTAssertEqual(EffetDecision(justifiedRecords: 1, lockedRecords: 0).resume(.accepter), "1 jour d’absence justifié.")
        XCTAssertEqual(EffetDecision(justifiedRecords: 0, lockedRecords: 0).resume(.refuser), "Justificatif refusé.")
    }

    func testUnJustificatifDejaTraiteLeDit() async throws {
        let service = try await presences(ServeurSimule { _, _ in .erreur(409, "JUSTIFICATION_ALREADY_REVIEWED") })
        let texte = await message { try await service.traiter(UUID(), .accepter, note: "") }
        // La décision est parfois la sienne : la réponse du premier essai a pu se perdre.
        XCTAssertEqual(texte, "Une décision est déjà enregistrée pour ce justificatif.")
    }

    // MARK: Recherche d'un élève

    func testLaRechercheDUnEleveEnvoieLeTexteSaisi() async throws {
        let corps = """
        {"items":[
          {"id":"\(a)","last_name":"Kabeya","middle_name":null,"first_name":"Aimé","matricule":"ELV-2026-00001","display_name":"Kabeya Aimé",
           "gender":"M","birth_date":"2010-02-03","status":"active","class":{"id":"\(b)","display_name":"1re A"},"enrollment_id":"\(b)","category":null},
          {"id":"\(b)","last_name":"Kabeya","middle_name":null,"first_name":"Zoé","matricule":"ELV-2025-00044","display_name":"Kabeya Zoé",
           "gender":"F","birth_date":null,"status":"inactive","class":null,"enrollment_id":null,"category":null}],
         "page":1,"page_size":50,"total":120}
        """
        let serveur = ServeurSimule { _, _ in .json(corps) }
        let service = ServiceScolarite(lecteur: try await acces(serveur).lecteur)
        let page = try await service.eleves(recherche: "  Kabeya Aimé ").charger().valeur
        XCTAssertEqual(serveur.requetes[0].url?.path, "/api/v1/students")
        XCTAssertEqual(parametres(serveur.requetes[0]), ["q": "Kabeya Aimé", "page_size": "50"])
        XCTAssertEqual(page.items.map(\.detail), ["1re A · ELV-2026-00001", "Sans classe · ELV-2025-00044"])
        XCTAssertTrue(page.aUneSuite)

        _ = try await service.eleves(recherche: " ").charger()
        XCTAssertEqual(parametres(serveur.requetes[1]), ["page_size": "50"])
    }

    func testUneRechercheRefuseeLeDit() async throws {
        let service = ServiceScolarite(lecteur: try await acces(ServeurSimule { _, _ in .erreur(403, "FORBIDDEN") }).lecteur)
        let texte = await message { try await service.eleves(recherche: "a").charger() }
        XCTAssertEqual(texte, "Votre rôle ne permet pas cette action. Contactez la direction de l’établissement.")
    }

    // MARK: Assiduité d'un élève (UX-ATT-06)

    func testLAssiduiteDUnEleveSeLitParDatesSansResterSurLAppareil() async throws {
        let corps = """
        {"student":{"id":"\(a)","matricule":"ELV-1","display_name":"Kabeya Aimé"},"from":"2026-09-01","to":"2027-07-02",
         "summary":{"present":18,"absent":1,"justified":1,"late":1,"total":21,"rate":"90.48"},"records":[
          {"session_id":"\(a)","date":"2026-10-05","session_type":"course","half_day":null,"slot_label":"2e heure","start_time":"08:20",
           "subject_name":"Français","class":{"id":"\(b)","display_name":"1re A"},"status":"absent","minutes_late":null,"note":"Parti sans prévenir","counted":false},
          {"session_id":"\(b)","date":"2026-10-05","session_type":"daily","half_day":null,"slot_label":null,"start_time":null,"subject_name":null,
           "class":{"id":"\(b)","display_name":"1re A"},"status":"present","minutes_late":null,"note":null,"counted":true},
          {"session_id":"\(b)","date":"2026-10-02","session_type":"half_day","half_day":"morning","slot_label":null,"start_time":null,"subject_name":null,
           "class":{"id":"\(b)","display_name":"1re A"},"status":"late","minutes_late":15,"note":null,"counted":true}]}
        """
        let serveur = ServeurSimule { _, _ in .json(corps) }
        let service = try await presences(serveur)
        let eleve = try XCTUnwrap(UUID(uuidString: a))
        let ressource = service.historique(eleve: eleve, du: JourCalendaire("2026-10-01"), au: JourCalendaire("2026-10-31"))
        let lu = try await ressource.charger().valeur
        XCTAssertEqual(serveur.requetes[0].url?.path, "/api/v1/attendance/students/\(a)/history")
        XCTAssertEqual(parametres(serveur.requetes[0]), ["from": "2026-10-01", "to": "2026-10-31"])
        XCTAssertEqual(lu.absencesEtRetards.map(\.texte), ["Absence", "Retard de 15 min"])
        // La journée dit l'élève présent : ce cours manqué n'est compté nulle part, et l'écran ne dit pas l'inverse.
        XCTAssertEqual(lu.absencesEtRetards.map(\.moment), ["Français, 2e heure, 08:20 · hors total", "Matin"])
        XCTAssertTrue(try XCTUnwrap(lu.horsTotal).contains("hors total"))
        XCTAssertEqual(lu.absencesEtRetards.first?.note, "Parti sans prévenir")
        let copie = await ressource.enCache()
        XCTAssertNil(copie, "Une remarque peut toucher à la famille ou à la santé.")

        _ = try await service.historique(eleve: eleve, du: nil, au: nil).charger()
        XCTAssertEqual(parametres(serveur.requetes[1]), [:], "Sans dates, le serveur prend l'année scolaire.")
    }

    /// Un cours manqué n'est pas une journée d'absence : l'unité se dit.
    func testUnTotalDAbsencesDitSonUnite() throws {
        func bilan(_ suite: String) throws -> HistoriquePresences.Resume {
            try CodageJson.decoder(HistoriquePresences.Resume.self, depuis: Data(#"{"present":10,"absent":5,"justified":2,"late":0,"rate":null\#(suite)}"#.utf8))
        }
        let parCours = try bilan(#","absent_lessons":5,"justified_lessons":2"#)
        XCTAssertEqual([parCours.nonJustifiees, parCours.justifiees].map(\.intitule), ["Cours manqués non justifiés", "Cours manqués justifiés"])
        XCTAssertEqual(parCours.nonJustifiees.valeur, "5")
        XCTAssertEqual(parCours.nonJustifiees.texte, "5 cours manqués non justifiés")
        let melange = try bilan(#","absent_lessons":3,"justified_lessons":0"#)
        XCTAssertEqual(melange.nonJustifiees.intitule, "Absences non justifiées")
        XCTAssertEqual(melange.nonJustifiees.valeur, "5, dont 3 cours")
        XCTAssertEqual(melange.nonJustifiees.texte, "5 absences non justifiées, dont 3 cours")
        XCTAssertEqual(melange.justifiees.valeur, "2")
        XCTAssertEqual(try bilan("").nonJustifiees.texte, "5 absences non justifiées", "Un serveur plus ancien n'en dit rien.")
        XCTAssertEqual(TotalAbsences(1, dontCours: 1, .nonJustifiees).texte, "1 cours manqué non justifié")

        let enfant = try CodageJson.decoder(Enfant.self, depuis: Data("""
        {"student":{"id":"\(a)","matricule":null,"display_name":"Kabila Aline"},"class":null,
         "alerts":{"absences_30d":6,"absent_lessons_30d":6,"late_30d":0,"unread_report_cards":0,"overdue_invoices":null},"balances":null}
        """.utf8))
        XCTAssertEqual(enfant.absences?.texte, "6 cours manqués non justifiés")
    }

    func testLesDatesChoisiesSontRemisesDansLOrdre() {
        let (debut, fin) = (JourCalendaire("2026-10-01")!, JourCalendaire("2026-10-31")!)
        let inversees = PlageAssiduite.dates(du: fin, au: debut).bornes(aujourdHui: fin)
        XCTAssertEqual(inversees.du, debut)
        XCTAssertEqual(inversees.au, fin)
        XCTAssertEqual(PlageAssiduite.trenteJours.bornes(aujourdHui: fin).du, JourCalendaire("2026-10-02"))
        XCTAssertNil(PlageAssiduite.annee.bornes(aujourdHui: fin).du)
    }

    // MARK: Emplois du temps (UX-TTB-01)

    func testLaDirectionOuvreLaSemaineDUnEnseignantOuDUneSalle() async throws {
        let liste = """
        {"academic_year":{"id":"\(a)","name":"2026-2027","status":"active"},"can_manage":false,"classes":[],
         "teachers":[{"id":"\(a)","display_name":"Kalala Grâce","hours":18}],"rooms":[{"id":"\(b)","name":"Salle 4","code":"S4","capacity":40}]}
        """
        let semaine = """
        {"entries":[{"id":"\(a)","slot_id":"\(b)","day_of_week":2,"start_time":"07:30","end_time":"08:20","subject":{"id":"\(b)","name":"Chimie"},
          "class":{"id":"\(b)","display_name":"2e C"},"teacher":{"id":"\(a)","display_name":"Kalala Grâce"},"room":{"id":"\(b)","name":"Salle 4"}}]}
        """
        let serveur = ServeurSimule { requete, _ in .json(requete.url?.path.hasSuffix("overview") == true ? liste : semaine) }
        let service = ServiceScolarite(lecteur: try await acces(serveur).lecteur)
        let emplois = try await service.emploisConsultables().charger().valeur
        XCTAssertEqual(emplois.teachers.map(\.displayName), ["Kalala Grâce"])
        XCTAssertEqual(emplois.rooms.map(\.name), ["Salle 4"])
        let duProfesseur = try await service.emploiDuTemps(enseignant: emplois.teachers[0].id).charger().valeur
        XCTAssertEqual(duProfesseur.entries.first?.classe?.displayName, "2e C")
        _ = try await service.emploiDuTemps(salle: emplois.rooms[0].id).charger()
        XCTAssertEqual(serveur.requetes.map { $0.url?.path }, [
            "/api/v1/timetable/overview", "/api/v1/timetable/teachers/\(a)", "/api/v1/timetable/rooms/\(b)/week",
        ])
    }

    // MARK: Mot de passe (FR-AUTH-005)

    private func compte(_ serveur: ServeurSimule) async throws -> ServiceCompte {
        let (client, lecteur) = try await acces(serveur)
        return ServiceCompte(client: client, lecteur: lecteur)
    }

    /// L'adresse d'un appareil aide à reconnaître une connexion étrangère ; le serveur ne la connaît pas toujours.
    func testLaListeDesAppareilsDonneLeurAdresse() async throws {
        func appareil(_ id: String, _ nom: String, _ adresse: String) -> String {
            """
            {"id":"\(id)","current":\(id == a),"device":"\(nom)","agent":null,"ip_address":\(adresse),"created_at":"2026-12-01T08:00:00Z",
             "last_activity_at":"2026-12-26T08:00:00Z","expires_at":"2027-01-02T08:00:00Z",
             "tenant":{"membership_id":"\(a)","tenant_id":"\(b)","tenant_name":"École Lumière"}}
            """
        }
        let corps = #"{"sessions":["# + [
            appareil(a, "Application · iOS", "null"), appareil(b, "Chrome · Windows", #""192.0.2.61""#),
        ].joined(separator: ",") + "]}"
        let serveur = ServeurSimule { _, _ in .json(corps) }
        let sessions = try await compte(serveur).sessions().charger().valeur
        XCTAssertEqual(serveur.requetes[0].url?.path, "/api/v1/auth/sessions")
        XCTAssertEqual(sessions.map(\.current), [true, false])
        XCTAssertEqual(sessions.map(\.ipAddress), [nil, "192.0.2.61"])
    }

    func testChangerSonMotDePasseEnvoieLActuelEtLeNouveau() async throws {
        let serveur = ServeurSimule { _, _ in .json(#"{"changed":true,"sessions_revoked":2}"#) }
        let fermees = try await compte(serveur).changerMotDePasse(actuel: "Ancien-mot-1", nouveau: "Nouveau-mot-22")
        XCTAssertEqual(fermees, 2)
        XCTAssertEqual(serveur.requetes[0].httpMethod, "POST")
        XCTAssertEqual(serveur.requetes[0].url?.path, "/api/v1/auth/change-password")
        XCTAssertEqual(
            serveur.requetes[0].corpsJson as? [String: String], ["current_password": "Ancien-mot-1", "new_password": "Nouveau-mot-22"]
        )
        XCTAssertNil(serveur.requetes[0].value(forHTTPHeaderField: "X-Step-Up-Token"))
    }

    func testUnSecondFacteurSeConfirmeAvantLeChangement() async throws {
        let serveur = ServeurSimule { requete, _ in
            if requete.url?.path == "/api/v1/auth/step-up" { return .json(#"{"step_up_token":"preuve","expires_in":300}"#) }
            guard requete.value(forHTTPHeaderField: "X-Step-Up-Token") == "preuve" else { return .erreur(401, "STEP_UP_REQUIRED") }
            return .json(#"{"changed":true,"sessions_revoked":0}"#)
        }
        let compte = try await compte(serveur)
        do {
            _ = try await compte.changerMotDePasse(actuel: "a", nouveau: "b")
            XCTFail("Un compte à second facteur doit donner un code.")
        } catch {
            XCTAssertEqual(ErreurApi.depuis(error).code, .confirmationExigee)
        }
        XCTAssertEqual(serveur.requetes.count, 1, "Ce refus ne renouvelle pas la session, et ne la ferme pas.")
        let preuve = try await compte.confirmerIdentite(.codeTemporaire("123456"), action: "password.change")
        XCTAssertEqual(serveur.requetes[1].corpsJson as? [String: String], ["code": "123456", "action": "password.change"])
        _ = try await compte.changerMotDePasse(actuel: "a", nouveau: "b", confirmation: preuve)
        XCTAssertEqual(serveur.requetes.count, 3)

        _ = try await compte.confirmerIdentite(.codeDeSecours("ABCD-EFGH"), action: "password.change")
        XCTAssertEqual(serveur.requetes[3].corpsJson as? [String: String], ["recovery_code": "ABCD-EFGH", "action": "password.change"])
    }

    func testLesReglesDUnMotDePasseSontCellesDuSite() {
        XCTAssertNil(PolitiqueMotDePasse.defaut("Kinshasa-2026"))
        XCTAssertEqual(PolitiqueMotDePasse.defaut("Kin2026"), "Il doit contenir au moins 12 caractères.")
        XCTAssertEqual(PolitiqueMotDePasse.defaut("123456789012"), "Il doit contenir au moins une lettre.")
        XCTAssertEqual(PolitiqueMotDePasse.defaut("motdepassesanschiffre"), "Il doit contenir au moins un chiffre.")
        XCTAssertEqual(PolitiqueMotDePasse.defaut(String(repeating: "a1", count: 65)), "Il ne doit pas dépasser 128 caractères.")
    }

    // MARK: Préférences de notification

    private func preferences(push: Bool = false, telephones: String = "[]", facture: Bool = true) -> String {
        """
        {"items":[
          {"notification_type":"account.security","label":"Sécurité du compte","description":"Connexion inhabituelle.","category":"account",
           "mandatory":true,"locked_channels":["in_app","email"],"in_app":true,"email":true,"push":true},
          {"notification_type":"invoice.issued","label":"Nouvelle facture","description":"Une facture est émise.","category":"finance",
           "mandatory":false,"locked_channels":[],"in_app":\(facture),"email":false,"push":true}],
         "categories":[{"code":"account","label":"Compte et sécurité"},{"code":"finance","label":"Finances"}],
         "channels":{"in_app":true,"email":true,"push":\(push)},"push_platforms":\(telephones)}
        """
    }

    private func notifications(_ serveur: ServeurSimule) async throws -> ServiceNotifications {
        let (client, lecteur) = try await acces(serveur)
        return ServiceNotifications(client: client, lecteur: lecteur)
    }

    func testLesPreferencesDisentCeQuiSeRegle() async throws {
        let corps = preferences()
        let serveur = ServeurSimule { _, _ in .json(corps) }
        let recues = try await notifications(serveur).preferences().charger().valeur
        XCTAssertEqual(serveur.requetes.first?.url?.path, "/api/v1/notifications/preferences")
        XCTAssertEqual(recues.categories.flatMap { recues.reglages($0) }.map(\.label), ["Sécurité du compte", "Nouvelle facture"])
        XCTAssertTrue(recues.items[0].impose(.courriel))
        XCTAssertFalse(recues.items[0].impose(.telephone))
        XCTAssertTrue(recues.items[1].recoit(.application))
        XCTAssertFalse(recues.items[1].recoit(.courriel))
        XCTAssertEqual(recues.canauxEnService, [.application, .courriel])
    }

    func testLeTelephoneNEstProposeQueSiLesIPhoneSontServis() throws {
        func canaux(_ json: String) throws -> [CanalNotification] {
            try CodageJson.decoder(PreferencesNotifications.self, depuis: Data(json.utf8)).canauxEnService
        }
        XCTAssertEqual(try canaux(preferences(push: true, telephones: #"["android"]"#)), [.application, .courriel])
        XCTAssertEqual(try canaux(preferences(push: true, telephones: #"["android","ios"]"#)), [.application, .courriel, .telephone])
        XCTAssertEqual(try canaux(preferences(push: true, telephones: "null")), [.application, .courriel, .telephone])
    }

    /// Le serveur ne dépose pas un message coupé dans l'application : rien ne reste à relayer.
    func testUnMessageCoupeDansLApplicationNePartParAucunAutreMoyen() throws {
        func facture(_ recue: Bool) throws -> PreferencesNotifications.Reglage {
            try CodageJson.decoder(PreferencesNotifications.self, depuis: Data(preferences(facture: recue).utf8)).items[1]
        }
        XCTAssertEqual(try CanalNotification.allCases.filter(facture(false).estMuet), [.courriel, .telephone])
        XCTAssertEqual(try CanalNotification.allCases.filter(facture(true).estMuet), [])
    }

    func testUnReglageNEnvoieQueSonCanal() async throws {
        let corps = preferences(facture: false)
        let serveur = ServeurSimule { _, _ in .json(corps) }
        let service = try await notifications(serveur)
        let recues = try await service.regler("invoice.issued", .application, actif: false)
        let requete = try XCTUnwrap(serveur.requetes.first)
        XCTAssertEqual(requete.httpMethod, "PUT")
        XCTAssertEqual(requete.url?.path, "/api/v1/notifications/preferences")
        XCTAssertEqual(
            requete.httpBody.map { String(decoding: $0, as: UTF8.self) },
            #"{"items":[{"in_app":false,"notification_type":"invoice.issued"}]}"#
        )
        // Une réponse en retard ne doit pas défaire un autre réglage.
        let affichees = try CodageJson.decoder(PreferencesNotifications.self, depuis: Data(preferences(push: true).utf8))
        let reprises = affichees.reprenant("invoice.issued", de: recues)
        XCTAssertFalse(reprises.items[1].recoit(.application))
        XCTAssertEqual(reprises.items[0], affichees.items[0])
        XCTAssertEqual(reprises.channels, affichees.channels)
    }

    func testUnReglageImposeEstExplique() async throws {
        let service = try await notifications(ServeurSimule { _, _ in .erreur(422, "NOTIFICATION_MANDATORY") })
        let texte = await message { try await service.regler("account.security", .courriel, actif: false) }
        XCTAssertEqual(texte, "Cette information est obligatoire : elle ne se désactive pas.")
    }

    // MARK: Remises et échéancier (US-13-06)

    func testLaFamilleLitLesRemisesDecidees() async throws {
        let corps = """
        {"items":[
          {"id":"\(a)","student":{"id":"\(a)","matricule":"ELV-2026-00001","display_name":"Kabila Aline"},"class":null,
           "academic_year_id":"\(b)","year":{"id":"\(b)","name":"2026-2027"},"fee":{"id":"\(b)","name":"Minerval"},
           "discount_type":"percentage","percentage":"25","amount_minor":null,"currency":null,"remaining_minor":null,
           "applied":[{"currency":"USD","amount_minor":5000,"invoice_count":1}],"reason":"Deuxième enfant inscrit","status":"approved",
           "decided_at":"2026-12-25T10:12:00Z","decision_note":"Valable toute l'année.","requested_by":null,"decided_by":null,
           "created_at":"2026-12-24T08:00:00Z"},
          {"id":"\(b)","student":{"id":"\(a)","matricule":null,"display_name":"Kabila Aline"},"class":null,"academic_year_id":"\(b)",
           "year":{"id":"\(b)","name":"2026-2027"},"fee":null,"discount_type":"fixed","percentage":null,"amount_minor":5000,"currency":"USD",
           "remaining_minor":5000,"applied":[],"reason":"Perte d'emploi","status":"rejected","decided_at":"2026-12-24T10:12:00Z",
           "decision_note":null,"requested_by":null,"decided_by":null,"created_at":"2026-12-23T08:00:00Z"},
          {"id":"\(b)","student":{"id":"\(a)","matricule":null,"display_name":"Kabila Aline"},"class":null,"academic_year_id":"\(b)",
           "year":null,"fee":null,"discount_type":"fixed","percentage":null,"amount_minor":1000,"currency":"USD","remaining_minor":1000,
           "applied":[],"reason":"En cours","status":"pending","decided_at":null,"decision_note":null,"requested_by":null,"decided_by":null,
           "created_at":"2026-12-23T08:00:00Z"}],
         "page":1,"page_size":100,"total":3,"pending_count":1}
        """
        let serveur = ServeurSimule { _, _ in .json(corps) }
        let enfant = try XCTUnwrap(UUID(uuidString: a))
        let remises = try await ServiceFamille(lecteur: try await acces(serveur).lecteur).remises(enfant: enfant).charger().valeur
        XCTAssertEqual(serveur.requetes.first?.url?.path, "/api/v1/finance/discounts")
        XCTAssertEqual(parametres(serveur.requetes.first), ["student_id": a, "page_size": "100"])
        XCTAssertEqual(remises.map(\.titre), ["25\u{00A0}% sur Minerval", "50,00\u{00A0}USD sur tous les frais"], "Une demande en attente n'est pas une décision.")
        XCTAssertEqual(remises.map(\.decision), ["Accordée le 25 décembre 2026", "Non accordée le 24 décembre 2026"])
        XCTAssertEqual(remises.map(\.reason), ["Deuxième enfant inscrit", "Perte d'emploi"])
        XCTAssertEqual(remises.map(\.decisionNote), ["Valable toute l'année.", nil])
        XCTAssertEqual(remises.map(\.dejaDeduit), ["50,00\u{00A0}USD", nil])
    }

    func testLEcheancierAccordeAccompagneSaFacture() throws {
        func facture(solde: Int, echeancier: String) throws -> FinancesEnfant.Facture {
            let finances = try CodageJson.decoder(FinancesEnfant.self, depuis: Data("""
            {"currency_totals":[],"payments":[],"invoices":[{"id":"\(a)","number":"FAC-2026-00012","currency":"USD",
              "total_minor":30000,"paid_minor":10000,"credited_minor":0,"balance_minor":\(solde),"status":"partially_paid",
              "issue_date":"2026-09-10","due_date":"2027-04-15","next_due_date":"2026-12-15","overdue":true,"overdue_minor":6668,
              "payment_plan":\(echeancier),"installments":[
                {"sequence":0,"label":"À régler de nouveau","due_date":"2026-12-15","amount_minor":6668,"paid_minor":0,"overdue":true},
                {"sequence":1,"label":"Échéance 1","due_date":"2027-01-15","amount_minor":6666,"paid_minor":1666,"overdue":false},
                {"sequence":2,"label":"Échéance 2","due_date":"2027-04-15","amount_minor":6666,"paid_minor":6666,"overdue":false}]}]}
            """.utf8))
            return finances.invoices[0]
        }
        let accord = #"{"amount_minor":20000,"reason":"Perte d'emploi du père","granted_at":"2026-12-25T10:12:00Z"}"#
        let accordee = try facture(solde: 11668, echeancier: accord)
        XCTAssertEqual(accordee.paymentPlan?.titre, "Échéancier accordé le 25 décembre 2026")
        XCTAssertEqual(accordee.paymentPlan?.reason, "Perte d'emploi du père")
        XCTAssertEqual(accordee.echeancesAccordees.map(\.etat), [
            "En retard depuis le 15/12/2026", "Avant le 15/01/2027, déjà payée en partie", "Payée",
        ])
        XCTAssertEqual(accordee.echeancesAccordees.map { accordee.montant($0).texte }, [
            "66,68\u{00A0}USD", "50,00\u{00A0}USD", "66,66\u{00A0}USD",
        ])
        XCTAssertTrue(try facture(solde: 11668, echeancier: "null").echeancesAccordees.isEmpty, "Les échéances des frais n'ont pas été accordées.")
        XCTAssertTrue(try facture(solde: 0, echeancier: accord).echeancesAccordees.isEmpty, "Tout est réglé : rien à rappeler.")
    }

    /// `due_date` est la dernière date d'une facture payable en plusieurs fois : la famille
    /// laisserait passer les autres.
    func testUneFactureAnnonceSaProchaineEcheance() throws {
        func echeance(_ suite: String) throws -> String? {
            try CodageJson.decoder(FinancesEnfant.Facture.self, depuis: Data("""
            {"id":"\(a)","number":"FAC-2026-00012","currency":"USD","total_minor":30000,"paid_minor":0,"due_date":"2027-04-15",\(suite)}
            """.utf8)).echeanceATenir
        }
        let emise = #""balance_minor":30000,"status":"issued""#
        XCTAssertEqual(try echeance(emise + #","next_due_date":"2027-01-15""#), "Prochaine échéance le 15/01/2027")
        XCTAssertEqual(try echeance(emise + #","next_due_date":"2027-04-15""#), "Échéance le 15/04/2027")
        XCTAssertEqual(try echeance(emise), "Échéance le 15/04/2027")
        XCTAssertNil(try echeance(#""balance_minor":0,"status":"paid","next_due_date":null"#))
        // Le serveur laisse son montant à une facture annulée.
        XCTAssertNil(try echeance(#""balance_minor":30000,"status":"void","next_due_date":null"#), "Plus rien n'est dû.")
        let accord = #","payment_plan":{"amount_minor":30000,"reason":"Accord","granted_at":"2026-12-25T10:12:00Z"},"installments":["#
            + #"{"sequence":1,"label":"Échéance 1","due_date":"2027-01-15","amount_minor":30000,"paid_minor":0,"overdue":false}]"#
        XCTAssertNil(try echeance(emise + accord), "Les dates accordées sont déjà écrites sous la facture.")
    }

    /// Comme sur le site : toutes les dates d'une facture payable en plusieurs fois.
    func testLesEcheancesOrdinairesDUneFactureSeLisent() throws {
        func facture(_ suite: String) throws -> FinancesEnfant.Facture {
            try CodageJson.decoder(FinancesEnfant.Facture.self, depuis: Data("""
            {"id":"\(a)","number":"FAC-2026-00012","currency":"USD","total_minor":30000,"paid_minor":10000,"due_date":"2027-04-15",\(suite)}
            """.utf8))
        }
        let echeances = #""installments":[{"sequence":1,"label":"1re tranche","due_date":"2026-10-15","amount_minor":10000,"paid_minor":10000,"overdue":false},"#
            + #"{"sequence":2,"label":"2e tranche","due_date":"2027-01-15","amount_minor":20000,"paid_minor":0,"overdue":true}]"#
        let ouverte = try facture(#""balance_minor":20000,"status":"partially_paid","# + echeances)
        XCTAssertEqual(ouverte.echeancesOrdinaires.map(\.label), ["1re tranche", "2e tranche"])
        XCTAssertEqual(ouverte.echeancesOrdinaires.map(ouverte.etat), ["Payée", "En retard depuis le 15/01/2027"])
        XCTAssertTrue(ouverte.echeancesAccordees.isEmpty)
        let parAvoir = try facture(#""balance_minor":20000,"status":"issued","credited_minor":10000,"# + echeances)
        XCTAssertEqual(parAvoir.echeancesOrdinaires.map(parAvoir.etat).first, "Soldée", "Un avoir l'a couverte : personne n'a payé.")

        XCTAssertTrue(try facture(#""balance_minor":0,"status":"paid","# + echeances).echeancesOrdinaires.isEmpty)
        XCTAssertTrue(try facture(#""balance_minor":30000,"status":"void","# + echeances).echeancesOrdinaires.isEmpty)
        let uneSeule = #""balance_minor":30000,"status":"issued","installments":[{"sequence":1,"label":"Totalité","due_date":"2027-04-15","amount_minor":30000,"paid_minor":0,"overdue":false}]"#
        XCTAssertTrue(try facture(uneSeule).echeancesOrdinaires.isEmpty, "La facture dit déjà sa date.")
    }

    // MARK: Dossier d'un enfant (US-22-06, US-22-08)

    /// Ces routes ne rendent que les enfants au lien vérifié et les bulletins publiés ; toutes se lisent.
    func testLeDossierDUnEnfantNePasseQueParLesRoutesDeLaFamille() async throws {
        let serveur = ServeurSimule { _, _ in .erreur(500, "INTERNAL_ERROR") }
        let famille = ServiceFamille(lecteur: try await acces(serveur).lecteur)
        let enfant = try XCTUnwrap(UUID(uuidString: a))
        _ = await message { try await famille.enfants().charger() }
        _ = await message { try await famille.notes(enfant: enfant, periode: nil).charger() }
        _ = await message { try await famille.bulletins(enfant: enfant).charger() }
        _ = await message { try await famille.presences(enfant: enfant, du: nil, au: nil).charger() }
        _ = await message { try await famille.emploiDuTemps(enfant: enfant).charger() }
        _ = await message { try await famille.finances(enfant: enfant).charger() }
        XCTAssertEqual(serveur.requetes.map { $0.url?.path }, ["/api/v1/family/children"] + [
            "marks", "report-cards", "attendance", "timetable", "finance",
        ].map { "/api/v1/family/children/\(a)/\($0)" })
        XCTAssertEqual(Set(serveur.requetes.map { $0.httpMethod }), ["GET"])
    }

    /// Sans taille demandée, le serveur s'arrête à vingt-cinq, et rien à l'écran ne le dirait.
    func testLesDocumentsDUnEnfantNeSArretentPasAuVingtCinquieme() async throws {
        let serveur = ServeurSimule { _, _ in .json(#"{"items":[],"page":1,"page_size":100,"total":0}"#) }
        let famille = ServiceFamille(lecteur: try await acces(serveur).lecteur)
        _ = try await famille.documents(enfant: try XCTUnwrap(UUID(uuidString: a))).charger()
        XCTAssertEqual(serveur.requetes.first?.url?.path, "/api/v1/documents")
        XCTAssertEqual(parametres(serveur.requetes.first), ["owner_type": "student", "owner_id": a, "page_size": "100"])
    }

    func testUnLienRompuEffaceLeDossierGardeSurLAppareil() async throws {
        let serveur = ServeurSimule { _, _ in .json(#"{"currency_totals":[],"invoices":[],"payments":[]}"#) }
        let famille = ServiceFamille(lecteur: try await acces(serveur).lecteur)
        let finances = famille.finances(enfant: UUID())
        _ = try await finances.charger()
        let gardee = await finances.enCache()
        XCTAssertNotNil(gardee)
        serveur.repondre { _, _ in .erreur(404, "NOT_FOUND") }
        let texte = await message { try await finances.charger() }
        XCTAssertEqual(texte, "Cette information est introuvable. Elle a peut-être été retirée.")
        let copie = await finances.enCache()
        XCTAssertNil(copie, "Le lien n'est plus actif : rien de l'enfant ne reste lisible.")
    }

    func testLesSoldesSontCeuxDuServeur() throws {
        let finances = try CodageJson.decoder(FinancesEnfant.self, depuis: Data("""
        {"currency_totals":[{"currency":"USD","invoiced_minor":120000,"paid_minor":60000,"balance_minor":45000,"overdue_minor":1000}],
         "payments":[],"invoices":[{"id":"\(a)","number":"FAC-2026-00001","currency":"USD","total_minor":120000,"paid_minor":60000,
           "balance_minor":45000,"status":"partially_paid","overdue":false}]}
        """.utf8))
        // 1 200 − 600 ne fait pas 450 : l'application affiche ce qu'elle reçoit, sans recalculer.
        XCTAssertEqual(finances.currencyTotals[0].solde.texte, "450,00\u{00A0}USD")
        XCTAssertEqual(finances.currencyTotals[0].enRetard.texte, "10,00\u{00A0}USD")
        XCTAssertEqual(finances.invoices[0].solde.texte, "450,00\u{00A0}USD")
    }

    // MARK: PDF par lien signé (US-22-06, US-22-08)

    private static let pdf = ServeurSimule.Reponse(corps: Data("%PDF".utf8), entetes: [
        "Content-Type": "application/pdf", "Content-Disposition": "inline; filename=\"BUL-2026-00001.pdf\"",
    ])

    private static func lien(_ jeton: String) -> ServeurSimule.Reponse {
        .json(#"{"url":"/api/v1/downloads/\#(jeton)","expires_at":"2026-12-25T10:17:00Z"}"#, statut: 201)
    }

    private func documents(_ serveur: ServeurSimule) async throws -> ServiceDocuments {
        ServiceDocuments(client: try await acces(serveur).client, configuration: Exemple.configuration, transport: serveur)
    }

    func testUnPdfPasseParUnLienSigneQuiNePorteAucuneSession() async throws {
        let id = UUID()
        for (document, chemin) in [
            (DocumentDistant.bulletin(id), "/api/v1/report-cards/\(id.texteApi)/pdf"),
            (.facture(id), "/api/v1/finance/invoices/\(id.texteApi)/pdf"),
            (.recu(id), "/api/v1/finance/receipts/\(id.texteApi)/pdf"),
            (.fichePaie(id), "/api/v1/payroll/payslips/\(id.texteApi)/pdf"),
        ] {
            let serveur = ServeurSimule { requete, _ in requete.httpMethod == "POST" ? Self.lien("abc.DEF-1_2") : Self.pdf }
            let fichier = try await documents(serveur).telecharger(document, nom: "Document")
            XCTAssertEqual(fichier, FichierTelecharge(donnees: Data("%PDF".utf8), nom: "Document.pdf"))
            XCTAssertEqual(serveur.requetes.map { $0.url?.path }, ["/api/v1/downloads", "/api/v1/downloads/abc.DEF-1_2"])
            XCTAssertEqual(serveur.requetes[0].corpsJson as? [String: String], ["path": chemin])
            XCTAssertEqual(serveur.requetes[0].value(forHTTPHeaderField: "Authorization"), "Bearer acces-1")
            XCTAssertNil(serveur.requetes[1].value(forHTTPHeaderField: "Authorization"), "Le lien se suffit à lui-même.")
        }
    }

    func testUnLienExpireEnRouteEstRedemandeUneSeuleFois() async throws {
        let serveur = ServeurSimule { requete, rang in
            if requete.httpMethod == "POST" { return Self.lien("jeton-\(rang)") }
            return rang == 2 ? .erreur(401, "DOWNLOAD_LINK_EXPIRED") : Self.pdf
        }
        let fichier = try await documents(serveur).telecharger(.recu(UUID()), nom: "Reçu")
        XCTAssertEqual(fichier.donnees, Data("%PDF".utf8))
        XCTAssertEqual(serveur.requetes.map { $0.url?.path }, [
            "/api/v1/downloads", "/api/v1/downloads/jeton-1", "/api/v1/downloads", "/api/v1/downloads/jeton-3",
        ])

        let toujoursExpire = ServeurSimule { requete, _ in
            requete.httpMethod == "POST" ? Self.lien("j") : .erreur(401, "DOWNLOAD_LINK_EXPIRED")
        }
        let service = try await documents(toujoursExpire)
        let texte = await message { try await service.telecharger(.recu(UUID()), nom: "Reçu") }
        XCTAssertEqual(texte, "Le document n’a pas pu être téléchargé à temps. Réessayez.")
        XCTAssertEqual(toujoursExpire.requetes.count, 4)
    }

    func testUnServeurPlusAncienGardeLAncienChemin() async throws {
        let id = UUID()
        for absent in [ServeurSimule.Reponse.erreur(404, "NOT_FOUND"), .init(statut: 404)] {
            let serveur = ServeurSimule { requete, _ in requete.httpMethod == "POST" ? absent : Self.pdf }
            let fichier = try await documents(serveur).telecharger(.bulletin(id), nom: "Bulletin")
            XCTAssertEqual(fichier.donnees, Data("%PDF".utf8))
            XCTAssertEqual(serveur.requetes.map { $0.url?.path }, ["/api/v1/downloads", "/api/v1/report-cards/\(id.texteApi)/pdf"])
            XCTAssertEqual(serveur.requetes[1].value(forHTTPHeaderField: "Authorization"), "Bearer acces-1")
        }
    }

    func testUnDroitRetireEntreTempsResteUnRefus() async throws {
        for (statut, code) in [(403, "FORBIDDEN"), (404, "NOT_FOUND")] {
            let serveur = ServeurSimule { requete, _ in requete.httpMethod == "POST" ? Self.lien("j") : .erreur(statut, code) }
            let service = try await documents(serveur)
            await assertEchec(
                try await service.telecharger(.facture(UUID()), nom: "Facture"),
                .refus(RefusApi(statut: statut, code: CodeErreur(rawValue: code), reference: "req_1"))
            )
            XCTAssertEqual(serveur.requetes.count, 2, "Ni nouveau lien, ni retour à la route directe.")
        }
    }

    /// Sans message propre, l'écran accuserait le rôle (403) ou une modification récente (409).
    func testUnDocumentRefuseDitSaVraieRaison() async throws {
        for (statut, code, raison) in [
            (403, "MODULE_NOT_SUBSCRIBED", "abonnement"), (409, "REPORTCARD_ALTERED", "original"),
            (409, "PAYSLIP_INTEGRITY", "original"), (409, "DOCUMENT_NOT_UPLOADED", "pas terminé l’envoi"),
            (409, "DOCUMENT_SCAN_PENDING", "en cours d’analyse"), (409, "DOCUMENT_SCAN_UNAVAILABLE", "pas encore pu être analysé"),
            (409, "DOCUMENT_QUARANTINED", "dangereux"),
        ] {
            let service = try await documents(ServeurSimule { _, _ in .erreur(statut, code) })
            let texte = await message { try await service.telecharger(.document(UUID()), nom: "Pièce") } ?? ""
            XCTAssertTrue(texte.contains(raison), "\(code) : \(texte)")
        }
    }

    func testUnLienQuiSortDeLApiEstRefuse() async throws {
        for adresse in ["https://ailleurs.test/a.pdf", "/api/v1/report-cards/x/pdf", "/api/v1/downloads"] {
            let serveur = ServeurSimule { _, _ in .json(#"{"url":"\#(adresse)"}"#, statut: 201) }
            let service = try await documents(serveur)
            await assertEchec(try await service.telecharger(.recu(UUID()), nom: "Reçu"), .illisible(statut: 201, reference: nil))
            XCTAssertEqual(serveur.requetes.count, 1, adresse)
        }
    }
}
