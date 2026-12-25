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

/// `GET /attendance/justifications` : demande de justification d'une absence. Le motif peut
/// toucher à la santé ou à la famille : il se lit en ligne et n'est jamais gardé sur l'appareil.
public struct Justificatif: Decodable, Equatable, Identifiable, Sendable {
    public let id: UUID
    public let student: ReferenceEleve
    public let classe: ReferenceClasse
    public let startDate: JourCalendaire
    public let endDate: JourCalendaire
    public let reason: String
    /// Pièce jointe, lisible avec `document.read` seulement.
    public let documentId: UUID?
    public let submittedBy: Libelle?
    public let createdAt: Date?
    /// Absences déjà relevées à ces dates, qu'une acceptation justifierait.
    public let unjustifiedCount: Int?

    enum CodingKeys: String, CodingKey {
        case id, student, startDate, endDate, reason, documentId, submittedBy, createdAt, unjustifiedCount
        case classe = "class"
    }

    /// « 12/10/2026 » ou « 12/10/2026 au 14/10/2026 »
    public var dates: String {
        startDate == endDate ? startDate.court : "\(startDate.court) au \(endDate.court)"
    }

    /// Ce qu'une acceptation changerait, dit avant de décider.
    public var effetAttendu: String {
        guard let nombre = unjustifiedCount, nombre > 0 else {
            return "Aucune absence n’est encore relevée à ces dates. Celles que l’appel relèvera seront justifiées."
        }
        return Pluriel.texte(nombre, "absence sera justifiée", "absences seront justifiées") + "."
    }
}

public enum DecisionJustificatif: String, Encodable, Hashable, Sendable {
    case accepter = "accepted"
    case refuser = "rejected"
}

/// Ce que la décision a changé ; une feuille verrouillée garde son absence.
public struct EffetDecision: Decodable, Equatable, Sendable {
    public let justifiedRecords: Int
    public let lockedRecords: Int

    public func resume(_ decision: DecisionJustificatif) -> String {
        guard decision == .accepter else { return "Justificatif refusé." }
        let change = justifiedRecords > 0
            ? Pluriel.texte(justifiedRecords, "absence justifiée", "absences justifiées") + "."
            : "Justificatif accepté."
        guard lockedRecords > 0 else { return change }
        return change + " " + Pluriel.texte(
            lockedRecords, "feuille verrouillée n’a pas changé", "feuilles verrouillées n’ont pas changé"
        ) + "."
    }
}
