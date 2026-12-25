import SaasKit
import SwiftUI

/// Centre de notifications, alimenté par l'API. Il fonctionne sans notification push.
struct NotificationsView: View {
    @EnvironmentObject private var session: SessionDeTravail

    var body: some View {
        ListeNotifications(session: session)
            .navigationTitle("Notifications")
    }
}

private struct ListeNotifications: View {
    @ObservedObject var session: SessionDeTravail
    @StateObject private var modele: ModeleNotifications
    @State private var ecran: Ecran?

    init(session: SessionDeTravail) {
        self.session = session
        _modele = StateObject(wrappedValue: ModeleNotifications(service: session.notifications))
    }

    var body: some View {
        Group {
            if let liste = modele.liste {
                if liste.isEmpty {
                    EtatVide(phrase: "Aucune notification pour le moment.", symbole: "bell")
                } else {
                    List {
                        ForEach(liste) { notification in
                            Button { Task { await ouvrir(notification) } } label: {
                                LigneNotification(notification: notification)
                            }
                            .buttonStyle(.plain)
                        }
                        if modele.aUneSuite {
                            Button(modele.enCours ? "Chargement…" : "Afficher les précédentes") { Task { await modele.suite() } }
                                .disabled(modele.enCours)
                        }
                    }
                    .listStyle(.plain)
                    .refreshable { await Task { await actualiser() }.value }
                }
            } else if let erreur = modele.erreur {
                EtatErreur(erreur: erreur) { Task { await actualiser() } }
            } else {
                Squelette()
            }
        }
        .safeAreaInset(edge: .top, spacing: 0) {
            if let erreur = modele.erreur, modele.liste != nil {
                Bandeau(ton: .alerte, symbole: "exclamationmark.triangle", phrase: MessagesErreur.texte(erreur))
            }
        }
        .task { await actualiser() }
        .navigationDestination(isPresented: Binding(get: { ecran != nil }, set: { if !$0 { ecran = nil } })) {
            switch ecran {
            case .fichesDePaie: FichesDePaieView(session: session)
            case .justificatifs: JustificatifsView(session: session)
            case .rechercheEleves, nil: EmptyView()
            }
        }
        .toolbar {
            if session.nonLues > 0 {
                ToolbarItem(placement: .primaryAction) {
                    Button("Tout marquer comme lu") {
                        Task { if await modele.toutMarquerLu() { session.toutesNotificationsLues() } }
                    }
                }
            }
        }
    }

    private func actualiser() async {
        await modele.charger()
        await session.actualiserCompteur()
    }

    private func ouvrir(_ notification: NotificationRecue) async {
        if !notification.estLue, await modele.marquerLue(notification) { session.notificationLue() }
        if !session.ouvrir(notification), let cible = Ecran(notification), session.ecrans.contains(cible) { ecran = cible }
    }
}

@MainActor
final class ModeleNotifications: ObservableObject {
    @Published private(set) var liste: [NotificationRecue]?
    @Published private(set) var erreur: ErreurApi?
    @Published private(set) var enCours = false
    @Published private(set) var aUneSuite = false
    @Published private var luesIci: Set<UUID> = []

    private let service: ServiceNotifications
    private var page = 1

    init(service: ServiceNotifications) { self.service = service }

    func charger() async {
        guard !enCours else { return }
        enCours = true
        defer { enCours = false }
        let ressource = service.page(1, nonLuesSeulement: false)
        if liste == nil, let copie = await ressource.enCache() { liste = copie.valeur.items }
        do {
            let lecture = try await ressource.charger()
            page = 1
            liste = lecture.valeur.items
            aUneSuite = lecture.valeur.aUneSuite && !lecture.provientDuCache
            luesIci = []
            erreur = lecture.provientDuCache ? .horsLigne : nil
        } catch {
            let echec = ErreurApi.depuis(error)
            if echec != .annulee { erreur = echec }
        }
    }

    func suite() async {
        guard !enCours, aUneSuite else { return }
        enCours = true
        defer { enCours = false }
        do {
            let suivante = try await service.page(page + 1, nonLuesSeulement: false).charger().valeur
            page += 1
            // Une notification arrivée entre deux pages décale la suivante : pas de doublon.
            let connues = Set(liste?.map(\.id) ?? [])
            liste?.append(contentsOf: suivante.items.filter { !connues.contains($0.id) })
            aUneSuite = suivante.aUneSuite
            erreur = nil
        } catch {
            erreur = ErreurApi.depuis(error)
        }
    }

    func marquerLue(_ notification: NotificationRecue) async -> Bool {
        do {
            try await service.marquerLue(notification.id)
            await recharger()
            return true
        } catch {
            return false
        }
    }

    func toutMarquerLu() async -> Bool {
        do {
            try await service.toutMarquerLu()
            await recharger()
            return true
        } catch {
            erreur = ErreurApi.depuis(error)
            return false
        }
    }

    private func recharger() async {
        guard page == 1, let lecture = try? await service.page(1, nonLuesSeulement: false).charger() else { return }
        liste = lecture.valeur.items
    }
}

private struct LigneNotification: View {
    let notification: NotificationRecue

    var body: some View {
        HStack(alignment: .firstTextBaseline, spacing: 8) {
            Circle()
                .fill(notification.estLue ? Color.clear : Color.accentColor)
                .frame(width: 8, height: 8)
                .accessibilityHidden(true)
            VStack(alignment: .leading, spacing: 4) {
                Text(notification.title).font(notification.estLue ? .body : .headline)
                Text(notification.body).font(.subheadline)
                Text(FormatDate.proche(notification.createdAt)).font(.footnote).foregroundStyle(.secondary)
            }
        }
        .frame(maxWidth: .infinity, alignment: .leading)
        .contentShape(Rectangle())
        .accessibilityElement(children: .combine)
        .accessibilityValue(notification.estLue ? "Lue" : "Non lue")
    }
}
