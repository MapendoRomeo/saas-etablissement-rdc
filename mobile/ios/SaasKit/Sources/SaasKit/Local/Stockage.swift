import Foundation

/// Petit magasin de fichiers nommés, isolé dans un dossier.
public protocol StockageFichiers: Sendable {
    func lire(_ nom: String) throws -> Data?
    func ecrire(_ donnees: Data, nom: String) throws
    func supprimer(_ nom: String) throws
    func toutSupprimer() throws
}

/// Écritures atomiques : une coupure pendant l'enregistrement laisse l'ancienne version intacte.
/// Sur iOS, l'application fournit les options de protection des fichiers.
public struct StockageDossier: StockageFichiers {
    public let dossier: URL
    private let options: Data.WritingOptions
    private let preparer: @Sendable (URL) throws -> Void

    /// - Parameter preparer: réglages propres à la plateforme, appliqués au dossier créé
    ///   (exclusion des sauvegardes, protection).
    public init(
        dossier: URL,
        options: Data.WritingOptions = [.atomic],
        preparer: @escaping @Sendable (URL) throws -> Void = { _ in }
    ) {
        self.dossier = dossier
        self.options = options.union(.atomic)
        self.preparer = preparer
    }

    public func lire(_ nom: String) throws -> Data? {
        let url = dossier.appendingPathComponent(nom)
        guard FileManager.default.fileExists(atPath: url.path) else { return nil }
        return try Data(contentsOf: url)
    }

    public func ecrire(_ donnees: Data, nom: String) throws {
        if !FileManager.default.fileExists(atPath: dossier.path) {
            try FileManager.default.createDirectory(at: dossier, withIntermediateDirectories: true)
            try preparer(dossier)
        }
        try donnees.write(to: dossier.appendingPathComponent(nom), options: options)
    }

    public func supprimer(_ nom: String) throws {
        let url = dossier.appendingPathComponent(nom)
        guard FileManager.default.fileExists(atPath: url.path) else { return }
        try FileManager.default.removeItem(at: url)
    }

    public func toutSupprimer() throws {
        guard FileManager.default.fileExists(atPath: dossier.path) else { return }
        try FileManager.default.removeItem(at: dossier)
    }
}

/// Dossiers locaux rattachés à un seul propriétaire à la fois (architecture § 10.2) :
/// l'ouverture par un autre compte ou dans un autre établissement efface tout.
public struct EspaceLocal: Sendable {
    public let racine: URL
    private let options: Data.WritingOptions
    private let preparer: @Sendable (URL) throws -> Void

    private static let fichierProprietaire = "proprietaire.json"

    public init(
        racine: URL,
        options: Data.WritingOptions = [.atomic],
        preparer: @escaping @Sendable (URL) throws -> Void = { _ in }
    ) {
        self.racine = racine
        self.options = options
        self.preparer = preparer
    }

    private var magasinRacine: StockageDossier {
        StockageDossier(dossier: racine, options: options, preparer: preparer)
    }

    public var proprietaire: Proprietaire? {
        guard let donnees = try? magasinRacine.lire(Self.fichierProprietaire) else { return nil }
        return try? CodageJson.decoder(Proprietaire.self, depuis: donnees)
    }

    /// Prépare l'espace pour ce propriétaire ; renvoie `true` si les données d'un autre ont été effacées.
    @discardableResult
    public func ouvrir(pour nouveau: Proprietaire) throws -> Bool {
        guard proprietaire != nouveau else { return false }
        let existait = FileManager.default.fileExists(atPath: racine.path)
        try magasinRacine.toutSupprimer()
        try magasinRacine.ecrire(try CodageJson.encoder(nouveau), nom: Self.fichierProprietaire)
        return existait
    }

    /// Lectures mises en cache, effaçables sans toucher aux saisies en attente.
    public var cache: StockageDossier {
        StockageDossier(dossier: racine.appendingPathComponent("lectures", isDirectory: true), options: options, preparer: preparer)
    }

    /// Saisies hors ligne en attente d'envoi.
    public var saisies: StockageDossier {
        StockageDossier(dossier: racine.appendingPathComponent("saisies", isDirectory: true), options: options, preparer: preparer)
    }

    public func toutEffacer() throws {
        try magasinRacine.toutSupprimer()
    }
}
