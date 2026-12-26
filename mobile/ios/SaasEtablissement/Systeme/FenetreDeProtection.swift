import SwiftUI
import UIKit

/// Fenêtre placée au-dessus de tout, y compris des feuilles et de la visionneuse de documents,
/// que ne couvrirait pas une vue superposée à la racine.
@MainActor
final class FenetreDeProtection {
    private var fenetre: UIWindow?

    func montrer<Contenu: View>(_ contenu: Contenu) {
        let scenes = UIApplication.shared.connectedScenes.compactMap { $0 as? UIWindowScene }
        guard let scene = scenes.first else { return }
        let fenetre = self.fenetre ?? UIWindow(windowScene: scene)
        fenetre.windowLevel = .alert + 1
        let controleur = UIHostingController(rootView: contenu)
        controleur.view.accessibilityViewIsModal = true
        fenetre.rootViewController = controleur
        fenetre.isHidden = false
        self.fenetre = fenetre
    }

    func masquer() {
        fenetre?.isHidden = true
        fenetre = nil
    }
}

/// Masque le contenu dans le sélecteur d'applications (ux-design § 10.7).
struct EcranDeConfidentialite: View {
    var body: some View {
        Marque()
            .frame(maxWidth: .infinity, maxHeight: .infinity)
            .background(Color(uiColor: .systemBackground))
    }
}

struct EcranVerrouille: View {
    @ObservedObject var application: EtatApplication
    @State private var enCours = false
    @State private var confirmerDeconnexion = false

    var body: some View {
        VStack(spacing: 24) {
            Marque()
            Text("Application verrouillée")
                .font(.headline)
            BoutonPrincipal(titre: "Déverrouiller", enCours: enCours) { Task { await deverrouiller() } }
            Button("Se déconnecter", role: .destructive) { confirmerDeconnexion = true }
                .frame(minHeight: Mesure.cibleTactile)
        }
        .frame(maxWidth: Mesure.colonneConnexion)
        .padding(Mesure.marge)
        .frame(maxWidth: .infinity, maxHeight: .infinity)
        .background(Color(uiColor: .systemBackground))
        .task { await deverrouiller() }
        .confirmationDialog("Se déconnecter de cet appareil ?", isPresented: $confirmerDeconnexion, titleVisibility: .visible) {
            Button("Se déconnecter", role: .destructive) { Task { await application.deconnecter() } }
            Button("Annuler", role: .cancel) {}
        } message: {
            Text("Les données enregistrées sur cet appareil seront effacées, y compris les saisies non envoyées.")
        }
    }

    private func deverrouiller() async {
        guard !enCours else { return }
        enCours = true
        defer { enCours = false }
        if await Biometrie.confirmer(raison: "Accéder à votre établissement") { application.deverrouiller() }
    }
}
