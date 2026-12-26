import XCTest
#if canImport(FoundationNetworking)
import FoundationNetworking
#endif
@testable import SaasKit

/// L'appel de la journée, d'une demi-journée ou d'un cours (FR-ATT-001), et sa correction (FR-ATT-004).
final class AppelsTests: XCTestCase {
    private let horloge = HorlogeSimulee()
    private let stockage = StockageMemoire()
    private let jour = JourCalendaire("2026-10-05")!
    private let creneau = UUID(uuidString: "01900000-0000-7000-8000-0000000000c1")!
    private let ancienCreneau = UUID(uuidString: "01900000-0000-7000-8000-0000000000c9")!

    private func lire<T: Decodable>(_ type: T.Type, _ json: String) throws -> T {
        try CodageJson.decoder(type, depuis: Data(json.utf8))
    }

    private func seance(_ moment: MomentAppel) -> SeanceAppel {
        SeanceAppel.pour(moment, classe: Appel.classe, date: jour) ?? .cours(classe: Appel.classe, date: jour, creneau: creneau)
    }

    /// Feuille d'un jour, telle que le serveur la résume.
    private func feuille(
        _ moment: MomentAppel, _ etat: String = "submitted", presents: Int = 26, absents: Int = 1, retards: Int = 1,
        creneau: UUID? = nil, debut: String = "07:30"
    ) -> String {
        let (type, demi): (String, String)
        switch moment {
        case .journee: (type, demi) = ("daily", "null")
        case .matin: (type, demi) = ("half_day", "\"morning\"")
        case .apresMidi: (type, demi) = ("half_day", "\"afternoon\"")
        case .cours: (type, demi) = ("course", "null")
        }
        let cours = moment == .cours
        return """
        {"id":"\(UUID().texteApi)","status":"\(etat)","session_type":"\(type)","half_day":\(demi),
         "slot_id":\(cours ? "\"\((creneau ?? self.creneau).texteApi)\"" : "null"),"slot_label":\(cours ? "\"1re heure\"" : "null"),
         "start_time":\(cours ? "\"\(debut)\"" : "null"),"end_time":null,"subject_name":\(cours ? "\"Mathématiques\"" : "null"),
         "present":\(presents),"absent":\(absents),"justified":0,"late":\(retards),"submitted_at":null}
        """
    }

    private func classe(_ feuilles: [String], quotidienne: String? = nil) throws -> ClasseDuJour {
        try lire(ClasseDuJour.self, """
        {"class":{"id":"\(Appel.classe.texteApi)","display_name":"1re A"},"student_count":28,"can_record":true,
         "session":\(quotidienne ?? "null"),"sessions":[\(feuilles.joined(separator: ","))]}
        """)
    }

    // MARK: Journée et demi-journées

    func testChaqueMomentDesigneSaFeuille() {
        XCTAssertEqual(MomentAppel.allCases.map(\.libelle), ["Journée", "Matin", "Après-midi", "Cours"])
        XCTAssertEqual(MomentAppel.allCases.map { seance($0).sessionType }, ["daily", "half_day", "half_day", "course"])
        XCTAssertEqual(MomentAppel.allCases.map { seance($0).halfDay }, [nil, "morning", "afternoon", nil])
        XCTAssertEqual(MomentAppel.allCases.map { seance($0).slotId }, [nil, nil, nil, creneau])
        XCTAssertEqual(MomentAppel.allCases.map { seance($0).moment }, MomentAppel.allCases)
        XCTAssertNil(SeanceAppel.pour(.cours, classe: Appel.classe, date: jour), "Un cours se désigne par son créneau.")
        // L'habitude « demi-journée » suit l'heure ; les autres ne changent pas.
        let (matin, midi) = (HeureLocale("07:40")!, HeureLocale("13:10")!)
        XCTAssertEqual(MomentAppel.apresMidi.actuel(a: matin), .matin)
        XCTAssertEqual(MomentAppel.matin.actuel(a: midi), .apresMidi)
        XCTAssertEqual([MomentAppel.journee, .cours].map { $0.actuel(a: midi) }, [.journee, .cours])
    }

    func testLesFeuillesDuMatinEtDeLApresMidiSontLues() throws {
        let classe = try classe([feuille(.matin), feuille(.apresMidi, "open", absents: 0)])
        XCTAssertNil(classe.session)
        XCTAssertEqual(classe.feuille(seance(.matin))?.bilan, "1 absent, 1 retard")
        XCTAssertEqual(classe.feuille(seance(.apresMidi))?.status, .ouverte)
        XCTAssertNil(classe.feuille(seance(.journee)))

        let couvrent = classe.appelsQuiRecouvrent(seance(.journee))
        XCTAssertEqual(ClasseDuJour.dejaAppelee(couvrent), "Déjà appelée : matin. Appel commencé : après-midi")
        let validees = [feuille(.matin), feuille(.apresMidi, absents: 0)]
        XCTAssertEqual(ClasseDuJour.dejaAppelee(try self.classe(validees).appelsQuiRecouvrent(seance(.journee))), "Déjà appelée : matin, après-midi")
    }

    /// Ouvrir une classe suffit à créer sa feuille. Tant que personne n'y a rien noté, rien n'est fait ; tant
    /// qu'elle n'est pas validée, elle ne compte pas et les parents ne sont pas prévenus.
    func testUneFeuilleSeulementOuverteNEstPasUnAppelFait() throws {
        let vide = feuille(.journee, "open", presents: 0, absents: 0, retards: 0)
        XCTAssertEqual(try classe([vide], quotidienne: vide).appelsQuiRecouvrent(seance(.matin)), [])
        let matinVide = feuille(.matin, "open", presents: 0, absents: 0, retards: 0)
        XCTAssertEqual(try classe([matinVide]).appelsQuiRecouvrent(seance(.journee)), [])

        let commencee = feuille(.journee, "open")
        let couvrent = try classe([commencee], quotidienne: commencee).appelsQuiRecouvrent(seance(.matin))
        XCTAssertEqual(ClasseDuJour.dejaAppelee(couvrent), "Appel commencé : journée")
    }

    func testUnAppelFaitSurLeSiteNEnFaitPasCreerUnSecond() throws {
        let parJournee = try classe([feuille(.journee)], quotidienne: feuille(.journee))
        XCTAssertEqual(parJournee.appelsQuiRecouvrent(seance(.matin)).map(\.moment), [.journee])
        XCTAssertEqual(parJournee.appelsQuiRecouvrent(seance(.journee)), [], "C'est la feuille demandée : elle se rouvre.")
        XCTAssertEqual(parJournee.appelsQuiRecouvrent(seance(.cours)), [], "Un cours s'appelle toujours à part.")

        let parCours = try classe([
            feuille(.cours), feuille(.cours, creneau: ancienCreneau, debut: "08:20"), feuille(.cours, "open", creneau: UUID()),
        ])
        let couvrent = parCours.appelsQuiRecouvrent(seance(.journee))
        XCTAssertEqual(ClasseDuJour.dejaAppelee(couvrent), "Déjà appelée : 2 cours", "Un cours seulement ouvert ne couvre rien.")
        XCTAssertEqual(couvrent.first?.titre, "Mathématiques, 1re heure, 07:30")
        XCTAssertEqual(parCours.feuille(seance(.cours))?.slotId, creneau)
    }

    func testUneApiPlusAncienneNeDonneQueLaJournee() throws {
        let ancienne = try lire(ClasseDuJour.self, """
        {"class":{"id":"\(Appel.classe.texteApi)","display_name":"1re A"},"student_count":28,
         "session":{"id":"\(UUID().texteApi)","status":"submitted","present":27,"absent":1,"late":0,"submitted_at":null}}
        """)
        XCTAssertEqual(ancienne.feuille(seance(.journee))?.moment, .journee)
        XCTAssertEqual(ancienne.appelsQuiRecouvrent(seance(.matin)).count, 1)
    }

    // MARK: Cours

    /// Réponse de `GET /attendance/lessons` : le sien, celui d'un collègue, et un cours dont l'heure a changé
    /// depuis son appel.
    private var journeeDeCours: String {
        """
        {"date":"2026-10-05","today":"2026-10-05","items":[
          {"class":{"id":"\(Appel.classe.texteApi)","display_name":"1re A"},"slot":{"id":"\(creneau.texteApi)","label":"1re heure","start_time":"07:30","end_time":"08:20"},
           "subject":{"id":"\(creneau.texteApi)","name":"Mathématiques"},"teacher":{"id":"\(creneau.texteApi)","display_name":"Kalala Grâce"},
           "room":{"id":"\(creneau.texteApi)","name":"Salle 4"},"mine":true,"student_count":28,"can_record":true,"session":null},
          {"class":{"id":"\(Appel.classe.texteApi)","display_name":"1re A"},"slot":{"id":"\(UUID().texteApi)","label":"2e heure","start_time":"08:20","end_time":"09:10"},
           "subject":{"id":"\(creneau.texteApi)","name":"Informatique"},"teacher":{"id":"\(creneau.texteApi)","display_name":"Ngoy Henri"},
           "room":null,"mine":false,"student_count":28,"can_record":false,"session":null},
          {"class":{"id":"\(Appel.classe.texteApi)","display_name":"1re A"},"slot":{"id":"\(creneau.texteApi)","label":"3e heure","start_time":"09:30","end_time":"10:20"},
           "subject":null,"teacher":null,"room":null,"mine":true,"student_count":28,"can_record":true,
           "session":\(feuille(.cours, "open", creneau: ancienCreneau))}],
         "classes_without_timetable":[\((1...7).map { #"{"id":"\#(UUID().texteApi)","display_name":"\#($0)e B"}"# }.joined(separator: ","))]}
        """
    }

    func testLesCoursDuJourDisentQuiPeutEnFaireLAppel() throws {
        let journee = try lire(JourneeDeCours.self, journeeDeCours)
        XCTAssertEqual(journee.lesSiens.map(\.matiere), ["Mathématiques", "Cours"], "Ses cours d'abord ; une matière peut manquer.")
        XCTAssertEqual(journee.items.map(\.estAppelable), [true, false, true])
        XCTAssertEqual(journee.items[0].detail, "1re A · 1re heure, 07:30 – 08:20 · Salle 4")
        XCTAssertEqual(journee.items[1].detail, "1re A · 2e heure, 08:20 – 09:10 · Ngoy Henri", "Un collègue se nomme.")
        XCTAssertEqual(journee.items[0].titre, "Mathématiques, 1re heure, 07:30")
        XCTAssertEqual(journee.items.map { $0.aLieu(a: HeureLocale("08:20")!) }, [false, true, false])
        XCTAssertEqual(journee.classesSansEmploi, "1e B, 2e B, 3e B, 4e B, 5e B et 2 autres")
        // Un surveillant n'enseigne pas : il voit tous les cours.
        let sansLesSiens = JourneeDeCours(date: jour, items: [journee.items[1]], classesWithoutTimetable: [])
        XCTAssertEqual(sansLesSiens.lesSiens.count, 1)
        XCTAssertNil(sansLesSiens.classesSansEmploi)
    }

    func testUneFeuilleDeCoursSeRouvreMemeSiLHoraireADecale() throws {
        let cours = try lire(JourneeDeCours.self, journeeDeCours).items
        XCTAssertEqual(cours[0].seance(le: jour).slotId, creneau)
        XCTAssertEqual(cours[2].seance(le: jour).slotId, ancienCreneau, "Le nouveau créneau créerait une seconde feuille.")
    }

    private func presences(_ serveur: ServeurSimule) async throws -> (service: ServicePresences, copie: CopieHorsLigne, lecteur: LecteurApi) {
        let sessions = GestionnaireSession(client: Exemple.client(serveur), coffre: CoffreMemoire(), horloge: horloge.lecture)
        try await sessions.ouvrir(Exemple.session(accesExpireLe: horloge.maintenant.addingTimeInterval(7 * 86_400)))
        let client = ClientAuthentifie(client: Exemple.client(serveur), jetons: sessions)
        let cache = CacheLecture(stockage: stockage)
        let copie = CopieHorsLigne(client: client, stockage: StockageMemoire(), horloge: horloge.lecture)
        let lecteur = LecteurApi(client: client, cache: cache, horloge: horloge.lecture)
        return (ServicePresences(client: client, lecteur: lecteur, cache: cache, copie: copie, horloge: horloge.lecture), copie, lecteur)
    }

    func testLesCoursSeDemandentPourLeJourChoisi() async throws {
        let corps = journeeDeCours
        let serveur = ServeurSimule { _, _ in .json(corps) }
        let lue = try await presences(serveur).service.cours(jour).charger()
        XCTAssertEqual(lue.valeur.items.count, 3)
        XCTAssertEqual(serveur.requetes.map { $0.url?.path }, ["/api/v1/attendance/lessons"])
        XCTAssertEqual(serveur.requetes.first?.url?.query, "date=2026-10-05")
    }

    /// Un jour jamais ouvert, sans réseau : l'emploi du temps gardé donne les cours, la copie donne les élèves.
    func testSansReseauLesCoursViennentDeLEmploiDuTempsGarde() async throws {
        let (classe, creneau) = (Appel.classe.texteApi, creneau.texteApi)
        let serveur = ServeurSimule { _, _ in throw URLError(.notConnectedToInternet) }
        let (service, copie, lecteur) = try await presences(serveur)
        await assertEchec(try await service.cours(jour).charger(), .horsLigne)

        serveur.repondre { requete, _ in
            .json(requete.url?.path == "/api/v1/timetable/me" ? Self.semaine(classe, creneau) : Self.tirage(classe, creneau))
        }
        _ = try await ServiceScolarite(lecteur: lecteur).monEmploiDuTemps().charger()
        try await copie.actualiser()
        serveur.repondre { _, _ in throw URLError(.notConnectedToInternet) }

        let lundi = try await service.cours(jour).charger()
        XCTAssertTrue(lundi.provientDuCache)
        XCTAssertEqual(lundi.valeur.items.map(\.matiere), ["Mathématiques"], "Sans créneau, un cours ne peut pas être appelé.")
        XCTAssertEqual(lundi.valeur.items.first?.studentCount, 1)
        XCTAssertEqual(lundi.valeur.items.first?.estAppelable, true)
        XCTAssertNil(lundi.valeur.items.first?.session)
        let suivant = try await service.cours(jour.ajoutant(jours: 7)).charger()
        XCTAssertEqual(suivant.valeur.items.first?.session?.bilan, "1 absent, 0 retard")

        // La feuille de ce cours s'ouvre aussi sans réseau.
        let feuille = try await service.ouvrir(XCTUnwrap(suivant.valeur.items.first).seance(le: jour.ajoutant(jours: 7)))
        XCTAssertEqual(feuille.etat, .transmise)
        XCTAssertEqual(feuille.lignes.map(\.status), [.absent])
    }

    private static func semaine(_ classe: String, _ creneau: String) -> String {
        """
        {"slots":[],"status":"published","entries":[
          {"id":"\(creneau)","slot_id":"\(creneau)","day_of_week":1,"start_time":"07:30","end_time":"08:20","subject":{"id":"\(creneau)","name":"Mathématiques"},
           "class":{"id":"\(classe)","display_name":"1re A"},"teacher":{"id":"\(creneau)","display_name":"Kalala Grâce"},"room":null},
          {"id":"\(classe)","slot_id":null,"day_of_week":1,"start_time":"09:30","end_time":"10:20","subject":{"id":"\(creneau)","name":"Étude"},
           "class":{"id":"\(classe)","display_name":"1re A"},"teacher":null,"room":null}]}
        """
    }

    private static func tirage(_ classe: String, _ creneau: String) -> String {
        """
        {"cursor":"c1","has_more":false,"revoked":false,"classes":[{"id":"\(classe)","display_name":"1re A","status":"active","courses":[]}],
         "students":[{"enrollment_id":"\(Appel.inscription(1).texteApi)","class_id":"\(classe)","gender":"F","active":true,
                      "student":{"id":"\(Appel.inscription(1).texteApi)","matricule":"ELV-1","display_name":"Kabila Aline"}}],
         "evaluations":[],"marks":[],"deleted":[],
         "sessions":[{"id":"\(creneau)","class_id":"\(classe)","date":"2026-10-12","session_type":"course","half_day":null,"slot_id":"\(creneau)","status":"submitted"}],
         "attendance":[{"class_id":"\(classe)","date":"2026-10-12","session_type":"course","half_day":null,"slot_id":"\(creneau)",
                        "enrollment_id":"\(Appel.inscription(1).texteApi)","status":"absent","minutes_late":null,"note":null,"version":1}]}
        """
    }

    func testPendantUnCoursLAppelSuitLHabitudeDeLEcole() throws {
        let cours = try lire(EmploiDuTemps.self, Self.semaine(Appel.classe.texteApi, creneau.texteApi)).entries
        XCTAssertEqual(SeanceAppel.pendant(cours[0], .journee, date: jour), seance(.journee))
        XCTAssertEqual(SeanceAppel.pendant(cours[0], .apresMidi, date: jour), seance(.matin), "Un cours de 07:30 se compte le matin.")
        XCTAssertEqual(SeanceAppel.pendant(cours[0], .cours, date: jour), seance(.cours))
        XCTAssertNil(SeanceAppel.pendant(cours[1], .cours, date: jour))
    }

    // MARK: File hors ligne

    private func saisie(_ seance: SeanceAppel, _ statut: StatutPresence, motif: String? = nil, base: Int? = nil) -> FileSaisies.Nouvelle {
        .init(
            contenu: .presence(SaisiePresence(seance: seance, enrollmentId: Appel.inscription(1), status: statut, reason: motif)),
            versionDeBase: base, eleve: "Élève 1"
        )
    }

    private func ouvrirLaFile() -> FileSaisies {
        FileSaisies(stockage: stockage, proprietaire: Appel.proprietaire, horloge: horloge.lecture)
    }

    /// Absent le matin, présent à la 2e heure : deux saisies, jamais un conflit entre elles.
    func testDeuxAppelsDuMemeEleveLeMemeJourNeSEcrasentPas() async throws {
        let file = ouvrirLaFile()
        try await file.enregistrer([saisie(seance(.matin), .absent)], sujet: "Matin")
        try await file.enregistrer([saisie(seance(.cours), .present)], sujet: "Cours")
        try await file.enregistrer([saisie(.cours(classe: Appel.classe, date: jour, creneau: ancienCreneau), .retard)], sujet: "Cours")
        let etat = await file.courant
        XCTAssertEqual(etat.saisies.map(\.contenu.texte), ["Absent", "Présent", "Retard"])
        let lot = try await file.prendreLot(maximum: 10)
        XCTAssertEqual(lot.count, 3, "Aucune n'attend le sort d'une autre.")
        let matin = AppelEnCours(seance: seance(.matin), feuille: [ligne(nil)], file: etat)
        let cours = AppelEnCours(seance: seance(.cours), feuille: [ligne(nil)], file: etat)
        XCTAssertEqual([matin, cours].map { $0.lignes[0].valeur.statut }, [.absent, .present])
    }

    private func ligne(_ statut: StatutPresence?, version: Int? = nil) -> FeuilleAppel.Ligne {
        FeuilleAppel.Ligne(
            enrollmentId: Appel.inscription(1), student: ReferenceEleve(id: Appel.inscription(1), matricule: nil, displayName: "Élève 1"),
            status: statut, minutesLate: nil, note: nil, version: version
        )
    }

    private func moteur(_ serveur: ServeurSimule, _ file: FileSaisies) async throws -> MoteurSynchronisation {
        let sessions = GestionnaireSession(client: Exemple.client(serveur), coffre: CoffreMemoire(), horloge: horloge.lecture)
        try await sessions.ouvrir(Exemple.session(accesExpireLe: horloge.maintenant.addingTimeInterval(7 * 86_400)))
        let client = ClientAuthentifie(client: Exemple.client(serveur), jetons: sessions)
        return MoteurSynchronisation(client: client, file: file, horloge: horloge.lecture, alea: { 1 })
    }

    private static func toutAccepter(_ requete: URLRequest) -> ServeurSimule.Reponse {
        switch requete.url?.path {
        case "/api/v1/sync/push":
            let mutations = requete.corpsJson["mutations"] as? [[String: Any]] ?? []
            let resultats = mutations.map { #"{"client_mutation_id":"\#($0["client_mutation_id"] as? String ?? "")","status":"applied","version":1}"# }
            return .json(#"{"results":[\#(resultats.joined(separator: ","))]}"#)
        default:
            return .json(#"{"id":"01900000-0000-7000-8000-00000000005e","status":"open"}"#)
        }
    }

    func testUnAppelDeCoursPartAvecSonCreneauPuisSeValide() async throws {
        let serveur = ServeurSimule { requete, _ in Self.toutAccepter(requete) }
        let file = ouvrirLaFile()
        try await file.enregistrer([saisie(seance(.cours), .absent)], sujet: "Cours", transmettre: seance(.cours))
        let bilan = try await moteur(serveur, file).synchroniser()
        XCTAssertNil(bilan.erreur)

        let mutations = try XCTUnwrap(serveur.requetes(vers: "/api/v1/sync/push").first?.corpsJson["mutations"] as? [[String: Any]])
        let charge = try XCTUnwrap(mutations.first?["payload"] as? [String: Any])
        XCTAssertEqual(charge["session_type"] as? String, "course")
        XCTAssertEqual(charge["slot_id"] as? String, creneau.texteApi)
        XCTAssertNil(charge["half_day"], "Le serveur refuse une demi-journée pour un cours.")
        XCTAssertNil(charge["reason"], "Un premier appel n'a rien à expliquer.")
        let ouverture = try XCTUnwrap(serveur.requetes(vers: "/api/v1/attendance/sessions").first).corpsJson as? [String: String]
        XCTAssertEqual(ouverture, [
            "class_id": Appel.classe.texteApi, "date": "2026-10-05", "session_type": "course", "slot_id": creneau.texteApi,
        ])
        XCTAssertEqual(serveur.requetes.last?.url?.path, "/api/v1/attendance/sessions/01900000-0000-7000-8000-00000000005e/submit")
    }

    // MARK: Correction (BR-ATT-04)

    func testUneCorrectionPorteSonMotifJusquAuServeur() async throws {
        var appel = AppelEnCours(seance: seance(.journee), feuille: [ligne(.present, version: 2)], file: EtatFile())
        appel.definir(.absent, pour: Appel.inscription(1))
        XCTAssertEqual(appel.nombreDeChangements, 1)
        let motif = try XCTUnwrap(AppelEnCours.motif("  Parti à la 2e heure \n"))
        let serveur = ServeurSimule { requete, _ in Self.toutAccepter(requete) }
        let file = ouvrirLaFile()
        try await file.enregistrer(appel.aEnregistrer(motif: motif), sujet: "Présences")
        _ = try await moteur(serveur, file).synchroniser()
        let mutations = try XCTUnwrap(serveur.requetes.first?.corpsJson["mutations"] as? [[String: Any]])
        XCTAssertEqual(mutations.first?["base_version"] as? Int, 2)
        XCTAssertEqual((mutations.first?["payload"] as? [String: Any])?["reason"] as? String, "Parti à la 2e heure")
    }

    func testUnMotifTropCourtOuTropLongSuitLesBornesDuServeur() {
        XCTAssertNil(AppelEnCours.motif("  ok "))
        XCTAssertEqual(AppelEnCours.motif("bus"), "bus")
        XCTAssertEqual(AppelEnCours.motif(String(repeating: "é", count: 900))?.count, 500)
    }

    func testAnnulerUneCorrectionRendLaFeuilleDuServeur() {
        var appel = AppelEnCours(seance: seance(.journee), feuille: [ligne(.present, version: 2)], file: EtatFile())
        appel.definir(.absent, pour: Appel.inscription(1))
        appel.abandonnerLesChangements()
        XCTAssertFalse(appel.estModifie)
        XCTAssertEqual(appel.lignes[0].valeur.statut, .present)
        XCTAssertTrue(appel.aEnregistrer(motif: "Erreur de ligne").isEmpty)
    }

    /// La feuille gardée date d'avant la validation : sans cette trace, une correction partirait sans motif.
    func testLAppareilSeSouvientDesAppelsQuIlAValides() async throws {
        let serveur = ServeurSimule { requete, _ in Self.toutAccepter(requete) }
        let file = ouvrirLaFile()
        try await file.enregistrer([saisie(seance(.matin), .present)], sujet: "Matin", transmettre: seance(.matin))
        var etat = await file.courant
        XCTAssertFalse(etat.estValidee(seance(.matin)), "En attente d'envoi, l'appel n'est pas encore validé.")
        _ = try await moteur(serveur, file).synchroniser()
        etat = await file.courant
        XCTAssertTrue(etat.estValidee(seance(.matin)))
        XCTAssertFalse(etat.estValidee(seance(.journee)))
        XCTAssertTrue(etat.estAJour, "Cette trace n'est pas un travail en attente.")

        let relancee = await ouvrirLaFile().courant
        XCTAssertTrue(relancee.estValidee(seance(.matin)))
        horloge.avancer(60 * 86_400)
        let ancienne = await ouvrirLaFile().courant
        XCTAssertFalse(ancienne.estValidee(seance(.matin)), "La trace ne s'allonge pas toute l'année.")
    }

    /// Un élève en retard arrive pendant que la validation part : le noter corrige déjà un appel validé.
    func testUnePresenceChangeePendantLaValidationAttendSonMotif() async throws {
        let file = ouvrirLaFile()
        let (matin, retard) = (seance(.matin), saisie(seance(.matin), .retard))
        let serveur = ServeurSimule { requete, _ in
            if requete.url?.path.hasSuffix("/submit") == true {
                try await file.enregistrer([retard], sujet: "Matin", transmettre: matin)
            }
            return Self.toutAccepter(requete)
        }
        try await file.enregistrer([saisie(matin, .absent)], sujet: "Matin", transmettre: matin)
        let moteur = try await moteur(serveur, file)
        _ = await moteur.synchroniser()
        _ = await moteur.synchroniser(forcer: true)
        XCTAssertEqual(serveur.requetes(vers: "/api/v1/sync/push").count, 1, "Sans motif, la correction ne part pas.")
        let etat = await file.courant
        XCTAssertTrue(etat.estValidee(matin))
        let retenue = try XCTUnwrap(etat.aTraiter.first)
        XCTAssertEqual(retenue.contenu.texte, "Retard")
        XCTAssertTrue(MessagesSynchronisation.refus(retenue.codeErreur, matin).contains("dites pourquoi"))

        try await file.renvoyer(retenue.id, motif: "Arrivé à 8 h")
        _ = await moteur.synchroniser(forcer: true)
        let mutations = serveur.requetes(vers: "/api/v1/sync/push").last?.corpsJson["mutations"] as? [[String: Any]]
        let charge = try XCTUnwrap(mutations?.first?["payload"] as? [String: Any])
        XCTAssertEqual(charge["status"] as? String, "late")
        XCTAssertEqual(charge["reason"] as? String, "Arrivé à 8 h")
    }

    func testUnAppelNonTransmisParChoixNEstPasTenuPourValide() async throws {
        let file = ouvrirLaFile()
        try await file.enregistrer([saisie(seance(.matin), .present)], sujet: "Matin", transmettre: seance(.matin))
        var etat = await file.courant
        try await file.abandonner(transmission: XCTUnwrap(etat.transmissions.first).id)
        etat = await file.courant
        XCTAssertFalse(etat.estValidee(seance(.matin)))
    }

    func testLesSaisiesDUneVersionPlusAncienneSeRelisent() async throws {
        let file = ouvrirLaFile()
        try await file.enregistrer([saisie(seance(.matin), .absent)], sujet: "Matin")
        let ecrit = try XCTUnwrap(stockage.lire(FileSaisies.fichier))
        var ancien = try XCTUnwrap(JSONSerialization.jsonObject(with: ecrit) as? [String: Any])
        XCTAssertNil(ancien["validees"], "Rien n'est écrit tant que rien n'est validé.")
        ancien["validees"] = nil
        try stockage.ecrire(JSONSerialization.data(withJSONObject: ancien), nom: FileSaisies.fichier)
        let relue = ouvrirLaFile()
        let illisible = await relue.contientUnFichierIllisible
        XCTAssertFalse(illisible)
        let nombre = await relue.courant.enAttente.count
        XCTAssertEqual(nombre, 1)
    }

    /// Le site a validé l'appel pendant que le téléphone était hors ligne : garder sa valeur est une correction.
    func testGarderSaValeurApresUnConflitPeutPorterUnMotif() async throws {
        let file = ouvrirLaFile()
        try await file.enregistrer([saisie(seance(.journee), .absent, base: 1)], sujet: "Journée")
        let lot = try await file.prendreLot(maximum: 10)
        let resultat = try lire(ResultatPush.self, """
        {"client_mutation_id":"\(lot[0].id.texteApi)","status":"conflict","code":"VERSION_CONFLICT",
         "server":{"status":"absent","note":"Certificat reçu","version":4}}
        """)
        // Même statut, mais la remarque du collègue n'est pas opposée à une saisie qui n'en porte pas.
        try await file.appliquer([resultat], lot: lot)
        let reglee = await file.courant.saisies.first
        XCTAssertEqual(reglee?.etat, .synchronisee)

        try await file.enregistrer([saisie(seance(.journee), .present)], sujet: "Journée")
        let second = try await file.prendreLot(maximum: 10)
        try await file.appliquer([lire(ResultatPush.self, """
        {"client_mutation_id":"\(second[0].id.texteApi)","status":"conflict","code":"VERSION_CONFLICT",
         "server":{"status":"absent","note":"Certificat reçu","version":5}}
        """)], lot: second)
        let etat = await file.courant
        let conflit = try XCTUnwrap(etat.aTraiter.first)
        XCTAssertEqual(conflit.motsDifferents?.sien, "Aucun")
        XCTAssertEqual(conflit.motsDifferents?.serveur, "Certificat reçu")
        try await file.renvoyer(conflit.id, motif: "Revenu à 8 h")
        let renvoi = try await file.prendreLot(maximum: 10)
        guard case .presence(let presence)? = renvoi.first?.contenu else { return XCTFail("Une présence était attendue.") }
        XCTAssertEqual(presence.reason, "Revenu à 8 h")
        XCTAssertEqual(presence.status, .present)
        XCTAssertEqual(renvoi.first?.versionDeBase, 5)
    }

    func testLAppelDuCoursDUnCollegueSeRefuseAvecSaRaison() {
        XCTAssertEqual(MessagesSynchronisation.refus(.interdit, seance(.cours)), "Ce cours ne vous est pas affecté : vous pouvez lire son appel, pas le faire.")
        XCTAssertTrue(MessagesSynchronisation.refus(.interdit, seance(.journee)).hasPrefix("Votre rôle ne permet pas"))
        XCTAssertEqual(saisie(seance(.cours), .absent).contenu.seance, seance(.cours))
        XCTAssertNil(Appel.note(1, "12").contenu.seance)
    }

    func testUnAppelRefuseALOuvertureDitSaRaison() {
        for (code, extrait) in [
            ("ATTENDANCE_PERIOD_CLOSED", "période"), ("ATTENDANCE_DATE_OUT_OF_YEAR", "en dehors de l’année"), ("ATTENDANCE_DATE_FUTURE", "à venir"),
        ] {
            let texte = MessagesErreur.texte(RefusApi(statut: 422, code: CodeErreur(rawValue: code)))
            XCTAssertTrue(texte.contains(extrait), texte)
        }
    }
}
