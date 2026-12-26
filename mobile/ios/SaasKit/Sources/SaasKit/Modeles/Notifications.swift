import Foundation

public struct NotificationRecue: Decodable, Equatable, Identifiable, Sendable {
    public let id: UUID
    public let notificationType: String
    public let title: String
    public let body: String
    public let link: String?
    public let data: [String: ValeurJson]?
    public let readAt: Date?
    public let createdAt: Date

    public var estLue: Bool { readAt != nil }
}

public struct CompteurNotifications: Decodable, Equatable, Sendable {
    public let unread: Int
}

/// Message reçu d'Apple. Seul l'identifiant sert : le texte, le lien et les droits se relisent auprès
/// du serveur, jamais dans ce qui a transité par un tiers.
public enum MessagePush {
    public static func notification(_ charge: [AnyHashable: Any]) -> UUID? {
        (charge["notification_id"] as? String).flatMap(UUID.init(uuidString:))
    }
}

/// Serveur d'Apple auquel l'appareil est inscrit : une application installée depuis Xcode n'est pas
/// servie par le même que celle de TestFlight ou de l'App Store.
public enum EnvironnementPush: String, Encodable, Sendable {
    case essai = "sandbox"
    case production

    /// - Parameter droit: valeur du droit `aps-environment` de cette construction.
    public init(droit: String?) { self = droit == "development" ? .essai : .production }
}

/// Canal de réception, sous son nom dans l'API.
public enum CanalNotification: String, CaseIterable, Hashable, Sendable {
    case application = "in_app"
    case courriel = "email"
    case telephone = "push"

    public var libelle: String {
        switch self {
        case .application: return "Application"
        case .courriel: return "E-mail"
        case .telephone: return "Téléphone"
        }
    }
}

/// `GET /notifications/preferences`
public struct PreferencesNotifications: Decodable, Equatable, Sendable {
    public struct Categorie: Decodable, Equatable, Sendable {
        public let code: String
        public let label: String
    }

    public struct Canaux: Decodable, Equatable, Sendable {
        public let inApp: Bool
        public let email: Bool
        public let push: Bool
    }

    public struct Reglage: Decodable, Equatable, Identifiable, Sendable {
        public let notificationType: String
        public let label: String
        public let description: String?
        public let category: String
        /// Canaux que l'école impose : ils ne se coupent pas.
        public let lockedChannels: [String]
        public let inApp: Bool
        public let email: Bool
        public let push: Bool

        public var id: String { notificationType }

        public func recoit(_ canal: CanalNotification) -> Bool {
            switch canal {
            case .application: return inApp
            case .courriel: return email
            case .telephone: return push
            }
        }

        public func impose(_ canal: CanalNotification) -> Bool { lockedChannels.contains(canal.rawValue) }

        /// L'e-mail et le téléphone relaient la boîte de l'application : ce qu'elle ne reçoit pas
        /// ne part par aucun moyen.
        public func estMuet(_ canal: CanalNotification) -> Bool { canal != .application && !inApp }
    }

    public let items: [Reglage]
    public let categories: [Categorie]
    public let channels: Canaux
    /// Téléphones que le serveur sait joindre ; absent d'une API plus ancienne.
    public let pushPlatforms: [String]?

    /// Un canal hors service ne se règle pas : rien n'est promis sur un iPhone si seuls les
    /// téléphones Android sont servis.
    public var canauxEnService: [CanalNotification] {
        CanalNotification.allCases.filter { canal in
            switch canal {
            case .application: return channels.inApp
            case .courriel: return channels.email
            case .telephone: return channels.push && (pushPlatforms?.contains("ios") ?? true)
            }
        }
    }

    public func reglages(_ categorie: Categorie) -> [Reglage] {
        items.filter { $0.category == categorie.code }
    }

    /// Reprend un seul réglage : une réponse en retard ne doit pas défaire les autres.
    public func reprenant(_ type: String, de autre: PreferencesNotifications) -> PreferencesNotifications {
        guard let recu = autre.items.first(where: { $0.id == type }) else { return self }
        return PreferencesNotifications(
            items: items.map { $0.id == type ? recu : $0 },
            categories: categories, channels: channels, pushPlatforms: pushPlatforms
        )
    }
}
