import Foundation

public enum StatutPresence: String, Codable, CaseIterable, Hashable, Sendable {
    case present
    case absent
    case retard = "late"
    case justifie = "absent_justified"

    public var libelle: String {
        switch self {
        case .present: return "Présent"
        case .absent: return "Absent"
        case .retard: return "Retard"
        case .justifie: return "Justifié"
        }
    }

    /// Lettre du sélecteur compact, toujours accompagnée d'une légende.
    public var lettre: String { String(libelle.prefix(1)) }
}

public enum EtatSeance: String, ValeurOuverte, Encodable, Hashable, Sendable {
    case ouverte = "open"
    case transmise = "submitted"
    case verrouillee = "locked"
    case inconnu
}

/// `GET /attendance/today` : point d'entrée de l'appel.
public struct JourneeAppels: Decodable, Equatable, Sendable {
    public let date: JourCalendaire
    public let classes: [ClasseDuJour]
}

public struct ClasseDuJour: Decodable, Equatable, Identifiable, Sendable {
    public struct Resume: Decodable, Equatable, Sendable {
        public let id: UUID
        public let status: EtatSeance
        public let present: Int
        public let absent: Int
        public let late: Int
        public let submittedAt: Date?
    }

    public let classe: ReferenceClasse
    public let studentCount: Int
    /// Faux pour une classe que le compte peut consulter sans y faire l'appel.
    public let canRecord: Bool?
    public let session: Resume?

    enum CodingKeys: String, CodingKey {
        case studentCount, canRecord, session
        case classe = "class"
    }

    public var id: UUID { classe.id }
}

public struct FeuilleAppel: Decodable, Equatable, Sendable {
    public let id: UUID
    public let classe: ReferenceClasse
    public let date: JourCalendaire
    public let sessionType: String
    public let status: EtatSeance
    /// Droit de modifier cette feuille, selon son état et le rôle.
    public let editable: Bool?
    public let records: [Ligne]

    enum CodingKeys: String, CodingKey {
        case id, date, sessionType, status, editable, records
        case classe = "class"
    }

    public struct Ligne: Decodable, Equatable, Identifiable, Sendable {
        public let enrollmentId: UUID
        public let student: ReferenceEleve
        public let status: StatutPresence?
        public let minutesLate: Int?
        public let note: String?
        public let version: Int?

        public var id: UUID { enrollmentId }
    }
}

public struct HistoriquePresences: Decodable, Equatable, Sendable {
    public struct Resume: Decodable, Equatable, Sendable {
        public let present: Int
        public let absent: Int
        public let justified: Int
        public let late: Int
        /// Taux de présence en pourcentage, absent s'il n'y a aucun appel sur la période.
        public let rate: Decimale?
    }

    public struct Evenement: Decodable, Equatable, Hashable, Sendable {
        public let date: JourCalendaire
        public let sessionType: String?
        public let status: StatutPresence
        public let minutesLate: Int?
        public let note: String?
    }

    public let summary: Resume
    public let records: [Evenement]
}
