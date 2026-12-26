@testable import SaasKit
import SwiftUI
import XCTest
#if canImport(FoundationNetworking)
import FoundationNetworking
#endif
@testable import SaasEtablissement

/// Notifications sur l'écran du téléphone (US-22-07), de l'accord de la personne à l'écran ouvert. Seuls
/// iOS et le serveur sont remplacés.
@MainActor
final class NotificationsPushTests: XCTestCase {
    private static let id = UUID(uuidString: "01900000-0000-7000-8000-0000000000aa")!
    private static let enfant = UUID(uuidString: "01900000-0000-7000-8000-0000000000bb")!
    private static let appareil = UUID(uuidString: "01900000-0000-7000-8000-0000000000cc")!
    private static let lumiere = Etablissement(membershipId: UUID(), tenantId: UUID(), tenantName: "École Lumière")
    private static let saintJoseph = Etablissement(membershipId: UUID(), tenantId: UUID(), tenantName: "Institut Saint-Joseph")
    private static let lecture = "GET /notifications/\(id.texteApi)"
    private static let inscription = "POST /notifications/devices"

    // MARK: Banc

    private final class Centre: CentreDeNotifications {
        var etat: AutorisationPush
        var reponse = AutorisationPush.accordee
        private(set) var gestes: [String] = []

        init(_ etat: AutorisationPush) { self.etat = etat }

        func autorisation() async -> AutorisationPush { etat }
        func demander() async {
            gestes.append("demander")
            etat = reponse
        }
        func inscrire() { gestes.append("inscrire") }
        func desinscrire() { gestes.append("désinscrire") }
        func effacerLesMessages() { gestes.append("effacer") }
    }

    private final class Coffre: CoffreSession, @unchecked Sendable {
        private let verrou = NSLock()
        private var contenu: SessionOuverte?
        func lire() throws -> SessionOuverte? { verrou.withLock { contenu } }
        func enregistrer(_ session: SessionOuverte) throws { verrou.withLock { contenu = session } }
        func effacer() throws { verrou.withLock { contenu = nil } }
    }

    /// Répond selon « MÉTHODE /chemin » et note chaque requête ; une route absente répond 404.
    private final class Serveur: TransportHttp, @unchecked Sendable {
        enum Reponse { case json(String, Int), lente(String, Int), horsLigne }

        private let verrou = NSLock()
        private var reponses: [String: Reponse] = [:]
        private var journal: [(route: String, requete: URLRequest)] = []

        subscript(route: String) -> Reponse? {
            get { verrou.withLock { reponses[route] } }
            set { verrou.withLock { reponses[route] = newValue } }
        }

        var routes: [String] { verrou.withLock { journal.map(\.route) } }

        func requetes(_ route: String) -> [URLRequest] {
            verrou.withLock { journal.filter { $0.route == route }.map(\.requete) }
        }

        func envoyer(_ requete: URLRequest) async throws -> (Data, HTTPURLResponse) {
            let url = try XCTUnwrap(requete.url)
            let route = (requete.httpMethod ?? "") + " " + url.path.replacingOccurrences(of: "/api/v1", with: "")
            let reponse = verrou.withLock { () -> Reponse? in
                journal.append((route, requete))
                return reponses[route]
            }
            let (corps, statut): (String, Int)
            switch reponse {
            case .json(let texte, let code): (corps, statut) = (texte, code)
            case .lente(let texte, let code):
                try await Task.sleep(nanoseconds: 300_000_000)
                (corps, statut) = (texte, code)
            case .horsLigne: throw URLError(.notConnectedToInternet)
            case nil: (corps, statut) = (NotificationsPushTests.refus("NOT_FOUND"), 404)
            }
            let http = HTTPURLResponse(url: url, statusCode: statut, httpVersion: "HTTP/1.1", headerFields: nil)
            return (Data(corps.utf8), try XCTUnwrap(http))
        }
    }

    private struct Banc {
        let application: EtatApplication
        let push: NotificationsPush
        let centre: Centre
        let serveur: Serveur
        let preferences: Preferences
    }

    private var dossiers: [URL] = []
    private var suites: [String] = []

    override func tearDown() async throws {
        dossiers.forEach { try? FileManager.default.removeItem(at: $0) }
        suites.forEach { UserDefaults(suiteName: $0)?.removePersistentDomain(forName: $0) }
    }

    /// Un parent d'un enfant, dans une école qui sert les iPhone.
    private func banc(_ accord: AutorisationPush = .accordee) throws -> Banc {
        let suite = "tests.push." + UUID().uuidString
        let dossier = FileManager.default.temporaryDirectory.appendingPathComponent(suite)
        suites.append(suite)
        dossiers.append(dossier)
        let preferences = Preferences(try XCTUnwrap(UserDefaults(suiteName: suite)))
        preferences.dejaLancee = true
        let centre = Centre(accord), serveur = Serveur()
        let push = NotificationsPush(centre: centre, preferences: preferences)
        let configuration = try ConfigurationApi(adresse: "https://api.test", autoriserHttpLocal: false)
        let application = EtatApplication(push: push, preferences: preferences) { surFermeture in
            Services(
                configuration: configuration, transport: serveur, coffre: Coffre(), protecteur: SansProtection(),
                racine: dossier, surFermeture: surFermeture
            )
        }
        serveur["GET /me"] = .json(Self.profil(Self.parent, tuteur: true), 200)
        serveur["GET /family/children"] = .json(Self.enfants([Self.enfant]), 200)
        serveur[Self.lecture] = .json(Self.notification("invoice.issued", "/famille/\(Self.enfant.texteApi)?onglet=paiements"), 200)
        serveur[Self.inscription] = .json(#"{"id":"\#(Self.appareil.texteApi)","platform":"ios"}"#, 200)
        serveur["POST /auth/logout"] = .json("{}", 200)
        return Banc(application: application, push: push, centre: centre, serveur: serveur, preferences: preferences)
    }

    private func session() -> SessionOuverte {
        SessionOuverte(
            jetonAcces: "acces-1", jetonRafraichissement: "raf-1", accesExpireLe: Date().addingTimeInterval(900),
            rafraichissementExpireLe: Date().addingTimeInterval(86_400), userId: Self.id, email: "parent@exemple.test",
            etablissement: Self.lumiere, etablissements: [Self.lumiere, Self.saintJoseph]
        )
    }

    private func attendre(_ quoi: String, _ condition: () -> Bool) async {
        let limite = Date().addingTimeInterval(60)
        while !condition(), Date() < limite { try? await Task.sleep(nanoseconds: 5_000_000) }
        XCTAssertTrue(condition(), quoi)
    }

    /// Touche la notification et attend qu'elle soit ouverte, ou que l'application dise pourquoi non.
    private func toucher(_ banc: Banc) async {
        banc.push.toucher(Self.id)
        await attendre("La notification touchée reste sans suite.") {
            !banc.application.ouvertureEnCours && (banc.push.touchee == nil || banc.application.obstacle != nil)
        }
    }

    // MARK: Réponses du serveur

    nonisolated private static func refus(_ code: String, donnees: String = "null") -> String {
        #"{"code":"\#(code)","message":"m","details":[],"request_id":"r","trace_id":"t","data":\#(donnees)}"#
    }

    private static func notification(_ type: String, _ lien: String?, donnees: String = "{}") -> String {
        """
        {"id":"\(id.texteApi)","notification_type":"\(type)","title":"T","body":"C","link":\(lien.map { "\"\($0)\"" } ?? "null"),
         "data":\(donnees),"read_at":null,"created_at":"2026-12-25T08:00:00Z"}
        """
    }

    private static let parent = #"{"kind":"system","code":"PARENT","name":"Parent"}"#
    private static let enseignant = #"{"kind":"system","code":"ENSEIGNANT","name":"Enseignant"}"#

    private static func profil(_ role: String, droits: [String] = [], tuteur: Bool = false, employe: Bool = false) -> String {
        func lien(_ vrai: Bool) -> String { vrai ? "\"\(id.texteApi)\"" : "null" }
        return """
        {"user":{"id":"\(id.texteApi)","email":"parent@exemple.test"},"tenant":{"id":"\(id.texteApi)","name":"École Lumière"},
         "is_owner":false,"roles":[\(role)],"permissions":[\(droits.map { "\"\($0)\"" }.joined(separator: ","))],
         "modules":null,"person":null,
         "profiles":{"teacher_id":null,"student_id":null,"guardian_id":\(lien(tuteur)),"employee_id":\(lien(employe))},
         "current_year":null,"periods":[]}
        """
    }

    private static func enfants(_ ids: [UUID], classes: [UUID] = []) -> String {
        let items = ids.enumerated().map { rang, id in
            let classe = classes.indices.contains(rang) ? #"{"id":"\#(classes[rang].texteApi)","display_name":"1re A"}"# : "null"
            return #"{"student":{"id":"\#(id.texteApi)","matricule":null,"display_name":"Kabila Aline"},"class":\#(classe)}"#
        }
        return #"{"items":["# + items.joined(separator: ",") + "]}"
    }

    private static func ouverture(_ ecole: Etablissement, acces: String) -> String {
        func objet(_ ecole: Etablissement) -> String {
            #"{"membership_id":"\#(ecole.membershipId.texteApi)","tenant_id":"\#(ecole.tenantId.texteApi)","tenant_name":"\#(ecole.tenantName)"}"#
        }
        return """
        {"access_token":"\(acces)","refresh_token":"raf-2","expires_in":900,"refresh_expires_in":86400,"user_id":"\(id.texteApi)",
         "email":"parent@exemple.test","tenant":\(objet(ecole)),"memberships":[\(objet(lumiere)),\(objet(saintJoseph))]}
        """
    }

    // MARK: Accord

    func testRienNEstDemandeSansUnGesteDeLaPersonne() async throws {
        let banc = try banc(.aDemander)
        await banc.application.demarrer()
        try await banc.application.ouvrir(session())
        banc.application.changer(.active)
        await attendre("L'accord se relit à l'ouverture.") { banc.push.autorisation == .aDemander }
        XCTAssertEqual(banc.centre.gestes, [], "Ni question du système, ni inscription.")

        await banc.push.activer()
        XCTAssertEqual(banc.centre.gestes.prefix(2), ["demander", "inscrire"])
        XCTAssertEqual(banc.push.autorisation, .accordee)
    }

    func testUnRefusLaisseLApplicationEntiere() async throws {
        let banc = try banc(.aDemander)
        banc.centre.reponse = .refusee
        try await banc.application.ouvrir(session())
        await banc.push.activer()
        XCTAssertEqual(banc.push.autorisation, .refusee)
        XCTAssertEqual(banc.centre.gestes, ["demander"])
        XCTAssertNotNil(banc.application.session)
        XCTAssertTrue(banc.serveur.requetes(Self.inscription).isEmpty)
    }

    func testPlusTardNeRevientPasAvantUneNouvelleConnexion() async throws {
        let banc = try banc(.aDemander)
        try await banc.application.ouvrir(session())
        banc.push.ecarterLaProposition()
        XCTAssertTrue(banc.push.propositionEcartee)
        XCTAssertTrue(NotificationsPush(centre: banc.centre, preferences: banc.preferences).propositionEcartee, "Même après une relance.")
        await banc.application.deconnecter()
        XCTAssertFalse(banc.push.propositionEcartee, "Une autre personne n'a encore rien écarté.")
    }

    // MARK: Inscription et retrait

    private func jetons(_ banc: Banc) throws -> [String] {
        try banc.serveur.requetes(Self.inscription).map { requete in
            let corps = try JSONSerialization.jsonObject(with: try XCTUnwrap(requete.httpBody)) as? [String: String]
            return try XCTUnwrap(corps?["token"])
        }
    }

    func testLAppareilSInscritPourChaqueSessionEtChaqueJeton() async throws {
        let banc = try banc()
        try await banc.application.ouvrir(session())
        banc.application.changer(.active)
        await attendre("Apple n'a pas été interrogé.") { banc.centre.gestes.contains("inscrire") }
        await banc.push.recevoir(jeton: Data([1, 2]))
        await banc.push.recevoir(jeton: Data([1, 2]))
        XCTAssertEqual(try jetons(banc), ["0102"], "Le même jeton ne repart pas.")
        await banc.push.recevoir(jeton: Data([3, 4]))
        XCTAssertEqual(try jetons(banc), ["0102", "0304"], "Apple a renouvelé le jeton.")
        XCTAssertEqual(banc.preferences.appareilInscrit, Self.appareil)

        // Le serveur a retiré l'appareil avec la session de l'autre école.
        banc.serveur["POST /auth/switch-tenant"] = .json(Self.ouverture(Self.saintJoseph, acces: "acces-2"), 200)
        try await banc.application.basculer(vers: Self.saintJoseph)
        await banc.push.recevoir(jeton: Data([3, 4]))
        XCTAssertEqual(try jetons(banc), ["0102", "0304", "0304"])
        let derniere = banc.serveur.requetes(Self.inscription).last
        XCTAssertEqual(derniere?.value(forHTTPHeaderField: "Authorization"), "Bearer acces-2", "Inscrit pour la nouvelle école.")
    }

    func testLaDeconnexionRetireLAppareilMemeSansReseau() async throws {
        for sansReseau in [false, true] {
            let banc = try banc()
            try await banc.application.ouvrir(session())
            await banc.push.recevoir(jeton: Data([1, 2]))
            if sansReseau { banc.serveur["POST /auth/logout"] = .horsLigne }
            await banc.application.deconnecter()
            XCTAssertTrue(banc.centre.gestes.contains("désinscrire"), "Le téléphone lui-même ne reçoit plus rien.")
            XCTAssertTrue(banc.centre.gestes.contains("effacer"), "Les messages affichés ne restent pas à la personne suivante.")
            XCTAssertEqual(banc.serveur.requetes("POST /auth/logout").count, 1, "Le serveur retire l'appareil avec sa session.")
            XCTAssertNil(banc.preferences.appareilInscrit)
            await banc.push.recevoir(jeton: Data([1, 2]))
            XCTAssertEqual(try jetons(banc), ["0102"], "Sans session, un jeton ne part nulle part.")
        }
    }

    func testUneSessionFermeeParLeServeurArreteLesMessages() async throws {
        let banc = try banc()
        try await banc.application.ouvrir(session())
        banc.serveur["GET /me"] = .json(Self.refus("SESSION_INVALID"), 401)
        banc.serveur["POST /auth/refresh"] = .json(Self.refus("SESSION_INVALID"), 401)
        await banc.application.session?.chargerProfil()
        XCTAssertNil(banc.application.session)
        XCTAssertTrue(banc.centre.gestes.contains("désinscrire"))
        XCTAssertFalse(banc.centre.gestes.contains("effacer"), "La même personne peut encore toucher un message reçu.")
    }

    func testLesNotificationsCoupeesDansLesReglagesRetirentLAppareil() async throws {
        let banc = try banc()
        let retrait = "DELETE /notifications/devices/\(Self.appareil.texteApi)"
        try await banc.application.ouvrir(session())
        // L'ouverture relit elle aussi l'accord, juste avant le profil : après elle, l'appareil n'est retiré que d'ici.
        await attendre("La session ne s'ouvre pas.") { banc.serveur.routes.contains("GET /me") }
        await banc.push.recevoir(jeton: Data([1, 2]))
        banc.centre.etat = .refusee
        banc.serveur[retrait] = .horsLigne
        await banc.push.actualiser()
        XCTAssertEqual(banc.preferences.appareilInscrit, Self.appareil, "Refait au prochain retour.")
        banc.serveur[retrait] = .json("", 204)
        await banc.push.actualiser()
        await banc.push.actualiser()
        XCTAssertEqual(banc.serveur.requetes(retrait).count, 2, "Retiré une fois pour toutes.")
        XCTAssertNil(banc.preferences.appareilInscrit)
        XCTAssertNotNil(banc.application.session)

        banc.centre.etat = .accordee
        await banc.push.actualiser()
        await banc.push.recevoir(jeton: Data([1, 2]))
        XCTAssertEqual(try jetons(banc), ["0102", "0102"], "Réactivées : l'appareil se réinscrit.")
    }

    func testUneInscriptionEchoueeSeDitPuisSeRefait() async throws {
        let banc = try banc()
        try await banc.application.ouvrir(session())
        banc.serveur[Self.inscription] = .json(Self.refus("SERVICE_UNAVAILABLE"), 503)
        await banc.push.recevoir(jeton: Data([1, 2]))
        XCTAssertTrue(banc.push.inscriptionEchouee)
        XCTAssertNil(banc.preferences.appareilInscrit)

        banc.serveur[Self.inscription] = .json(#"{"id":"\#(Self.appareil.texteApi)"}"#, 200)
        await banc.push.recevoir(jeton: Data([1, 2]))
        XCTAssertFalse(banc.push.inscriptionEchouee)
        banc.push.inscriptionRefusee()
        XCTAssertTrue(banc.push.inscriptionEchouee, "Apple n'a pas donné de jeton.")
    }

    // MARK: Notification touchée

    func testUneNotificationToucheeOuvreLaBonneRubriqueApresControle() async throws {
        let banc = try banc()
        try await banc.application.ouvrir(session())
        await toucher(banc)
        let session = try XCTUnwrap(banc.application.session)
        XCTAssertNil(banc.application.obstacle)
        XCTAssertEqual(session.onglet, .enfants)
        XCTAssertEqual(session.departs[.enfants]?.route, RouteEnfant(enfant: Self.enfant, rubrique: .finances))

        // Session et destinataire, puis droits du moment, puis lien avec l'enfant.
        let routes = banc.serveur.routes
        let lue = try XCTUnwrap(routes.firstIndex(of: Self.lecture))
        let droits = try XCTUnwrap(routes[lue...].firstIndex(of: "GET /me"))
        XCTAssertTrue(routes[droits...].contains("GET /family/children"))
        let ouverte = "POST /notifications/\(Self.id.texteApi)/read"
        await attendre("L'ouverture n'est pas comptée.") { !banc.serveur.requetes(ouverte).isEmpty }
        XCTAssertEqual(banc.serveur.requetes(ouverte).first?.url?.query, "source=push")
    }

    /// L'écran d'un envoi se refermerait sous la page ouverte : le document serait perdu sans un mot.
    func testUneNotificationAttendQuUnDocumentSoitArrive() async throws {
        let banc = try banc()
        try await banc.application.ouvrir(session())
        let session = try XCTUnwrap(banc.application.session)
        session.envoiEnCours = true
        banc.push.toucher(Self.id)
        await attendre("La demande ne se voit pas.") { banc.application.ouvertureEnCours }
        try await Task.sleep(nanoseconds: 50_000_000)
        XCTAssertEqual(session.ouvertures, 0, "Rien ne s'est refermé.")
        XCTAssertFalse(banc.serveur.routes.contains(Self.lecture))
        session.envoiEnCours = false
        await attendre("La notification reste sans suite.") { !banc.application.ouvertureEnCours && banc.push.touchee == nil }
        XCTAssertEqual(session.onglet, .enfants)
        XCTAssertEqual(session.ouvertures, 1)
    }

    func testSansSessionLaConnexionPuisLaRessource() async throws {
        let banc = try banc()
        // L'application était fermée : le message arrive avant tout le reste.
        banc.push.toucher(Self.id)
        await banc.application.demarrer()
        XCTAssertEqual(banc.application.avis, "Connectez-vous pour lire votre notification.")
        XCTAssertEqual(banc.serveur.routes, [], "Rien ne se lit sans session.")

        try await banc.application.poursuivre(.ouverte(session()))
        await attendre("La notification est perdue.") { banc.push.touchee == nil }
        XCTAssertEqual(banc.application.session?.onglet, .enfants)
        XCTAssertNil(banc.application.avis)
    }

    func testUneSessionExpireeGardeLaNotificationJusquALaConnexion() async throws {
        let banc = try banc()
        let reponse = banc.serveur[Self.lecture]
        try await banc.application.ouvrir(session())
        banc.serveur[Self.lecture] = .json(Self.refus("SESSION_INVALID"), 401)
        banc.serveur["POST /auth/refresh"] = .json(Self.refus("SESSION_INVALID"), 401)
        banc.push.toucher(Self.id)
        await attendre("La session devrait être fermée.") { banc.application.session == nil }
        XCTAssertEqual(banc.push.touchee, Self.id)
        XCTAssertNil(banc.application.obstacle, "L'écran de connexion dit déjà pourquoi.")

        banc.serveur[Self.lecture] = reponse
        await attendre("L'essai précédent n'est pas fini.") { !banc.application.ouvertureEnCours }
        try await banc.application.ouvrir(session())
        await attendre("La notification est perdue.") { banc.push.touchee == nil }
        XCTAssertEqual(banc.application.session?.onglet, .enfants)
    }

    private func ailleurs(_ ecole: UUID) -> Serveur.Reponse {
        .json(Self.refus(
            "NOTIFICATION_OTHER_SCHOOL", donnees: #"{"tenant_id":"\#(ecole.texteApi)","tenant_name":"Institut Saint-Joseph"}"#
        ), 409)
    }

    func testUneAutreEcoleEstProposeePuisOuverte() async throws {
        let banc = try banc()
        let reponse = banc.serveur[Self.lecture]
        try await banc.application.ouvrir(session())
        banc.serveur[Self.lecture] = ailleurs(Self.saintJoseph.tenantId)
        await toucher(banc)
        let obstacle = EtatApplication.Obstacle.autreEcole(Self.saintJoseph, saisiesPerdues: 0)
        XCTAssertEqual(banc.application.obstacle, obstacle)
        XCTAssertEqual(
            obstacle.message, "Cette notification vient de « Institut Saint-Joseph ». Changez d’établissement pour la lire."
        )
        XCTAssertEqual(banc.application.session?.ouverte.etablissement, Self.lumiere, "Rien ne change sans son accord.")

        banc.serveur["POST /auth/switch-tenant"] = .json(Self.ouverture(Self.saintJoseph, acces: "acces-2"), 200)
        banc.serveur[Self.lecture] = reponse
        await banc.application.changerPourLaNotification(vers: Self.saintJoseph)
        await attendre("La notification est perdue.") { banc.push.touchee == nil }
        XCTAssertEqual(banc.application.session?.ouverte.etablissement, Self.saintJoseph)
        XCTAssertEqual(banc.application.session?.onglet, .enfants)
        XCTAssertNil(banc.application.obstacle)
    }

    /// Sur un réseau lent, changer d'école prend des secondes : sans rien à l'écran, le bouton semble sans effet.
    func testLeChangementDEcoleSeVoitPendantQuIlSeFait() async throws {
        let banc = try banc()
        let reponse = banc.serveur[Self.lecture]
        try await banc.application.ouvrir(session())
        banc.serveur[Self.lecture] = ailleurs(Self.saintJoseph.tenantId)
        await toucher(banc)
        banc.serveur["POST /auth/switch-tenant"] = .lente(Self.ouverture(Self.saintJoseph, acces: "acces-2"), 200)
        banc.serveur[Self.lecture] = reponse
        let application = banc.application
        let changement = Task { await application.changerPourLaNotification(vers: Self.saintJoseph) }
        await attendre("Le changement n'est pas demandé.") { !banc.serveur.requetes("POST /auth/switch-tenant").isEmpty }
        XCTAssertEqual(application.session?.ouverte.etablissement, Self.lumiere)
        XCTAssertTrue(application.ouvertureEnCours, "« Ouverture de votre notification… »")
        await changement.value
        await attendre("La notification est perdue.") { banc.push.touchee == nil && !application.ouvertureEnCours }
        XCTAssertEqual(application.session?.onglet, .enfants)
    }

    func testSansReseauLeChangementDEcoleSeDitEtSeRetente() async throws {
        let banc = try banc()
        try await banc.application.ouvrir(session())
        banc.serveur[Self.lecture] = ailleurs(Self.saintJoseph.tenantId)
        await toucher(banc)
        banc.serveur["POST /auth/switch-tenant"] = .horsLigne
        await banc.application.changerPourLaNotification(vers: Self.saintJoseph)
        XCTAssertEqual(banc.application.obstacle, .passager(MessagesErreur.texte(ErreurApi.horsLigne)))
        XCTAssertFalse(banc.application.ouvertureEnCours)
        XCTAssertEqual(banc.application.session?.ouverte.etablissement, Self.lumiere)
        XCTAssertEqual(banc.push.touchee, Self.id, "« Réessayer » la retrouve.")
    }

    /// Validé sans réseau, l'appel part après ses présences : lui seul peut rester à envoyer.
    func testUnAppelPasEncoreTransmisEstAnnonceAvantDeChangerDEcole() async throws {
        let banc = try banc()
        try await banc.application.ouvrir(session())
        let appel = SeanceAppel.journaliere(classe: UUID(), date: JourCalendaire(date: Date()))
        try await banc.application.session?.enregistrer([], sujet: "1re A", transmettre: appel)
        banc.serveur[Self.lecture] = ailleurs(Self.saintJoseph.tenantId)
        await toucher(banc)
        XCTAssertEqual(banc.application.obstacle, .autreEcole(Self.saintJoseph, saisiesPerdues: 1))
    }

    func testRenoncerNeChangePasDEcole() async throws {
        let banc = try banc()
        try await banc.application.ouvrir(session())
        banc.serveur[Self.lecture] = ailleurs(Self.saintJoseph.tenantId)
        await toucher(banc)
        banc.application.renoncerALaNotification()
        XCTAssertNil(banc.push.touchee)
        XCTAssertNil(banc.application.obstacle)
        XCTAssertEqual(banc.application.session?.ouverte.etablissement, Self.lumiere)
        XCTAssertTrue(banc.serveur.requetes("POST /auth/switch-tenant").isEmpty)
    }

    func testUneEcoleRejointeDepuisLaConnexionDemandeDeSeReconnecter() async throws {
        let banc = try banc()
        try await banc.application.ouvrir(session())
        banc.serveur[Self.lecture] = ailleurs(UUID())
        await toucher(banc)
        XCTAssertEqual(banc.application.obstacle?.message.contains("« Institut Saint-Joseph ». Reconnectez-vous"), true)
    }

    func testDesSaisiesNonEnvoyeesSontAnnonceesAvantDeChangerDEcole() async {
        let message = EtatApplication.Obstacle.autreEcole(Self.saintJoseph, saisiesPerdues: 2).message
        XCTAssertTrue(message.hasSuffix("2 saisies n’ont pas été envoyées et seront perdues."), message)
    }

    func testUnDroitPerduEstDitSansRienOuvrir() async throws {
        let banc = try banc()
        try await banc.application.ouvrir(session())
        await banc.application.session?.chargerProfil()
        let onglet = banc.application.session?.onglet
        // Le profil gardé sur l'appareil disait encore « parent ».
        banc.serveur["GET /me"] = .json(Self.profil(#"{"kind":"system","code":"PERSONNEL","name":"Personnel"}"#), 200)
        await toucher(banc)
        XCTAssertEqual(banc.application.obstacle, .definitif(MessagesErreur.accesPerdu))
        XCTAssertEqual(banc.application.session?.departs, [:])
        XCTAssertNotEqual(banc.application.session?.onglet, .enfants, "Onglet précédent : \(String(describing: onglet))")
        XCTAssertNil(banc.push.touchee, "Il n'y a rien à réessayer.")
    }

    func testUnEnfantQuiNEstPlusRattacheNeSOuvrePas() async throws {
        let banc = try banc()
        try await banc.application.ouvrir(session())
        await banc.application.session?.modeleFamille.charger()
        banc.serveur["GET /family/children"] = .json(Self.enfants([UUID()]), 200)
        await toucher(banc)
        XCTAssertEqual(banc.application.obstacle, .definitif(MessagesErreur.accesPerdu))
        XCTAssertEqual(banc.application.session?.departs, [:])
    }

    /// Le serveur répond la même chose si elle a disparu ou si elle est à quelqu'un d'autre.
    func testLaNotificationDUneAutrePersonneResteFermee() async throws {
        let banc = try banc()
        try await banc.application.ouvrir(session())
        banc.serveur[Self.lecture] = nil
        await toucher(banc)
        XCTAssertEqual(
            banc.application.obstacle, .definitif("Cette notification n’existe plus, ou elle s’adresse à un autre compte.")
        )
        XCTAssertNil(banc.push.touchee)
    }

    func testSansReseauLaNotificationAttendUnNouvelEssai() async throws {
        let banc = try banc()
        let reponse = banc.serveur[Self.lecture]
        try await banc.application.ouvrir(session())
        banc.serveur[Self.lecture] = .horsLigne
        await toucher(banc)
        XCTAssertEqual(banc.application.obstacle, .passager(MessagesErreur.texte(ErreurApi.horsLigne)))
        XCTAssertEqual(banc.push.touchee, Self.id)
        banc.serveur[Self.lecture] = reponse
        await banc.application.ouvrirLaNotification()
        XCTAssertNil(banc.application.obstacle)
        XCTAssertEqual(banc.application.session?.onglet, .enfants)
    }

    /// Une fratrie : le premier est affiché, la notification concerne l'autre.
    func testLesNotesPublieesOuvrentLEnfantDeLaClasseEtNonCeluiQuiEstAffiche() async throws {
        let banc = try banc()
        let autre = UUID(), classes = [UUID(), UUID()]
        banc.serveur["GET /family/children"] = .json(Self.enfants([Self.enfant, autre], classes: classes), 200)
        try await banc.application.ouvrir(session())
        banc.serveur[Self.lecture] = .json(
            Self.notification("evaluation.published", "/famille", donnees: #"{"class_id":"\#(classes[1].texteApi)"}"#), 200
        )
        await toucher(banc)
        let travail = try XCTUnwrap(banc.application.session)
        XCTAssertEqual(travail.modeleFamille.enfant?.id, Self.enfant)
        XCTAssertEqual(travail.departs[.enfants]?.route, RouteEnfant(enfant: autre, rubrique: .notes))
        XCTAssertEqual(travail.onglet, .enfants)
    }

    func testUnEnfantQuOnNePeutDevinerSeChoisit() async throws {
        let banc = try banc()
        banc.serveur["GET /family/children"] = .json(Self.enfants([Self.enfant, UUID()]), 200)
        try await banc.application.ouvrir(session())
        for (type, onglet) in [("mark.corrected", Onglet.enfants), ("invoice.issued", .paiements)] {
            banc.serveur[Self.lecture] = .json(Self.notification(type, "/famille"), 200)
            await toucher(banc)
            XCTAssertNil(banc.application.obstacle)
            XCTAssertEqual(banc.application.session?.onglet, onglet, type)
            let depart = try XCTUnwrap(banc.application.session?.departs[onglet])
            XCTAssertNil(depart.route, "Aucun dossier ne s'ouvre à la place d'un autre.")
        }
    }

    func testUnDocumentPartageOuvreLesDocumentsDeLEnfant() async throws {
        let banc = try banc()
        try await banc.application.ouvrir(session())
        banc.serveur[Self.lecture] = .json(Self.notification("document.available", "/documents"), 200)
        await toucher(banc)
        XCTAssertEqual(banc.application.session?.departs[.enfants]?.route, RouteEnfant(enfant: Self.enfant, rubrique: .documents))
        XCTAssertEqual(banc.application.session?.onglet, .enfants)
    }

    /// La page visée est déjà à l'écran, ou un document la cache : la toucher de nouveau doit la relire.
    func testUneNotificationRepartToujoursDUnePageNeuve() async throws {
        let banc = try banc()
        try await banc.application.ouvrir(session())
        await toucher(banc)
        let travail = try XCTUnwrap(banc.application.session)
        let (premier, ouvertures) = (try XCTUnwrap(travail.departs[.enfants]), travail.ouvertures)
        travail.onglet = .paiements
        await toucher(banc)
        let second = try XCTUnwrap(travail.departs[.enfants])
        XCTAssertEqual(second.route, premier.route)
        XCTAssertNotEqual(second.rang, premier.rang, "Sinon la page restée ouverte garderait ses données d'avant.")
        XCTAssertEqual(travail.onglet, .enfants)
        XCTAssertNil(travail.departs[.paiements], "Les autres onglets ne bougent pas.")
        XCTAssertNotEqual(travail.ouvertures, ouvertures, "Un PDF resté ouvert cacherait la page.")
        travail.choisir(.parent)
        XCTAssertEqual(travail.departs, [:], "Revenir plus tard à cet espace ne rouvre pas ce dossier.")
    }

    /// Un appel en cours ne se ferme pas parce que son propre enfant est absent.
    func testUnEnseignantLitLAbsenceDeSonEnfantSansQuitterSonEspace() async throws {
        let banc = try banc()
        banc.serveur["GET /me"] = .json(Self.profil(Self.enseignant + "," + Self.parent, tuteur: true), 200)
        try await banc.application.ouvrir(session())
        let absence = Self.notification("attendance.absence", "/famille/\(Self.enfant.texteApi)?onglet=absences")
        banc.serveur[Self.lecture] = .json(absence, 200)
        await toucher(banc)
        let travail = try XCTUnwrap(banc.application.session)
        XCTAssertEqual(travail.pageOuverte, .famille(RouteEnfant(enfant: Self.enfant, rubrique: .presences)))
        XCTAssertEqual(travail.espace, .enseignant)
        XCTAssertNil(banc.preferences.espace, "Demain, l'application s'ouvre encore sur ses classes.")

        banc.serveur["GET /family/children"] = .json(Self.enfants([Self.enfant, UUID()]), 200)
        banc.serveur[Self.lecture] = .json(Self.notification("mark.corrected", "/famille"), 200)
        await toucher(banc)
        XCTAssertEqual(travail.pageOuverte, .famille(nil), "Deux enfants : la liste, pour choisir.")
    }

    func testCeQuiNEstPasUnDossierSOuvreParDessusLesOnglets() async throws {
        let banc = try banc()
        banc.serveur["GET /me"] = .json(Self.profil(Self.enseignant, droits: ["timetable.read", "grade.create"], employe: true), 200)
        try await banc.application.ouvrir(session())
        for (type, lien, page) in [
            ("payroll.payslip_available", "/compte/fiches-de-paie", SessionDeTravail.PageOuverte.ecran(.fichesDePaie)),
            ("timetable.published", "/scolarite/emploi-du-temps", .ecran(.maSemaine)),
            ("evaluation.marks_missing", "/enseignement/notes-manquantes", .ecran(.notesACompleter)),
            ("account.security", "/compte/sessions", .ecran(.appareils)),
            ("announcement.published", nil, .notifications),
        ] {
            banc.serveur[Self.lecture] = .json(Self.notification(type, lien), 200)
            await toucher(banc)
            XCTAssertEqual(banc.application.session?.pageOuverte, page, type)
        }
    }

    func testUneAnnonceSeLitDansLOngletDesNotifications() async throws {
        let banc = try banc()
        try await banc.application.ouvrir(session())
        banc.serveur[Self.lecture] = .json(Self.notification("announcement.published", "/famille"), 200)
        await toucher(banc)
        XCTAssertEqual(banc.application.session?.onglet, .notifications)
        XCTAssertNil(banc.application.session?.pageOuverte)
        await attendre("La liste affichée ne se relit pas.") { (banc.application.session?.reception ?? 0) > 0 }
    }

    /// Au lancement, l'accueil demande déjà les enfants : juger sans attendre sa réponse dirait à tort
    /// que l'enfant n'est plus rattaché.
    func testDeuxDemandesDesEnfantsAttendentLaMemeReponse() async throws {
        let banc = try banc()
        try await banc.application.ouvrir(session())
        let famille = try XCTUnwrap(banc.application.session?.modeleFamille)
        banc.serveur["GET /family/children"] = .lente(Self.enfants([Self.enfant]), 200)
        let accueil = Task { await famille.charger() }
        await attendre("L'accueil ne demande rien.") { !banc.serveur.requetes("GET /family/children").isEmpty }
        await famille.charger()
        XCTAssertNotNil(famille.enfant(Self.enfant))
        await accueil.value
        XCTAssertEqual(banc.serveur.requetes("GET /family/children").count, 1)
    }

    // MARK: Construction

    /// Le droit demandé à Apple et l'environnement annoncé au serveur viennent du même réglage.
    func testLEnvironnementDApplePasseParInfoPlist() async throws {
        guard let valeur = Bundle.main.object(forInfoDictionaryKey: "ApsEnvironment") as? String else {
            throw XCTSkip("Ces tests ne s'exécutent pas dans l'application construite par Xcode.")
        }
        #if DEBUG
        XCTAssertEqual(valeur, "development")
        XCTAssertEqual(EnvironnementPush.deCetteConstruction, .essai)
        #else
        XCTAssertEqual(valeur, "production")
        XCTAssertEqual(EnvironnementPush.deCetteConstruction, .production)
        #endif
    }
}
