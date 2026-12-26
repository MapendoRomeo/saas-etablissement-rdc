import Foundation

/// Conservation de la session entre deux lancements (Keychain sur iOS).
public protocol CoffreSession: Sendable {
    /// `nil` si aucune session n'est enregistrée ; lève une erreur si le coffre est
    /// momentanément illisible (appareil verrouillé), ce qui n'est pas une déconnexion.
    func lire() throws -> SessionOuverte?
    func enregistrer(_ session: SessionOuverte) throws
    func effacer() throws
}

/// Laisse à une opération courte le temps de finir quand l'application passe en arrière-plan.
public protocol ProtecteurActivite: Sendable {
    func proteger<T: Sendable>(_ operation: @Sendable () async throws -> T) async rethrows -> T
}

public struct SansProtection: ProtecteurActivite {
    public init() {}
    public func proteger<T: Sendable>(_ operation: @Sendable () async throws -> T) async rethrows -> T {
        try await operation()
    }
}

/// Jeton d'accès accompagné du propriétaire pour lequel il a été émis.
public struct JetonAcces: Equatable, Sendable {
    public let valeur: String
    public let proprietaire: Proprietaire

    public init(valeur: String, proprietaire: Proprietaire) {
        self.valeur = valeur
        self.proprietaire = proprietaire
    }
}

public enum MotifFermeture: Equatable, Sendable {
    case deconnexion
    /// Session expirée, révoquée à distance, compte désactivé ou établissement suspendu :
    /// le serveur répond volontairement de la même façon.
    case refuseeParLeServeur
}

/// Seul détenteur des jetons. Le jeton de rafraîchissement est à usage unique et sa
/// réutilisation ferme la session côté serveur : tous les appels concurrents partagent
/// donc un même renouvellement.
public actor GestionnaireSession: FournisseurJeton {
    private let client: ClientApi
    private let coffre: CoffreSession
    private let protecteur: ProtecteurActivite
    private let horloge: @Sendable () -> Date
    private let surFermeture: @Sendable (MotifFermeture) async -> Void
    private var session: SessionOuverte?
    private var renouvellement: Task<SessionOuverte, Error>?

    /// Renouvelle un peu avant l'échéance pour éviter un aller-retour refusé.
    static let marge: TimeInterval = 60

    public init(
        client: ClientApi,
        coffre: CoffreSession,
        protecteur: ProtecteurActivite = SansProtection(),
        horloge: @escaping @Sendable () -> Date = { Date() },
        surFermeture: @escaping @Sendable (MotifFermeture) async -> Void = { _ in }
    ) {
        self.client = client
        self.coffre = coffre
        self.protecteur = protecteur
        self.horloge = horloge
        self.surFermeture = surFermeture
    }

    public var sessionCourante: SessionOuverte? { session }

    /// Reprend la session enregistrée, sans appel réseau (l'application s'ouvre hors ligne).
    public func restaurer() throws -> SessionOuverte? {
        guard session == nil else { return session }
        guard let enregistree = try coffre.lire() else { return nil }
        guard enregistree.rafraichissementExpireLe > horloge() else {
            try? coffre.effacer()
            return nil
        }
        session = enregistree
        return enregistree
    }

    public func ouvrir(_ nouvelle: SessionOuverte) throws {
        session = nouvelle
        try coffre.enregistrer(nouvelle)
    }

    public func jetonAcces() async throws -> JetonAcces {
        guard let session else { throw ErreurApi.sessionExpiree }
        if session.accesExpireLe.timeIntervalSince(horloge()) > Self.marge {
            return JetonAcces(valeur: session.jetonAcces, proprietaire: session.proprietaire)
        }
        return try await renouvelerUneFois()
    }

    public func renouveler(apresRefusDe jetonRefuse: JetonAcces) async throws -> JetonAcces {
        guard let session else { throw ErreurApi.sessionExpiree }
        // L'établissement a changé pendant l'appel : rejouer la demande avec le nouveau
        // jeton mélangerait les données de deux établissements.
        guard session.proprietaire == jetonRefuse.proprietaire else { throw ErreurApi.annulee }
        if session.jetonAcces != jetonRefuse.valeur {
            return JetonAcces(valeur: session.jetonAcces, proprietaire: session.proprietaire)
        }
        return try await renouvelerUneFois()
    }

    private func renouvelerUneFois() async throws -> JetonAcces {
        let tache: Task<SessionOuverte, Error>
        if let enCours = renouvellement {
            tache = enCours
        } else {
            guard let session else { throw ErreurApi.sessionExpiree }
            // Tâche détachée de l'appelant : une vue refermée ne doit pas interrompre la
            // rotation, sinon le nouveau jeton serait perdu.
            tache = Task { try await self.echanger(session) }
            renouvellement = tache
        }
        let nouvelle = try await tache.value
        return JetonAcces(valeur: nouvelle.jetonAcces, proprietaire: nouvelle.proprietaire)
    }

    private struct DemandeRafraichissement: Encodable { let refreshToken: String }

    private func echanger(_ ancienne: SessionOuverte) async throws -> SessionOuverte {
        defer { renouvellement = nil }
        let requete = try RequeteApi.json(
            .post, "/api/v1/auth/refresh", DemandeRafraichissement(refreshToken: ancienne.jetonRafraichissement)
        )
        let client = client
        do {
            let reponse = try await protecteur.proteger {
                try await client.envoyer(requete, reponse: ReponseConnexion.self)
            }
            let nouvelle = try reponse.session(recueLe: horloge())
            guard session?.jetonRafraichissement == ancienne.jetonRafraichissement else {
                // Déconnexion ou changement d'établissement survenu entre-temps.
                throw ErreurApi.annulee
            }
            session = nouvelle
            try? coffre.enregistrer(nouvelle)
            return nouvelle
        } catch let erreur as ErreurApi where erreur.refus?.statut == 401 {
            if session?.jetonRafraichissement == ancienne.jetonRafraichissement {
                await fermer(.refuseeParLeServeur)
            }
            throw ErreurApi.sessionExpiree
        }
    }

    private struct ChangementEtablissement: Encodable { let tenantId: String }

    /// Bascule vers un autre établissement : le serveur révoque la session courante avant
    /// d'en ouvrir une nouvelle (iam-auth § 4.7).
    public func basculer(vers etablissement: Etablissement) async throws -> SessionOuverte {
        let jeton = try await jetonAcces()
        let requete = try RequeteApi.json(
            .post, "/api/v1/auth/switch-tenant", ChangementEtablissement(tenantId: etablissement.tenantId.texteApi)
        )
        let client = client
        do {
            let reponse = try await protecteur.proteger {
                try client.lire(try await client.executer(requete, jeton: jeton.valeur), ReponseConnexion.self)
            }
            let nouvelle = try reponse.session(recueLe: horloge())
            try ouvrir(nouvelle)
            return nouvelle
        } catch let erreur as ErreurApi where ClientAuthentifie.estRefusDeSession(erreur) {
            await fermer(.refuseeParLeServeur)
            throw ErreurApi.sessionExpiree
        }
    }

    /// Ferme la session sur l'appareil immédiatement, puis tente de la révoquer sur le
    /// serveur. Renvoie `false` si le serveur n'a pas pu être prévenu (hors ligne).
    @discardableResult
    public func deconnecter() async -> Bool {
        if let enCours = renouvellement { _ = try? await enCours.value }
        guard let session else { return true }
        await fermer(.deconnexion)

        let client = client
        let maintenant = horloge()
        return await protecteur.proteger {
            var jeton = session.jetonAcces
            if session.accesExpireLe <= maintenant.addingTimeInterval(5) {
                // Le serveur ignore une déconnexion présentée avec un jeton échu : il faut
                // le renouveler pour que la révocation soit effective.
                guard let requete = try? RequeteApi.json(
                    .post, "/api/v1/auth/refresh",
                    DemandeRafraichissement(refreshToken: session.jetonRafraichissement)
                ) else { return false }
                do {
                    let reponse = try await client.envoyer(requete, reponse: ReponseConnexion.self)
                    jeton = try reponse.session(recueLe: maintenant).jetonAcces
                } catch {
                    // Session déjà refusée par le serveur : il n'y a plus rien à révoquer.
                    return ErreurApi.depuis(error).refus?.statut == 401
                }
            }
            do {
                _ = try await client.executer(RequeteApi(.post, "/api/v1/auth/logout"), jeton: jeton)
                return true
            } catch {
                return false
            }
        }
    }

    private func fermer(_ motif: MotifFermeture) async {
        session = nil
        try? coffre.effacer()
        await surFermeture(motif)
    }
}
