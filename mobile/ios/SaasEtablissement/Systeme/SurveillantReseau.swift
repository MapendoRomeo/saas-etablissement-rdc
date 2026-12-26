import Combine
import Foundation
import Network

/// État de la connexion, pour le bandeau hors ligne et la reprise des envois. Il oriente
/// l'interface sans rien interdire : seule une requête prouve que le service est joignable.
@MainActor
final class SurveillantReseau: ObservableObject {
    @Published private(set) var estEnLigne = true

    private let moniteur = NWPathMonitor()

    init() {
        moniteur.pathUpdateHandler = { [weak self] chemin in
            let enLigne = chemin.status != .unsatisfied
            Task { @MainActor in self?.actualiser(enLigne) }
        }
        moniteur.start(queue: DispatchQueue(label: "rdc.saasetablissement.reseau"))
    }

    deinit {
        moniteur.cancel()
    }

    /// Ouvert aux tests : le simulateur, lui, est toujours en ligne.
    func actualiser(_ enLigne: Bool) {
        if enLigne != estEnLigne { estEnLigne = enLigne }
    }
}
