import SaasKit
import SwiftUI

struct RacineView: View {
    @EnvironmentObject private var application: EtatApplication
    @Environment(\.scenePhase) private var scene

    var body: some View {
        contenu
            .task { await application.demarrer() }
            .onChange(of: scene) { nouvelle in application.changer(nouvelle) }
            .alert(
                "Notification", isPresented: Binding(
                    get: { application.obstacle != nil }, set: { if !$0 { application.fermerLObstacle() } }
                ),
                presenting: application.obstacle
            ) { obstacle in
                switch obstacle {
                case .autreEcole(let ecole, let saisiesPerdues):
                    Button(
                        saisiesPerdues == 0 ? "Changer d’établissement" : "Changer et perdre ces saisies",
                        role: saisiesPerdues == 0 ? nil : .destructive
                    ) { Task { await application.changerPourLaNotification(vers: ecole) } }
                    Button("Annuler", role: .cancel) { application.renoncerALaNotification() }
                case .passager:
                    Button("Réessayer") { Task { await application.ouvrirLaNotification() } }
                    Button("Fermer", role: .cancel) { application.renoncerALaNotification() }
                case .definitif:
                    Button("Fermer", role: .cancel) {}
                }
            } message: { obstacle in Text(obstacle.message) }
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

extension EtatApplication.Obstacle {
    var message: String {
        switch self {
        case .autreEcole(let ecole, let saisiesPerdues):
            let origine = "Cette notification vient de « \(ecole.tenantName) ». Changez d’établissement pour la lire."
            guard saisiesPerdues > 0 else { return origine }
            return origine + " " + Pluriel.texte(
                saisiesPerdues, "saisie n’a pas été envoyée et sera perdue", "saisies n’ont pas été envoyées et seront perdues"
            ) + "."
        case .definitif(let texte), .passager(let texte):
            return texte
        }
    }
}
