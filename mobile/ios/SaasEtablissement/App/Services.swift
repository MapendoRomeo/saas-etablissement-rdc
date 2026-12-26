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
    let protecteur: ProtecteurActivite

    @MainActor
    init(surFermeture: @escaping @Sendable (MotifFermeture) async -> Void) throws {
        #if DEBUG
        let httpLocalPermis = true
        #else
        let httpLocalPermis = false
        #endif
        self.init(
            configuration: try ConfigurationApi(
                adresse: Bundle.main.object(forInfoDictionaryKey: "ApiBaseUrl") as? String,
                autoriserHttpLocal: httpLocalPermis
            ),
            transport: TransportURLSession.parDefaut(), coffre: CoffreKeychain(), protecteur: ProtecteurArrierePlan(),
            racine: URL.applicationSupportDirectory.appending(path: "Donnees", directoryHint: .isDirectory),
            surFermeture: surFermeture
        )
    }

    @MainActor
    init(
        configuration: ConfigurationApi, transport: TransportHttp, coffre: CoffreSession, protecteur: ProtecteurActivite,
        racine: URL, surFermeture: @escaping @Sendable (MotifFermeture) async -> Void
    ) {
        self.configuration = configuration
        self.transport = transport
        self.protecteur = protecteur
        client = ClientApi(configuration: configuration, transport: transport, agent: Self.agent)
        authentification = ServiceAuthentification(client: client)
        sessions = GestionnaireSession(client: client, coffre: coffre, protecteur: protecteur, surFermeture: surFermeture)
        local = EspaceLocal(
            racine: racine,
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

    /// Une par session : le serveur lie l'appareil à celle qui l'inscrit.
    @MainActor
    func enregistrementPush(_ client: ClientAuthentifie) -> EnregistrementPush {
        EnregistrementApi(client: client, modele: UIDevice.current.model, environnement: .deCetteConstruction)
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
