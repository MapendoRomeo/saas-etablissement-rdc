import SwiftUI
import UIKit

/// Couleurs propres au produit (docs/ux/direction-artistique.md § 2). Les fonds, textes et
/// séparateurs viennent du système (`Color(.systemBackground)`, `.primary`, `.secondary`…) et
/// n'ont donc pas de jeton ici.
enum Couleurs {
    /// Remplissage du bouton principal, sous un texte blanc. `AccentColor` ne convient pas :
    /// sa variante sombre n'offre qu'un contraste de 2:1 avec le blanc.
    static let bouton = Color(clair: 0x0F5C6E, sombre: 0x1C7F97)
    static let boutonDanger = Color(clair: 0xB42318, sombre: 0xD0443A)
}

/// Sens d'un statut : une couleur n'en a qu'un, et elle accompagne toujours un mot ou une icône.
enum TonStatut: CaseIterable {
    case neutre, succes, alerte, danger, info

    var texte: Color {
        switch self {
        case .neutre: return .secondary
        case .succes: return Color(clair: 0x1C7547, sombre: 0x63C993)
        case .alerte: return Color(clair: 0x985600, sombre: 0xF0B054)
        case .danger: return Color(clair: 0xB42318, sombre: 0xFF8A7E)
        case .info: return Color(clair: 0x175CD3, sombre: 0x8AB4FF)
        }
    }

    var fond: Color {
        switch self {
        case .neutre: return Color(.secondarySystemFill)
        case .succes: return Color(clair: 0xE7F3EC, sombre: 0x15301F)
        case .alerte: return Color(clair: 0xFBF1E3, sombre: 0x38270C)
        case .danger: return Color(clair: 0xFBEAE8, sombre: 0x40191A)
        case .info: return Color(clair: 0xE8EFFC, sombre: 0x17294A)
        }
    }
}

extension Color {
    /// Couleur qui suit l'apparence du système, à partir de deux valeurs `0xRRGGBB`.
    init(clair: UInt32, sombre: UInt32) {
        self.init(uiColor: UIColor { traits in
            UIColor(rvb: traits.userInterfaceStyle == .dark ? sombre : clair)
        })
    }
}

extension UIColor {
    convenience init(rvb: UInt32) {
        self.init(
            red: CGFloat((rvb >> 16) & 0xFF) / 255,
            green: CGFloat((rvb >> 8) & 0xFF) / 255,
            blue: CGFloat(rvb & 0xFF) / 255,
            alpha: 1
        )
    }
}
