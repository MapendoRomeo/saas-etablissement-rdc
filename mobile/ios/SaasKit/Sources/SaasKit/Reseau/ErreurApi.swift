import Foundation
#if canImport(FoundationNetworking)
import FoundationNetworking
#endif

/// Codes stables renvoyés par l'API. Le type reste ouvert : un code inconnu de cette
/// version de l'application est conservé et affiché avec un message générique.
public struct CodeErreur: RawRepresentable, Hashable, Codable, Sendable, ExpressibleByStringLiteral {
    public let rawValue: String

    public init(rawValue: String) { self.rawValue = rawValue }
    public init(stringLiteral value: String) { rawValue = value }

    public static let sessionInvalide: CodeErreur = "SESSION_INVALID"
    public static let identifiantsInvalides: CodeErreur = "INVALID_CREDENTIALS"
    public static let tropDeTentatives: CodeErreur = "TOO_MANY_ATTEMPTS"
    public static let tropDeRequetes: CodeErreur = "TOO_MANY_REQUESTS"
    public static let validation: CodeErreur = "VALIDATION_ERROR"
    public static let interdit: CodeErreur = "FORBIDDEN"
    public static let ticketMfaInvalide: CodeErreur = "MFA_TICKET_INVALID"
    public static let codeMfaInvalide: CodeErreur = "MFA_CODE_INVALID"
    public static let ticketEnrolementInvalide: CodeErreur = "MFA_ENROLLMENT_TICKET_INVALID"
    public static let ticketSelectionInvalide: CodeErreur = "SELECTION_TICKET_INVALID"
    public static let etablissementNonAutorise: CodeErreur = "TENANT_NOT_AUTHORIZED"
    public static let lienExpire: CodeErreur = "DOWNLOAD_LINK_EXPIRED"
    public static let confirmationExigee: CodeErreur = "STEP_UP_REQUIRED"
    public static let identiteNonConfirmee: CodeErreur = "STEP_UP_FAILED"
    public static let motDePasseActuelRefuse: CodeErreur = "CURRENT_PASSWORD_INVALID"
    public static let notificationDAilleurs: CodeErreur = "NOTIFICATION_OTHER_SCHOOL"
    public static let fichierNonArrive: CodeErreur = "UPLOAD_MISSING"
    /// Posé par l'application, jamais par le serveur : la correction d'un appel validé attend son motif.
    static let motifManquant: CodeErreur = "REASON_MISSING"
}

/// Refus explicite du serveur : `{ code, message, details, request_id, data? }` (architecture § 9.2).
public struct RefusApi: Error, Equatable, Sendable {
    public let statut: Int
    public let code: CodeErreur
    public let details: [String]
    /// Référence à communiquer au support (`request_id`).
    public let reference: String?
    /// Délai conseillé par l'en-tête `Retry-After`, en secondes.
    public let reessayerApres: Int?
    /// Champ `data` de certains refus : l'école d'où vient une notification, par exemple.
    public let donnees: [String: ValeurJson]

    public init(
        statut: Int, code: CodeErreur, details: [String] = [], reference: String? = nil, reessayerApres: Int? = nil,
        donnees: [String: ValeurJson] = [:]
    ) {
        self.statut = statut
        self.code = code
        self.details = details
        self.reference = reference
        self.reessayerApres = reessayerApres
        self.donnees = donnees
    }
}

public enum ErreurApi: Error, Equatable, Sendable {
    case horsLigne
    case delaiDepasse
    case annulee
    /// La session n'est plus reconnue par le serveur, même après rafraîchissement.
    case sessionExpiree
    case refus(RefusApi)
    /// Réponse qui ne respecte pas le contrat attendu.
    case illisible(statut: Int, reference: String?)
    case reseau

    public var refus: RefusApi? {
        if case .refus(let refus) = self { return refus }
        return nil
    }

    public var code: CodeErreur? { refus?.code }

    /// Statut HTTP, quand le serveur a répondu.
    public var statut: Int? {
        switch self {
        case .refus(let refus): return refus.statut
        case .illisible(let statut, _): return statut
        default: return nil
        }
    }

    /// Vrai si une nouvelle tentative identique a une chance d'aboutir plus tard.
    public var estPassagere: Bool {
        switch self {
        case .horsLigne, .delaiDepasse, .annulee, .reseau: return true
        case .sessionExpiree: return false
        case .illisible(let statut, _): return statut >= 500
        case .refus(let refus): return refus.statut >= 500 || refus.statut == 429 || refus.statut == 408
        }
    }

    /// Vrai si l'appareil n'a pas pu joindre le serveur : les données en cache restent utiles.
    public var estReseau: Bool {
        switch self {
        case .horsLigne, .delaiDepasse, .reseau: return true
        default: return false
        }
    }

    /// Ramène n'importe quelle erreur technique à une erreur présentable.
    public static func depuis(_ erreur: Error) -> ErreurApi {
        if let api = erreur as? ErreurApi { return api }
        if erreur is CancellationError { return .annulee }
        if let url = erreur as? URLError {
            switch url.code {
            case .notConnectedToInternet, .networkConnectionLost, .cannotFindHost, .cannotConnectToHost,
                 .dnsLookupFailed, .dataNotAllowed, .internationalRoamingOff, .callIsActive:
                return .horsLigne
            case .timedOut:
                return .delaiDepasse
            case .cancelled:
                return .annulee
            default:
                return .reseau
            }
        }
        return .reseau
    }
}
