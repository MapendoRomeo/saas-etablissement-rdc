import Foundation

public struct Etablissement: Codable, Hashable, Identifiable, Sendable {
    public let membershipId: UUID
    public let tenantId: UUID
    public let tenantName: String

    public init(membershipId: UUID, tenantId: UUID, tenantName: String) {
        self.membershipId = membershipId
        self.tenantId = tenantId
        self.tenantName = tenantName
    }

    public var id: UUID { tenantId }
}

/// Propriétaire des données locales : un compte dans un établissement. Le cache, la file
/// hors ligne et chaque requête en cours lui sont rattachés, pour qu'aucune donnée d'un
/// établissement n'apparaisse dans un autre (architecture § 10.2).
public struct Proprietaire: Codable, Hashable, Sendable {
    public let userId: UUID
    public let tenantId: UUID

    public init(userId: UUID, tenantId: UUID) {
        self.userId = userId
        self.tenantId = tenantId
    }
}

public struct SessionOuverte: Codable, Equatable, Sendable {
    public let jetonAcces: String
    public let jetonRafraichissement: String
    public let accesExpireLe: Date
    public let rafraichissementExpireLe: Date
    public let userId: UUID
    public let email: String
    public let etablissement: Etablissement
    public let etablissements: [Etablissement]

    public init(
        jetonAcces: String,
        jetonRafraichissement: String,
        accesExpireLe: Date,
        rafraichissementExpireLe: Date,
        userId: UUID,
        email: String,
        etablissement: Etablissement,
        etablissements: [Etablissement]
    ) {
        self.jetonAcces = jetonAcces
        self.jetonRafraichissement = jetonRafraichissement
        self.accesExpireLe = accesExpireLe
        self.rafraichissementExpireLe = rafraichissementExpireLe
        self.userId = userId
        self.email = email
        self.etablissement = etablissement
        self.etablissements = etablissements
    }

    public var proprietaire: Proprietaire {
        Proprietaire(userId: userId, tenantId: etablissement.tenantId)
    }
}

/// Les jetons ne doivent jamais apparaître dans un journal ou un message de débogage.
extension SessionOuverte: CustomStringConvertible, CustomDebugStringConvertible, CustomReflectable {
    public var description: String { "SessionOuverte(jetons masqués)" }
    public var debugDescription: String { description }
    public var customMirror: Mirror { Mirror(self, children: [:]) }
}

/// Suite donnée à une connexion : ouverte, ou une étape de plus à franchir.
public enum EtapeConnexion: Equatable, Sendable {
    case ouverte(SessionOuverte)
    case choixEtablissement(ChoixEtablissement)
    case mfa(DefiMfa)
    /// Rôle sensible sans second facteur : la configuration est obligatoire avant tout accès.
    case enrolementMfa(DefiMfa)
}

public struct ChoixEtablissement: Equatable, Sendable {
    public let ticket: String
    public let expireLe: Date
    public let email: String
    public let etablissements: [Etablissement]

    public init(ticket: String, expireLe: Date, email: String, etablissements: [Etablissement]) {
        self.ticket = ticket
        self.expireLe = expireLe
        self.email = email
        self.etablissements = etablissements
    }
}

public struct DefiMfa: Equatable, Sendable {
    public let ticket: String
    public let expireLe: Date
    public let email: String

    public init(ticket: String, expireLe: Date, email: String) {
        self.ticket = ticket
        self.expireLe = expireLe
        self.email = email
    }
}

/// Corps commun de `login`, `select-tenant`, `switch-tenant`, `refresh`, `mfa/verify`
/// et `mfa/confirm` (docs/runbooks/iam-auth.md § 4.3).
struct ReponseConnexion: Decodable {
    let userId: UUID?
    let email: String?
    let accessToken: String?
    let refreshToken: String?
    let expiresIn: Double?
    let refreshExpiresIn: Double?
    let tenant: Etablissement?
    let memberships: [Etablissement]?
    let selectionRequired: Bool?
    let selectionTicket: String?
    let selectionExpiresIn: Double?
    let mfaRequired: Bool?
    let mfaTicket: String?
    let mfaExpiresIn: Double?
    let mfaEnrollmentRequired: Bool?
    let mfaEnrollmentTicket: String?
    let mfaEnrollmentExpiresIn: Double?

    func etape(recueLe maintenant: Date) throws -> EtapeConnexion {
        if mfaRequired == true, let mfaTicket, let email {
            return .mfa(DefiMfa(
                ticket: mfaTicket, expireLe: maintenant.addingTimeInterval(mfaExpiresIn ?? 300), email: email
            ))
        }
        if mfaEnrollmentRequired == true, let mfaEnrollmentTicket, let email {
            return .enrolementMfa(DefiMfa(
                ticket: mfaEnrollmentTicket,
                expireLe: maintenant.addingTimeInterval(mfaEnrollmentExpiresIn ?? 600),
                email: email
            ))
        }
        if selectionRequired == true, let selectionTicket, let email, let memberships {
            return .choixEtablissement(ChoixEtablissement(
                ticket: selectionTicket,
                expireLe: maintenant.addingTimeInterval(selectionExpiresIn ?? 300),
                email: email,
                etablissements: memberships
            ))
        }
        return .ouverte(try session(recueLe: maintenant))
    }

    func session(recueLe maintenant: Date) throws -> SessionOuverte {
        guard let accessToken, let refreshToken, let expiresIn, let refreshExpiresIn,
              let userId, let email, let tenant
        else { throw ErreurApi.illisible(statut: 200, reference: nil) }
        return SessionOuverte(
            jetonAcces: accessToken,
            jetonRafraichissement: refreshToken,
            accesExpireLe: maintenant.addingTimeInterval(expiresIn),
            rafraichissementExpireLe: maintenant.addingTimeInterval(refreshExpiresIn),
            userId: userId,
            email: email,
            etablissement: tenant,
            etablissements: memberships ?? [tenant]
        )
    }
}
