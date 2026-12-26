import Foundation
#if canImport(FoundationNetworking)
import FoundationNetworking
#endif

/// Point d'entrée réseau unique, remplaçable dans les tests.
public protocol TransportHttp: Sendable {
    func envoyer(_ requete: URLRequest) async throws -> (Data, HTTPURLResponse)
    /// Envoie un fichier depuis la mémoire : il n'est jamais écrit sur l'appareil.
    /// - Parameter progression: part réellement partie, de 0 à 1.
    func deposer(
        _ fichier: Data, _ requete: URLRequest, progression: @escaping @Sendable (Double) -> Void
    ) async throws -> (Data, HTTPURLResponse)
}

extension TransportHttp {
    /// Un transport qui ne mesure rien n'annonce rien : la progression reste à zéro jusqu'à la réponse.
    public func deposer(
        _ fichier: Data, _ requete: URLRequest, progression: @escaping @Sendable (Double) -> Void
    ) async throws -> (Data, HTTPURLResponse) {
        var demande = requete
        demande.httpBody = fichier
        return try await envoyer(demande)
    }
}

public struct TransportURLSession: TransportHttp {
    private let session: URLSession
    private let depots: URLSession

    init(session: URLSession, depots: URLSession) {
        self.session = session
        self.depots = depots
    }

    /// Session éphémère : ni cache disque, ni cookies, ni identifiants conservés.
    /// Le cache hors ligne est géré explicitement par `CacheLecture`, purgé avec la session.
    public static func parDefaut() -> TransportURLSession {
        // Vingt mégaoctets sur un réseau lent prennent des minutes, à lire comme à envoyer : seul un silence dit la panne.
        // Les derniers octets confiés au téléphone mettent parfois plus de trente secondes à partir.
        TransportURLSession(session: ephemere(silence: 30, duree: 900), depots: ephemere(silence: 120, duree: 900))
    }

    /// - Parameters:
    ///   - silence: temps sans rien envoyer ni recevoir au bout duquel l'échange s'arrête.
    ///   - duree: temps laissé à l'échange entier.
    private static func ephemere(silence: TimeInterval, duree: TimeInterval) -> URLSession {
        let configuration = URLSessionConfiguration.ephemeral
        configuration.timeoutIntervalForRequest = silence
        configuration.timeoutIntervalForResource = duree
        configuration.httpShouldSetCookies = false
        configuration.httpCookieAcceptPolicy = .never
        configuration.requestCachePolicy = .reloadIgnoringLocalCacheData
        configuration.urlCache = nil
        return URLSession(configuration: configuration)
    }

    public func envoyer(_ requete: URLRequest) async throws -> (Data, HTTPURLResponse) {
        try Self.http(try await session.data(for: requete))
    }

    public func deposer(
        _ fichier: Data, _ requete: URLRequest, progression: @escaping @Sendable (Double) -> Void
    ) async throws -> (Data, HTTPURLResponse) {
        try Self.http(try await depots.upload(for: requete, from: fichier, delegate: SuiviDEnvoi(progression)))
    }

    private static func http(_ echange: (Data, URLResponse)) throws -> (Data, HTTPURLResponse) {
        guard let http = echange.1 as? HTTPURLResponse else { throw URLError(.badServerResponse) }
        return (echange.0, http)
    }
}

/// `URLSession` ne dit ce qui est parti qu'à un délégué.
private final class SuiviDEnvoi: NSObject, URLSessionTaskDelegate, Sendable {
    private let progression: @Sendable (Double) -> Void

    init(_ progression: @escaping @Sendable (Double) -> Void) { self.progression = progression }

    func urlSession(
        _ session: URLSession, task: URLSessionTask, didSendBodyData bytesSent: Int64, totalBytesSent: Int64,
        totalBytesExpectedToSend: Int64
    ) {
        guard totalBytesExpectedToSend > 0 else { return }
        progression(min(1, Double(totalBytesSent) / Double(totalBytesExpectedToSend)))
    }
}
