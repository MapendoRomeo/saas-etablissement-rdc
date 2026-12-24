import Foundation
import SaasKit

/// Documents ouverts dans la visionneuse : copies temporaires protégées, effacées avec la session.
enum Documents {
    private static var dossier: URL {
        FileManager.default.temporaryDirectory.appending(path: "documents", directoryHint: .isDirectory)
    }

    static func enregistrer(_ fichier: FichierTelecharge) throws -> URL {
        let destination = dossier.appending(path: UUID().uuidString, directoryHint: .isDirectory)
        try FileManager.default.createDirectory(at: destination, withIntermediateDirectories: true)
        let url = destination.appending(path: fichier.nom, directoryHint: .notDirectory)
        try fichier.donnees.write(to: url, options: [.atomic, .completeFileProtection])
        return url
    }

    static func toutEffacer() {
        try? FileManager.default.removeItem(at: dossier)
    }
}
