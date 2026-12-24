import BackgroundTasks
import Foundation

/// Reprise des envois quand l'application n'est plus à l'écran. Le système choisit le moment
/// et peut ne jamais l'accorder : la reprise au retour dans l'application reste la règle.
enum TacheDeFond {
    /// Déclaré dans Info.plist (`BGTaskSchedulerPermittedIdentifiers`).
    static let identifiant = "rdc.saasetablissement.app.synchronisation"

    static func programmer() {
        let demande = BGAppRefreshTaskRequest(identifier: identifiant)
        demande.earliestBeginDate = Date(timeIntervalSinceNow: 15 * 60)
        try? BGTaskScheduler.shared.submit(demande)
    }

    static func annuler() {
        BGTaskScheduler.shared.cancel(taskRequestWithIdentifier: identifiant)
    }
}
