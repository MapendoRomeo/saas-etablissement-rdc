import Foundation

public struct RequeteApi: Sendable {
    public enum Methode: String, Sendable {
        case get = "GET"
        case post = "POST"
        case put = "PUT"
        case delete = "DELETE"
    }

    public var methode: Methode
    public var chemin: String
    public var parametres: [URLQueryItem]
    public var corps: Data?
    public var cleIdempotence: String?
    /// Preuve d'identité confirmée, exigée par les actions sensibles.
    var confirmation: String?
    /// Empreinte de la version déjà détenue : le serveur répond `304` si elle est à jour.
    var empreinteConnue: String?

    public init(
        _ methode: Methode = .get,
        _ chemin: String,
        parametres: [URLQueryItem] = [],
        corps: Data? = nil,
        cleIdempotence: String? = nil
    ) {
        self.methode = methode
        self.chemin = chemin
        self.parametres = parametres
        self.corps = corps
        self.cleIdempotence = cleIdempotence
    }

    /// Requête dont le corps est encodé en JSON.
    public static func json<T: Encodable>(
        _ methode: Methode,
        _ chemin: String,
        _ valeur: T,
        cleIdempotence: String? = nil
    ) throws -> RequeteApi {
        RequeteApi(methode, chemin, corps: try CodageJson.encoder(valeur), cleIdempotence: cleIdempotence)
    }
}

extension UUID {
    /// Forme minuscule attendue par l'API (`uuidString` est en majuscules).
    public var texteApi: String { uuidString.lowercased() }
}

/// Assemble les paramètres de requête en ignorant les valeurs absentes.
public func parametresDefinis(_ valeurs: KeyValuePairs<String, String?>) -> [URLQueryItem] {
    valeurs.compactMap { nom, valeur in
        valeur.map { URLQueryItem(name: nom, value: $0) }
    }
}
