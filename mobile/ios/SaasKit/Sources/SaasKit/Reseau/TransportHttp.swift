import Foundation
#if canImport(FoundationNetworking)
import FoundationNetworking
#endif

/// Point d'entrée réseau unique, remplaçable dans les tests.
public protocol TransportHttp: Sendable {
    func envoyer(_ requete: URLRequest) async throws -> (Data, HTTPURLResponse)
}

public struct TransportURLSession: TransportHttp {
    private let session: URLSession

    public init(session: URLSession) {
        self.session = session
    }

    /// Session éphémère : ni cache disque, ni cookies, ni identifiants conservés.
    /// Le cache hors ligne est géré explicitement par `CacheLecture`, purgé avec la session.
    public static func parDefaut() -> TransportURLSession {
        let configuration = URLSessionConfiguration.ephemeral
        configuration.timeoutIntervalForRequest = 30
        configuration.timeoutIntervalForResource = 90
        configuration.httpShouldSetCookies = false
        configuration.httpCookieAcceptPolicy = .never
        configuration.requestCachePolicy = .reloadIgnoringLocalCacheData
        configuration.urlCache = nil
        return TransportURLSession(session: URLSession(configuration: configuration))
    }

    public func envoyer(_ requete: URLRequest) async throws -> (Data, HTTPURLResponse) {
        let (donnees, reponse) = try await session.data(for: requete)
        guard let http = reponse as? HTTPURLResponse else { throw URLError(.badServerResponse) }
        return (donnees, http)
    }
}
