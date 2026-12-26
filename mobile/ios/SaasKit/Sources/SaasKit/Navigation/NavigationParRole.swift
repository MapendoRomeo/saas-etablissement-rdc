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
        case .consultation: return "Personnel"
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
    case fichesDePaie, justificatifs, rechercheEleves, appareils, ficheEleve, emploisDuTemps, maSemaine, notesACompleter, documents
}

/// Suite donnée à une notification que la personne ouvre.
public enum OuvertureNotification: Equatable, Sendable {
    /// Dossier d'un enfant dans l'espace Parent, ou le sien dans l'espace Élève.
    case famille(DestinationNotification, Espace)
    case ecran(Ecran)
    /// Aucun écran du téléphone n'y correspond : le message se lit dans la liste.
    case message
    /// L'écran existe, mais ce compte n'y a plus accès.
    case refusee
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
        // Secrétaire, comptable : sans espace à lui, qui est aussi parent ne retrouverait ici que ses enfants.
        if espaces.allSatisfy(\.estFamilial), !ecrans(.consultation, profil).isDisjoint(with: [.documents, .justificatifs]) {
            espaces.append(.consultation)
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
        case .consultation: souhaites = [.accueil, .notifications, .classes, .profil]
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
        // Une famille lit ceux que l'école partage dans le dossier de son enfant.
        if !espace.estFamilial, profil.estDuPersonnel, profil.peut("document.read", module: "documents") { ecrans.insert(.documents) }
        // L'enseignant et le surveillant partent de leurs classes.
        if espace == .direction, profil.peut("student.read"), profil.aLeModule("people") { ecrans.insert(.rechercheEleves) }
        if espace == .direction || espace == .surveillance, profil.peut("attendance.read"), profil.aLeModule("attendance") {
            ecrans.insert(.ficheEleve)
        }
        if profil.peut("timetable.read"), profil.aLeModule("timetable") {
            if espace == .direction { ecrans.insert(.emploisDuTemps) }
            if espace == .enseignant { ecrans.insert(.maSemaine) }
        }
        if espace == .enseignant, profil.peut("grade.create"), profil.aLeModule("assessment") { ecrans.insert(.notesACompleter) }
        return ecrans
    }

    /// Accueil d'un rôle dont les tâches n'existent pas sur téléphone : comptable, bibliothécaire…
    public static func travailSurLeSite(_ profil: ProfilUtilisateur) -> String {
        let roles = profil.roles.filter { !["PARENT", "ELEVE"].contains($0.code) }.map(\.name)
        // Un parent ou un élève n'arrive ici que si l'abonnement de l'école n'a pas l'espace des familles.
        if roles.isEmpty, !profil.roles.isEmpty {
            return "Votre école n’a pas encore ouvert l’espace des familles. Adressez-vous à son secrétariat."
        }
        let sujet: String
        switch roles.count {
        case 0: sujet = "Votre travail"
        case 1: sujet = "Votre travail (\(roles[0]))"
        default: sujet = "Votre travail (\(roles.dropLast().joined(separator: ", ")) et \(roles[roles.count - 1]))"
        }
        return sujet + " se fait sur le site de l’école, depuis un ordinateur."
    }

    /// Une notification ouvre son écran quel que soit l'espace affiché : seul le droit compte.
    /// Chacun voit ses propres appareils.
    public static func peutOuvrir(_ ecran: Ecran, _ profil: ProfilUtilisateur) -> Bool {
        ecran == .appareils || espaces(profil).contains { ecrans($0, profil).contains(ecran) }
    }

    /// Ce que ce compte ouvre depuis une notification, d'après ses droits du moment.
    public static func ouverture(_ notification: NotificationRecue, _ profil: ProfilUtilisateur) -> OuvertureNotification {
        if let destination = DestinationNotification(notification) {
            let familiaux = espaces(profil).filter(\.estFamilial)
            // Un élève lit son dossier, pas la situation financière de sa famille. Prévenu d'un paiement
            // reçu pour lui, il n'a perdu aucun droit : il lit le message.
            if destination.rubrique == .finances, familiaux == [.eleve] { return .message }
            guard let espace = familiaux.first else { return .refusee }
            return .famille(destination, espace)
        }
        guard let ecran = Ecran(notification) else { return .message }
        return peutOuvrir(ecran, profil) ? .ecran(ecran) : .refusee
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
        } else if lien.hasPrefix("/compte/sessions") {
            self = .appareils
        } else if lien.hasPrefix("/scolarite/presences?"), lien.contains("onglet=justificatifs") {
            self = .justificatifs
        } else if lien.hasPrefix("/scolarite/emploi-du-temps") {
            self = .maSemaine
        } else if lien.hasPrefix("/enseignement/evaluations/") || lien.hasPrefix("/enseignement/notes-manquantes") {
            self = .notesACompleter
        } else if lien.hasPrefix("/documents") {
            // Un document déposé vient d'être refusé : la liste dit pourquoi.
            self = .documents
        } else {
            return nil
        }
    }
}

/// Destination ouverte depuis une notification familiale. Elle ne transporte qu'un
/// identifiant : l'écran recharge les données, donc revérifie la session et les droits.
public struct DestinationNotification: Equatable, Hashable, Sendable {
    public enum Rubrique: Hashable, Sendable {
        case bulletins, notes, presences, finances, emploiDuTemps, documents, dossier
    }

    public let rubrique: Rubrique
    /// Absent quand la notification concerne plusieurs enfants, ou ne le précise pas.
    public let enfant: UUID?
    /// Classe concernée : des notes ou un emploi du temps publiés ne nomment qu'elle.
    public let classe: UUID?

    public init?(_ notification: NotificationRecue) {
        let type = notification.notificationType
        // Les envois au personnel portent d'autres liens. `/documents` y mène à ses propres dépôts, sauf
        // pour « Document disponible », réservé aux familles.
        guard let lien = notification.link, lien.hasPrefix("/famille") || type == "document.available" else { return nil }
        switch type.split(separator: ".").first.map(String.init) ?? "" {
        case "reportcard": rubrique = .bulletins
        case "evaluation", "mark": rubrique = .notes
        case "attendance": rubrique = .presences
        case "invoice", "payment": rubrique = .finances
        case "timetable": rubrique = .emploiDuTemps
        case "document": rubrique = .documents
        case "enrollment": rubrique = .dossier
        default: return nil
        }
        let depuisLien = lien
            .split(whereSeparator: { "/?&=#".contains($0) })
            .lazy.compactMap { UUID(uuidString: String($0)) }.first
        enfant = notification.data?["student_id"]?.identifiant ?? depuisLien
        classe = notification.data?["class_id"]?.identifiant
    }

    /// Enfant visé parmi ceux du compte. `nil` : la personne le choisit elle-même, car en ouvrir un au
    /// hasard ferait lire à un parent les notes de l'un pour celles de l'autre.
    public func enfant(parmi enfants: [Enfant]) -> UUID? {
        if let enfant { return enfant }
        if enfants.count == 1 { return enfants[0].id }
        guard let classe else { return nil }
        let inscrits = enfants.filter { $0.classe?.id == classe }
        return inscrits.count == 1 ? inscrits[0].id : nil
    }
}
