import Foundation

/// Affichage des dates en français, au fuseau de l'établissement (ux-design § 12.3).
/// Écrit sans `DateFormatter` : le résultat ne dépend ni des réglages de l'appareil
/// ni de la version des données régionales du système.
public enum FormatDate {
    public static let fuseau: TimeZone =
        TimeZone(identifier: "Africa/Kinshasa") ?? TimeZone(secondsFromGMT: 3600) ?? .current

    static let mois = [
        "janvier", "février", "mars", "avril", "mai", "juin",
        "juillet", "août", "septembre", "octobre", "novembre", "décembre",
    ]
    static let jours = ["lundi", "mardi", "mercredi", "jeudi", "vendredi", "samedi", "dimanche"]

    static func calendrier(_ fuseau: TimeZone = FormatDate.fuseau) -> Calendar {
        var calendrier = Calendar(identifier: .gregorian)
        calendrier.timeZone = fuseau
        return calendrier
    }

    static func deuxChiffres(_ valeur: Int) -> String {
        valeur < 10 ? "0\(valeur)" : String(valeur)
    }

    /// « 17/10/2026 »
    public static func court(_ date: Date) -> String {
        JourCalendaire(date: date).court
    }

    /// « 17 octobre 2026 »
    public static func long(_ date: Date) -> String {
        JourCalendaire(date: date).long
    }

    /// « 08:42 »
    public static func heure(_ date: Date) -> String {
        let composants = calendrier().dateComponents([.hour, .minute], from: date)
        return deuxChiffres(composants.hour ?? 0) + ":" + deuxChiffres(composants.minute ?? 0)
    }

    /// « 17/10/2026 à 08:42 »
    public static func courtAvecHeure(_ date: Date) -> String {
        court(date) + " à " + heure(date)
    }

    /// « aujourd’hui à 08:42 », « hier à 17:05 », sinon la date complète.
    public static func proche(_ date: Date, maintenant: Date = Date()) -> String {
        let jour = JourCalendaire(date: date)
        let aujourdHui = JourCalendaire(date: maintenant)
        if jour == aujourdHui { return "aujourd’hui à " + heure(date) }
        if jour == aujourdHui.ajoutant(jours: -1) { return "hier à " + heure(date) }
        return courtAvecHeure(date)
    }
}

/// Date sans heure ni fuseau (`yyyy-MM-dd` dans l'API) : une naissance ou un jour
/// d'appel ne doit jamais glisser d'un jour à cause d'un décalage horaire.
public struct JourCalendaire: Hashable, Comparable, Sendable {
    public let annee: Int
    public let mois: Int
    public let jour: Int

    public init?(annee: Int, mois: Int, jour: Int) {
        guard (1...9999).contains(annee), (1...12).contains(mois), (1...31).contains(jour) else { return nil }
        var composants = DateComponents()
        composants.year = annee
        composants.month = mois
        composants.day = jour
        let calendrier = FormatDate.calendrier(.gmt0)
        guard let date = calendrier.date(from: composants),
              calendrier.component(.day, from: date) == jour,
              calendrier.component(.month, from: date) == mois
        else { return nil }
        self.annee = annee
        self.mois = mois
        self.jour = jour
    }

    /// Lit `yyyy-MM-dd`, en tolérant un horodatage complet dont seule la date compte.
    public init?(_ texte: String) {
        let parties = texte.prefix(10).split(separator: "-", omittingEmptySubsequences: false)
        guard parties.count == 3, parties[0].count == 4, parties[1].count == 2, parties[2].count == 2,
              let annee = Int(parties[0]), let mois = Int(parties[1]), let jour = Int(parties[2])
        else { return nil }
        self.init(annee: annee, mois: mois, jour: jour)
    }

    public init(date: Date, fuseau: TimeZone = FormatDate.fuseau) {
        let composants = FormatDate.calendrier(fuseau).dateComponents([.year, .month, .day], from: date)
        annee = composants.year ?? 1970
        mois = composants.month ?? 1
        jour = composants.day ?? 1
    }

    public static func < (gauche: JourCalendaire, droite: JourCalendaire) -> Bool {
        (gauche.annee, gauche.mois, gauche.jour) < (droite.annee, droite.mois, droite.jour)
    }

    private var minuitUTC: Date {
        var composants = DateComponents()
        composants.year = annee
        composants.month = mois
        composants.day = jour
        return FormatDate.calendrier(.gmt0).date(from: composants) ?? Date(timeIntervalSince1970: 0)
    }

    public func ajoutant(jours: Int) -> JourCalendaire {
        JourCalendaire(date: minuitUTC.addingTimeInterval(Double(jours) * 86_400), fuseau: .gmt0)
    }

    /// 1 = lundi … 7 = dimanche (ISO 8601).
    public var jourDeSemaine: Int {
        let gregorien = FormatDate.calendrier(.gmt0).component(.weekday, from: minuitUTC)
        return gregorien == 1 ? 7 : gregorien - 1
    }

    public var nomDuJour: String { FormatDate.jours[jourDeSemaine - 1] }

    /// `2026-10-17`, le format de l'API.
    public var iso: String {
        let texteAnnee = String(annee)
        let zeros = String(repeating: "0", count: max(0, 4 - texteAnnee.count))
        return zeros + texteAnnee + "-" + FormatDate.deuxChiffres(mois) + "-" + FormatDate.deuxChiffres(jour)
    }

    /// « 17/10/2026 »
    public var court: String {
        FormatDate.deuxChiffres(jour) + "/" + FormatDate.deuxChiffres(mois) + "/" + String(annee)
    }

    /// « 17 octobre 2026 »
    public var long: String {
        (jour == 1 ? "1er" : String(jour)) + " " + FormatDate.mois[mois - 1] + " " + String(annee)
    }

    /// « samedi 17 octobre 2026 »
    public var longAvecJour: String { nomDuJour + " " + long }

    /// « Samedi 17 octobre 2026 », en tête d'écran.
    public var titre: String { longAvecJour.prefix(1).uppercased() + longAvecJour.dropFirst() }

    /// Instant à midi dans le fuseau de l'établissement, pour les composants système
    /// (`DatePicker`) qui n'acceptent que des `Date`.
    public var midi: Date {
        var composants = DateComponents()
        composants.year = annee
        composants.month = mois
        composants.day = jour
        composants.hour = 12
        return FormatDate.calendrier().date(from: composants) ?? minuitUTC
    }
}

extension JourCalendaire: Codable {
    public init(from decoder: Decoder) throws {
        let conteneur = try decoder.singleValueContainer()
        let texte = try conteneur.decode(String.self)
        guard let jour = JourCalendaire(texte) else {
            throw DecodingError.dataCorruptedError(in: conteneur, debugDescription: "Date attendue au format yyyy-MM-dd.")
        }
        self = jour
    }

    public func encode(to encoder: Encoder) throws {
        var conteneur = encoder.singleValueContainer()
        try conteneur.encode(iso)
    }
}

/// Heure locale d'un créneau (`08:00` ou `08:00:00` dans l'API).
public struct HeureLocale: Hashable, Comparable, Sendable {
    public let minutesDepuisMinuit: Int

    public init?(_ texte: String) {
        let parties = texte.split(separator: ":")
        guard parties.count >= 2, let heures = Int(parties[0]), let minutes = Int(parties[1]),
              (0...23).contains(heures), (0...59).contains(minutes)
        else { return nil }
        minutesDepuisMinuit = heures * 60 + minutes
    }

    public init(date: Date, fuseau: TimeZone = FormatDate.fuseau) {
        let composants = FormatDate.calendrier(fuseau).dateComponents([.hour, .minute], from: date)
        minutesDepuisMinuit = (composants.hour ?? 0) * 60 + (composants.minute ?? 0)
    }

    public static func < (gauche: HeureLocale, droite: HeureLocale) -> Bool {
        gauche.minutesDepuisMinuit < droite.minutesDepuisMinuit
    }

    public var estLeMatin: Bool { minutesDepuisMinuit < 12 * 60 }

    /// « 08:00 »
    public var texte: String {
        FormatDate.deuxChiffres(minutesDepuisMinuit / 60) + ":" + FormatDate.deuxChiffres(minutesDepuisMinuit % 60)
    }
}

extension HeureLocale: Codable {
    public init(from decoder: Decoder) throws {
        let conteneur = try decoder.singleValueContainer()
        guard let heure = HeureLocale(try conteneur.decode(String.self)) else {
            throw DecodingError.dataCorruptedError(in: conteneur, debugDescription: "Heure attendue au format HH:mm.")
        }
        self = heure
    }

    public func encode(to encoder: Encoder) throws {
        var conteneur = encoder.singleValueContainer()
        try conteneur.encode(texte)
    }
}

/// Lecture tolérante des horodatages du serveur (RFC 3339, avec ou sans fraction).
public enum Horodatage {
    public static func analyser(_ texte: String) -> Date? {
        let caracteres = Array(texte.trimmingCharacters(in: .whitespaces))
        guard caracteres.count >= 19, let jour = JourCalendaire(String(caracteres[0..<10])),
              caracteres[10] == "T" || caracteres[10] == "t" || caracteres[10] == " ",
              let heures = entier(caracteres, 11), caracteres[13] == ":",
              let minutes = entier(caracteres, 14), caracteres[16] == ":",
              let secondes = entier(caracteres, 17),
              heures < 24, minutes < 60, secondes <= 60
        else { return nil }

        var position = 19
        var fraction = 0.0
        if position < caracteres.count, caracteres[position] == "." {
            position += 1
            var chiffres = ""
            while position < caracteres.count, caracteres[position].isASCII, caracteres[position].isNumber {
                chiffres.append(caracteres[position])
                position += 1
            }
            guard !chiffres.isEmpty, let valeur = Double("0." + chiffres) else { return nil }
            fraction = valeur
        }
        guard let decalage = decalageEnSecondes(caracteres[position...]) else { return nil }

        var composants = DateComponents()
        composants.year = jour.annee
        composants.month = jour.mois
        composants.day = jour.jour
        composants.hour = heures
        composants.minute = minutes
        composants.second = secondes
        guard let date = FormatDate.calendrier(.gmt0).date(from: composants) else { return nil }
        return date.addingTimeInterval(fraction - Double(decalage))
    }

    /// `2026-10-17T08:42:00Z`
    public static func texte(_ date: Date) -> String {
        let composants = FormatDate.calendrier(.gmt0)
            .dateComponents([.year, .month, .day, .hour, .minute, .second], from: date)
        let jour = JourCalendaire(date: date, fuseau: .gmt0).iso
        let heure = [composants.hour ?? 0, composants.minute ?? 0, composants.second ?? 0]
            .map(FormatDate.deuxChiffres).joined(separator: ":")
        return jour + "T" + heure + "Z"
    }

    private static func entier(_ caracteres: [Character], _ debut: Int) -> Int? {
        guard debut + 2 <= caracteres.count else { return nil }
        return Int(String(caracteres[debut..<(debut + 2)]))
    }

    private static func decalageEnSecondes(_ suffixe: ArraySlice<Character>) -> Int? {
        guard let premier = suffixe.first else { return 0 }
        if premier == "Z" || premier == "z" { return suffixe.count == 1 ? 0 : nil }
        guard premier == "+" || premier == "-" else { return nil }
        let chiffres = suffixe.dropFirst().filter { $0 != ":" }
        guard chiffres.count == 2 || chiffres.count == 4, chiffres.allSatisfy({ $0.isASCII && $0.isNumber }),
              let heures = Int(String(chiffres.prefix(2)))
        else { return nil }
        let minutes = chiffres.count == 4 ? (Int(String(chiffres.suffix(2))) ?? 0) : 0
        let total = heures * 3600 + minutes * 60
        return premier == "-" ? -total : total
    }
}

extension TimeZone {
    static let gmt0 = TimeZone(secondsFromGMT: 0) ?? .current
}
