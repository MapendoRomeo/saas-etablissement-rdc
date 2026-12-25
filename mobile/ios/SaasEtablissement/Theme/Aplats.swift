import SwiftUI

/// Aplats de couleur (docs/ux/direction-artistique.md § 3) : ils disent de quoi l'on parle, une
/// matière ou une personne, jamais un état. Même règle et mêmes couleurs que le site
/// (`web/src/components/patterns/aplats.ts`).
enum Aplat: CaseIterable {
    case menthe, ciel, lilas, rose, beurre, peche, sauge

    var fond: Color {
        switch self {
        case .menthe: return Color(clair: 0xC9ECDC, sombre: 0x16382D)
        case .ciel: return Color(clair: 0xCFE5F8, sombre: 0x153349)
        case .lilas: return Color(clair: 0xDFD8F8, sombre: 0x2D2653)
        case .rose: return Color(clair: 0xFAD5E1, sombre: 0x46202F)
        case .beurre: return Color(clair: 0xFBE6A2, sombre: 0x3D3211)
        case .peche: return Color(clair: 0xFCD8C1, sombre: 0x44291A)
        case .sauge: return Color(clair: 0xDCE8BB, sombre: 0x2E3717)
        }
    }

    /// Texte posé sur l'aplat : 7,4:1 au moins en clair, 8,5:1 en sombre.
    var encre: Color {
        switch self {
        case .menthe: return Color(clair: 0x0A4A37, sombre: 0xA6E8CD)
        case .ciel: return Color(clair: 0x0D426A, sombre: 0xA9D6F8)
        case .lilas: return Color(clair: 0x402F82, sombre: 0xD0C6FB)
        case .rose: return Color(clair: 0x7B1C43, sombre: 0xFBBACF)
        case .beurre: return Color(clair: 0x594100, sombre: 0xF6DA7C)
        case .peche: return Color(clair: 0x722F0A, sombre: 0xFBC4A2)
        case .sauge: return Color(clair: 0x3A4A10, sombre: 0xD3E39A)
        }
    }

    /// Couleur stable d'une clé : la même personne garde la sienne partout.
    static func de(_ cle: String) -> Aplat {
        var somme: UInt32 = 0
        for scalaire in cle.unicodeScalars {
            somme = (somme * 31 + scalaire.value) % 1_000_003
        }
        return allCases[Int(somme) % allCases.count]
    }

    /// Comme les protège-cahiers : une famille de matières, une couleur. L'ordre compte.
    private static let matieres: [(motif: String, aplat: Aplat)] = [
        ("education physique", .sauge),
        ("math|algebre|geometrie|calcul|arithm|statist|mesure|grandeur", .ciel),
        ("franc|lecture|ecriture|orthograph|grammaire|redaction|latin", .rose),
        ("angl|swahili|lingala|kikongo|tshiluba|langue|vocabul", .peche),
        ("phys|chim|electr|mecan|techno|dessin tech|machine|atelier", .lilas),
        ("bio|zoolog|botan|anatom|science|sante|agri|environ|micro", .menthe),
        ("hist|geo|civ|philo|socio|econom|compta|commerce|droit", .beurre),
        ("sport|gymn|physique|music|art|chant|dessin|travail manuel|jeu", .sauge),
    ]

    static func matiere(_ nom: String) -> Aplat {
        let simple = nom.folding(options: .diacriticInsensitive, locale: Locale(identifier: "fr")).lowercased()
        let trouvee = matieres.first { simple.range(of: $0.motif, options: .regularExpression) != nil }
        return trouvee?.aplat ?? de(simple)
    }
}
