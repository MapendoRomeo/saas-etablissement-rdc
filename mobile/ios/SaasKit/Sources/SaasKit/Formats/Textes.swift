import Foundation

/// Notes : la virgule et le point sont acceptés à la saisie, la virgule est affichée
/// (ux-design § 8.4 et § 12.3).
public enum FormatNote {
    /// Lit une saisie : `14,5`, `14.5`, ` 9,75 `. `nil` si ce n'est pas un nombre positif.
    public static func analyser(_ saisie: String) -> Decimal? {
        let texte = saisie.trimmingCharacters(in: .whitespacesAndNewlines)
            .replacingOccurrences(of: ",", with: ".")
        guard !texte.isEmpty, texte.count <= 12 else { return nil }
        let parties = texte.split(separator: ".", omittingEmptySubsequences: false)
        guard parties.count <= 2, parties.allSatisfy({ $0.allSatisfy { $0.isASCII && $0.isNumber } }),
              let entiers = parties.first, !entiers.isEmpty
        else { return nil }
        if parties.count == 2, parties[1].isEmpty { return Decimal(string: String(entiers), locale: posix) }
        return Decimal(string: texte, locale: posix)
    }

    /// « 14,5 »
    public static func texte(_ valeur: Decimal) -> String {
        "\(valeur)".replacingOccurrences(of: ".", with: ",")
    }

    /// « 14,5 / 20 »
    public static func texte(_ valeur: Decimal, sur maximum: Decimal) -> String {
        texte(valeur) + espaceInsecable + "/" + espaceInsecable + texte(maximum)
    }

    private static let posix = Locale(identifier: "en_US_POSIX")
}

/// « 70,5 % » : une décimale, espace insécable.
public enum FormatPourcentage {
    public static func texte(_ valeur: Decimal) -> String {
        var source = valeur
        var arrondi = Decimal()
        NSDecimalRound(&arrondi, &source, 1, .plain)
        var texte = "\(arrondi)"
        if !texte.contains(".") { texte += ".0" }
        return texte.replacingOccurrences(of: ".", with: ",") + espaceInsecable + "%"
    }
}

/// Accords simples des compteurs affichés.
public enum Pluriel {
    /// `Pluriel.texte(2, "élève")` → « 2 élèves » ; zéro reste au singulier en français.
    public static func texte(_ nombre: Int, _ singulier: String, _ pluriel: String? = nil) -> String {
        "\(nombre) " + (abs(nombre) >= 2 ? (pluriel ?? singulier + "s") : singulier)
    }
}
