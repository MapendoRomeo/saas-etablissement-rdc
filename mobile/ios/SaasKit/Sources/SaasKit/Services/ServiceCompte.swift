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

    /// Fiches de paie de la personne connectée, sans permission particulière.
    public func fichesDePaie() -> Ressource<[FicheDePaie]> {
        lecteur.enLigne(RequeteApi(.get, "/api/v1/payroll/me/payslips"), Liste<FicheDePaie>.self).map(\.items)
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

    private struct ChangementMotDePasse: Encodable { let currentPassword: String; let newPassword: String }
    private struct MotDePasseChange: Decodable { let sessionsRevoked: Int }

    /// Ferme les sessions des autres appareils et rend leur nombre ; celle-ci continue.
    /// - Parameter confirmation: preuve rendue par `confirmerIdentite`, exigée d'un compte à second facteur.
    public func changerMotDePasse(actuel: String, nouveau: String, confirmation: String? = nil) async throws -> Int {
        var requete = try RequeteApi.json(
            .post, "/api/v1/auth/change-password", ChangementMotDePasse(currentPassword: actuel, newPassword: nouveau)
        )
        requete.confirmation = confirmation
        return try await client.envoyer(requete, reponse: MotDePasseChange.self).sessionsRevoked
    }

    private struct DemandeDeConfirmation: Encodable { let code: String?; let recoveryCode: String?; let action: String }
    private struct IdentiteConfirmee: Decodable { let stepUpToken: String }

    /// Confirme l'identité par le second facteur ; la preuve rendue vaut quelques minutes.
    public func confirmerIdentite(_ preuve: PreuveMfa, action: String) async throws -> String {
        let demande: DemandeDeConfirmation
        switch preuve {
        case .codeTemporaire(let code): demande = DemandeDeConfirmation(code: code, recoveryCode: nil, action: action)
        case .codeDeSecours(let code): demande = DemandeDeConfirmation(code: nil, recoveryCode: code, action: action)
        }
        return try await client.envoyer(
            RequeteApi.json(.post, "/api/v1/auth/step-up", demande), reponse: IdentiteConfirmee.self
        ).stepUpToken
    }
}

/// Règles d'un mot de passe, les mêmes que sur le site ; le serveur reste seul juge.
public enum PolitiqueMotDePasse {
    public static let regle = "Au moins 12 caractères, avec au moins une lettre et un chiffre."

    /// Première règle non suivie ; `nil` si le mot de passe convient.
    public static func defaut(_ motDePasse: String) -> String? {
        // Même compte que le serveur : une lettre accentuée composée y vaut deux caractères.
        let nombre = motDePasse.unicodeScalars.count
        if nombre < 12 { return "Il doit contenir au moins 12 caractères." }
        if nombre > 128 { return "Il ne doit pas dépasser 128 caractères." }
        if !motDePasse.contains(where: \.isLetter) { return "Il doit contenir au moins une lettre." }
        if !motDePasse.contains(where: { $0.isASCII && $0.isNumber }) { return "Il doit contenir au moins un chiffre." }
        return nil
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

    /// Celle que désigne un message du téléphone. Le serveur vérifie la session, l'école et le destinataire.
    public func notification(_ id: UUID) async throws -> NotificationRecue {
        try await client.envoyer(RequeteApi(.get, "/api/v1/notifications/\(id.texteApi)"), reponse: NotificationRecue.self)
    }

    /// - Parameter depuisPush: ouverte depuis un message du téléphone ; l'école compte ces ouvertures.
    public func marquerLue(_ id: UUID, depuisPush: Bool = false) async throws {
        try await client.envoyer(RequeteApi(
            .post, "/api/v1/notifications/\(id.texteApi)/read",
            parametres: parametresDefinis(["source": depuisPush ? "push" : nil])
        ))
    }

    public func toutMarquerLu() async throws {
        try await client.envoyer(RequeteApi(.post, "/api/v1/notifications/read-all"))
    }

    private static let cheminPreferences = "/api/v1/notifications/preferences"

    public func preferences() -> Ressource<PreferencesNotifications> {
        lecteur.enLigne(RequeteApi(.get, Self.cheminPreferences), PreferencesNotifications.self)
    }

    private struct Reglages: Encodable { let items: [Reglage] }

    /// Un canal absent garde son réglage.
    private struct Reglage: Encodable {
        let notificationType: String
        let inApp: Bool?
        let email: Bool?
        let push: Bool?
    }

    /// Change un seul réglage et rend l'ensemble, tel que le serveur l'a retenu.
    public func regler(_ type: String, _ canal: CanalNotification, actif: Bool) async throws -> PreferencesNotifications {
        let reglage = Reglage(
            notificationType: type,
            inApp: canal == .application ? actif : nil,
            email: canal == .courriel ? actif : nil,
            push: canal == .telephone ? actif : nil
        )
        return try await client.envoyer(
            RequeteApi.json(.put, Self.cheminPreferences, Reglages(items: [reglage])), reponse: PreferencesNotifications.self
        )
    }
}

/// Inscription de l'appareil aux notifications d'Apple (US-22-07), pour la session ouverte : le serveur
/// le retire de lui-même quand elle se ferme, par une déconnexion ou un changement d'école.
public protocol EnregistrementPush: Sendable {
    /// Le même jeton ne crée pas de second appareil ; un jeton renouvelé remplace l'ancien.
    /// - Returns: l'identifiant à présenter pour retirer l'appareil.
    func enregistrer(jetonAppareil: Data) async throws -> UUID
    func retirer(_ appareil: UUID) async throws
}

public struct EnregistrementApi: EnregistrementPush {
    private let client: ClientAuthentifie
    private let modele: String
    private let environnement: EnvironnementPush

    /// - Parameter modele: « iPhone » ou « iPad », jamais le nom que la personne lui a donné.
    public init(client: ClientAuthentifie, modele: String, environnement: EnvironnementPush) {
        self.client = client
        self.modele = modele
        self.environnement = environnement
    }

    private static let chemin = "/api/v1/notifications/devices"

    private struct Appareil: Encodable {
        let platform = "ios"
        let token: String
        let deviceName: String
        let environment: EnvironnementPush
    }

    private struct Inscription: Decodable { let id: UUID }

    public func enregistrer(jetonAppareil: Data) async throws -> UUID {
        let appareil = Appareil(
            token: jetonAppareil.map { String(format: "%02x", $0) }.joined(), deviceName: modele, environment: environnement
        )
        return try await client.envoyer(RequeteApi.json(.post, Self.chemin, appareil), reponse: Inscription.self).id
    }

    public func retirer(_ appareil: UUID) async throws {
        try await client.envoyer(RequeteApi(.delete, "\(Self.chemin)/\(appareil.texteApi)"))
    }
}
