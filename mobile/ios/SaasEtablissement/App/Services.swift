import Foundation
import SaasKit
import UIKit

/// Assemblage des services qui vivent aussi longtemps que l'application.
struct Services {
    let configuration: ConfigurationApi
    let transport: TransportHttp
    let client: ClientApi
    let authentification: ServiceAuthentification
    let sessions: GestionnaireSession
    let local: EspaceLocal

    @MainActor
    init(surFermeture: @escaping @Sendable (MotifFermeture) async -> Void) throws {
        #if DEBUG
        let httpLocalPermis = true
        #else
        let httpLocalPermis = false
        #endif
        configuration = try ConfigurationApi(
            adresse: Bundle.main.object(forInfoDictionaryKey: "ApiBaseUrl") as? String,
            autoriserHttpLocal: httpLocalPermis
        )
        transport = TransportURLSession.parDefaut()
        client = ClientApi(configuration: configuration, transport: transport, agent: Self.agent)
        authentification = ServiceAuthentification(client: client)
        sessions = GestionnaireSession(
            client: client, coffre: CoffreKeychain(), protecteur: ProtecteurArrierePlan(), surFermeture: surFermeture
        )
        local = EspaceLocal(
            racine: URL.applicationSupportDirectory.appending(path: "Donnees", directoryHint: .isDirectory),
            options: [.atomic, .completeFileProtectionUntilFirstUserAuthentication],
            preparer: { dossier in
                // Données scolaires : jamais dans une sauvegarde iCloud ou d'ordinateur.
                var url = dossier
                var valeurs = URLResourceValues()
                valeurs.isExcludedFromBackup = true
                try url.setResourceValues(valeurs)
            }
        )
    }

    /// Reconnu par le serveur comme « iOS » dans la liste des appareils connectés.
    @MainActor
    private static var agent: String {
        let appareil = UIDevice.current
        return "SaasEtablissement/\(Version.numero) (\(appareil.model); iOS \(appareil.systemVersion))"
    }
}

enum Version {
    static var numero: String {
        Bundle.main.object(forInfoDictionaryKey: "CFBundleShortVersionString") as? String ?? "0"
    }

    static var complete: String {
        let construction = Bundle.main.object(forInfoDictionaryKey: "CFBundleVersion") as? String ?? "0"
        return "\(numero) (\(construction))"
    }
}
