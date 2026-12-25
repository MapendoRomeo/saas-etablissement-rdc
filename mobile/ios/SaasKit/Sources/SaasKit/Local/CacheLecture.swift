import Foundation

/// Donnée affichée avec son origine : l'écran doit toujours pouvoir dire de quand elle date.
public struct Lecture<Valeur: Sendable>: Sendable {
    public let valeur: Valeur
    public let misAJourLe: Date
    public let provientDuCache: Bool

    public init(valeur: Valeur, misAJourLe: Date, provientDuCache: Bool) {
        self.valeur = valeur
        self.misAJourLe = misAJourLe
        self.provientDuCache = provientDuCache
    }

    public func map<Autre: Sendable>(_ transformer: (Valeur) throws -> Autre) rethrows -> Lecture<Autre> {
        Lecture<Autre>(valeur: try transformer(valeur), misAJourLe: misAJourLe, provientDuCache: provientDuCache)
    }
}

extension Lecture: Equatable where Valeur: Equatable {}

/// Dernières réponses reçues, relues quand le réseau manque.
public actor CacheLecture {
    private struct Entree: Codable {
        let cle: String
        let misAJourLe: Date
        let donnees: Data
        let empreinte: String?
    }

    public struct Copie: Sendable {
        public let donnees: Data
        public let misAJourLe: Date
        public let empreinte: String?
    }

    private let stockage: StockageFichiers

    public init(stockage: StockageFichiers) {
        self.stockage = stockage
    }

    public func enregistrer(_ donnees: Data, cle: String, le date: Date, empreinte: String? = nil) throws {
        let entree = Entree(cle: cle, misAJourLe: date, donnees: donnees, empreinte: empreinte)
        try stockage.ecrire(try CodageJson.encoder(entree), nom: Self.nomFichier(cle))
    }

    public func lire(cle: String) -> Copie? {
        guard let brut = try? stockage.lire(Self.nomFichier(cle)),
              let entree = try? CodageJson.decoder(Entree.self, depuis: brut), entree.cle == cle
        else { return nil }
        return Copie(donnees: entree.donnees, misAJourLe: entree.misAJourLe, empreinte: entree.empreinte)
    }

    public func oublier(cle: String) {
        try? stockage.supprimer(Self.nomFichier(cle))
    }

    public func vider() throws {
        try stockage.toutSupprimer()
    }

    /// Nom court et sûr : empreinte FNV-1a de la clé. Une collision est sans danger, la clé
    /// complète étant vérifiée à la lecture.
    static func nomFichier(_ cle: String) -> String {
        var empreinte: UInt64 = 0xcbf2_9ce4_8422_2325
        for octet in cle.utf8 {
            empreinte ^= UInt64(octet)
            empreinte = empreinte &* 0x0000_0100_0000_01b3
        }
        let hexadecimal = String(empreinte, radix: 16)
        return String(repeating: "0", count: 16 - hexadecimal.count) + hexadecimal + ".json"
    }
}

/// Lecture d'une donnée de l'API : la dernière version connue tout de suite, puis la version
/// à jour, avec repli sur le cache si le serveur est injoignable.
public struct Ressource<Valeur: Sendable>: Sendable {
    public let enCache: @Sendable () async -> Lecture<Valeur>?
    public let charger: @Sendable () async throws -> Lecture<Valeur>

    public init(
        enCache: @escaping @Sendable () async -> Lecture<Valeur>?,
        charger: @escaping @Sendable () async throws -> Lecture<Valeur>
    ) {
        self.enCache = enCache
        self.charger = charger
    }

    public func map<Autre: Sendable>(_ transformer: @escaping @Sendable (Valeur) -> Autre) -> Ressource<Autre> {
        Ressource<Autre>(
            enCache: { await enCache()?.map(transformer) },
            charger: { try await charger().map(transformer) }
        )
    }
}

public struct LecteurApi: Sendable {
    private let client: ClientAuthentifie
    private let cache: CacheLecture
    private let horloge: @Sendable () -> Date

    public init(client: ClientAuthentifie, cache: CacheLecture, horloge: @escaping @Sendable () -> Date = { Date() }) {
        self.client = client
        self.cache = cache
        self.horloge = horloge
    }

    public func ressource<T: Decodable & Sendable>(_ requete: RequeteApi, _ type: T.Type) -> Ressource<T> {
        Ressource(
            enCache: { await self.enCache(requete, type) },
            charger: { try await self.charger(requete, type) }
        )
    }

    /// Lecture sans copie locale, pour ce qui ne doit pas rester sur l'appareil : un salaire, le
    /// motif d'une absence. Hors ligne, il n'y a donc rien à montrer.
    public func enLigne<T: Decodable & Sendable>(_ requete: RequeteApi, _ type: T.Type) -> Ressource<T> {
        Ressource(
            enCache: { nil },
            charger: {
                let valeur = try await self.client.envoyer(requete, reponse: type)
                return Lecture(valeur: valeur, misAJourLe: self.horloge(), provientDuCache: false)
            }
        )
    }

    private func enCache<T: Decodable & Sendable>(_ requete: RequeteApi, _ type: T.Type) async -> Lecture<T>? {
        guard let entree = await cache.lire(cle: Self.cle(requete)),
              let valeur = try? CodageJson.decoder(type, depuis: entree.donnees)
        else { return nil }
        return Lecture(valeur: valeur, misAJourLe: entree.misAJourLe, provientDuCache: true)
    }

    private func charger<T: Decodable & Sendable>(_ requete: RequeteApi, _ type: T.Type) async throws -> Lecture<T> {
        let cle = Self.cle(requete)
        do {
            let copie = await cache.lire(cle: cle)
            var demande = requete
            demande.empreinteConnue = copie?.empreinte
            var brute = try await client.executer(demande)
            var donnees = brute.donnees
            if brute.statut == 304 {
                if let copie, (try? CodageJson.decoder(type, depuis: copie.donnees)) != nil {
                    donnees = copie.donnees
                } else {
                    // Copie devenue illisible (nouvelle version de l'application) : tout relire.
                    brute = try await client.executer(requete)
                    donnees = brute.donnees
                }
            }
            let valeur: T
            do {
                valeur = try CodageJson.decoder(type, depuis: donnees)
            } catch {
                throw ErreurApi.illisible(statut: brute.statut, reference: brute.reference)
            }
            let maintenant = horloge()
            try? await cache.enregistrer(donnees, cle: cle, le: maintenant, empreinte: brute.empreinte)
            return Lecture(valeur: valeur, misAJourLe: maintenant, provientDuCache: false)
        } catch {
            let erreur = ErreurApi.depuis(error)
            if let statut = erreur.refus?.statut, statut == 403 || statut == 404 {
                // Droit retiré ou donnée dépubliée : la copie locale ne doit plus être montrée.
                await cache.oublier(cle: cle)
                throw erreur
            }
            guard erreur.estReseau, let ancienne = await enCache(requete, type) else { throw erreur }
            return ancienne
        }
    }

    static func cle(_ requete: RequeteApi) -> String {
        let parametres = requete.parametres
            .map { $0.name + "=" + ($0.value ?? "") }
            .sorted()
            .joined(separator: "&")
        return requete.chemin + "?" + parametres
    }
}
