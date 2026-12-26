import SaasKit
import UIKit

/// Demande au système quelques secondes de plus quand l'application passe en arrière-plan
/// pendant une rotation de jeton : perdre la réponse fermerait la session.
struct ProtecteurArrierePlan: ProtecteurActivite {
    func proteger<T: Sendable>(_ operation: @Sendable () async throws -> T) async rethrows -> T {
        let assertion = await AssertionArrierePlan()
        do {
            let resultat = try await operation()
            await assertion.terminer()
            return resultat
        } catch {
            await assertion.terminer()
            throw error
        }
    }
}

@MainActor
private final class AssertionArrierePlan {
    private var identifiant = UIBackgroundTaskIdentifier.invalid

    init() {
        identifiant = UIApplication.shared.beginBackgroundTask(withName: "session") { [weak self] in
            // Le système appelle ce bloc sur le fil principal.
            MainActor.assumeIsolated { () -> Void in self?.terminer() }
        }
    }

    func terminer() {
        guard identifiant != .invalid else { return }
        UIApplication.shared.endBackgroundTask(identifiant)
        identifiant = .invalid
    }
}
