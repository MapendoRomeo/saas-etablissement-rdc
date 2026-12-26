import Foundation

/// Adresse de l'API, fournie à la compilation (`API_BASE_URL`, voir project.yml).
/// Aucune adresse n'est supposée par défaut : une valeur absente est une erreur
/// de configuration affichée comme telle.
public struct ConfigurationApi: Equatable, Sendable {
    public let urlDeBase: URL

    public enum Erreur: Error, Equatable, Sendable {
        case absente
        case invalide
        case nonSecurisee
    }

    /// - Parameter autoriserHttpLocal: tolère `http://` vers la machine locale
    ///   uniquement (développement) ; tout autre hôte exige HTTPS.
    public init(adresse: String?, autoriserHttpLocal: Bool) throws {
        let texte = (adresse ?? "").trimmingCharacters(in: .whitespacesAndNewlines)
        guard !texte.isEmpty else { throw Erreur.absente }
        guard let composants = URLComponents(string: texte),
              let schema = composants.scheme?.lowercased(),
              let hote = composants.host?.lowercased(), !hote.isEmpty,
              composants.query == nil, composants.fragment == nil,
              composants.user == nil, composants.password == nil,
              let url = composants.url
        else { throw Erreur.invalide }

        switch schema {
        case "https":
            break
        case "http":
            guard autoriserHttpLocal, Self.hotesLocaux.contains(hote) else { throw Erreur.nonSecurisee }
        default:
            throw Erreur.invalide
        }
        urlDeBase = url
    }

    private static let hotesLocaux: Set<String> = ["localhost", "127.0.0.1", "::1", "[::1]"]

    func url(chemin: String, parametres: [URLQueryItem]) throws -> URL {
        guard var composants = URLComponents(url: urlDeBase, resolvingAgainstBaseURL: false) else {
            throw Erreur.invalide
        }
        let base = composants.path.hasSuffix("/") ? String(composants.path.dropLast()) : composants.path
        composants.path = base + (chemin.hasPrefix("/") ? chemin : "/" + chemin)
        composants.queryItems = parametres.isEmpty ? nil : parametres
        // `URLComponents` laisse « + » tel quel, que les serveurs lisent comme une espace.
        composants.percentEncodedQuery = composants.percentEncodedQuery?
            .replacingOccurrences(of: "+", with: "%2B")
        guard let url = composants.url else { throw Erreur.invalide }
        return url
    }

    /// Vrai si l'URL vise l'API elle-même : le jeton d'accès ne doit partir nulle part ailleurs.
    func estInterne(_ url: URL) -> Bool {
        url.scheme?.lowercased() == urlDeBase.scheme?.lowercased()
            && url.host?.lowercased() == urlDeBase.host?.lowercased()
            && url.port == urlDeBase.port
    }
}

extension ConfigurationApi.Erreur {
    public var message: String {
        switch self {
        case .absente:
            return "L’adresse du service n’est pas configurée dans cette version de l’application."
        case .invalide:
            return "L’adresse du service configurée dans cette version de l’application est invalide."
        case .nonSecurisee:
            return "L’adresse du service doit être sécurisée (HTTPS)."
        }
    }
}
