import SaasKit
import SwiftUI

/// Ce que le compte veut recevoir, un moyen à la fois. Chaque réglage part dès qu'on le change ;
/// un moyen que l'école n'a pas mis en service n'est pas proposé (US-16-03).
struct PreferencesNotificationsView: View {
    @StateObject private var reglages: ReglagesNotifications
    @State private var canal: CanalNotification = .application

    init(service: ServiceNotifications) {
        _reglages = StateObject(wrappedValue: ReglagesNotifications(service: service))
    }

    var body: some View {
        VueChargee(
            chargeur: reglages.chargeur, horsLigne: "Vos réglages se lisent et se changent avec une connexion Internet."
        ) { preferences in
            let canaux = preferences.canauxEnService
            List {
                if let erreur = reglages.erreur {
                    Section { MessageDErreur(texte: "Le réglage n’a pas été enregistré. \(erreur)").id(erreur) }
                }
                if canaux.count > 1 {
                    Section {
                        Picker("Moyen", selection: $canal) {
                            ForEach(canaux, id: \.self) { Text($0.libelle).tag($0) }
                        }
                        .pickerStyle(.segmented)
                    }
                }
                ForEach(preferences.categories, id: \.code) { categorie in
                    let types = preferences.reglages(categorie)
                    if !types.isEmpty {
                        Section(categorie.label) {
                            ForEach(types) { type in
                                LigneReglage(
                                    type: type, canal: canal, actif: reglages.estActif(type, canal),
                                    enCours: reglages.demandes[type.id] != nil
                                ) { voulu in Task { await reglages.regler(type.id, canal, actif: voulu) } }
                            }
                        }
                    }
                }
                if canaux.count == 1 {
                    Section {} footer: { Text("Pour l’instant, seule l’application vous prévient.") }
                }
            }
        }
        .navigationTitle("Ce que je reçois")
        .navigationBarTitleDisplayMode(.inline)
    }
}

@MainActor
final class ReglagesNotifications: ObservableObject {
    struct Demande: Equatable {
        let canal: CanalNotification
        let actif: Bool
    }

    /// Réglages en route, un au plus par type de notification.
    @Published private(set) var demandes: [String: Demande] = [:]
    @Published private(set) var erreur: String?

    let chargeur: Chargeur<PreferencesNotifications>
    private let service: ServiceNotifications

    init(service: ServiceNotifications) {
        self.service = service
        chargeur = Chargeur(service.preferences())
    }

    /// L'interrupteur suit le choix pendant l'envoi, puis ce que le serveur a retenu.
    func estActif(_ type: PreferencesNotifications.Reglage, _ canal: CanalNotification) -> Bool {
        if let demande = demandes[type.id], demande.canal == canal { return demande.actif }
        return type.recoit(canal)
    }

    func regler(_ type: String, _ canal: CanalNotification, actif: Bool) async {
        guard demandes[type] == nil else { return }
        demandes[type] = Demande(canal: canal, actif: actif)
        erreur = nil
        defer { demandes[type] = nil }
        do {
            let recues = try await service.regler(type, canal, actif: actif)
            if let affichees = chargeur.valeur { chargeur.adopter(affichees.reprenant(type, de: recues)) }
        } catch {
            self.erreur = MessagesErreur.texte(error)
        }
    }
}

struct LigneReglage: View {
    let type: PreferencesNotifications.Reglage
    let canal: CanalNotification
    let actif: Bool
    let enCours: Bool
    let changer: (Bool) -> Void

    var body: some View {
        if type.impose(canal) {
            IntituleEtValeur { intitule } valeur: { Text("Toujours").font(.subheadline).foregroundStyle(.secondary) }
                .accessibilityElement(children: .combine)
        } else {
            Toggle(isOn: Binding(get: { actif }, set: { changer($0) })) { intitule }
                .disabled(enCours)
        }
    }

    private var intitule: some View {
        VStack(alignment: .leading, spacing: 2) {
            Text(type.label)
            if let description = type.description {
                Text(description).font(.footnote).foregroundStyle(.secondary)
            }
        }
    }
}
