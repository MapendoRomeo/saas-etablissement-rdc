import AVFoundation
import SaasKit
import SwiftUI
import UIKit

@MainActor
protocol AccesAppareilPhoto {
    var existe: Bool { get }
    /// Demande l'accord la première fois ; ensuite, rend la réponse déjà donnée.
    func autoriser() async -> Bool
}

struct AppareilPhotoDuTelephone: AccesAppareilPhoto {
    /// Construit comme valeur par défaut, hors du fil principal.
    nonisolated init() {}

    var existe: Bool { UIImagePickerController.isSourceTypeAvailable(.camera) }

    func autoriser() async -> Bool {
        switch AVCaptureDevice.authorizationStatus(for: .video) {
        case .authorized: return true
        case .notDetermined: return await AVCaptureDevice.requestAccess(for: .video)
        default: return false
        }
    }
}

/// Appareil photo du système. La photo n'est écrite nulle part, ni dans Photos, ni dans un fichier : elle passe
/// directement en mémoire.
struct PriseDeVue: UIViewControllerRepresentable {
    /// `nil` : la personne a renoncé.
    let prise: (UIImage?) -> Void

    func makeUIViewController(context: Context) -> UIImagePickerController {
        let controleur = UIImagePickerController()
        controleur.sourceType = .camera
        controleur.delegate = context.coordinator
        return controleur
    }

    func updateUIViewController(_ controleur: UIImagePickerController, context: Context) {}

    func makeCoordinator() -> Coordinateur { Coordinateur(prise) }

    final class Coordinateur: NSObject, UIImagePickerControllerDelegate, UINavigationControllerDelegate {
        private let prise: (UIImage?) -> Void

        init(_ prise: @escaping (UIImage?) -> Void) { self.prise = prise }

        func imagePickerController(
            _ controleur: UIImagePickerController, didFinishPickingMediaWithInfo infos: [UIImagePickerController.InfoKey: Any]
        ) {
            prise(infos[.originalImage] as? UIImage)
        }

        func imagePickerControllerDidCancel(_ controleur: UIImagePickerController) { prise(nil) }
    }
}

/// Un fichier choisi ou une photo, prêts à partir.
enum LecteurDeFichier {
    /// Une feuille A4 y reste lisible jusqu'aux lignes de 8 points, et la photo pèse environ cinq fois moins : autant de
    /// temps et de forfait gagnés sur un réseau lent.
    private static let coteMaximal: CGFloat = 2_400
    /// Une capture d'écran très longue garde sa largeur : ramenée à la hauteur d'une feuille, elle ne se lirait plus.
    private static let coteMinimal: CGFloat = 1_200
    private static let qualite: CGFloat = 0.7

    static func lire(_ url: URL, maximum: Int) throws -> FichierADeposer {
        let ouvert = url.startAccessingSecurityScopedResource()
        defer { if ouvert { url.stopAccessingSecurityScopedResource() } }
        // Une image lourde s'allège ensuite ; bien au-delà, la lire remplirait la mémoire du téléphone.
        if let poids = try url.resourceValues(forKeys: [.fileSizeKey]).fileSize, poids > 5 * maximum {
            throw FichierADeposer.Refus.tropLourd(poids, maximum: maximum)
        }
        return try preparer(try Data(contentsOf: url), nom: url.lastPathComponent, maximum: maximum)
    }

    /// - Parameter nom: nom d'origine, `nil` pour une image choisie dans Photos, qui n'en dit rien d'utile.
    static func preparer(_ donnees: Data, nom: String?, maximum: Int) throws -> FichierADeposer {
        guard let image = UIImage(data: donnees) else { return try FichierADeposer(donnees, nom: nom, maximum: maximum) }
        return try preparer(image, nom: nom, maximum: maximum)
    }

    static func echelle(_ largeur: CGFloat, _ hauteur: CGFloat) -> CGFloat {
        min(1, max(coteMaximal / max(largeur, hauteur), coteMinimal / min(largeur, hauteur)))
    }

    /// Redressée, ramenée à une taille utile, sans rien d'autre que ses pixels : ni lieu, ni date, ni appareil.
    static func preparer(_ image: UIImage, nom: String? = nil, maximum: Int) throws -> FichierADeposer {
        let (largeur, hauteur) = (image.size.width * image.scale, image.size.height * image.scale)
        guard largeur >= 1, hauteur >= 1 else { throw FichierADeposer.Refus.abime }
        let echelle = echelle(largeur, hauteur)
        let cadre = CGRect(x: 0, y: 0, width: (largeur * echelle).rounded(.up), height: (hauteur * echelle).rounded(.up))
        let format = UIGraphicsImageRendererFormat()
        format.scale = 1
        format.opaque = true
        format.preferredRange = .standard
        let jpeg = UIGraphicsImageRenderer(bounds: cadre, format: format).jpegData(withCompressionQuality: qualite) { contexte in
            // Une image transparente aurait un fond noir.
            UIColor.white.setFill()
            contexte.fill(cadre)
            image.draw(in: cadre)
        }
        return try FichierADeposer(jpeg, nom: nom, maximum: maximum)
    }
}
