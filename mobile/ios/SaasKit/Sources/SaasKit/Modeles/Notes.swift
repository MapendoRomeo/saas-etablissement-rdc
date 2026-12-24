import Foundation

/// `GET /assessment/courses` : un cours accessible à l'enseignant.
public struct CoursEnseigne: Decodable, Equatable, Hashable, Identifiable, Sendable {
    public let classSubjectId: UUID
    public let classe: ReferenceClasse
    public let subject: ReferenceNommee
    public let coefficient: Decimale?

    enum CodingKeys: String, CodingKey {
        case classSubjectId, subject, coefficient
        case classe = "class"
    }

    public var id: UUID { classSubjectId }
}

public enum EtatEvaluation: String, ValeurOuverte, Hashable, Sendable {
    case brouillon = "draft"
    case ouverte = "open"
    case close = "closed"
    case publiee = "published"
    case inconnu

    public var libelle: String {
        switch self {
        case .brouillon: return "Brouillon"
        case .ouverte: return "Ouverte"
        case .close: return "Close"
        case .publiee: return "Publiée"
        case .inconnu: return "État inconnu"
        }
    }
}

public struct Evaluation: Decodable, Equatable, Hashable, Identifiable, Sendable {
    public let id: UUID
    public let title: String
    public let classSubjectId: UUID
    public let classe: ReferenceClasse
    public let subject: ReferenceNommee
    public let period: Periode
    public let category: Libelle?
    public let evaluationDate: JourCalendaire
    public let maxScore: Decimale
    public let status: EtatEvaluation
    public let enteredCount: Int?
    public let studentCount: Int?
    public let version: Int?

    enum CodingKeys: String, CodingKey {
        case id, title, classSubjectId, subject, period, category, evaluationDate, maxScore
        case status, enteredCount, studentCount, version
        case classe = "class"
    }

    /// Notes encore attendues ; `nil` si le serveur ne communique pas les effectifs.
    public var manquantes: Int? {
        guard let enteredCount, let studentCount else { return nil }
        return max(0, studentCount - enteredCount)
    }
}

/// `GET /assessment/evaluations/{id}/marks`
public struct GrilleNotes: Decodable, Equatable, Sendable {
    public let evaluation: Evaluation
    public let editable: Bool
    public let marks: [Ligne]

    public struct Ligne: Decodable, Equatable, Identifiable, Sendable {
        public let enrollmentId: UUID
        public let student: ReferenceEleve
        public let score: Decimale?
        public let isAbsent: Bool
        public let comment: String?
        public let status: String?
        public let version: Int?

        public var id: UUID { enrollmentId }
    }
}
