import SaasKit
import SwiftUI

/// Onglets de la session, adaptés à l'espace choisi et aux droits du compte.
struct EspacePrincipalView: View {
    @ObservedObject var session: SessionDeTravail
    @EnvironmentObject private var reseau: SurveillantReseau

    var body: some View {
        Group {
            if session.profil != nil {
                onglets
            } else if let erreur = session.erreurProfil {
                EtatErreur(erreur: erreur) { Task { await session.chargerProfil() } }
            } else {
                Squelette()
            }
        }
        .environmentObject(session)
        .alert("Saisies illisibles", isPresented: .constant(session.saisiesIllisibles && !alerteVue)) {
            Button("Compris") { alerteVue = true }
        } message: {
            Text("Des saisies enregistrées sur cet appareil n’ont pas pu être relues. Vérifiez vos derniers appels et vos dernières notes.")
        }
    }

    @State private var alerteVue = false

    private var onglets: some View {
        TabView(selection: $session.onglet) {
            ForEach(session.onglets, id: \.self) { onglet in
                NavigationStack {
                    contenu(onglet)
                }
                .safeAreaInset(edge: .top, spacing: 0) { bandeau }
                .tabItem { Label(onglet.libelle, systemImage: onglet.symbole) }
                .badge(pastille(onglet))
                .tag(onglet)
            }
        }
    }

    @ViewBuilder
    private func contenu(_ onglet: Onglet) -> some View {
        switch onglet {
        case .accueil:
            if session.espace.estFamilial { AccueilFamilleView() } else { AccueilPersonnelView() }
        case .classes: ClassesView()
        case .presences: PresencesView()
        case .notes: NotesView()
        case .enfants: EnfantsView()
        case .paiements: PaiementsView()
        case .notifications: NotificationsView()
        case .profil, .plus: PlusView()
        }
    }

    /// Réservée à ce qui demande une action : conflit, refus, notification non lue.
    private func pastille(_ onglet: Onglet) -> Int {
        switch onglet {
        case .notifications: return session.nonLues
        case .plus: return session.etatFile.nombreATraiter + session.nonLues
        case .profil: return session.etatFile.nombreATraiter
        default: return 0
        }
    }

    @ViewBuilder
    private var bandeau: some View {
        if !reseau.estEnLigne {
            Bandeau(
                ton: .alerte, symbole: "wifi.slash",
                phrase: session.etatFile.enAttente.isEmpty
                    ? "Vous êtes hors ligne."
                    : "Vous êtes hors ligne. Vos saisies sont conservées et seront synchronisées."
            )
        }
    }
}

extension Onglet {
    var symbole: String {
        switch self {
        case .accueil: return "house"
        case .classes: return "person.3"
        case .presences: return "checklist"
        case .notes: return "square.and.pencil"
        case .enfants: return "person.2"
        case .paiements: return "creditcard"
        case .notifications: return "bell"
        case .profil: return "person.crop.circle"
        case .plus: return "ellipsis.circle"
        }
    }
}
