import SaasKit
import SwiftUI
import UIKit

/// Photos que cette session a lues. Les images restent en mémoire le temps de la session, et sur l'appareil avec les
/// autres lectures : la déconnexion efface les deux.
@MainActor
final class PhotosDesEleves: ObservableObject {
    /// Version de la photo de chaque élève qui en a une.
    @Published private(set) var versions: [UUID: String] = [:]

    private let service: ServicePhotos
    private let images = NSCache<NSString, UIImage>()

    init(service: ServicePhotos) { self.service = service }

    /// Élèves d'une classe qui ont une photo. Un échec ne s'annonce pas : les initiales suffisent.
    func charger(classe: UUID) async {
        let ressource = service.versions(classe: classe)
        let connues = await ressource.enCache()?.valeur ?? [:]
        versions.merge(connues) { actuelle, _ in actuelle }
        do {
            let lues = try await ressource.charger().valeur
            await retirer(connues.keys.filter { lues[$0] == nil })
            versions.merge(lues) { _, derniere in derniere }
        } catch {
            // Classe retirée à ce compte : ses photos quittent l'appareil avec sa liste.
            if let statut = ErreurApi.depuis(error).refus?.statut, statut == 403 || statut == 404 { await retirer(Array(connues.keys)) }
        }
    }

    /// Ce que la recherche vient de dire de ces élèves.
    func retenir(_ trouves: [EleveTrouve]) async {
        for eleve in trouves { if let version = eleve.photoVersion { versions[eleve.id] = version } }
        await retirer(trouves.filter { $0.photoVersion == nil }.map(\.id))
    }

    private func retirer(_ eleves: [UUID]) async {
        for eleve in eleves {
            versions[eleve] = nil
            await service.oublier(eleve)
        }
    }

    private static func cle(_ eleve: UUID, _ version: String) -> NSString { "\(eleve)/\(version)" as NSString }

    /// Image déjà lue : une ligne qui revient à l'écran ne repasse pas par les initiales.
    func dejaLue(_ eleve: UUID) -> UIImage? {
        versions[eleve].flatMap { images.object(forKey: Self.cle(eleve, $0)) }
    }

    func image(_ eleve: UUID) async -> UIImage? {
        guard let version = versions[eleve] else { return nil }
        if let image = dejaLue(eleve) { return image }
        guard let image = await service.image(de: eleve, version: version).flatMap(UIImage.init(data:)) else { return nil }
        images.setObject(image, forKey: Self.cle(eleve, version))
        return image
    }
}

/// Photo d'un élève, ou ses initiales (FR-STD-001). Son nom est toujours écrit à côté : VoiceOver l'ignore.
struct VignetteEleve: View {
    let eleve: UUID
    let nom: String
    @ObservedObject var photos: PhotosDesEleves
    var taille = Initiales.Taille.ligne
    @State private var lue: UIImage?

    var body: some View {
        Group {
            if photos.versions[eleve] != nil, let image = photos.dejaLue(eleve) ?? lue {
                Initiales(nom: nom, taille: taille).overlay {
                    Image(uiImage: image).resizable().scaledToFill().clipShape(Circle())
                }
            } else {
                Initiales(nom: nom, taille: taille)
            }
        }
        .accessibilityHidden(true)
        .task(id: photos.versions[eleve]) { lue = await photos.image(eleve) }
    }
}
