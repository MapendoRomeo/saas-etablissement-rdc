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

/// Ce que couvre un appel. L'école choisit : la journée, chaque demi-journée ou chaque cours.
public enum MomentAppel: String, CaseIterable, Hashable, Sendable {
    case journee, matin, apresMidi, cours

    public var libelle: String {
        switch self {
        case .journee: return "Journée"
        case .matin: return "Matin"
        case .apresMidi: return "Après-midi"
        case .cours: return "Cours"
        }
    }

    /// Moment à proposer d'office : une demi-journée suit l'heure, le reste suit l'habitude.
    public func actuel(a heure: HeureLocale) -> MomentAppel {
        guard self == .matin || self == .apresMidi else { return self }
        return heure.estLeMatin ? .matin : .apresMidi
    }

    /// Une feuille d'une API plus ancienne, sans type, porte sur la journée.
    init(sessionType: String?, halfDay: String?) {
        switch sessionType {
        case "half_day": self = halfDay == "afternoon" ? .apresMidi : .matin
        case "course": self = .cours
        default: self = .journee
        }
    }

    /// « Matin », « Mathématiques, 1re heure, 07:30 »
    func titre(matiere: String?, creneau: String?, debut: HeureLocale?) -> String {
        guard self == .cours else { return libelle }
        return [matiere ?? libelle, creneau, debut?.texte].compactMap { $0 }.filter { !$0.isEmpty }.joined(separator: ", ")
    }
}

/// `GET /attendance/today` : point d'entrée de l'appel.
public struct JourneeAppels: Decodable, Equatable, Sendable {
    public let date: JourCalendaire
    public let classes: [ClasseDuJour]
}

public struct ClasseDuJour: Decodable, Equatable, Identifiable, Sendable {
    public struct Resume: Decodable, Equatable, Hashable, Identifiable, Sendable {
        public let id: UUID
        public let status: EtatSeance
        public let sessionType: String?
        public let halfDay: String?
        public let slotId: UUID?
        public let slotLabel: String?
        public let startTime: HeureLocale?
        public let subjectName: String?
        public let present: Int
        public let absent: Int
        public let late: Int
        public let submittedAt: Date?

        public var moment: MomentAppel { MomentAppel(sessionType: sessionType, halfDay: halfDay) }

        public var titre: String { moment.titre(matiere: subjectName, creneau: slotLabel, debut: startTime) }

        /// « 2 absents, 1 retard »
        public var bilan: String { "\(Pluriel.texte(absent, "absent")), \(Pluriel.texte(late, "retard"))" }

        public var estFait: Bool { status != .ouverte }
        /// Ouvrir une classe suffit à créer sa feuille : vide, elle ne dit pas que quelqu'un a commencé.
        var estCommence: Bool { estFait || present + absent + late > 0 }
    }

    public let classe: ReferenceClasse
    public let studentCount: Int
    /// Faux pour une classe que le compte peut consulter sans y faire l'appel.
    public let canRecord: Bool?
    public let session: Resume?
    /// Toutes les feuilles du jour, demi-journées et cours compris.
    public let sessions: [Resume]?

    enum CodingKeys: String, CodingKey {
        case studentCount, canRecord, session, sessions
        case classe = "class"
    }

    public var id: UUID { classe.id }

    private var feuilles: [Resume] { sessions ?? session.map { [$0] } ?? [] }

    public func feuille(_ seance: SeanceAppel) -> Resume? {
        feuilles.first { $0.moment == seance.moment && $0.slotId == seance.slotId }
    }

    /// Appels déjà faits qui recouvrent celui-ci : en ouvrir un autre créerait une seconde feuille,
    /// et seule la plus large compte. Un cours s'appelle toujours à part.
    public func appelsQuiRecouvrent(_ seance: SeanceAppel) -> [Resume] {
        guard feuille(seance) == nil else { return [] }
        switch seance.moment {
        case .journee: return feuilles.filter { $0.moment == .cours ? $0.estFait : $0.estCommence }
        case .matin, .apresMidi: return feuilles.filter { $0.moment == .journee && $0.estCommence }
        case .cours: return []
        }
    }

    /// « Déjà appelée : matin, après-midi », « Déjà appelée : 2 cours », « Déjà appelée : matin. Appel commencé :
    /// après-midi » : une feuille pas encore validée ne compte pas, et ses absences ne sont pas annoncées.
    public static func dejaAppelee(_ appels: [Resume]) -> String {
        func texte(_ debut: String, _ appels: [Resume]) -> String? {
            let moments = MomentAppel.allCases.filter { moment in moment != .cours && appels.contains { $0.moment == moment } }
            let cours = appels.filter { $0.moment == .cours }.count
            let noms = moments.map { $0.libelle.lowercased() } + (cours > 0 ? [Pluriel.texte(cours, "cours", "cours")] : [])
            return noms.isEmpty ? nil : debut + " : " + noms.joined(separator: ", ")
        }
        return [texte("Déjà appelée", appels.filter(\.estFait)), texte("Appel commencé", appels.filter { !$0.estFait })]
            .compactMap { $0 }.joined(separator: ". ")
    }
}

/// `GET /attendance/lessons` : les cours d'un jour, chacun avec son appel.
public struct JourneeDeCours: Decodable, Equatable, Sendable {
    public let date: JourCalendaire
    /// Dans l'ordre des heures.
    public let items: [CoursAAppeler]
    /// Classes sans emploi du temps publié : leurs cours ne peuvent pas figurer ici.
    public let classesWithoutTimetable: [ReferenceClasse]?

    /// Cours de la personne connectée ; tous, si elle n'enseigne pas ce jour-là.
    public var lesSiens: [CoursAAppeler] {
        let siens = items.filter(\.mine)
        return siens.isEmpty ? items : siens
    }

    /// Classes dont les cours manquent ici, faute d'emploi du temps : « 1re A, 1re B et 4 autres ».
    public var classesSansEmploi: String? {
        guard let classes = classesWithoutTimetable, !classes.isEmpty else { return nil }
        let noms = classes.prefix(5).map(\.displayName).joined(separator: ", ")
        return classes.count > 5 ? noms + " et " + Pluriel.texte(classes.count - 5, "autre") : noms
    }
}

public struct CoursAAppeler: Decodable, Equatable, Identifiable, Sendable {
    public struct Creneau: Decodable, Equatable, Sendable {
        public let id: UUID
        /// « 1re heure » ; inconnu sans réseau.
        public let label: String?
        public let startTime: HeureLocale
        public let endTime: HeureLocale
    }

    public let classe: ReferenceClasse
    public let slot: Creneau
    /// Absents quand le cours a changé de place depuis l'appel.
    public let subject: ReferenceNommee?
    public let room: ReferenceNommee?
    public let teacher: ReferencePersonne?
    public let mine: Bool
    public let studentCount: Int?
    public let canRecord: Bool?
    public let session: ClasseDuJour.Resume?

    enum CodingKeys: String, CodingKey {
        case slot, subject, room, teacher, mine, studentCount, canRecord, session
        case classe = "class"
    }

    public var id: String { classe.id.texteApi + "/" + slot.id.texteApi }

    public var matiere: String { subject?.name ?? "Cours" }

    /// « 1re heure, 07:30 – 08:20 »
    public var horaire: String {
        [slot.label, slot.startTime.texte + " – " + slot.endTime.texte].compactMap { $0 }.filter { !$0.isEmpty }.joined(separator: ", ")
    }

    /// « Mathématiques, 1re heure, 07:30 »
    public var titre: String { MomentAppel.cours.titre(matiere: matiere, creneau: slot.label, debut: slot.startTime) }

    /// « 1re A · 1re heure, 07:30 – 08:20 · Salle 4 », et l'enseignant quand c'est un collègue.
    public var detail: String {
        [classe.displayName, horaire, mine ? nil : teacher?.displayName, room?.name].compactMap { $0 }.joined(separator: " · ")
    }

    /// L'appel de ce cours. Une feuille déjà ouverte garde son créneau, même si l'école a décalé ses heures
    /// depuis : le nouveau créneau en créerait une seconde.
    public func seance(le jour: JourCalendaire) -> SeanceAppel {
        .cours(classe: classe.id, date: jour, creneau: session?.slotId ?? slot.id)
    }

    /// Cette personne peut faire l'appel, et il y a quelqu'un à appeler. Sans réseau, seul le serveur
    /// refusera.
    public var estAppelable: Bool { canRecord != false && studentCount != 0 }

    public func aLieu(a heure: HeureLocale) -> Bool { slot.startTime <= heure && heure < slot.endTime }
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
        /// Part des absences relevée cours par cours ; absente d'un serveur plus ancien.
        public let absentLessons: Int?
        public let justifiedLessons: Int?
        /// Taux de présence en pourcentage, absent s'il n'y a aucun appel sur la période.
        public let rate: Decimale?

        public var nonJustifiees: TotalAbsences { TotalAbsences(absent, dontCours: absentLessons, .nonJustifiees) }
        public var justifiees: TotalAbsences { TotalAbsences(justified, dontCours: justifiedLessons, .justifiees) }
    }

    public struct Evenement: Decodable, Equatable, Hashable, Sendable {
        public let date: JourCalendaire
        public let sessionType: String?
        public let halfDay: String?
        public let slotLabel: String?
        public let startTime: HeureLocale?
        public let subjectName: String?
        public let status: StatutPresence
        public let minutesLate: Int?
        /// Remarque destinée à l'équipe : la famille ne la reçoit pas.
        public let note: String?
        /// Faux quand un appel plus large du même jour fait foi : la ligne est vraie, sans être additionnée.
        public let counted: Bool?

        /// « Journée », « Mathématiques, 1re heure, 07:30 », « Français, 2e heure, 08:20 · hors total »
        public var moment: String {
            MomentAppel(sessionType: sessionType, halfDay: halfDay).titre(matiere: subjectName, creneau: slotLabel, debut: startTime)
                + (counted == false ? " · hors total" : "")
        }

        public var texte: String {
            switch status {
            case .retard: return minutesLate.map { "Retard de \($0) min" } ?? "Retard"
            case .justifie: return "Absence justifiée"
            case .absent: return "Absence"
            case .present: return "Présent"
            }
        }
    }

    public let summary: Resume
    public let records: [Evenement]

    public var absencesEtRetards: [Evenement] { records.filter { $0.status != .present } }

    /// Dit quand une ligne montrée n'entre pas dans les totaux. La journée peut dire l'élève présent : ce cours
    /// manqué n'est alors compté nulle part.
    public var horsTotal: String? {
        guard absencesEtRetards.contains(where: { $0.counted == false }) else { return nil }
        return "Une journée ne se compte qu’une fois. Quand son appel a été fait, les cours du même jour restent ici, hors total."
    }
}

/// Dates d'un historique d'assiduité ; à défaut, le serveur prend l'année scolaire en cours.
public enum PlageAssiduite: Hashable, Sendable {
    case annee
    case trenteJours
    case dates(du: JourCalendaire, au: JourCalendaire)

    public func bornes(aujourdHui: JourCalendaire) -> (du: JourCalendaire?, au: JourCalendaire?) {
        switch self {
        case .annee: return (nil, nil)
        case .trenteJours: return (aujourdHui.ajoutant(jours: -29), aujourdHui)
        // Dates inversées par mégarde : la période reste celle que l'on voulait lire.
        case .dates(let du, let au): return (min(du, au), max(du, au))
        }
    }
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
    /// Jours d'absence déjà relevés à ces dates, qu'une acceptation justifierait.
    public let unjustifiedCount: Int?

    enum CodingKeys: String, CodingKey {
        case id, student, startDate, endDate, reason, documentId, submittedBy, createdAt, unjustifiedCount
        case classe = "class"
    }

    /// « 12/10/2026 » ou « 12/10/2026 au 14/10/2026 »
    public var dates: String {
        startDate == endDate ? startDate.court : "\(startDate.court) au \(endDate.court)"
    }

    /// Ce qu'une acceptation changerait, dit avant de décider. Le serveur ne compte pas une absence
    /// déjà verrouillée : zéro ne veut pas dire que l'élève était présent.
    public var effetAttendu: String {
        guard let nombre = unjustifiedCount, nombre > 0 else {
            return "Aucune absence à justifier à ces dates pour l’instant. Celles que l’appel relèvera seront justifiées."
        }
        return Pluriel.texte(nombre, "jour d’absence sera justifié", "jours d’absence seront justifiés") + "."
    }
}

public enum DecisionJustificatif: String, Encodable, Hashable, Sendable {
    case accepter = "accepted"
    case refuser = "rejected"
}

/// Ce que la décision a changé ; une feuille verrouillée garde son absence.
public struct EffetDecision: Decodable, Equatable, Sendable {
    /// Jours, comme le justificatif lui-même : quatre cours manqués le même jour en font un.
    public let justifiedRecords: Int
    public let lockedRecords: Int

    public func resume(_ decision: DecisionJustificatif) -> String {
        guard decision == .accepter else { return "Justificatif refusé." }
        let change = justifiedRecords > 0
            ? Pluriel.texte(justifiedRecords, "jour d’absence justifié", "jours d’absence justifiés") + "."
            : "Justificatif accepté."
        guard lockedRecords > 0 else { return change }
        return change + " " + Pluriel.texte(
            lockedRecords, "feuille verrouillée n’a pas changé", "feuilles verrouillées n’ont pas changé"
        ) + "."
    }
}
