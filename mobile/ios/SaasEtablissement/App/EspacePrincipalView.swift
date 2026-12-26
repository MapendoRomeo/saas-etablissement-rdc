import SaasKit
import SwiftUI

/// Onglets de la session, adaptés à l'espace choisi et aux droits du compte.
struct EspacePrincipalView: View {
    @ObservedObject var session: SessionDeTravail
    @EnvironmentObject private var application: EtatApplication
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
        .sheet(item: $session.pageOuverte) { PageDeNotification(session: session, page: $0) }
        .environmentObject(session)
        .environment(\.ouverturesDeNotification, session.ouvertures)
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
                .id(session.departs[onglet]?.rang ?? 0)
                .environment(\.dossierDemande, session.departs[onglet]?.route)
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
            switch session.espace {
            case .parent, .eleve: AccueilFamilleView()
            case .enseignant, .direction, .surveillance: AccueilPersonnelView()
            case .consultation: AccueilSiteView()
            }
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
        } else if application.ouvertureEnCours {
            Bandeau(ton: .info, symbole: "bell", phrase: "Ouverture de votre notification…")
        }
    }
}

extension EnvironmentValues {
    private struct Ouvertures: EnvironmentKey { static let defaultValue = 0 }
    private struct Dossier: EnvironmentKey { static let defaultValue: RouteEnfant? = nil }

    /// Dossier que cet onglet ouvre en repartant ; `nil` hors d'une notification.
    var dossierDemande: RouteEnfant? {
        get { self[Dossier.self] }
        set { self[Dossier.self] = newValue }
    }

    /// Change quand une notification touchée va s'ouvrir : ce qui se lit par-dessus un écran se referme.
    var ouverturesDeNotification: Int {
        get { self[Ouvertures.self] }
        set { self[Ouvertures.self] = newValue }
    }
}

/// Ouverte depuis l'écran du téléphone par-dessus les onglets : la refermer ramène où l'on était.
private struct PageDeNotification: View {
    @ObservedObject var session: SessionDeTravail
    let page: SessionDeTravail.PageOuverte

    var body: some View {
        NavigationStack {
            Group {
                switch page {
                case .ecran(let ecran): VueEcran(session: session, ecran: ecran)
                case .notifications: NotificationsView()
                case .famille(nil): EnfantsView()
                case .famille(let route?):
                    DestinationEnfant(session: session, route: route)
                        .navigationDestination(for: RouteEnfant.self) { DestinationEnfant(session: session, route: $0) }
                }
            }
            .toolbar {
                ToolbarItem(placement: .cancellationAction) { Button("Fermer") { session.pageOuverte = nil } }
            }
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
