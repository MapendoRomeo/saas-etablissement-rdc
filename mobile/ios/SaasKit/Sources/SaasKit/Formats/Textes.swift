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

/// « 1,4 Mo », « 320 Ko » : le poids d'un fichier, une décimale au plus.
public enum FormatTaille {
    public static func texte(_ octets: Int) -> String {
        let (unite, nom) = octets >= 1_048_576 ? (1_048_576, "Mo") : (1_024, "Ko")
        let dixiemes = max(nom == "Ko" ? 10 : 0, (octets * 10 + unite / 2) / unite)
        return "\(dixiemes / 10)" + (dixiemes % 10 == 0 ? "" : ",\(dixiemes % 10)") + espaceInsecable + nom
    }
}

/// Accords simples des compteurs affichés.
/// L'unité d'un total d'absences : un cours manqué n'est pas une journée. Une école qui n'appelle que ses
/// cours lit « cours manqués » ; des journées mêlées de cours disent combien.
public struct TotalAbsences: Equatable, Sendable {
    public enum Qualite: Sendable { case justifiees, nonJustifiees }

    let nombre: Int
    let cours: Int
    let qualite: Qualite

    /// - Parameter cours: part relevée cours par cours ; absente d'un serveur plus ancien.
    public init(_ nombre: Int, dontCours cours: Int?, _ qualite: Qualite) {
        self.nombre = nombre
        self.cours = min(max(cours ?? 0, 0), nombre)
        self.qualite = qualite
    }

    private var enCours: Bool { cours > 0 && cours == nombre }
    private var part: String { cours > 0 && !enCours ? ", dont \(cours) cours" : "" }

    /// « Absences non justifiées », « Cours manqués justifiés »
    public var intitule: String {
        let non = qualite == .nonJustifiees ? "non " : ""
        return enCours ? "Cours manqués \(non)justifiés" : "Absences \(non)justifiées"
    }

    /// « 5, dont 3 cours »
    public var valeur: String { "\(nombre)" + part }

    /// « 6 cours manqués non justifiés », « 5 absences non justifiées, dont 3 cours »
    public var texte: String {
        let non = qualite == .nonJustifiees ? "non " : ""
        return enCours
            ? Pluriel.texte(nombre, "cours manqué \(non)justifié", "cours manqués \(non)justifiés")
            : Pluriel.texte(nombre, "absence \(non)justifiée", "absences \(non)justifiées") + part
    }
}

public enum Pluriel {
    /// `Pluriel.texte(2, "élève")` → « 2 élèves » ; zéro reste au singulier en français.
    public static func texte(_ nombre: Int, _ singulier: String, _ pluriel: String? = nil) -> String {
        "\(nombre) " + (abs(nombre) >= 2 ? (pluriel ?? singulier + "s") : singulier)
    }
}
