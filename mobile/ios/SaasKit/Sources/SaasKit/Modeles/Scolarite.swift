import Foundation

public struct Classe: Decodable, Equatable, Hashable, Identifiable, Sendable {
    public let id: UUID
    public let displayName: String
    public let studentCount: Int?
    public let homeroomTeacher: ReferencePersonne?

    public var reference: ReferenceClasse { ReferenceClasse(id: id, displayName: displayName) }
}

public struct EleveInscrit: Decodable, Equatable, Identifiable, Sendable {
    public let enrollmentId: UUID
    public let student: ReferenceEleve
    public let gender: String?
    public let birthDate: JourCalendaire?

    public var id: UUID { enrollmentId }
}

/// `GET /students` : un élève trouvé par la recherche.
public struct EleveTrouve: Decodable, Equatable, Identifiable, Sendable {
    public let id: UUID
    public let matricule: String?
    public let displayName: String
    /// `nil` : sans classe cette année.
    public let classe: ReferenceClasse?

    enum CodingKeys: String, CodingKey {
        case id, matricule, displayName
        case classe = "class"
    }

    /// « 1re A · ELV-2026-00001 »
    public var detail: String {
        [classe?.displayName ?? "Sans classe", matricule].compactMap { $0 }.joined(separator: " · ")
    }
}

/// Emploi du temps d'une classe ou d'un enseignant (contrats-modules § 4.5).
public struct EmploiDuTemps: Decodable, Equatable, Sendable {
    public let entries: [Cours]
    public let status: String?

    public struct Cours: Decodable, Equatable, Hashable, Identifiable, Sendable {
        public let id: UUID
        /// 1 = lundi … 7 = dimanche.
        public let dayOfWeek: Int
        public let startTime: HeureLocale
        public let endTime: HeureLocale
        public let subject: ReferenceNommee
        public let classe: ReferenceClasse?
        public let teacher: ReferencePersonne?
        public let room: ReferenceNommee?

        enum CodingKeys: String, CodingKey {
            case id, dayOfWeek, startTime, endTime, subject, teacher, room
            case classe = "class"
        }

        public var estLeMatin: Bool { startTime.minutesDepuisMinuit < 12 * 60 }

        /// « 08:00 – 09:40 »
        public var horaire: String { startTime.texte + " – " + endTime.texte }
    }

    public func cours(duJour jour: Int) -> [Cours] {
        entries.filter { $0.dayOfWeek == jour }.sorted { $0.startTime < $1.startTime }
    }

    /// Jours portant au moins un cours, dans l'ordre de la semaine.
    public var joursOccupes: [Int] { Set(entries.map(\.dayOfWeek)).sorted() }

    /// Cours en train d'avoir lieu.
    public func coursEnCours(jour: JourCalendaire, heure: HeureLocale) -> Cours? {
        cours(duJour: jour.jourDeSemaine).first { $0.startTime <= heure && heure < $0.endTime }
    }

    /// Premier cours non terminé à partir de cet instant, dans les sept jours à venir.
    public func prochainCours(jour: JourCalendaire, heure: HeureLocale) -> (cours: Cours, jour: JourCalendaire)? {
        for decalage in 0..<7 {
            let date = jour.ajoutant(jours: decalage)
            let candidats = cours(duJour: date.jourDeSemaine)
            if let prochain = candidats.first(where: { decalage > 0 || $0.endTime > heure }) {
                return (prochain, date)
            }
        }
        return nil
    }

    public static func nomDuJour(_ numero: Int) -> String {
        guard (1...7).contains(numero) else { return "" }
        let nom = FormatDate.jours[numero - 1]
        return nom.prefix(1).uppercased() + nom.dropFirst()
    }
}
