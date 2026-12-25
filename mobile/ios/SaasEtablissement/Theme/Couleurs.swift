import SwiftUI
import UIKit

/// Couleurs propres au produit (docs/ux/direction-artistique.md § 3). Les fonds, textes et
/// séparateurs viennent du système (`Color(.systemBackground)`, `.primary`, `.secondary`…) et
/// n'ont donc pas de jeton ici.
enum Couleurs {
    /// Remplissage du bouton principal, sous un texte blanc. `AccentColor` ne convient pas :
    /// sa variante sombre n'offre qu'un contraste de 2:1 avec le blanc.
    static let bouton = Color(clair: 0x0F5C6E, sombre: 0x1B7D92)
    static let boutonDanger = Color(clair: 0xB3261E, sombre: 0xCF453B)
    /// Seul repère d'un champ vide : 3:1 au moins avec le fond.
    static let contourDeChamp = Color(uiColor: .systemGray)
}

/// Sens d'un statut : une couleur n'en a qu'un, et elle accompagne toujours un mot ou une icône.
enum TonStatut: CaseIterable {
    case neutre, succes, alerte, danger, info

    var texte: Color {
        switch self {
        case .neutre: return .secondary
        case .succes: return Color(clair: 0x17693F, sombre: 0x6FD49C)
        case .alerte: return Color(clair: 0x8A4B00, sombre: 0xF3B65F)
        case .danger: return Color(clair: 0xB3261E, sombre: 0xFF9187)
        case .info: return Color(clair: 0x1A56B8, sombre: 0x93BBFF)
        }
    }

    var fond: Color {
        switch self {
        case .neutre: return Color(.secondarySystemFill)
        case .succes: return Color(clair: 0xDCF2E5, sombre: 0x153325)
        case .alerte: return Color(clair: 0xFDECCF, sombre: 0x3A2A0E)
        case .danger: return Color(clair: 0xFCE4E1, sombre: 0x431D1C)
        case .info: return Color(clair: 0xE0EBFD, sombre: 0x182C4D)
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
