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

    /// Module d'abonnement sans lequel le serveur refuserait l'écran.
    var module: String? {
        switch self {
        case .presences: return "attendance"
        case .notes: return "assessment"
        case .paiements: return "finance"
        default: return nil
        }
    }
}

/// Écran ouvert depuis un onglet, réservé à certains comptes.
public enum Ecran: CaseIterable, Hashable, Sendable {
    case fichesDePaie, justificatifs, rechercheEleves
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
        // Ces deux espaces ne lisent que le module Famille.
        if profil.aLeModule("family") {
            if profil.profiles.guardianId != nil || profil.aLeRole("PARENT") { espaces.append(.parent) }
            if profil.profiles.studentId != nil || profil.aLeRole("ELEVE") { espaces.append(.eleve) }
        }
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
        return souhaites.filter { onglet in
            (onglet.permission.map(profil.peut) ?? true) && (onglet.module.map(profil.aLeModule) ?? true)
        }
    }

    /// Écrans hors onglets, selon les droits, l'abonnement et l'espace choisi.
    public static func ecrans(_ espace: Espace, _ profil: ProfilUtilisateur) -> Set<Ecran> {
        var ecrans: Set<Ecran> = []
        // Chacun lit ses propres fiches, sans permission particulière.
        if profil.profiles.employeeId != nil, profil.aLeModule("payroll") { ecrans.insert(.fichesDePaie) }
        if !espace.estFamilial, profil.peut("attendance.justify"), profil.aLeModule("attendance") {
            ecrans.insert(.justificatifs)
        }
        // L'enseignant et le surveillant partent de leurs classes.
        if espace == .direction, profil.peut("student.read"), profil.aLeModule("people") { ecrans.insert(.rechercheEleves) }
        return ecrans
    }

    /// L'espace mémorisé reste actif tant que le compte y a droit.
    public static func espaceActif(_ profil: ProfilUtilisateur, memorise: Espace?) -> Espace {
        let ouverts = espaces(profil)
        guard let memorise, ouverts.contains(memorise) else { return ouverts[0] }
        return memorise
    }
}

extension Ecran {
    /// Écran du personnel désigné par une notification ; le compte doit encore y avoir accès.
    public init?(_ notification: NotificationRecue) {
        guard let lien = notification.link else { return nil }
        if lien.hasPrefix("/compte/fiches-de-paie") {
            self = .fichesDePaie
        } else if lien.hasPrefix("/scolarite/presences?"), lien.contains("onglet=justificatifs") {
            self = .justificatifs
        } else {
            return nil
        }
    }
}

/// Destination ouverte depuis une notification familiale. Elle ne transporte qu'un
/// identifiant : l'écran recharge les données, donc revérifie la session et les droits.
public struct DestinationNotification: Equatable, Hashable, Sendable {
    public enum Rubrique: Hashable, Sendable {
        case bulletins, notes, presences, finances, emploiDuTemps
    }

    public let rubrique: Rubrique
    /// Absent quand la notification concerne plusieurs enfants, ou ne le précise pas.
    public let enfant: UUID?

    public init?(_ notification: NotificationRecue) {
        // Les envois au personnel portent d'autres liens, sans écran mobile correspondant.
        guard let lien = notification.link, lien.hasPrefix("/famille") else { return nil }
        switch notification.notificationType.split(separator: ".").first.map(String.init) ?? "" {
        case "reportcard": rubrique = .bulletins
        case "evaluation", "mark": rubrique = .notes
        case "attendance": rubrique = .presences
        case "invoice", "payment": rubrique = .finances
        case "timetable": rubrique = .emploiDuTemps
        default: return nil
        }
        let depuisLien = lien
            .split(whereSeparator: { "/?&=#".contains($0) })
            .lazy.compactMap { UUID(uuidString: String($0)) }.first
        enfant = notification.data?["student_id"]?.identifiant ?? depuisLien
    }
}
