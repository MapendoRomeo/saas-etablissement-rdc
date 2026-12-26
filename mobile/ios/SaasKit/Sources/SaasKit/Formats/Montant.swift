import Foundation

/// Espace insécable utilisée dans les montants et les unités (ux-design § 12.3).
let espaceInsecable = "\u{00A0}"

/// Montant exact en unité mineure de sa devise, jamais en virgule flottante :
/// centimes pour l'USD, francs entiers pour le CDF (contrats-modules § 2).
public struct Montant: Equatable, Hashable, Sendable {
    public let unitesMineures: Int64
    public let devise: String

    public init(unitesMineures: Int64, devise: String) {
        self.unitesMineures = unitesMineures
        self.devise = devise.uppercased()
    }

    public var estNul: Bool { unitesMineures == 0 }

    /// « 1 200,00 USD », « 125 000 CDF »
    public var texte: String {
        nombre + espaceInsecable + devise
    }

    /// Lecture VoiceOver, devise en toutes lettres : « 1 200,00 dollars américains ».
    public var texteAccessible: String {
        nombre + " " + Self.nomDevise(devise)
    }

    private var nombre: String {
        let decimales = Self.decimales(devise)
        let valeur = unitesMineures.magnitude
        let diviseur = decimales == 0 ? 1 : UInt64(100)
        let signe = unitesMineures < 0 ? "−" : ""
        let entiers = signe + Self.grouperMilliers(String(valeur / diviseur))
        guard decimales > 0 else { return entiers }
        let centimes = valeur % diviseur
        return entiers + "," + (centimes < 10 ? "0" : "") + String(centimes)
    }

    static func decimales(_ devise: String) -> Int {
        devise == "CDF" ? 0 : 2
    }

    static func grouperMilliers(_ chiffres: String) -> String {
        var groupes: [Substring] = []
        var reste = chiffres[...]
        while reste.count > 3 {
            groupes.insert(reste.suffix(3), at: 0)
            reste = reste.dropLast(3)
        }
        groupes.insert(reste, at: 0)
        return groupes.joined(separator: espaceInsecable)
    }

    static func nomDevise(_ code: String) -> String {
        switch code {
        case "USD": return "dollars américains"
        case "CDF": return "francs congolais"
        default: return code
        }
    }
}
