import SaasKit
import SwiftUI

/// Comptable, bibliothécaire, secrétaire : l'essentiel de leurs tâches n'existe pas sur téléphone. L'accueil le
/// dit, puis montre ce qui s'y trouve.
struct AccueilSiteView: View {
    @EnvironmentObject private var session: SessionDeTravail

    var body: some View {
        List {
            if let profil = session.profil {
                Section {
                    Text(profil.nomAffiche).font(.headline)
                    Text(NavigationParRole.travailSurLeSite(profil))
                }
            }
            Section("Dans cette application") {
                ForEach(session.onglets.filter { $0 == .notifications || $0 == .classes }, id: \.self) { onglet in
                    Button { session.onglet = onglet } label: { Label(onglet.libelle, systemImage: onglet.symbole) }
                }
                if session.ecrans.contains(.documents) {
                    NavigationLink { DocumentsView(session: session) } label: { Label("Documents", systemImage: "folder") }
                }
                // Un rôle propre à l'école peut les traiter sans avoir d'autre écran ici.
                if session.ecrans.contains(.justificatifs) {
                    NavigationLink { JustificatifsView(session: session) } label: {
                        Label("Justificatifs d’absence", systemImage: "doc.text")
                    }
                }
                if session.ecrans.contains(.fichesDePaie) {
                    NavigationLink { FichesDePaieView(session: session) } label: {
                        Label("Mes fiches de paie", systemImage: "banknote")
                    }
                }
            }
        }
        .navigationTitle("Accueil")
    }
}
