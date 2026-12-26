import Foundation

/// Identité métier d'un appel. L'identifiant attribué par le serveur est inconnu tant que
/// l'appel n'a pas été transmis, ce qui permet de le faire sans réseau.
public struct SeanceAppel: Codable, Hashable, Sendable {
    public let classId: UUID
    public let date: JourCalendaire
    public let sessionType: String
    public let halfDay: String?
    public let slotId: UUID?

    public static func journaliere(classe: UUID, date: JourCalendaire) -> SeanceAppel {
        SeanceAppel(classId: classe, date: date, sessionType: "daily", halfDay: nil, slotId: nil)
    }

    public static func cours(classe: UUID, date: JourCalendaire, creneau: UUID) -> SeanceAppel {
        SeanceAppel(classId: classe, date: date, sessionType: "course", halfDay: nil, slotId: creneau)
    }

    /// Appel de toute la classe ; `nil` pour un cours, que son créneau désigne.
    public static func pour(_ moment: MomentAppel, classe: UUID, date: JourCalendaire) -> SeanceAppel? {
        switch moment {
        case .journee: return journaliere(classe: classe, date: date)
        case .matin: return SeanceAppel(classId: classe, date: date, sessionType: "half_day", halfDay: "morning", slotId: nil)
        case .apresMidi: return SeanceAppel(classId: classe, date: date, sessionType: "half_day", halfDay: "afternoon", slotId: nil)
        case .cours: return nil
        }
    }

    /// Appel à proposer pendant ce cours, selon la façon dont l'école le fait.
    public static func pendant(_ cours: EmploiDuTemps.Cours, _ habitude: MomentAppel, date: JourCalendaire) -> SeanceAppel? {
        guard let classe = cours.classe?.id else { return nil }
        guard habitude == .cours else { return pour(habitude.actuel(a: cours.startTime), classe: classe, date: date) }
        return cours.slotId.map { .cours(classe: classe, date: date, creneau: $0) }
    }

    public var moment: MomentAppel { MomentAppel(sessionType: sessionType, halfDay: halfDay) }

    public init(classId: UUID, date: JourCalendaire, sessionType: String, halfDay: String?, slotId: UUID?) {
        self.classId = classId
        self.date = date
        self.sessionType = sessionType
        self.halfDay = halfDay
        self.slotId = slotId
    }

    var cle: String {
        [classId.texteApi, date.iso, sessionType, halfDay ?? "", slotId?.texteApi ?? ""].joined(separator: "/")
    }
}

public struct SaisiePresence: Codable, Hashable, Sendable {
    public let seance: SeanceAppel
    public let enrollmentId: UUID
    public let status: StatutPresence
    public let minutesLate: Int?
    public let note: String?
    /// Motif d'une correction faite après la validation de l'appel (BR-ATT-04).
    public let reason: String?

    public init(
        seance: SeanceAppel, enrollmentId: UUID, status: StatutPresence, minutesLate: Int? = nil, note: String? = nil,
        reason: String? = nil
    ) {
        self.seance = seance
        self.enrollmentId = enrollmentId
        self.status = status
        self.minutesLate = status == .retard ? minutesLate : nil
        self.note = note
        self.reason = reason
    }
}

public struct SaisieNote: Codable, Hashable, Sendable {
    public let evaluationId: UUID
    public let enrollmentId: UUID
    public let score: Decimale?
    public let isAbsent: Bool
    public let comment: String?

    public init(evaluationId: UUID, enrollmentId: UUID, score: Decimale?, isAbsent: Bool, comment: String? = nil) {
        self.evaluationId = evaluationId
        self.enrollmentId = enrollmentId
        self.score = isAbsent ? nil : score
        self.isAbsent = isAbsent
        self.comment = comment
    }
}

/// Ce qui peut être saisi sans réseau. La liste est volontairement fermée : aucune opération
/// financière n'est représentable dans la file (architecture § 10.1).
public enum ContenuSaisie: Codable, Hashable, Sendable {
    case presence(SaisiePresence)
    case note(SaisieNote)

    /// Une seule valeur par élève et par séance ou évaluation.
    public var cle: String {
        switch self {
        case .presence(let saisie): return "presence/" + saisie.seance.cle + "/" + saisie.enrollmentId.texteApi
        case .note(let saisie): return "note/" + saisie.evaluationId.texteApi + "/" + saisie.enrollmentId.texteApi
        }
    }

    /// Valeur en clair, pour comparer la saisie à celle du serveur.
    public var texte: String {
        switch self {
        case .presence(let saisie):
            guard saisie.status == .retard, let minutes = saisie.minutesLate else { return saisie.status.libelle }
            return "Retard de \(minutes) min"
        case .note(let saisie):
            if saisie.isAbsent { return "Absent" }
            return saisie.score.map { FormatNote.texte($0.valeur) } ?? "Note effacée"
        }
    }

    /// Appel dont cette saisie fait partie ; `nil` pour une note.
    public var seance: SeanceAppel? {
        guard case .presence(let saisie) = self else { return nil }
        return saisie.seance
    }

    /// Remarque d'une présence, commentaire d'une note.
    public var commentaire: String? {
        switch self {
        case .presence(let saisie): return saisie.note
        case .note(let saisie): return saisie.comment
        }
    }

    /// La même valeur, avec la raison de corriger un appel validé. Une note ne se corrige pas ici.
    func motivee(_ motif: String) -> ContenuSaisie {
        guard case .presence(let saisie) = self else { return self }
        return .presence(SaisiePresence(
            seance: saisie.seance, enrollmentId: saisie.enrollmentId, status: saisie.status,
            minutesLate: saisie.minutesLate, note: saisie.note, reason: motif
        ))
    }
}

/// États de la file, sous les noms retenus par l'architecture (§ 10.2).
public enum EtatSaisie: String, Codable, Hashable, Sendable {
    case enAttente = "PENDING"
    case enCours = "SYNCING"
    case synchronisee = "SYNCED"
    case refusee = "FAILED"
    case conflit = "CONFLICT"
}

/// Valeur retenue par le serveur lors d'un conflit.
public struct ValeurServeur: Codable, Hashable, Sendable {
    public var status: StatutPresence?
    public var minutesLate: Int?
    public var score: Decimale?
    public var isAbsent: Bool?
    public var remarque: String?
    public var version: Int?
    public var auteur: String?
    public var modifieeLe: Date?

    public func texte(comme contenu: ContenuSaisie) -> String {
        switch contenu {
        case .presence:
            guard let status else { return "Aucun statut" }
            guard status == .retard, let minutesLate else { return status.libelle }
            return "Retard de \(minutesLate) min"
        case .note:
            if isAbsent == true { return "Absent" }
            return score.map { FormatNote.texte($0.valeur) } ?? "Aucune note"
        }
    }

    /// La valeur du serveur, sous la forme d'une saisie pour le même élève.
    func contenu(comme modele: ContenuSaisie) -> ContenuSaisie? {
        switch modele {
        case .presence(let saisie):
            guard let status else { return nil }
            return .presence(SaisiePresence(
                seance: saisie.seance, enrollmentId: saisie.enrollmentId, status: status,
                minutesLate: minutesLate, note: remarque
            ))
        case .note(let saisie):
            return .note(SaisieNote(
                evaluationId: saisie.evaluationId, enrollmentId: saisie.enrollmentId,
                score: score, isAbsent: isAbsent ?? false, comment: remarque
            ))
        }
    }

    /// Vrai si le serveur porte déjà exactement ce que l'utilisateur a saisi. Une remarque de présence
    /// absente de la saisie n'efface pas celle d'un collègue ; un commentaire de note, si.
    func correspond(a contenu: ContenuSaisie) -> Bool {
        switch contenu {
        case .presence(let saisie):
            return status == saisie.status && minutesLate == saisie.minutesLate && (saisie.note == nil || saisie.note == remarque)
        case .note(let saisie):
            return (isAbsent ?? false) == saisie.isAbsent && score == saisie.score && (saisie.comment ?? "") == (remarque ?? "")
        }
    }
}

/// Une saisie en file. Son identifiant est le `client_mutation_id` transmis au serveur : un
/// renvoi identique porte le même identifiant, une nouvelle valeur en reçoit un nouveau.
public struct Saisie: Codable, Hashable, Identifiable, Sendable {
    public let id: UUID
    public let proprietaire: Proprietaire
    public let contenu: ContenuSaisie
    /// Nom de l'élève et sujet, affichés dans le centre de synchronisation.
    public let eleve: String
    public let sujet: String
    public let saisieLe: Date
    /// Version du serveur sur laquelle la saisie s'appuie ; `nil` si rien n'existait.
    public internal(set) var versionDeBase: Int?
    public internal(set) var etat: EtatSaisie = .enAttente
    public internal(set) var tentatives = 0
    /// Code stable du refus, ou de la dernière erreur passagère.
    public internal(set) var codeErreur: CodeErreur?
    public internal(set) var valeurServeur: ValeurServeur?
    public internal(set) var synchroniseeLe: Date?

    /// Remarque ou commentaire de chacun, quand ils diffèrent : deux notes égales sembleraient sinon en
    /// conflit sans raison, et envoyer la sienne effacerait un mot que l'on n'a pas vu.
    public var motsDifferents: (sien: String, serveur: String)? {
        guard let valeurServeur else { return nil }
        let (sien, serveur) = (contenu.commentaire ?? "", valeurServeur.remarque ?? "")
        guard sien != serveur else { return nil }
        return (sien.isEmpty ? "Aucun" : sien, serveur.isEmpty ? "Aucun" : serveur)
    }

    public var cle: String { contenu.cle }
    public var resteAEnvoyer: Bool { etat == .enAttente || etat == .enCours }
    public var demandeUneAction: Bool { etat == .conflit || etat == .refusee }
}

/// Clôture d'un appel complet, envoyée une fois toutes ses saisies acceptées.
public struct TransmissionAppel: Codable, Hashable, Identifiable, Sendable {
    public let seance: SeanceAppel
    public let sujet: String
    public let demandeeLe: Date
    public internal(set) var codeErreur: CodeErreur?
    public internal(set) var estRefusee = false

    public var id: String { seance.cle }
}
