import Foundation

// Formes partagées par tous les modules (docs/architecture/contrats-modules.md § 2).
// Les noms de propriétés sont ceux des champs JSON.

public struct ReferenceEleve: Codable, Hashable, Identifiable, Sendable {
    public let id: UUID
    public let matricule: String?
    public let displayName: String
}

public struct ReferenceClasse: Codable, Hashable, Identifiable, Sendable {
    public let id: UUID
    public let displayName: String
}

public struct ReferencePersonne: Codable, Hashable, Identifiable, Sendable {
    public let id: UUID
    public let displayName: String
}

/// Matière, salle, année… : tout ce qui se résume à un identifiant et un nom.
public struct ReferenceNommee: Codable, Hashable, Identifiable, Sendable {
    public let id: UUID
    public let name: String
}

public struct Liste<Element: Decodable & Sendable>: Decodable, Sendable {
    public let items: [Element]
}

public struct Page<Element: Decodable & Sendable>: Decodable, Sendable {
    public let items: [Element]
    public let page: Int
    public let pageSize: Int
    public let total: Int

    public var aUneSuite: Bool { page * pageSize < total }
}

/// Énumération du serveur : une valeur ajoutée après la sortie de cette version de
/// l'application est lue comme `inconnu` au lieu de rendre toute la réponse illisible.
public protocol ValeurOuverte: RawRepresentable, Decodable where RawValue == String {
    static var inconnu: Self { get }
}

extension ValeurOuverte {
    public init(from decoder: Decoder) throws {
        let texte = try decoder.singleValueContainer().decode(String.self)
        self = Self(rawValue: texte) ?? .inconnu
    }
}

/// Nombre exact transmis en chaîne (`"16.50"`), ou en nombre par tolérance.
public struct Decimale: Hashable, Comparable, Sendable {
    public let valeur: Decimal

    public init(_ valeur: Decimal) { self.valeur = valeur }

    public static func < (gauche: Decimale, droite: Decimale) -> Bool { gauche.valeur < droite.valeur }

    /// Forme envoyée à l'API : point décimal, jamais de notation scientifique.
    public var texteApi: String { "\(valeur)" }
}

extension Decimale: Codable {
    public init(from decoder: Decoder) throws {
        let conteneur = try decoder.singleValueContainer()
        if let texte = try? conteneur.decode(String.self) {
            guard let lu = Self.lire(texte) else {
                throw DecodingError.dataCorruptedError(in: conteneur, debugDescription: "Nombre décimal attendu.")
            }
            valeur = lu
        } else {
            valeur = try conteneur.decode(Decimal.self)
        }
    }

    public func encode(to encoder: Encoder) throws {
        var conteneur = encoder.singleValueContainer()
        try conteneur.encode(texteApi)
    }

    private static func lire(_ texte: String) -> Decimal? {
        let chiffres = texte.hasPrefix("-") ? texte.dropFirst() : texte[...]
        guard !chiffres.isEmpty, chiffres.allSatisfy({ ($0.isASCII && $0.isNumber) || $0 == "." }) else { return nil }
        return Decimal(string: texte, locale: Locale(identifier: "en_US_POSIX"))
    }
}

/// Libellé transmis tantôt comme texte, tantôt comme objet `{id, name}` ou
/// `{id, display_name}` selon le module : seul le nom est utile à l'affichage.
public struct Libelle: Codable, Hashable, Sendable {
    public let texte: String

    public init(_ texte: String) { self.texte = texte }

    private struct Objet: Decodable {
        let name: String?
        let displayName: String?
        let label: String?
    }

    public init(from decoder: Decoder) throws {
        let conteneur = try decoder.singleValueContainer()
        if let texte = try? conteneur.decode(String.self) {
            self.texte = texte
            return
        }
        let objet = try conteneur.decode(Objet.self)
        guard let texte = objet.displayName ?? objet.name ?? objet.label else {
            throw DecodingError.dataCorruptedError(in: conteneur, debugDescription: "Libellé absent.")
        }
        self.texte = texte
    }

    public func encode(to encoder: Encoder) throws {
        var conteneur = encoder.singleValueContainer()
        try conteneur.encode(texte)
    }
}

/// Valeur JSON quelconque, pour les champs libres (`notifications.data`).
public enum ValeurJson: Decodable, Hashable, Sendable {
    case texte(String)
    case nombre(Double)
    case booleen(Bool)
    case autre

    public init(from decoder: Decoder) throws {
        let conteneur = try decoder.singleValueContainer()
        if let valeur = try? conteneur.decode(String.self) {
            self = .texte(valeur)
        } else if let valeur = try? conteneur.decode(Bool.self) {
            self = .booleen(valeur)
        } else if let valeur = try? conteneur.decode(Double.self) {
            self = .nombre(valeur)
        } else {
            self = .autre
        }
    }

    public var texte: String? {
        guard case .texte(let texte) = self else { return nil }
        return texte
    }

    public var identifiant: UUID? { texte.flatMap(UUID.init(uuidString:)) }
}
