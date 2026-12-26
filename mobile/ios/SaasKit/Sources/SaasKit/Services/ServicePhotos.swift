import Foundation

/// Photos des élèves (FR-STD-001), facultatives. Gardées avec les lectures de l'appareil pour s'afficher sans réseau :
/// une déconnexion, un changement d'école ou un accès retiré les effacent avec elles.
public struct ServicePhotos: Sendable {
    private let client: ClientAuthentifie
    private let lecteur: LecteurApi
    private let cache: CacheLecture

    public init(client: ClientAuthentifie, lecteur: LecteurApi, cache: CacheLecture) {
        self.client = client
        self.lecteur = lecteur
        self.cache = cache
    }

    private struct Version: Decodable, Sendable {
        let studentId: UUID
        let photoVersion: String
    }

    /// Version de la photo de chaque élève d'une classe ; un élève absent n'en a pas.
    public func versions(classe: UUID) -> Ressource<[UUID: String]> {
        lecteur.ressource(
            RequeteApi(.get, "/api/v1/students/photos", parametres: parametresDefinis(["class_id": classe.texteApi])),
            Liste<Version>.self
        ).map { liste in Dictionary(liste.items.map { ($0.studentId, $0.photoVersion) }, uniquingKeysWith: { _, derniere in derniere }) }
    }

    private static func chemin(_ eleve: UUID) -> String { "/api/v1/students/\(eleve.texteApi)/photo" }

    /// Image JPEG de cette version, lue sur l'appareil si elle y est. `nil` : il n'y en a pas, ou elle n'a pas pu être lue ;
    /// les initiales la remplacent, sans rien annoncer.
    public func image(de eleve: UUID, version: String) async -> Data? {
        let cle = Self.chemin(eleve)
        // L'empreinte de la réponse commence par la version : une photo remplacée ne se montre plus.
        if let copie = await cache.lire(cle: cle), copie.empreinte?.contains(version) == true { return copie.donnees }
        do {
            let recue = try await client.executer(RequeteApi(.get, cle))
            guard recue.statut == 200, !recue.donnees.isEmpty else {
                await cache.oublier(cle: cle)
                return nil
            }
            try? await cache.enregistrer(recue.donnees, cle: cle, le: Date(), empreinte: recue.empreinte)
            return recue.donnees
        } catch {
            // Droit perdu ou élève parti : sa photo ne reste pas sur l'appareil.
            if let statut = ErreurApi.depuis(error).refus?.statut, statut == 403 || statut == 404 { await cache.oublier(cle: cle) }
            return nil
        }
    }

    /// L'école a retiré la photo : elle quitte aussi l'appareil.
    public func oublier(_ eleve: UUID) async { await cache.oublier(cle: Self.chemin(eleve)) }
}
