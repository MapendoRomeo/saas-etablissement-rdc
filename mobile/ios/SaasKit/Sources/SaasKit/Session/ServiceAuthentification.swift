import Foundation

/// Preuve du second facteur : exactement un des deux moyens (iam-auth § 4.20).
public enum PreuveMfa: Equatable, Sendable {
    case codeTemporaire(String)
    case codeDeSecours(String)

    /// Six chiffres, espaces tolérées (certaines applications affichent « 123 456 »).
    public static func codeTemporaireNormalise(_ saisie: String) -> String? {
        let chiffres = saisie.filter { !$0.isWhitespace }
        guard chiffres.count == 6, chiffres.allSatisfy({ $0.isASCII && $0.isNumber }) else { return nil }
        return chiffres
    }
}

public struct EnrolementMfa: Decodable, Equatable, Sendable {
    public let manualKey: String
    public let otpauthUri: String
    public let issuer: String
    public let accountName: String

    /// Clé présentée par groupes de quatre caractères, plus facile à recopier.
    public var cleLisible: String {
        stride(from: 0, to: manualKey.count, by: 4).map { debut in
            String(manualKey.dropFirst(debut).prefix(4))
        }.joined(separator: " ")
    }
}

public struct EnrolementConfirme: Equatable, Sendable {
    /// Affichés une seule fois : aucun appel ne permet de les relire.
    public let codesDeSecours: [String]
    public let suite: EtapeConnexion
}

/// Routes publiques de connexion (docs/runbooks/iam-auth.md § 4).
public struct ServiceAuthentification: Sendable {
    private let client: ClientApi
    private let horloge: @Sendable () -> Date

    public init(client: ClientApi, horloge: @escaping @Sendable () -> Date = { Date() }) {
        self.client = client
        self.horloge = horloge
    }

    private struct Identifiants: Encodable { let email: String; let password: String }
    private struct Selection: Encodable { let selectionTicket: String; let tenantId: String }
    private struct VerificationMfa: Encodable { let mfaTicket: String; let code: String?; let recoveryCode: String? }
    private struct Enrolement: Encodable { let enrollmentTicket: String; let code: String? }
    private struct AdresseSeule: Encodable { let email: String }

    public func connecter(email: String, motDePasse: String) async throws -> EtapeConnexion {
        let corps = Identifiants(email: Self.normaliser(email), password: motDePasse)
        let requete = try RequeteApi.json(.post, "/api/v1/auth/login", corps)
        return try await client.envoyer(requete, reponse: ReponseConnexion.self).etape(recueLe: horloge())
    }

    public func choisir(_ etablissement: Etablissement, ticket: String) async throws -> SessionOuverte {
        let corps = Selection(selectionTicket: ticket, tenantId: etablissement.tenantId.texteApi)
        let requete = try RequeteApi.json(.post, "/api/v1/auth/select-tenant", corps)
        return try await client.envoyer(requete, reponse: ReponseConnexion.self).session(recueLe: horloge())
    }

    public func verifier(_ preuve: PreuveMfa, defi: DefiMfa) async throws -> EtapeConnexion {
        let corps: VerificationMfa
        switch preuve {
        case .codeTemporaire(let code):
            corps = VerificationMfa(mfaTicket: defi.ticket, code: code, recoveryCode: nil)
        case .codeDeSecours(let code):
            let normalise = code.trimmingCharacters(in: .whitespacesAndNewlines)
            corps = VerificationMfa(mfaTicket: defi.ticket, code: nil, recoveryCode: normalise)
        }
        let requete = try RequeteApi.json(.post, "/api/v1/auth/mfa/verify", corps)
        return try await client.envoyer(requete, reponse: ReponseConnexion.self).etape(recueLe: horloge())
    }

    public func commencerEnrolement(_ defi: DefiMfa) async throws -> EnrolementMfa {
        let corps = Enrolement(enrollmentTicket: defi.ticket, code: nil)
        return try await client.envoyer(
            RequeteApi.json(.post, "/api/v1/auth/mfa/enroll", corps), reponse: EnrolementMfa.self
        )
    }

    private struct ReponseConfirmation: Decodable { let recoveryCodes: [String] }

    public func confirmerEnrolement(_ defi: DefiMfa, code: String) async throws -> EnrolementConfirme {
        let corps = Enrolement(enrollmentTicket: defi.ticket, code: code)
        let brute = try await client.executer(
            RequeteApi.json(.post, "/api/v1/auth/mfa/confirm", corps), jeton: nil
        )
        let codes = try client.lire(brute, ReponseConfirmation.self).recoveryCodes
        let suite = try client.lire(brute, ReponseConnexion.self).etape(recueLe: horloge())
        return EnrolementConfirme(codesDeSecours: codes, suite: suite)
    }

    /// Réponse volontairement identique que le compte existe ou non.
    public func demanderReinitialisation(email: String) async throws {
        let corps = AdresseSeule(email: Self.normaliser(email))
        try await client.envoyer(RequeteApi.json(.post, "/api/v1/auth/request-password-reset", corps))
    }

    public static func normaliser(_ email: String) -> String {
        email.trimmingCharacters(in: .whitespacesAndNewlines).lowercased()
    }

    /// Contrôle de forme avant l'envoi ; le serveur reste seul juge.
    public static func estAdressePlausible(_ email: String) -> Bool {
        let parties = normaliser(email).split(separator: "@", omittingEmptySubsequences: false)
        guard parties.count == 2, !parties[0].isEmpty, !parties[1].contains(where: \.isWhitespace) else { return false }
        let domaine = parties[1].split(separator: ".", omittingEmptySubsequences: false)
        return domaine.count >= 2 && domaine.allSatisfy { !$0.isEmpty } && !parties[0].contains(where: \.isWhitespace)
    }
}
