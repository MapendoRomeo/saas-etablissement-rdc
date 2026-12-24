import Foundation
import SaasKit
import Security

/// Session conservée dans le Keychain : liée à cet appareil, ni synchronisée ni restaurée
/// ailleurs. Lisible après le premier déverrouillage pour que la synchronisation en
/// arrière-plan fonctionne écran verrouillé.
struct CoffreKeychain: CoffreSession {
    struct Echec: Error {
        let statut: OSStatus
    }

    private let service: String

    init(service: String = "rdc.saasetablissement.app.session") {
        self.service = service
    }

    private var requete: [String: Any] {
        [
            kSecClass as String: kSecClassGenericPassword,
            kSecAttrService as String: service,
            kSecAttrAccount as String: "session",
        ]
    }

    func lire() throws -> SessionOuverte? {
        var demande = requete
        demande[kSecReturnData as String] = true
        demande[kSecMatchLimit as String] = kSecMatchLimitOne
        var resultat: CFTypeRef?
        let statut = SecItemCopyMatching(demande as CFDictionary, &resultat)
        switch statut {
        case errSecSuccess:
            guard let donnees = resultat as? Data,
                  let session = try? CodageJson.decoder(SessionOuverte.self, depuis: donnees)
            else {
                // Format d'une version antérieure : inutilisable, une reconnexion suffit.
                try? effacer()
                return nil
            }
            return session
        case errSecItemNotFound:
            return nil
        default:
            throw Echec(statut: statut)
        }
    }

    func enregistrer(_ session: SessionOuverte) throws {
        let contenu: [String: Any] = [
            kSecValueData as String: try CodageJson.encoder(session),
            kSecAttrAccessible as String: kSecAttrAccessibleAfterFirstUnlockThisDeviceOnly,
        ]
        var statut = SecItemUpdate(requete as CFDictionary, contenu as CFDictionary)
        if statut == errSecItemNotFound {
            statut = SecItemAdd(requete.merging(contenu) { _, nouveau in nouveau } as CFDictionary, nil)
        }
        guard statut == errSecSuccess else { throw Echec(statut: statut) }
    }

    func effacer() throws {
        let statut = SecItemDelete(requete as CFDictionary)
        guard statut == errSecSuccess || statut == errSecItemNotFound else { throw Echec(statut: statut) }
    }
}
