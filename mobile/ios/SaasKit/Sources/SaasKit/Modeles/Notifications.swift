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
