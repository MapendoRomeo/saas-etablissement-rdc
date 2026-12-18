import SwiftUI

/// Tokens de couleur du design system (docs/ux/ux-design.md § 9).
/// Pas de mode sombre au MVP (UXQ-02).
enum DesignTokens {
    static let brand700 = Color(hex: 0x0F5C6E)
    static let brand600 = Color(hex: 0x146E83)
    static let brand50 = Color(hex: 0xE6F2F4)
    static let accent500 = Color(hex: 0xF2B705)
    static let neutral950 = Color(hex: 0x16212B)
    static let neutral700 = Color(hex: 0x3D4A55)
    static let neutral200 = Color(hex: 0xD8DEE4)
    static let neutral50 = Color(hex: 0xF7F8FA)
    static let surface = Color(hex: 0xFFFFFF)
    static let success600 = Color(hex: 0x1E7A4B)
    static let warning600 = Color(hex: 0xA15C00)
    static let danger600 = Color(hex: 0xB42318)
    static let info600 = Color(hex: 0x175CD3)
}

extension Color {
    /// Crée une couleur opaque à partir d'un entier hexadécimal RVB (0xRRGGBB).
    init(hex: UInt32) {
        let red = Double((hex >> 16) & 0xFF) / 255.0
        let green = Double((hex >> 8) & 0xFF) / 255.0
        let blue = Double(hex & 0xFF) / 255.0
        self.init(.sRGB, red: red, green: green, blue: blue, opacity: 1.0)
    }
}
