import SaasKit
import SwiftUI

struct RacineView: View {
    @EnvironmentObject private var application: EtatApplication
    @Environment(\.scenePhase) private var scene

    var body: some View {
        contenu
            .task { await application.demarrer() }
            .onChange(of: scene) { nouvelle in application.changer(nouvelle) }
    }

    @ViewBuilder
    private var contenu: some View {
        switch application.phase {
        case .demarrage:
            Marque().frame(maxWidth: .infinity, maxHeight: .infinity)
        case .configurationInvalide(let message):
            EtatVide(phrase: message, symbole: "gearshape")
        case .connexion:
            ConnexionView()
        case .choixEtablissement(let choix):
            ChoixEtablissementView(choix: choix)
        case .mfa(let defi):
            VerificationMfaView(defi: defi)
        case .enrolementMfa(let defi):
            EnrolementMfaView(defi: defi)
        case .codesDeSecours(let codes, let suite):
            CodesDeSecoursView(codes: codes, suite: suite)
        case .ouverte(let session):
            EspacePrincipalView(session: session)
                // Une nouvelle session (autre établissement) repart d'écrans vierges.
                .id(ObjectIdentifier(session))
        }
    }
}
