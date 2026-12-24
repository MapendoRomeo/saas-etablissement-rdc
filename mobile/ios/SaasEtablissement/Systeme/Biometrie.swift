import Foundation
import LocalAuthentication

/// Déverrouillage local de l'application. Il protège l'accès à l'écran et ne prolonge
/// jamais la session côté serveur (architecture § 10.5).
enum Biometrie {
    /// Nom du moyen proposé par l'appareil ; `nil` si aucune biométrie n'est configurée.
    static var nom: String? {
        let contexte = LAContext()
        guard contexte.canEvaluatePolicy(.deviceOwnerAuthenticationWithBiometrics, error: nil) else { return nil }
        switch contexte.biometryType {
        case .faceID: return "Face ID"
        case .touchID: return "Touch ID"
        default: return "la biométrie"
        }
    }

    static var symbole: String {
        let contexte = LAContext()
        _ = contexte.canEvaluatePolicy(.deviceOwnerAuthenticationWithBiometrics, error: nil)
        switch contexte.biometryType {
        case .faceID: return "faceid"
        case .touchID: return "touchid"
        default: return "lock"
        }
    }

    /// Demande la biométrie, avec le code de l'appareil en repli.
    static func confirmer(raison: String) async -> Bool {
        let contexte = LAContext()
        guard contexte.canEvaluatePolicy(.deviceOwnerAuthentication, error: nil) else { return false }
        return await withCheckedContinuation { suite in
            contexte.evaluatePolicy(.deviceOwnerAuthentication, localizedReason: raison) { reussi, _ in
                suite.resume(returning: reussi)
            }
        }
    }
}
