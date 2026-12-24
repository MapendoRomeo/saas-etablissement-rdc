import Foundation

/// Point de vue adopté dans l'application. Un même compte peut en avoir plusieurs : un
/// enseignant dont l'enfant est inscrit dans l'établissement, par exemple.
public enum Espace: String, CaseIterable, Codable, Sendable {
    case enseignant, direction, surveillance, parent, eleve, consultation

    public var libelle: String {
        switch self {
        case .enseignant: return "Enseignant"
        case .direction: return "Direction"
        case .surveillance: return "Surveillance"
        case .parent: return "Parent"
        case .eleve: return "Élève"
        case .consultation: return "Consultation"
        }
    }

    public var estFamilial: Bool { self == .parent || self == .eleve }
}

public enum Onglet: String, CaseIterable, Hashable, Sendable {
    case accueil, classes, presences, notes, enfants, paiements, notifications, profil, plus

    public var libelle: String {
        switch self {
        case .accueil: return "Accueil"
        case .classes: return "Classes"
        case .presences: return "Présences"
        case .notes: return "Notes"
        case .enfants: return "Enfants"
        case .paiements: return "Paiements"
        case .notifications: return "Notifications"
        case .profil: return "Profil"
        case .plus: return "Plus"
        }
    }

    /// Permission de lecture sans laquelle l'onglet serait vide. Les onglets familiaux n'en
    /// exigent aucune : l'accès y repose sur le lien vérifié avec l'enfant (contrats § 4.12).
    var permission: String? {
        switch self {
        case .classes: return "academic.class.read"
        case .presences: return "attendance.read"
        case .notes: return "grade.read"
        default: return nil
        }
    }
}

/// Calcul de l'affichage d'après `GET /api/v1/me` (ux-design § 5.3). Il ne protège rien :
/// chaque appel est revérifié par le serveur.
public enum NavigationParRole {
    /// Espaces ouverts au compte, du plus fréquent sur mobile au plus général.
    public static func espaces(_ profil: ProfilUtilisateur) -> [Espace] {
        var espaces: [Espace] = []
        if profil.profiles.teacherId != nil || profil.aLeRole("ENSEIGNANT") { espaces.append(.enseignant) }
        if profil.isOwner || profil.aLeRole("PROMOTEUR", "DIRECTEUR", "PREFET_ETUDES", "DIRECTEUR_ETUDES") {
            espaces.append(.direction)
        }
        if profil.aLeRole("SURVEILLANT", "DIRECTEUR_DISCIPLINES") { espaces.append(.surveillance) }
        if profil.profiles.guardianId != nil || profil.aLeRole("PARENT") { espaces.append(.parent) }
        if profil.profiles.studentId != nil || profil.aLeRole("ELEVE") { espaces.append(.eleve) }
        return espaces.isEmpty ? [.consultation] : espaces
    }

    /// Cinq onglets au plus, limités à ce que l'application sait faire et que le compte peut lire.
    public static func onglets(_ espace: Espace, _ profil: ProfilUtilisateur) -> [Onglet] {
        let souhaites: [Onglet]
        switch espace {
        case .enseignant: souhaites = [.accueil, .classes, .presences, .notes, .plus]
        case .direction: souhaites = [.accueil, .classes, .presences, .notes, .plus]
        case .surveillance: souhaites = [.accueil, .presences, .classes, .notifications, .profil]
        case .parent: souhaites = [.accueil, .enfants, .paiements, .notifications, .profil]
        case .eleve: souhaites = [.accueil, .notifications, .profil]
        case .consultation: souhaites = [.notifications, .classes, .profil]
        }
        return souhaites.filter { onglet in onglet.permission.map(profil.peut) ?? true }
    }

    /// L'espace mémorisé reste actif tant que le compte y a droit.
    public static func espaceActif(_ profil: ProfilUtilisateur, memorise: Espace?) -> Espace {
        let ouverts = espaces(profil)
        guard let memorise, ouverts.contains(memorise) else { return ouverts[0] }
        return memorise
    }
}

/// Destination ouverte depuis une notification. Elle ne transporte que des identifiants :
/// l'écran recharge les données, donc revérifie la session et les droits.
public enum DestinationNotification: Equatable, Hashable, Sendable {
    case bulletins(enfant: UUID)
    case notes(enfant: UUID)
    case presences(enfant: UUID)
    case finances(enfant: UUID)
    case emploiDuTemps(enfant: UUID)

    public init?(_ notification: NotificationRecue) {
        let donnees = notification.data ?? [:]
        let depuisLien = notification.link?
            .split(whereSeparator: { "/?&=#".contains($0) })
            .lazy.compactMap { UUID(uuidString: String($0)) }.first
        guard let enfant = donnees["student_id"]?.identifiant ?? depuisLien else { return nil }
        switch notification.notificationType.split(separator: ".").first.map(String.init) ?? "" {
        case "reportcard", "report_card": self = .bulletins(enfant: enfant)
        case "mark", "grade", "assessment", "evaluation": self = .notes(enfant: enfant)
        case "attendance", "absence", "justification": self = .presences(enfant: enfant)
        case "invoice", "payment", "receipt", "finance", "cash", "refund": self = .finances(enfant: enfant)
        case "timetable": self = .emploiDuTemps(enfant: enfant)
        default: return nil
        }
    }
}
