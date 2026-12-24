import SwiftUI

@main
struct SaasEtablissementApp: App {
    @StateObject private var application = EtatApplication()

    var body: some Scene {
        WindowGroup {
            RacineView()
                .environmentObject(application)
                .environmentObject(application.reseau)
        }
        .backgroundTask(.appRefresh(TacheDeFond.identifiant)) {
            await application.synchroniserEnArrierePlan()
        }
    }
}
