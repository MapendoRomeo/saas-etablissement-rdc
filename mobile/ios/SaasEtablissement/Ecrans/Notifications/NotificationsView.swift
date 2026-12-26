import SaasKit
import SwiftUI

/// Centre de notifications, alimenté par l'API. Il fonctionne sans notification sur l'écran du téléphone.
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
    @EnvironmentObject private var push: NotificationsPush
    @State private var ecran: Ecran?
    @State private var accesPerdu = false
    @State private var telephoneEnService = false

    init(session: SessionDeTravail) {
        self.session = session
        _modele = StateObject(wrappedValue: ModeleNotifications(service: session.notifications))
    }

    var body: some View {
        Group {
            if let liste = modele.liste {
                if liste.isEmpty, !proposerLeTelephone {
                    EtatVide(phrase: rienALire, symbole: "bell")
                } else {
                    List {
                        if proposerLeTelephone { PropositionPush(push: push, plusTard: push.ecarterLaProposition) }
                        if liste.isEmpty { Text(rienALire).foregroundStyle(.secondary) }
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
            VStack(spacing: 0) {
                Picker("Notifications affichées", selection: $modele.nonLuesSeulement) {
                    Text("Toutes").tag(false)
                    Text("Non lues").tag(true)
                }
                .pickerStyle(.segmented)
                .padding(.horizontal, Mesure.marge)
                .padding(.vertical, 8)
                .background(Color(uiColor: .systemBackground))
                if let erreur = modele.erreur, modele.liste != nil {
                    Bandeau(ton: .alerte, symbole: "exclamationmark.triangle", phrase: MessagesErreur.texte(erreur))
                }
            }
        }
        .task { await actualiser() }
        .onChange(of: modele.nonLuesSeulement) { _ in Task { await modele.charger() } }
        .task(id: push.autorisation) { await verifierLeTelephone() }
        .onChange(of: session.reception) { _ in Task { await modele.charger() } }
        .navigationDestination(isPresented: Binding(get: { ecran != nil }, set: { if !$0 { ecran = nil } })) {
            if let ecran { VueEcran(session: session, ecran: ecran) }
        }
        .alert("Accès retiré", isPresented: $accesPerdu) {
            Button("Fermer", role: .cancel) {}
        } message: {
            Text(MessagesErreur.accesPerdu)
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

    private var rienALire: String {
        modele.nonLuesSeulement ? "Vous avez tout lu." : "Aucune notification pour le moment."
    }

    private func actualiser() async {
        await modele.charger()
        await session.actualiserCompteur()
    }

    private func ouvrir(_ notification: NotificationRecue) async {
        if !notification.estLue, await modele.marquerLue(notification) { session.notificationLue() }
        switch await session.ouvrir(notification) {
        case .ecran(let cible): ecran = cible
        case .refusee: accesPerdu = true
        case .famille, .message: break
        }
    }

    /// La personne lit ses notifications : c'est ici qu'elle voit à quoi sert son accord, jamais au
    /// lancement. Rien n'est proposé tant que l'école ne sait pas écrire aux iPhone.
    private func verifierLeTelephone() async {
        guard push.autorisation == .aDemander, !push.propositionEcartee else { return }
        let preferences = try? await session.notifications.preferences().charger().valeur
        telephoneEnService = preferences?.canauxEnService.contains(.telephone) == true
    }

    private var proposerLeTelephone: Bool {
        telephoneEnService && push.autorisation == .aDemander && !push.propositionEcartee
    }
}

/// Écran hors onglets qu'une notification désigne.
struct VueEcran: View {
    @ObservedObject var session: SessionDeTravail
    let ecran: Ecran

    var body: some View {
        switch ecran {
        case .fichesDePaie: FichesDePaieView(session: session)
        case .justificatifs: JustificatifsView(session: session)
        case .appareils: AppareilsView(service: session.compte)
        case .maSemaine: EmploiDuTempsView(ressource: session.scolarite.monEmploiDuTemps(), montrerClasse: true)
        case .notesACompleter: NotesACompleterView(session: session)
        case .documents: DocumentsView(session: session)
        // Aucun lien du serveur ne mène aux autres.
        default: EmptyView()
        }
    }
}

@MainActor
final class ModeleNotifications: ObservableObject {
    @Published private(set) var liste: [NotificationRecue]?
    @Published private(set) var erreur: ErreurApi?
    @Published private(set) var enCours = false
    @Published private(set) var aUneSuite = false
    @Published private var luesIci: Set<UUID> = []

    /// Changer de liste vide l'écran ; la réponse de la précédente, en retard, est ignorée.
    @Published var nonLuesSeulement = false {
        didSet {
            guard nonLuesSeulement != oldValue else { return }
            rang += 1
            (liste, erreur, enCours, aUneSuite, page) = (nil, nil, false, false, 1)
        }
    }

    private let service: ServiceNotifications
    private var page = 1
    private var rang = 0

    init(service: ServiceNotifications) { self.service = service }

    /// Tâche indépendante, comme dans `Chargeur`.
    func charger() async {
        await Task { await lire() }.value
    }

    private func lire() async {
        guard !enCours else { return }
        enCours = true
        let demande = rang
        defer { if demande == rang { enCours = false } }
        let ressource = service.page(1, nonLuesSeulement: nonLuesSeulement)
        if liste == nil, let copie = await ressource.enCache(), demande == rang { liste = copie.valeur.items }
        do {
            let lecture = try await ressource.charger()
            guard demande == rang else { return }
            page = 1
            liste = lecture.valeur.items
            aUneSuite = lecture.valeur.aUneSuite && !lecture.provientDuCache
            luesIci = []
            erreur = lecture.provientDuCache ? .horsLigne : nil
        } catch {
            let echec = ErreurApi.depuis(error)
            if echec != .annulee, demande == rang { erreur = echec }
        }
    }

    func suite() async {
        guard !enCours, aUneSuite else { return }
        enCours = true
        let demande = rang
        defer { if demande == rang { enCours = false } }
        do {
            let suivante = try await service.page(page + 1, nonLuesSeulement: nonLuesSeulement).charger().valeur
            guard demande == rang else { return }
            page += 1
            // Une notification arrivée entre deux pages décale la suivante : pas de doublon.
            let connues = Set(liste?.map(\.id) ?? [])
            liste?.append(contentsOf: suivante.items.filter { !connues.contains($0.id) })
            aUneSuite = suivante.aUneSuite
            erreur = nil
        } catch {
            if demande == rang { erreur = ErreurApi.depuis(error) }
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
        let demande = rang
        guard page == 1, let lecture = try? await service.page(1, nonLuesSeulement: nonLuesSeulement).charger(), demande == rang
        else { return }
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
