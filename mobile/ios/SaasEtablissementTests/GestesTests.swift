@testable import SaasKit
import SwiftUI
import XCTest
#if canImport(FoundationNetworking)
import FoundationNetworking
#endif
@testable import SaasEtablissement

/// Ce que les écrans font des gestes d'une personne : appel et correction, note commentée, mot de passe,
/// notifications, dossier d'un enfant. Seul le serveur est remplacé.
@MainActor
final class GestesTests: XCTestCase {
    private static let id = "01900000-0000-7000-8000-0000000000aa"
    private static let eleve = UUID(uuidString: "01900000-0000-7000-8000-0000000000bb")!
    private static let classe = ReferenceClasse(id: UUID(uuidString: "01900000-0000-7000-8000-0000000000cc")!, displayName: "1re A")
    private static let creneau = UUID(uuidString: "01900000-0000-7000-8000-0000000000dd")!
    private static let ouverture = "POST /attendance/sessions"
    private static let envoi = "POST /sync/push"
    private let jour = JourCalendaire(date: Date())

    // MARK: Banc

    /// Répond selon « MÉTHODE /chemin » et note chaque requête. Une saisie envoyée est acceptée, une route
    /// absente répond 404.
    private final class Serveur: TransportHttp, @unchecked Sendable {
        private let verrou = NSLock()
        private var reponses: [String: (String, Int)] = [:]
        private var journal: [(route: String, requete: URLRequest)] = []
        private var coupe = false

        subscript(route: String) -> (String, Int)? {
            get { verrou.withLock { reponses[route] } }
            set { verrou.withLock { reponses[route] = newValue } }
        }

        func couper(_ oui: Bool = true) { verrou.withLock { coupe = oui } }

        func requetes(_ route: String) -> [URLRequest] {
            verrou.withLock { journal.filter { $0.route == route }.map(\.requete) }
        }

        /// Ce que l'application a envoyé pour ses élèves, saisie par saisie.
        func saisies() -> [[String: Any]] {
            requetes(GestesTests.envoi).flatMap { GestesTests.corps($0)["mutations"] as? [[String: Any]] ?? [] }
                .compactMap { $0["payload"] as? [String: Any] }
        }

        func envoyer(_ requete: URLRequest) async throws -> (Data, HTTPURLResponse) {
            let url = try XCTUnwrap(requete.url)
            let route = (requete.httpMethod ?? "") + " " + url.path.replacingOccurrences(of: "/api/v1", with: "")
            let (reponse, coupe) = verrou.withLock { () -> ((String, Int)?, Bool) in
                journal.append((route, requete))
                return (reponses[route], self.coupe)
            }
            if coupe { throw URLError(.notConnectedToInternet) }
            let (corps, statut) = reponse ?? (route == GestesTests.envoi ? (Self.acceptees(requete), 200) : (GestesTests.refus("NOT_FOUND"), 404))
            let http = HTTPURLResponse(url: url, statusCode: statut, httpVersion: "HTTP/1.1", headerFields: nil)
            return (Data(corps.utf8), try XCTUnwrap(http))
        }

        private static func acceptees(_ requete: URLRequest) -> String {
            let ids = (GestesTests.corps(requete)["mutations"] as? [[String: Any]] ?? []).compactMap { $0["client_mutation_id"] as? String }
            return #"{"results":["# + ids.map { #"{"client_mutation_id":"\#($0)","status":"applied","version":7}"# }.joined(separator: ",") + "]}"
        }
    }

    private struct Centre: CentreDeNotifications {
        func autorisation() async -> AutorisationPush { .accordee }
        func demander() async {}
        func inscrire() {}
        func desinscrire() {}
        func effacerLesMessages() {}
    }

    private struct Coffre: CoffreSession {
        func lire() throws -> SessionOuverte? { nil }
        func enregistrer(_ session: SessionOuverte) throws {}
        func effacer() throws {}
    }

    private var ouvertes: [EtatApplication] = []
    private var dossiers: [URL] = []
    private var suites: [String] = []

    override func tearDown() async throws {
        ouvertes.forEach { $0.session?.arreter() }
        dossiers.forEach { try? FileManager.default.removeItem(at: $0) }
        suites.forEach { UserDefaults(suiteName: $0)?.removePersistentDomain(forName: $0) }
    }

    private static let droits = ["attendance.read", "attendance.create", "attendance.update", "grade.read", "grade.create"]

    private func ouvrir(_ serveur: Serveur, droits: [String] = droits, modules: String = "null") async throws -> SessionDeTravail {
        let suite = "tests.gestes." + UUID().uuidString
        let dossier = FileManager.default.temporaryDirectory.appendingPathComponent(suite)
        suites.append(suite)
        dossiers.append(dossier)
        let preferences = Preferences(try XCTUnwrap(UserDefaults(suiteName: suite)))
        preferences.dejaLancee = true
        let configuration = try ConfigurationApi(adresse: "https://api.test", autoriserHttpLocal: false)
        let application = EtatApplication(push: NotificationsPush(centre: Centre(), preferences: preferences), preferences: preferences) { surFermeture in
            Services(
                configuration: configuration, transport: serveur, coffre: Coffre(), protecteur: SansProtection(), racine: dossier,
                surFermeture: surFermeture
            )
        }
        ouvertes.append(application)
        serveur["GET /me"] = (Self.profil(droits, modules: modules), 200)
        let ecole = Etablissement(membershipId: UUID(), tenantId: UUID(), tenantName: "École Lumière")
        try await application.ouvrir(SessionOuverte(
            jetonAcces: "acces", jetonRafraichissement: "raf", accesExpireLe: Date().addingTimeInterval(3_600),
            rafraichissementExpireLe: Date().addingTimeInterval(86_400), userId: UUID(), email: "enseignant@exemple.test",
            etablissement: ecole, etablissements: [ecole]
        ))
        let session = try XCTUnwrap(application.session)
        await attendre("Le profil ne se charge pas.") { session.profil != nil }
        return session
    }

    private func attendre(_ quoi: String, _ condition: () -> Bool) async {
        let limite = Date().addingTimeInterval(20)
        while !condition(), Date() < limite { try? await Task.sleep(nanoseconds: 5_000_000) }
        XCTAssertTrue(condition(), quoi)
    }

    nonisolated private static func corps(_ requete: URLRequest) -> [String: Any] {
        requete.httpBody.flatMap { try? JSONSerialization.jsonObject(with: $0) } as? [String: Any] ?? [:]
    }

    // MARK: Réponses du serveur

    nonisolated private static func refus(_ code: String) -> String {
        #"{"code":"\#(code)","message":"m","details":[],"request_id":"r","trace_id":"t"}"#
    }

    private static func profil(_ droits: [String], modules: String) -> String {
        """
        {"user":{"id":"\(id)","email":"enseignant@exemple.test"},"tenant":{"id":"\(id)","name":"École Lumière"},"is_owner":false,
         "roles":[{"kind":"system","code":"ENSEIGNANT","name":"Enseignant"}],"permissions":[\(droits.map { "\"\($0)\"" }.joined(separator: ","))],
         "modules":\(modules),"person":null,"profiles":{"teacher_id":"\(id)","student_id":null,"guardian_id":null,"employee_id":null},
         "current_year":null,"periods":[]}
        """
    }

    private static func feuille(_ etat: String, statut: String? = nil) -> String {
        """
        {"id":"\(id)","class":{"id":"\(classe.id.texteApi)","display_name":"1re A"},"date":"2026-10-05","session_type":"daily","status":"\(etat)",
         "editable":true,"version":1,"records":[{"enrollment_id":"\(eleve.texteApi)",
          "student":{"id":"\(eleve.texteApi)","matricule":"ELV-1","display_name":"Kabila Aline"},
          "status":\(statut.map { "\"\($0)\"" } ?? "null"),"minutes_late":null,"note":null,"version":\(statut == nil ? "null" : "3")}]}
        """
    }

    private func journee(_ feuilles: String = "", quotidienne: String = "null", saisissable: Bool = true) throws -> ClasseDuJour {
        try CodageJson.decoder(ClasseDuJour.self, depuis: Data("""
        {"class":{"id":"\(Self.classe.id.texteApi)","display_name":"1re A"},"student_count":1,"can_record":\(saisissable),
         "session":\(quotidienne),"sessions":[\(feuilles)]}
        """.utf8))
    }

    private var laJournee: SeanceAppel { .journaliere(classe: Self.classe.id, date: jour) }

    // MARK: Correction d'un appel validé (BR-ATT-04)

    func testUnAppelValideNeSeCorrigeQuAvecUnMotif() async throws {
        let serveur = Serveur()
        serveur[Self.ouverture] = (Self.feuille("submitted", statut: "present"), 200)
        let session = try await ouvrir(serveur)
        let modele = ModeleAppel(session: session, route: RouteAppel(try journee(), laJournee))
        await modele.charger()
        XCTAssertTrue(modele.modifiable)
        XCTAssertFalse(modele.correctionEnCours)

        modele.definir(.absent, pour: Self.eleve)
        XCTAssertTrue(modele.correctionEnCours, "Quitter l'écran la perdrait : le retour est remplacé par « Annuler ».")
        modele.conserver()
        await modele.enregistrer()
        XCTAssertTrue(modele.demanderMotif)
        XCTAssertTrue(session.etatFile.saisies.isEmpty, "Rien ne part sans motif.")

        modele.demanderMotif = false
        await modele.enregistrer(motif: "Parti à la 2e heure")
        await attendre("La correction ne part pas.") { !serveur.saisies().isEmpty }
        XCTAssertEqual(serveur.saisies().first?["reason"] as? String, "Parti à la 2e heure")
        XCTAssertEqual(serveur.saisies().first?["status"] as? String, "absent")
        XCTAssertFalse(modele.correctionEnCours)
        XCTAssertTrue(serveur.requetes("POST /attendance/sessions/\(Self.id)/submit").isEmpty, "Une feuille validée ne se revalide pas.")
    }

    func testAnnulerUneCorrectionNEnvoieRien() async throws {
        let serveur = Serveur()
        serveur[Self.ouverture] = (Self.feuille("submitted", statut: "present"), 200)
        let session = try await ouvrir(serveur)
        let modele = ModeleAppel(session: session, route: RouteAppel(try journee(), laJournee))
        await modele.charger()
        modele.definir(.retard, pour: Self.eleve)
        modele.abandonnerLaCorrection()
        XCTAssertEqual(modele.appel?.lignes.first?.valeur.statut, .present)
        await modele.enregistrer()
        XCTAssertFalse(modele.demanderMotif)
        XCTAssertTrue(session.etatFile.saisies.isEmpty)
    }

    func testSansLeDroitDeCorrigerUnAppelValideSeLitSeulement() async throws {
        let serveur = Serveur()
        serveur[Self.ouverture] = (Self.feuille("submitted", statut: "present"), 200)
        let session = try await ouvrir(serveur, droits: ["attendance.read", "attendance.create"])
        let modele = ModeleAppel(session: session, route: RouteAppel(try journee(), laJournee))
        await modele.charger()
        XCTAssertTrue(modele.estCorrection)
        XCTAssertFalse(modele.modifiable)
    }

    /// L'enseignant valide, voit une erreur et reste sur l'écran : c'est déjà une correction. Puis le réseau
    /// tombe, et la feuille gardée sur l'appareil date d'avant la validation.
    func testCorrigerJusteApresAvoirValideDemandeUnMotifMemeSansReseau() async throws {
        let serveur = Serveur()
        serveur[Self.ouverture] = (Self.feuille("open"), 201)
        serveur["POST /attendance/sessions/\(Self.id)/submit"] = (Self.feuille("submitted", statut: "present"), 200)
        let session = try await ouvrir(serveur)
        let route = RouteAppel(try journee(), laJournee)
        let modele = ModeleAppel(session: session, route: route)
        await modele.charger()
        XCTAssertFalse(modele.estCorrection)
        modele.definir(.present, pour: Self.eleve)
        await modele.enregistrer()
        await attendre("L'appel n'est pas validé.") { session.etatFile.estValidee(route.seance) }
        modele.actualiser(session.etatFile)
        XCTAssertTrue(modele.estCorrection)
        XCTAssertNil(serveur.saisies().first?["reason"], "Le premier appel n'a rien à expliquer.")

        serveur.couper()
        let relu = ModeleAppel(session: session, route: route)
        await relu.charger()
        XCTAssertTrue(relu.provientDuCache)
        XCTAssertTrue(relu.estCorrection, "La feuille gardée dit encore « ouverte ».")
        relu.definir(.absent, pour: Self.eleve)
        await relu.enregistrer()
        XCTAssertTrue(relu.demanderMotif)
        XCTAssertTrue(session.etatFile.enAttente.isEmpty)
        await relu.enregistrer(motif: "Erreur de ligne")
        guard case .presence(let presence)? = session.etatFile.enAttente.first?.contenu else { return XCTFail("La correction doit attendre le réseau.") }
        XCTAssertEqual(presence.reason, "Erreur de ligne")
    }

    /// Un collègue a validé l'appel sur le site pendant que le téléphone était hors ligne.
    func testGarderSaValeurSurUnAppelValideAilleursDemandeUnMotif() async throws {
        let serveur = Serveur()
        serveur[Self.ouverture] = (Self.feuille("open"), 200)
        let session = try await ouvrir(serveur)
        let modele = ModeleAppel(session: session, route: RouteAppel(try journee(), laJournee))
        await modele.charger()
        modele.definir(.absent, pour: Self.eleve)
        let mutation = try XCTUnwrap(modele.appel?.aEnregistrer().first)
        try await session.file.enregistrer([mutation], sujet: "Présences")
        let lot = try await session.file.prendreLot(maximum: 1)
        let conflit = """
        {"client_mutation_id":"\(lot[0].id.texteApi)","status":"conflict","server":{"status":"present","version":4}}
        """
        try await session.file.appliquer([CodageJson.decoder(ResultatPush.self, depuis: Data(conflit.utf8))], lot: lot)
        await attendre("Le conflit n'arrive pas à l'écran.") { session.etatFile.aTraiter.count == 1 }
        let saisie = try XCTUnwrap(session.etatFile.aTraiter.first)

        let encoreOuverte = await session.exigeUnMotif(saisie)
        XCTAssertFalse(encoreOuverte, "Feuille encore ouverte : choisir une valeur n'est pas une correction.")
        serveur.couper()
        let sansReponse = await session.exigeUnMotif(saisie)
        XCTAssertTrue(sansReponse, "Sans réseau, la feuille gardée ne dit pas si l'appel est validé depuis.")
        serveur.couper(false)
        serveur[Self.ouverture] = (Self.feuille("submitted", statut: "present"), 200)
        let validee = await session.exigeUnMotif(saisie)
        XCTAssertTrue(validee)
        try await session.renvoyer(saisie, motif: "Absence constatée en classe")
        await attendre("La valeur gardée ne part pas.") { !serveur.saisies().isEmpty }
        XCTAssertEqual(serveur.saisies().first?["reason"] as? String, "Absence constatée en classe")
    }

    // MARK: Moments de l'appel (FR-ATT-001)

    func testUnAppelDejaFaitSurLeSiteSeMontreAvantDEnCreerUnSecond() async throws {
        let quotidienne = #"{"id":"\#(Self.id)","status":"submitted","session_type":"daily","half_day":null,"slot_id":null,"present":1,"absent":0,"late":0,"submitted_at":null}"#
        let classe = try journee(quotidienne, quotidienne: quotidienne)
        let matin = RouteAppel(classe, try XCTUnwrap(.pour(.matin, classe: classe.id, date: jour)))
        XCTAssertEqual(matin.titre, "Matin")
        XCTAssertNil(matin.feuille)
        XCTAssertEqual(matin.recouverts.map(\.titre), ["Journée"], "L'écran le montre et ne crée rien avant un geste.")
        let existante = RouteAppel(try XCTUnwrap(matin.recouverts.first), aLaPlaceDe: matin)
        XCTAssertEqual(existante.seance, laJournee)
        XCTAssertEqual(existante.recouverts, [], "Celle-ci s'ouvre directement.")
    }

    /// `can_record` décide : l'appel d'un collègue se lit, il ne se fait pas et ne se crée pas.
    func testLeCoursDUnCollegueSeLitSansSeFaire() async throws {
        func cours(_ session: String) throws -> CoursAAppeler {
            try CodageJson.decoder(CoursAAppeler.self, depuis: Data("""
            {"class":{"id":"\(Self.classe.id.texteApi)","display_name":"1re A"},"slot":{"id":"\(Self.creneau.texteApi)","label":"1re heure","start_time":"07:30","end_time":"08:20"},
             "subject":null,"teacher":null,"room":null,"mine":false,"student_count":1,"can_record":false,"session":\(session)}
            """.utf8))
        }
        let serveur = Serveur()
        serveur["GET /attendance/sessions/\(Self.id)"] = (Self.feuille("submitted", statut: "absent"), 200)
        let session = try await ouvrir(serveur)
        let sansFeuille = RouteAppel(try cours("null"), jour: jour)
        XCTAssertEqual(sansFeuille.seance.slotId, Self.creneau)
        XCTAssertFalse(ModeleAppel(session: session, route: sansFeuille).peutSaisir)
        XCTAssertTrue(sansFeuille.estSansObjet, "La ligne ne mène nulle part tant que l'appel n'est pas commencé.")

        let resume = #"{"id":"\#(Self.id)","status":"submitted","session_type":"course","half_day":null,"slot_id":"\#(Self.creneau.texteApi)","present":0,"absent":1,"late":0,"submitted_at":null}"#
        let commence = RouteAppel(try cours(resume), jour: jour)
        XCTAssertFalse(commence.estSansObjet)
        let modele = ModeleAppel(session: session, route: commence)
        await modele.charger()
        XCTAssertEqual(modele.appel?.lignes.first?.valeur.statut, .absent)
        XCTAssertFalse(modele.modifiable)
        XCTAssertTrue(serveur.requetes(Self.ouverture).isEmpty, "Lire ne crée jamais de feuille.")
    }

    /// Un enseignant veut faire l'appel de la journée : l'écran montre les cours déjà appelés, dont celui d'un
    /// collègue, que le serveur lui refuse de rouvrir. Il peut le lire.
    func testLAppelDUnCollegueParmiCeuxDejaFaitsSeLit() async throws {
        let cours = #"{"id":"\#(Self.id)","status":"submitted","session_type":"course","half_day":null,"slot_id":"\#(Self.creneau.texteApi)","present":0,"absent":1,"late":0,"submitted_at":null}"#
        let demandee = RouteAppel(try journee(cours), laJournee)
        let existante = RouteAppel(try XCTUnwrap(demandee.recouverts.first), aLaPlaceDe: demandee)
        let serveur = Serveur()
        serveur[Self.ouverture] = (Self.refus("FORBIDDEN"), 403)
        serveur["GET /attendance/sessions/\(Self.id)"] = (Self.feuille("submitted", statut: "absent"), 200)
        let session = try await ouvrir(serveur)
        let modele = ModeleAppel(session: session, route: existante)
        await modele.charger()
        XCTAssertEqual(modele.appel?.lignes.first?.valeur.statut, .absent)
        XCTAssertNil(modele.erreur)
        XCTAssertFalse(modele.modifiable)

        // Le sien, lui, se corrige d'ici ; sans réseau, rien ne dit plus à qui il est.
        serveur[Self.ouverture] = (Self.feuille("submitted", statut: "absent"), 200)
        await modele.charger()
        XCTAssertTrue(modele.modifiable)
        serveur.couper()
        await modele.charger()
        XCTAssertTrue(modele.provientDuCache)
        XCTAssertFalse(modele.modifiable)
    }

    /// L'appel du matin se complète l'après-midi : un téléphone qui se verrouille ne change pas de feuille.
    func testUneDemiJourneeChoisieALaMainResteAuRetourDansLApplication() async throws {
        let session = try await ouvrir(Serveur())
        let autre: MomentAppel = HeureLocale(date: Date()).estLeMatin ? .apresMidi : .matin
        session.momentAppel = autre
        session.reprendre()
        XCTAssertEqual(session.momentAppel, autre)
    }

    /// L'application reste ouverte d'un jour à l'autre : l'appel du matin ne va pas sur la feuille de la veille.
    func testLeLendemainLesEcransDAppelRepartentDuJourMeme() async throws {
        let session = try await ouvrir(Serveur())
        XCTAssertEqual(session.aujourdhui, JourCalendaire(date: Date()))
        session.momentAppel = .matin
        let demainMatin = JourCalendaire(date: Date()).ajoutant(jours: 1).midi.addingTimeInterval(-4 * 3_600)
        session.reprendre(le: demainMatin)
        XCTAssertEqual(session.aujourdhui, JourCalendaire(date: demainMatin))
        XCTAssertEqual(session.momentAppel, .matin)
        session.reprendre(le: demainMatin.addingTimeInterval(6 * 3_600))
        XCTAssertEqual(session.momentAppel, .apresMidi, "La demi-journée suivante se propose d'elle-même.")
    }

    /// Le pays a deux fuseaux : à l'heure de Kinshasa, une école de Lubumbashi ferait l'appel du cours d'avant.
    func testLeCoursEnCeMomentSuitLHeureDeLEcole() async throws {
        let serveur = Serveur()
        let session = try await ouvrir(serveur)
        let kinshasa = session.heure.minutesDepuisMinuit
        serveur["GET /me"] = (Self.profil(Self.droits, modules: "null").replacingOccurrences(
            of: #""name":"École Lumière"}"#, with: #""name":"École Lumière","timezone":"Africa/Lubumbashi"}"#
        ), 200)
        await session.chargerProfil()
        let ecart = (session.heure.minutesDepuisMinuit - kinshasa + 1_440) % 1_440
        XCTAssertTrue((60...61).contains(ecart), "\(ecart) minutes")
    }

    func testChangerDEcoleOublieSaFaconDeFaireLAppel() async throws {
        let serveur = Serveur()
        let session = try await ouvrir(serveur)
        session.momentAppel = .cours
        let autre = Etablissement(membershipId: UUID(), tenantId: UUID(), tenantName: "École Les Horizons")
        let ecole = #"{"membership_id":"\#(autre.membershipId.texteApi)","tenant_id":"\#(autre.tenantId.texteApi)","tenant_name":"École Les Horizons"}"#
        serveur["POST /auth/switch-tenant"] = ("""
        {"selection_required":false,"access_token":"a2","refresh_token":"r2","token_type":"Bearer","expires_in":900,"refresh_expires_in":604800,
         "user_id":"\(Self.id)","email":"enseignant@exemple.test","tenant":\(ecole),"memberships":[\(ecole)]}
        """, 200)
        let application = try XCTUnwrap(ouvertes.last)
        try await application.basculer(vers: autre)
        XCTAssertEqual(application.session?.ouverte.etablissement, autre)
        XCTAssertEqual(application.session?.momentAppel, .journee)
    }

    func testLaFaconDeFaireLAppelEstGardee() async throws {
        let session = try await ouvrir(Serveur())
        XCTAssertEqual(session.momentAppel, .journee)
        session.momentAppel = .cours
        XCTAssertEqual(session.momentAppel, .cours)
        let suite = try XCTUnwrap(suites.last)
        let preferences = Preferences(try XCTUnwrap(UserDefaults(suiteName: suite)))
        XCTAssertEqual(preferences.momentAppel, .cours)
        preferences.oublierLeCompte()
        XCTAssertNil(preferences.momentAppel, "Une autre personne a ses propres habitudes.")
    }

    // MARK: Commentaire d'une note (FR-NOT-001)

    func testUnCommentaireSEnregistreAvecLaGrille() async throws {
        let evaluation = #"{"id":"\#(Self.id)","title":"Examen 1","class_subject_id":"\#(Self.id)","class":{"id":"\#(Self.id)","display_name":"1re A"},"subject":{"id":"\#(Self.id)","name":"Mathématiques"},"period":{"id":"\#(Self.id)","name":"Période 1","status":"open"},"category":null,"evaluation_date":"2026-10-12","max_score":"20.00","status":"open","version":1}"#
        let serveur = Serveur()
        serveur["GET /assessment/evaluations/\(Self.id)/marks"] = ("""
        {"evaluation":\(evaluation),"editable":true,"marks":[{"enrollment_id":"\(Self.eleve.texteApi)",
          "student":{"id":"\(Self.eleve.texteApi)","matricule":"ELV-1","display_name":"Kabila Aline"},"score":"14.50","is_absent":false,
          "comment":"Bon début","status":"draft","version":2}]}
        """, 200)
        let session = try await ouvrir(serveur)
        let modele = ModeleNotes(session: session, evaluation: try CodageJson.decoder(Evaluation.self, depuis: Data(evaluation.utf8)))
        await modele.charger()
        XCTAssertEqual(modele.notes?.lignes.first?.commentaire, "Bon début", "Le personnel lit celui qui existe.")
        modele.definirCommentaire("À revoir", pour: Self.eleve)
        await modele.enregistrer()
        await attendre("La note ne part pas.") { !serveur.saisies().isEmpty }
        XCTAssertEqual(serveur.saisies().first?["comment"] as? String, "À revoir")
        XCTAssertEqual(serveur.saisies().first?["score"] as? String, "14.5")
    }

    // MARK: Mot de passe (FR-AUTH-005)

    private static let changement = "POST /auth/change-password"

    func testChangerSonMotDePasseDitCombienDAppareilsSontDeconnectes() async throws {
        let serveur = Serveur()
        serveur[Self.changement] = (#"{"changed":true,"sessions_revoked":2}"#, 200)
        let session = try await ouvrir(serveur)
        let modele = ChangementMotDePasse(service: session.compte)
        await modele.changer()
        XCTAssertNotNil(modele.erreurActuel)
        XCTAssertNotNil(modele.erreurNouveau)
        (modele.actuel, modele.nouveau) = ("Ancien-mot-2026", "Ancien-mot-2026")
        await modele.changer()
        XCTAssertEqual(modele.erreurNouveau, "Choisissez un mot de passe différent de l’actuel.")
        XCTAssertTrue(serveur.requetes(Self.changement).isEmpty)

        modele.nouveau = "Nouveau-mot-2027"
        await modele.changer()
        XCTAssertEqual(modele.resultat, "Votre mot de passe est changé. 2 autres appareils sont déconnectés.")
        XCTAssertEqual([modele.actuel, modele.nouveau, modele.code], ["", "", ""], "Rien ne reste dans les champs.")
    }

    func testUnMauvaisMotDePasseActuelSeDitSansFermerLaSession() async throws {
        let serveur = Serveur()
        serveur[Self.changement] = (Self.refus("CURRENT_PASSWORD_INVALID"), 422)
        let session = try await ouvrir(serveur)
        let modele = ChangementMotDePasse(service: session.compte)
        (modele.actuel, modele.nouveau) = ("Autre-mot-2026", "Nouveau-mot-2027")
        await modele.changer()
        XCTAssertEqual(modele.erreurActuel, "Ce n’est pas votre mot de passe actuel.")
        XCTAssertNil(modele.resultat)
        XCTAssertNotNil(ouvertes.last?.session)
    }

    func testUnCompteASecondFacteurDonneUnCode() async throws {
        let serveur = Serveur()
        serveur[Self.changement] = (Self.refus("STEP_UP_REQUIRED"), 401)
        let session = try await ouvrir(serveur)
        let modele = ChangementMotDePasse(service: session.compte)
        (modele.actuel, modele.nouveau) = ("Ancien-mot-2026", "Nouveau-mot-2027")
        await modele.changer()
        XCTAssertTrue(modele.codeDemande)
        XCTAssertNil(modele.erreurCode, "La première fois, rien n'est faux : il manque un code.")
        await modele.changer()
        XCTAssertEqual(modele.erreurCode, "Indiquez le code.")

        serveur["POST /auth/step-up"] = (Self.refus("STEP_UP_FAILED"), 401)
        modele.code = "123456"
        await modele.changer()
        XCTAssertEqual(modele.erreurCode, "Ce code est incorrect ou a déjà servi.")
        serveur["POST /auth/step-up"] = (#"{"step_up_token":"preuve","expires_in":300}"#, 200)
        serveur[Self.changement] = (#"{"changed":true,"sessions_revoked":0}"#, 200)
        modele.code = "654321"
        await modele.changer()
        XCTAssertEqual(modele.resultat, "Votre mot de passe est changé. Aucun autre appareil n’était connecté.")
        XCTAssertEqual(serveur.requetes(Self.changement).last?.value(forHTTPHeaderField: "X-Step-Up-Token"), "preuve")
        XCTAssertEqual(Self.corps(try XCTUnwrap(serveur.requetes("POST /auth/step-up").last))["action"] as? String, "password.change")
    }

    // MARK: Notifications non lues (UX-NTF-01)

    func testLeFiltreNonLuesDemandeAuServeurEtRepartDUneListeVide() async throws {
        let serveur = Serveur()
        serveur["GET /notifications"] = ("""
        {"items":[{"id":"\(Self.id)","notification_type":"announcement.published","title":"Réunion","body":"Samedi","link":null,"data":{},
          "read_at":null,"created_at":"2026-12-25T08:00:00Z"}],"page":1,"page_size":25,"total":1,"unread":1}
        """, 200)
        let session = try await ouvrir(serveur)
        let modele = ModeleNotifications(service: session.notifications)
        await modele.charger()
        XCTAssertEqual(modele.liste?.count, 1)
        XCTAssertFalse(try XCTUnwrap(serveur.requetes("GET /notifications").last?.url?.query).contains("unread"))

        modele.nonLuesSeulement = true
        XCTAssertNil(modele.liste, "L'autre liste ne reste pas à l'écran.")
        await modele.charger()
        XCTAssertTrue(try XCTUnwrap(serveur.requetes("GET /notifications").last?.url?.query).contains("unread=true"))
        XCTAssertEqual(modele.liste?.count, 1)
    }

    // MARK: Dossier d'un enfant selon l'abonnement

    func testLeDossierNeMontreQueLesModulesDeLEcole() async throws {
        let serveur = Serveur()
        serveur["GET /family/children"] = ("""
        {"items":[{"student":{"id":"\(Self.eleve.texteApi)","matricule":null,"display_name":"Kabila Aline"},"class":null,
          "alerts":{"absences_30d":1,"late_30d":0,"unread_report_cards":0,"overdue_invoices":1},
          "balances":[{"currency":"USD","balance_minor":60000,"overdue_minor":0}]}]}
        """, 200)
        func rubriques(_ modules: String) async throws -> [RubriqueEnfant] {
            let session = try await ouvrir(serveur, modules: modules)
            await session.modeleFamille.charger()
            return RubriqueEnfant.accessibles(session.modeleFamille.enfant, session.profil)
        }
        let tout = try await rubriques("null")
        XCTAssertEqual(tout, RubriqueEnfant.allCases, "Un profil d'une version antérieure ne cache rien.")
        let horaires = try await rubriques(#"["school","people","family","timetable","documents"]"#)
        XCTAssertEqual(horaires, [.emploiDuTemps, .documents])
        let notes = try await rubriques(#"["family","assessment"]"#)
        XCTAssertEqual(notes, [.notes, .bulletins])
        let suivi = try await rubriques(#"["family","attendance","finance"]"#)
        XCTAssertEqual(suivi, [.presences, .finances])
        let rien = try await rubriques(#"["school","family"]"#)
        XCTAssertEqual(rien, [])
    }

    /// Un élève lit ses notes et ses documents (FR-STD-015), pas la situation financière de sa famille.
    func testLeDossierDUnEleveOuvreSesNotesEtSesDocuments() async throws {
        let serveur = Serveur()
        serveur["GET /family/children"] = (#"{"items":[{"student":{"id":"\#(Self.eleve.texteApi)","matricule":null,"display_name":"Kabila Aline"},"class":null,"alerts":{"absences_30d":0,"late_30d":0,"unread_report_cards":0,"overdue_invoices":null},"balances":null}]}"#, 200)
        let session = try await ouvrir(serveur)
        await session.modeleFamille.charger()
        XCTAssertEqual(
            RubriqueEnfant.accessibles(session.modeleFamille.enfant, session.profil),
            [.notes, .bulletins, .presences, .emploiDuTemps, .documents]
        )
    }
}
