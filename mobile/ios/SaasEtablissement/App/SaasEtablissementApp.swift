import SwiftUI

@main
struct SaasEtablissementApp: App {
    @UIApplicationDelegateAdaptor(DelegueApplication.self) private var delegue
    @StateObject private var application = EtatApplication()

    var body: some Scene {
        WindowGroup {
            RacineView()
                .environmentObject(application)
                .environmentObject(application.reseau)
                .environmentObject(application.push)
        }
        .backgroundTask(.appRefresh(TacheDeFond.identifiant)) {
            await application.synchroniserEnArrierePlan()
        }
    }
}
