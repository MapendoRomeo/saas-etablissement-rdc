import XCTest
#if canImport(FoundationNetworking)
import FoundationNetworking
#endif
@testable import SaasKit

/// Lecture des formes JSON de docs/architecture/contrats-modules.md.
final class ContratsTests: XCTestCase {
    private func lire<T: Decodable>(_ type: T.Type, _ json: String) throws -> T {
        try CodageJson.decoder(type, depuis: Data(json.utf8))
    }

    private let a = "01900000-0000-7000-8000-0000000000aa"
    private let b = "01900000-0000-7000-8000-0000000000bb"

    static func profil(
        roles: [String], permissions: [String] = [], modules: [String]? = nil, proprietaire: Bool = false,
        enseignant: Bool = false, tuteur: Bool = false, eleve: Bool = false, employe: Bool = false
    ) throws -> ProfilUtilisateur {
        let id = "01900000-0000-7000-8000-0000000000aa"
        let codes = roles.map { #"{"kind":"system","code":"\#($0)","name":"\#($0)"}"# }.joined(separator: ",")
        let droits = permissions.map { "\"\($0)\"" }.joined(separator: ",")
        let souscrits = modules.map { "[" + $0.map { "\"\($0)\"" }.joined(separator: ",") + "]" } ?? "null"
        return try CodageJson.decoder(ProfilUtilisateur.self, depuis: Data("""
        {"user":{"id":"\(id)","email":"a@b.cd"},
         "tenant":{"id":"\(id)","name":"École Lumière","status":"active","base_currency":"USD","timezone":"Africa/Kinshasa"},
         "membership_id":"\(id)","is_owner":\(proprietaire),"roles":[\(codes)],"permissions":[\(droits)],"modules":\(souscrits),"platform_permissions":[],
         "person":null,
         "profiles":{"teacher_id":\(enseignant ? "\"\(id)\"" : "null"),"student_id":\(eleve ? "\"\(id)\"" : "null"),"guardian_id":\(tuteur ? "\"\(id)\"" : "null"),"employee_id":\(employe ? "\"\(id)\"" : "null")},
         "current_year":{"id":"\(id)","name":"2026-2027","status":"active"},
         "periods":[
           {"id":"01900000-0000-7000-8000-0000000000f0","name":"1er semestre","status":"open","parent_period_id":null},
           {"id":"01900000-0000-7000-8000-0000000000f1","name":"Période 1","status":"open","parent_period_id":"01900000-0000-7000-8000-0000000000f0"}]}
        """.utf8))
    }

    func testLeProfilDonneLesDroitsEtLesPeriodesDeSaisie() throws {
        let profil = try Self.profil(roles: ["ENSEIGNANT"], permissions: ["grade.create"], enseignant: true)
        XCTAssertTrue(profil.peut("grade.create"))
        XCTAssertFalse(profil.peut("grade.publish"))
        XCTAssertEqual(profil.nomAffiche, "a@b.cd")
        XCTAssertEqual(profil.periodesDeSaisie.map(\.name), ["Période 1"])
        let proprietaire = try Self.profil(roles: [], proprietaire: true)
        XCTAssertTrue(proprietaire.peut("grade.publish"))
        XCTAssertFalse(proprietaire.peut("saas.tenant.read"))
    }

    /// Sans le module, l'accueil d'un enseignant ne propose pas un appel que le serveur refuserait.
    func testUnDroitSansSonModuleNOuvreRien() throws {
        let droits = ["attendance.create", "grade.create"]
        let profil = try Self.profil(roles: ["ENSEIGNANT"], permissions: droits, modules: ["school", "assessment"], enseignant: true)
        XCTAssertTrue(profil.peut("attendance.create"))
        XCTAssertFalse(profil.peut("attendance.create", module: "attendance"))
        XCTAssertTrue(profil.peut("grade.create", module: "assessment"))
        XCTAssertFalse(profil.peut("grade.publish", module: "assessment"))
    }

    func testLaJourneeDAppelEtLaFeuille() throws {
        let journee = try lire(JourneeAppels.self, """
        {"date":"2026-10-17","classes":[
          {"class":{"id":"\(a)","display_name":"1re Électronique A"},"student_count":28,"session":null},
          {"class":{"id":"\(b)","display_name":"2e C"},"student_count":30,
           "session":{"id":"\(b)","status":"submitted","present":27,"absent":2,"late":1,"submitted_at":"2026-10-17T07:42:00Z"}}]}
        """)
        XCTAssertNil(journee.classes[0].session)
        XCTAssertEqual(journee.classes[1].session?.status, .transmise)

        let feuille = try lire(FeuilleAppel.self, """
        {"id":"\(a)","class":{"id":"\(b)","display_name":"2e C"},"date":"2026-10-17","session_type":"daily","status":"open","version":1,
         "records":[{"enrollment_id":"\(a)","student":{"id":"\(b)","matricule":"ELV-2026-00001","display_name":"Kabila Aline"},
                     "status":null,"minutes_late":null,"note":null,"version":null},
                    {"enrollment_id":"\(b)","student":{"id":"\(a)","matricule":"ELV-2026-00002","display_name":"Ilunga Marie"},
                     "status":"absent_justified","minutes_late":null,"note":"Certificat","version":2}]}
        """)
        XCTAssertEqual(feuille.records.map(\.status), [nil, .justifie])
        XCTAssertEqual(feuille.records[1].version, 2)
    }

    func testUnEtatInconnuNeRendPasLaReponseIllisible() throws {
        let resume = try lire(ClasseDuJour.Resume.self, #"{"id":"\#(a)","status":"etat_futur","present":1,"absent":0,"late":0,"submitted_at":null}"#)
        XCTAssertEqual(resume.status, .inconnu)
    }

    func testLesEnfantsEtLeursAlertes() throws {
        let liste = try lire(Liste<Enfant>.self, """
        {"items":[{"student":{"id":"\(a)","matricule":"ELV-2026-00001","display_name":"Mukendi Kabeya Jean"},
          "class":{"id":"\(b)","display_name":"1re A"},"relationship_type":"mother","year":{"id":"\(b)","name":"2026-2027"},
          "alerts":{"absences_30d":2,"late_30d":1,"unread_report_cards":1,"overdue_invoices":0},
          "latest_report_card":{"id":"\(b)","type":"semester","period":{"id":"\(b)","name":"1er semestre"},"percentage":"70.5","rank":3,"class_size":28,"published_at":"2026-12-20T10:00:00.5Z"},
          "balances":[{"currency":"USD","balance_minor":60000,"overdue_minor":0}]},
         {"student":{"id":"\(b)","matricule":null,"display_name":"Mukendi Alice"},"class":null,"relationship_type":"self","year":null,
          "alerts":{"absences_30d":0,"late_30d":0,"unread_report_cards":0,"overdue_invoices":null},"latest_report_card":null,"balances":null}]}
        """)
        XCTAssertEqual(liste.items[0].alerts?.absences30Jours, 2)
        XCTAssertEqual(liste.items[0].alerts?.bulletinsNonLus, 1)
        XCTAssertEqual(liste.items[0].latestReportCard?.resultat, "70,5\u{00A0}% · 3e sur 28")
        XCTAssertEqual(liste.items[0].balances?.map(\.montant.texte), ["600,00\u{00A0}USD"])
        XCTAssertTrue(liste.items[0].financesAccessibles)
        XCTAssertNil(liste.items[1].classe)
        XCTAssertFalse(liste.items[1].financesAccessibles, "Un élève n'a pas à connaître la situation financière.")
    }

    func testLesNotesPublieesDUnEnfant() throws {
        let notes = try lire(NotesEnfant.self, """
        {"periods":[{"id":"\(a)","name":"Période 1","status":"open","parent_period_id":null}],
         "subjects":[{"subject":{"id":"\(a)","name":"Mathématiques"},"coefficient":"4.00","teacher":{"id":"\(b)","display_name":"Kalala Grâce"},
           "evaluations":[
             {"id":"\(a)","title":"Examen 1","category":"Examen","date":"2026-10-12","score":"16.50","max_score":"20.00","is_absent":false,"comment":null},
             {"id":"\(b)","title":"Interrogation","category":{"id":"\(a)","name":"Travail","kind":"continuous"},"date":"2026-10-02","score":null,"max_score":10,"is_absent":true,"comment":null}]}]}
        """)
        let matiere = notes.subjects[0]
        XCTAssertEqual(matiere.teacher?.texte, "Kalala Grâce")
        XCTAssertEqual(matiere.evaluations.map(\.texte), ["16,5\u{00A0}/\u{00A0}20", "Absent"])
        XCTAssertEqual(matiere.evaluations.map { $0.category?.texte }, ["Examen", "Travail"])
    }

    func testUnBulletinAfficheResultatEtRang() throws {
        let bulletins = try lire(Liste<Bulletin>.self, """
        {"items":[{"id":"\(a)","number":"BUL-2026-00001","period":{"id":"\(b)","name":"1er semestre"},"type":"semester",
                   "percentage":"70.50","rank":3,"class_size":28,"decision":null,"published_at":"2026-12-20T10:00:00Z"},
                  {"id":"\(b)","number":null,"period":null,"type":"annual","percentage":"81.25","rank":1,"class_size":28,"decision":"Admis","published_at":null}]}
        """).items
        XCTAssertEqual(bulletins[0].titre, "1er semestre")
        XCTAssertEqual(bulletins[0].resultat, "70,5\u{00A0}% · 3e sur 28")
        XCTAssertEqual(bulletins[1].titre, "Bulletin annuel")
        XCTAssertEqual(bulletins[1].resultat, "81,3\u{00A0}% · 1er sur 28")
        XCTAssertEqual(bulletins[1].decision?.texte, "Admis")
    }

    func testLesFinancesDUnEnfantGardentChaqueDeviseSeparee() throws {
        let finances = try lire(FinancesEnfant.self, """
        {"currency_totals":[{"currency":"USD","invoiced_minor":120000,"paid_minor":60000,"balance_minor":60000,"overdue_minor":0},
                            {"currency":"CDF","invoiced_minor":125000,"paid_minor":0,"balance_minor":125000,"overdue_minor":125000}],
         "invoices":[{"id":"\(a)","number":"FAC-2026-00001","student":{"id":"\(a)","matricule":null,"display_name":"X"},"class":null,
           "issue_date":"2026-09-10","due_date":"2026-10-10","currency":"USD","subtotal_minor":120000,"discount_minor":0,"total_minor":120000,
           "paid_minor":60000,"balance_minor":60000,"status":"partially_paid","overdue":true,"version":2}],
         "payments":[{"id":"\(b)","number":"PAI-2026-00001","paid_at":"2026-09-15T09:00:00Z","amount_minor":60000,"currency":"USD",
           "method":"Espèces","receipt_id":"\(a)","receipt_number":"REC-2026-00001"}]}
        """)
        XCTAssertEqual(finances.currencyTotals.map(\.solde.texte), ["600,00\u{00A0}USD", "125\u{00A0}000\u{00A0}CDF"])
        XCTAssertEqual(finances.invoices[0].libelleEtat, "En retard")
        XCTAssertEqual(finances.payments[0].method?.texte, "Espèces")
    }

    func testUneFactureDitSaRemiseEtSesAvoirs() throws {
        func facture(_ suite: String) throws -> FinancesEnfant.Facture {
            try lire(FinancesEnfant.self, """
            {"currency_totals":[],"payments":[],"invoices":[{"id":"\(a)","number":"FAC-2026-00001","currency":"USD",
              "issue_date":"2026-09-10","due_date":"2026-10-10","overdue":false,"total_minor":12000,\(suite)}]}
            """).invoices[0]
        }

        let corrigee = try facture("""
        "discount_minor":2000,"credited_minor":3000,"paid_minor":0,"balance_minor":9000,"status":"issued",
        "credit_notes":[{"id":"\(b)","number":"AV-2026-00001","amount_minor":3000,"released_minor":0,
          "reason":"Erreur de tarif","issued_at":"2026-09-12T08:00:00Z"}]
        """)
        XCTAssertEqual(corrigee.deductions.map(\.libelle), ["Remise déjà comprise", "Avoir déduit"])
        XCTAssertEqual(corrigee.deductions.map(\.montant.texte), ["20,00\u{00A0}USD", "30,00\u{00A0}USD"])
        XCTAssertEqual(corrigee.libelleEtat, "À payer")

        let couverte = try facture(#""credited_minor":12000,"paid_minor":0,"balance_minor":0,"status":"paid""#)
        XCTAssertEqual(couverte.libelleEtat, "Soldée par avoir", "Personne n'a payé cette facture.")

        // Une API plus ancienne ne parle ni de remise ni d'avoir.
        let ancienne = try facture(#""paid_minor":12000,"balance_minor":0,"status":"paid""#)
        XCTAssertTrue(ancienne.deductions.isEmpty)
        XCTAssertEqual(ancienne.libelleEtat, "Payée")
    }

    func testLEmploiDuTempsTrouveLeProchainCours() throws {
        let semaine = try lire(EmploiDuTemps.self, """
        {"slots":[],"status":"published","published_at":"2026-09-01T00:00:00Z","entries":[
          {"id":"\(a)","slot_id":"\(a)","day_of_week":1,"start_time":"10:00","end_time":"10:50","subject":{"id":"\(a)","name":"Français"},
           "class":{"id":"\(b)","display_name":"1re A"},"teacher":{"id":"\(b)","display_name":"Kalala"},"room":null},
          {"id":"\(b)","slot_id":"\(b)","day_of_week":1,"start_time":"08:00","end_time":"09:40","subject":{"id":"\(b)","name":"Mathématiques"},
           "class":{"id":"\(b)","display_name":"1re A"},"teacher":{"id":"\(b)","display_name":"Kalala"},"room":{"id":"\(a)","name":"Salle 12"}}]}
        """)
        XCTAssertEqual(semaine.cours(duJour: 1).map(\.subject.name), ["Mathématiques", "Français"])
        XCTAssertEqual(semaine.joursOccupes, [1])
        let lundi = JourCalendaire("2026-10-19")!
        XCTAssertEqual(semaine.prochainCours(jour: lundi, heure: HeureLocale("09:00")!)?.cours.subject.name, "Mathématiques")
        XCTAssertEqual(semaine.prochainCours(jour: lundi, heure: HeureLocale("09:40")!)?.cours.subject.name, "Français")
        XCTAssertNil(semaine.prochainCours(jour: lundi, heure: HeureLocale("18:00")!), "La semaine suivante est au-delà de sept jours.")
        XCTAssertEqual(semaine.prochainCours(jour: lundi.ajoutant(jours: 2), heure: HeureLocale("08:00")!)?.jour, lundi.ajoutant(jours: 7))
        XCTAssertEqual(EmploiDuTemps.nomDuJour(1), "Lundi")
    }

    func testUneNotificationFamilialeMeneALaBonneRubrique() throws {
        func destination(_ type: String, lien: String?, donnees: String) throws -> DestinationNotification? {
            DestinationNotification(try lire(NotificationRecue.self, """
            {"id":"\(a)","notification_type":"\(type)","type_label":"T","category":"school","title":"T","body":"C",
             "link":\(lien.map { "\"\($0)\"" } ?? "null"),"data":\(donnees),"read_at":null,"created_at":"2026-10-17T08:00:00.123456Z"}
            """))
        }
        let enfant = UUID(uuidString: b)!
        let facture = try destination("invoice.issued", lien: "/famille/finances", donnees: #"{"student_id":"\#(b)","n":1,"x":[1]}"#)
        XCTAssertEqual(facture?.rubrique, .finances)
        XCTAssertEqual(facture?.enfant, enfant)
        let bulletin = try destination("reportcard.published", lien: "/famille/\(b)/bulletins", donnees: "{}")
        XCTAssertEqual(bulletin?.rubrique, .bulletins)
        XCTAssertEqual(bulletin?.enfant, enfant)
        let note = try destination("evaluation.published", lien: "/famille", donnees: "{}")
        XCTAssertEqual(note?.rubrique, .notes)
        XCTAssertNil(note?.enfant, "Une notification collective ne désigne aucun enfant.")
        XCTAssertNil(try destination("announcement.published", lien: "/famille", donnees: "{}"))
        XCTAssertNil(try destination("timetable.published", lien: "/scolarite/emploi-du-temps", donnees: "{}"), "Envoi au personnel.")
        XCTAssertNil(try destination("invoice.issued", lien: nil, donnees: "{}"))
    }

    func testLesDecimauxRefusentLesFormesAmbigues() throws {
        XCTAssertEqual(try lire([Decimale].self, #"["16.50", 7, "-2"]"#).map(\.valeur), [Decimal(string: "16.5")!, 7, -2])
        for texte in [#"["1,5"]"#, #"["1e3"]"#, #"[""]"#, #"["NaN"]"#] {
            XCTAssertThrowsError(try lire([Decimale].self, texte), texte)
        }
    }

    // MARK: Documents

    private func documents(_ serveur: ServeurSimule) async throws -> ServiceDocuments {
        let sessions = GestionnaireSession(client: Exemple.client(serveur), coffre: CoffreMemoire())
        try await sessions.ouvrir(Exemple.session(accesExpireLe: Date().addingTimeInterval(900)))
        return ServiceDocuments(
            client: ClientAuthentifie(client: Exemple.client(serveur), jetons: sessions),
            configuration: Exemple.configuration, transport: serveur
        )
    }

    func testUnPdfDirectEstEnregistreSousUnNomSur() async throws {
        let serveur = ServeurSimule { _, _ in .init(corps: Data("%PDF".utf8), entetes: ["Content-Type": "application/pdf"]) }
        let fichier = try await documents(serveur).telecharger(.document(UUID()), nom: "Bulletin 1er semestre/../../secret")
        XCTAssertEqual(fichier.nom, "Bulletin 1er semestre-------secret.pdf")
        XCTAssertEqual(fichier.donnees, Data("%PDF".utf8))
    }

    func testLUrlSigneeEstSuivieSansTransmettreLeJeton() async throws {
        let serveur = ServeurSimule { requete, _ in
            requete.url?.host == "stockage.test"
                ? .init(corps: Data("x".utf8), entetes: ["Content-Type": "image/png"])
                : .json(#"{"url":"https://stockage.test/a?sig=1","expires_in":60}"#, entetes: ["Content-Type": "application/json"])
        }
        let fichier = try await documents(serveur).telecharger(.document(UUID()), nom: "Carte")
        XCTAssertEqual(fichier.nom, "Carte.png")
        XCTAssertEqual(serveur.requetes.count, 2)
        XCTAssertNil(serveur.requetes[1].value(forHTTPHeaderField: "Authorization"))
    }

    func testUneUrlSigneeNonChiffreeEstRefusee() async throws {
        let serveur = ServeurSimule { _, _ in
            .json(#"{"url":"http://stockage.test/a","expires_in":60}"#, entetes: ["Content-Type": "application/json"])
        }
        await assertEchec(try await documents(serveur).telecharger(.document(UUID()), nom: "Reçu"), .illisible(statut: 200, reference: nil))
        XCTAssertEqual(serveur.requetes.count, 1)
    }
}

final class NavigationTests: XCTestCase {
    private let enseignant = ["academic.class.read", "attendance.read", "attendance.create", "grade.read", "grade.create"]

    func testChaqueRoleAAuPlusCinqOnglets() throws {
        let profils = try [
            ContratsTests.profil(roles: ["ENSEIGNANT"], permissions: enseignant, enseignant: true),
            ContratsTests.profil(roles: [], proprietaire: true),
            ContratsTests.profil(roles: ["PARENT"], tuteur: true),
            ContratsTests.profil(roles: ["ELEVE"], eleve: true),
            ContratsTests.profil(roles: ["SURVEILLANT"], permissions: ["attendance.read", "academic.class.read"]),
            ContratsTests.profil(roles: ["PERSONNEL"]),
        ]
        for profil in profils {
            for espace in NavigationParRole.espaces(profil) {
                let onglets = NavigationParRole.onglets(espace, profil)
                XCTAssertTrue((2...5).contains(onglets.count), "\(espace) : \(onglets)")
                XCTAssertEqual(Set(onglets).count, onglets.count)
                XCTAssertTrue(onglets.contains(.plus) || onglets.contains(.profil), "La déconnexion doit rester accessible.")
            }
        }
    }

    func testLesOngletsSuiventLesPermissions() throws {
        let complet = try ContratsTests.profil(roles: ["ENSEIGNANT"], permissions: enseignant, enseignant: true)
        XCTAssertEqual(NavigationParRole.onglets(.enseignant, complet), [.accueil, .classes, .presences, .notes, .plus])
        let sansNotes = try ContratsTests.profil(roles: ["ENSEIGNANT"], permissions: ["academic.class.read", "attendance.read"], enseignant: true)
        XCTAssertEqual(NavigationParRole.onglets(.enseignant, sansNotes), [.accueil, .classes, .presences, .plus])
    }

    func testUnModuleNonSouscritNAPasDOnglet() throws {
        let enseignantLimite = try ContratsTests.profil(
            roles: ["ENSEIGNANT"], permissions: enseignant, modules: ["school", "people", "staff", "attendance"], enseignant: true
        )
        XCTAssertEqual(NavigationParRole.onglets(.enseignant, enseignantLimite), [.accueil, .classes, .presences, .plus])
        let parentLimite = try ContratsTests.profil(roles: ["PARENT"], permissions: [], modules: ["family"], tuteur: true)
        XCTAssertEqual(NavigationParRole.onglets(.parent, parentLimite), [.accueil, .enfants, .notifications, .profil])
        let sansFamille = try ContratsTests.profil(roles: ["PARENT"], permissions: [], modules: ["school"], tuteur: true)
        XCTAssertEqual(NavigationParRole.espaces(sansFamille), [.consultation], "Pas d'espace où tout serait refusé.")
    }

    func testLesEcransHorsOngletsSuiventLeRoleLesDroitsEtLAbonnement() throws {
        // Droits réels des rôles fournis (migration 0012).
        let direction = ["academic.class.read", "attendance.read", "attendance.justify", "grade.read", "student.read", "timetable.read"]
        let directeur = try ContratsTests.profil(roles: ["DIRECTEUR"], permissions: direction, employe: true)
        XCTAssertEqual(
            NavigationParRole.ecrans(.direction, directeur),
            [.fichesDePaie, .justificatifs, .rechercheEleves, .ficheEleve, .emploisDuTemps]
        )
        let prefet = try ContratsTests.profil(roles: ["PREFET_ETUDES"], permissions: ["attendance.read", "student.read"])
        XCTAssertEqual(NavigationParRole.ecrans(.direction, prefet), [.rechercheEleves, .ficheEleve], "Il ne justifie pas les absences.")
        let discipline = try ContratsTests.profil(
            roles: ["DIRECTEUR_DISCIPLINES"], permissions: ["attendance.read", "attendance.justify", "student.read"], employe: true
        )
        XCTAssertEqual(NavigationParRole.ecrans(.surveillance, discipline), [.fichesDePaie, .justificatifs, .ficheEleve])
        let professeur = try ContratsTests.profil(
            roles: ["ENSEIGNANT"], permissions: enseignant + ["student.read", "timetable.read"], enseignant: true, employe: true
        )
        XCTAssertEqual(NavigationParRole.ecrans(.enseignant, professeur), [.fichesDePaie, .maSemaine, .notesACompleter], "Pas la fiche d'un élève.")
        let personnel = try ContratsTests.profil(roles: ["PERSONNEL"], employe: true)
        XCTAssertEqual(NavigationParRole.ecrans(.consultation, personnel), [.fichesDePaie], "Tout membre du personnel lit ses fiches.")

        let parent = try ContratsTests.profil(roles: ["PARENT"], permissions: ["student.read", "attendance.read", "invoice.read"], tuteur: true)
        XCTAssertEqual(NavigationParRole.ecrans(.parent, parent), [])
        let eleve = try ContratsTests.profil(roles: ["ELEVE"], permissions: ["student.read"], eleve: true)
        XCTAssertEqual(NavigationParRole.ecrans(.eleve, eleve), [])

        let abonnementReduit = try ContratsTests.profil(roles: ["DIRECTEUR"], permissions: direction, modules: ["school"], employe: true)
        XCTAssertEqual(NavigationParRole.ecrans(.direction, abonnementReduit), [])
        // Dans son espace Parent, un directeur ne traite pas les absences de son enfant.
        let directeurParent = try ContratsTests.profil(roles: ["DIRECTEUR", "PARENT"], permissions: direction, tuteur: true, employe: true)
        XCTAssertEqual(NavigationParRole.ecrans(.parent, directeurParent), [.fichesDePaie])
        XCTAssertTrue(NavigationParRole.peutOuvrir(.justificatifs, directeurParent), "La notification s'ouvre depuis son espace Parent.")
        XCTAssertFalse(NavigationParRole.peutOuvrir(.justificatifs, prefet), "Un droit absent le reste.")
    }

    func testUneNotificationDuPersonnelDesigneSonEcran() throws {
        func ecran(_ type: String, _ lien: String) throws -> Ecran? {
            Ecran(try CodageJson.decoder(NotificationRecue.self, depuis: Data("""
            {"id":"01900000-0000-7000-8000-0000000000aa","notification_type":"\(type)","title":"T","body":"C","link":"\(lien)",
             "data":{},"read_at":null,"created_at":"2026-10-17T08:00:00Z"}
            """.utf8)))
        }
        XCTAssertEqual(try ecran("payroll.payslip_available", "/compte/fiches-de-paie"), .fichesDePaie)
        XCTAssertEqual(
            try ecran("attendance.justification_submitted", "/scolarite/presences?onglet=justificatifs&status=pending"), .justificatifs
        )
        XCTAssertNil(try ecran("attendance.absence", "/famille/x?onglet=absences"))
        XCTAssertNil(try ecran("assignment.changed", "/scolarite/classes/x"))
    }

    func testUnParentNaQueLesOngletsFamiliaux() throws {
        let parent = try ContratsTests.profil(roles: ["PARENT"], permissions: ["student.read", "attendance.read", "grade.read"], tuteur: true)
        XCTAssertEqual(NavigationParRole.espaces(parent), [.parent])
        XCTAssertEqual(NavigationParRole.onglets(.parent, parent), [.accueil, .enfants, .paiements, .notifications, .profil])
    }

    func testUnEnseignantParentPasseDUnEspaceALAutre() throws {
        let profil = try ContratsTests.profil(roles: ["ENSEIGNANT", "PARENT"], permissions: enseignant, enseignant: true, tuteur: true)
        XCTAssertEqual(NavigationParRole.espaces(profil), [.enseignant, .parent])
        XCTAssertEqual(NavigationParRole.espaceActif(profil, memorise: .parent), .parent)
        XCTAssertEqual(NavigationParRole.espaceActif(profil, memorise: .direction), .enseignant, "Un espace perdu n'est pas rouvert.")
        XCTAssertEqual(NavigationParRole.espaceActif(profil, memorise: nil), .enseignant)
    }

    func testUnCompteSansRoleResteUtilisable() throws {
        let profil = try ContratsTests.profil(roles: ["PERSONNEL"])
        XCTAssertEqual(NavigationParRole.espaces(profil), [.consultation])
        XCTAssertEqual(NavigationParRole.onglets(.consultation, profil), [.accueil, .notifications, .profil])
    }

    /// Comptable, bibliothécaire : au lieu d'un accueil vide, où se fait leur travail.
    func testUnRoleSansEcranSaitOuSeFaitSonTravail() throws {
        let comptable = try ContratsTests.profil(roles: ["COMPTABLE"], permissions: ["academic.class.read", "invoice.read"], employe: true)
        XCTAssertEqual(NavigationParRole.espaces(comptable), [.consultation])
        XCTAssertEqual(NavigationParRole.onglets(.consultation, comptable), [.accueil, .notifications, .classes, .profil])
        XCTAssertEqual(
            NavigationParRole.travailSurLeSite(comptable),
            "Votre travail (COMPTABLE) se fait sur le site de l’école, depuis un ordinateur."
        )
        let deux = try ContratsTests.profil(roles: ["COMPTABLE", "CAISSIER", "SECRETAIRE"])
        XCTAssertTrue(NavigationParRole.travailSurLeSite(deux).hasPrefix("Votre travail (COMPTABLE, CAISSIER et SECRETAIRE) se fait"))
        XCTAssertTrue(NavigationParRole.travailSurLeSite(try ContratsTests.profil(roles: [])).hasPrefix("Votre travail se fait"))
    }

    /// L'abonnement d'une école peut ne pas avoir l'espace des familles : un parent n'a pas de « travail » sur le site.
    func testUnParentSansEspaceDesFamillesSaitAQuiSAdresser() throws {
        for role in ["PARENT", "ELEVE"] {
            let profil = try ContratsTests.profil(
                roles: [role], permissions: ["student.read"], modules: ["school", "people"], tuteur: role == "PARENT", eleve: role == "ELEVE"
            )
            XCTAssertEqual(NavigationParRole.espaces(profil), [.consultation])
            XCTAssertEqual(
                NavigationParRole.travailSurLeSite(profil),
                "Votre école n’a pas encore ouvert l’espace des familles. Adressez-vous à son secrétariat."
            )
        }
        let comptable = try ContratsTests.profil(roles: ["COMPTABLE", "PARENT"], modules: ["school", "people"], tuteur: true)
        XCTAssertTrue(NavigationParRole.travailSurLeSite(comptable).hasPrefix("Votre travail (COMPTABLE) se fait"))
    }
}
