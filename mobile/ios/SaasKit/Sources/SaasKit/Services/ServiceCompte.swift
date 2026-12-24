import Foundation

public struct ServiceCompte: Sendable {
    private let client: ClientAuthentifie
    private let lecteur: LecteurApi

    public init(client: ClientAuthentifie, lecteur: LecteurApi) {
        self.client = client
        self.lecteur = lecteur
    }

    public func profil() -> Ressource<ProfilUtilisateur> {
        lecteur.ressource(RequeteApi(.get, "/api/v1/me"), ProfilUtilisateur.self)
    }

    private struct Sessions: Decodable, Sendable { let sessions: [SessionAppareil] }

    public func sessions() -> Ressource<[SessionAppareil]> {
        lecteur.ressource(RequeteApi(.get, "/api/v1/auth/sessions"), Sessions.self).map(\.sessions)
    }

    public func revoquer(session: UUID) async throws {
        try await client.envoyer(RequeteApi(.delete, "/api/v1/auth/sessions/\(session.texteApi)"))
    }

    private struct Revocations: Decodable { let revokedCount: Int }

    public func revoquerLesAutres() async throws -> Int {
        try await client.envoyer(
            RequeteApi(.post, "/api/v1/auth/sessions/revoke-others"), reponse: Revocations.self
        ).revokedCount
    }
}

public struct ServiceNotifications: Sendable {
    private let client: ClientAuthentifie
    private let lecteur: LecteurApi

    public init(client: ClientAuthentifie, lecteur: LecteurApi) {
        self.client = client
        self.lecteur = lecteur
    }

    public func page(_ numero: Int, nonLuesSeulement: Bool) -> Ressource<Page<NotificationRecue>> {
        lecteur.ressource(
            RequeteApi(.get, "/api/v1/notifications", parametres: parametresDefinis([
                "page": String(numero), "page_size": "25", "unread": nonLuesSeulement ? "true" : nil,
            ])),
            Page<NotificationRecue>.self
        )
    }

    public func nombreNonLues() async throws -> Int {
        try await client.envoyer(RequeteApi(.get, "/api/v1/notifications/count"), reponse: CompteurNotifications.self).unread
    }

    public func marquerLue(_ id: UUID) async throws {
        try await client.envoyer(RequeteApi(.post, "/api/v1/notifications/\(id.texteApi)/read"))
    }

    public func toutMarquerLu() async throws {
        try await client.envoyer(RequeteApi(.post, "/api/v1/notifications/read-all"))
    }
}

/// Enregistrement de l'appareil auprès du service de notifications push (US-22-07).
///
/// APNs exige un compte développeur Apple, et l'API ne propose pas encore de route pour
/// enregistrer un appareil : aucune implémentation réelle n'est fournie. Le centre de
/// notifications de l'application, lui, fonctionne par l'API.
public protocol EnregistrementPush: Sendable {
    func enregistrer(jetonAppareil: Data, pour proprietaire: Proprietaire) async throws
    func retirer(pour proprietaire: Proprietaire) async throws
}
