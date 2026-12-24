import Foundation
import XCTest
#if canImport(FoundationNetworking)
import FoundationNetworking
#endif
@testable import SaasKit

/// Serveur simulé : répond selon une fonction et mémorise chaque requête reçue.
final class ServeurSimule: TransportHttp, @unchecked Sendable {
    struct Reponse {
        var statut = 200
        var corps = Data()
        var entetes: [String: String] = [:]

        static func json(_ texte: String, statut: Int = 200, entetes: [String: String] = [:]) -> Reponse {
            Reponse(statut: statut, corps: Data(texte.utf8), entetes: entetes)
        }

        static func erreur(_ statut: Int, _ code: String, entetes: [String: String] = [:]) -> Reponse {
            json(
                #"{"code":"\#(code)","message":"texte du serveur","details":[],"request_id":"req_1","trace_id":"t"}"#,
                statut: statut, entetes: entetes
            )
        }
    }

    typealias Gestionnaire = @Sendable (URLRequest, Int) async throws -> Reponse

    private let verrou = NSLock()
    private var journal: [URLRequest] = []
    private var gestionnaire: Gestionnaire

    init(_ gestionnaire: @escaping Gestionnaire) { self.gestionnaire = gestionnaire }

    var requetes: [URLRequest] { verrou.withLock { journal } }

    func requetes(vers chemin: String) -> [URLRequest] {
        requetes.filter { $0.url?.path == chemin }
    }

    func repondre(_ nouveau: @escaping Gestionnaire) {
        verrou.withLock { gestionnaire = nouveau }
    }

    func envoyer(_ requete: URLRequest) async throws -> (Data, HTTPURLResponse) {
        let (rang, courant) = verrou.withLock { () -> (Int, Gestionnaire) in
            journal.append(requete)
            return (journal.count, gestionnaire)
        }
        let reponse = try await courant(requete, rang)
        let http = HTTPURLResponse(
            url: requete.url!, statusCode: reponse.statut, httpVersion: "HTTP/1.1", headerFields: reponse.entetes
        )!
        return (reponse.corps, http)
    }
}

final class CoffreMemoire: CoffreSession, @unchecked Sendable {
    struct Illisible: Error {}
    private let verrou = NSLock()
    private var contenu: SessionOuverte?
    private var ecritures = 0
    var estVerrouille = false

    init(_ session: SessionOuverte? = nil) { contenu = session }

    var session: SessionOuverte? { verrou.withLock { contenu } }
    var nombreEcritures: Int { verrou.withLock { ecritures } }

    func lire() throws -> SessionOuverte? {
        if estVerrouille { throw Illisible() }
        return session
    }

    func enregistrer(_ session: SessionOuverte) throws {
        verrou.withLock { contenu = session; ecritures += 1 }
    }

    func effacer() throws { verrou.withLock { contenu = nil } }
}

/// Horloge pilotée par les tests.
final class HorlogeSimulee: @unchecked Sendable {
    private let verrou = NSLock()
    private var instant: Date

    init(_ texte: String = "2026-10-17T08:00:00Z") { instant = Horodatage.analyser(texte)! }

    var maintenant: Date { verrou.withLock { instant } }
    func avancer(_ secondes: TimeInterval) { verrou.withLock { instant += secondes } }
    var lecture: @Sendable () -> Date { { self.maintenant } }
}

/// Collecte thread-safe d'événements.
final class Journal<Element: Sendable>: @unchecked Sendable {
    private let verrou = NSLock()
    private var elements: [Element] = []
    func ajouter(_ element: Element) { verrou.withLock { elements.append(element) } }
    var tout: [Element] { verrou.withLock { elements } }
}

enum Exemple {
    static let utilisateur = UUID(uuidString: "01900000-0000-7000-8000-000000000001")!
    static let lumiere = Etablissement(
        membershipId: UUID(uuidString: "01900000-0000-7000-8000-0000000000a1")!,
        tenantId: UUID(uuidString: "01900000-0000-7000-8000-0000000000b1")!,
        tenantName: "École Lumière"
    )
    static let saintJoseph = Etablissement(
        membershipId: UUID(uuidString: "01900000-0000-7000-8000-0000000000a2")!,
        tenantId: UUID(uuidString: "01900000-0000-7000-8000-0000000000b2")!,
        tenantName: "Institut Saint-Joseph"
    )

    static let configuration = try! ConfigurationApi(adresse: "https://api.test", autoriserHttpLocal: false)

    static func client(_ serveur: ServeurSimule) -> ClientApi {
        ClientApi(configuration: configuration, transport: serveur, agent: "Tests")
    }

    static func session(
        acces: String = "acces-1",
        rafraichissement: String = "raf-1",
        etablissement: Etablissement = lumiere,
        accesExpireLe: Date,
        rafraichissementExpireLe: Date? = nil
    ) -> SessionOuverte {
        SessionOuverte(
            jetonAcces: acces, jetonRafraichissement: rafraichissement,
            accesExpireLe: accesExpireLe,
            rafraichissementExpireLe: rafraichissementExpireLe ?? accesExpireLe.addingTimeInterval(86_400),
            userId: utilisateur, email: "enseignant@exemple.test",
            etablissement: etablissement, etablissements: [lumiere, saintJoseph]
        )
    }

    static func jsonSession(
        acces: String, rafraichissement: String, etablissement: Etablissement = lumiere
    ) -> String {
        """
        {"selection_required":false,"access_token":"\(acces)","refresh_token":"\(rafraichissement)",
         "token_type":"Bearer","expires_in":900,"refresh_expires_in":2592000,
         "user_id":"\(utilisateur.texteApi)","email":"enseignant@exemple.test",
         "tenant":{"membership_id":"\(etablissement.membershipId.texteApi)","tenant_id":"\(etablissement.tenantId.texteApi)","tenant_name":"\(etablissement.tenantName)"},
         "memberships":[{"membership_id":"\(lumiere.membershipId.texteApi)","tenant_id":"\(lumiere.tenantId.texteApi)","tenant_name":"École Lumière"}]}
        """
    }
}

extension URLRequest {
    var corpsJson: [String: Any] {
        guard let httpBody, let objet = try? JSONSerialization.jsonObject(with: httpBody) else { return [:] }
        return objet as? [String: Any] ?? [:]
    }
}

/// `XCTAssertThrowsError` pour une expression asynchrone, avec l'erreur traduite.
func assertEchec<T>(
    _ expression: @autoclosure () async throws -> T,
    _ attendue: ErreurApi,
    file: StaticString = #filePath,
    line: UInt = #line
) async {
    do {
        _ = try await expression()
        XCTFail("Une erreur était attendue : \(attendue)", file: file, line: line)
    } catch {
        XCTAssertEqual(ErreurApi.depuis(error), attendue, file: file, line: line)
    }
}
