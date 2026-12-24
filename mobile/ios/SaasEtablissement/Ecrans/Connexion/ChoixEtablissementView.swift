import SaasKit
import SwiftUI

/// UX-AUTH-02 : le dernier établissement ouvert est signalé, jamais choisi d'office.
struct ChoixEtablissementView: View {
    @EnvironmentObject private var application: EtatApplication
    let choix: ChoixEtablissement

    @State private var enCours: Etablissement?
    @State private var erreur: String?

    var body: some View {
        NavigationStack {
            List {
                if let erreur { Section { MessageDErreur(texte: erreur) } }
                Section {
                    ForEach(choix.etablissements) { etablissement in
                        Button { Task { await ouvrir(etablissement) } } label: {
                            LigneEtablissement(
                                etablissement: etablissement,
                                precision: etablissement.tenantId == application.preferences.dernierEtablissement
                                    ? "Dernier établissement ouvert" : nil,
                                enCours: enCours == etablissement
                            )
                        }
                        .disabled(enCours != nil)
                    }
                } footer: {
                    Text("Connecté avec \(choix.email)")
                }
            }
            .navigationTitle("Votre établissement")
            .toolbar {
                ToolbarItem(placement: .cancellationAction) {
                    Button("Annuler") { application.revenirALaConnexion() }
                }
            }
        }
    }

    private func ouvrir(_ etablissement: Etablissement) async {
        guard enCours == nil, let service = application.authentification else { return }
        enCours = etablissement
        defer { enCours = nil }
        do {
            try await application.ouvrir(try await service.choisir(etablissement, ticket: choix.ticket))
        } catch {
            if ErreurApi.depuis(error).code == .ticketSelectionInvalide {
                application.revenirALaConnexion(avis: MessagesErreur.texte(error))
            } else {
                erreur = MessagesErreur.texte(error)
            }
        }
    }
}

struct LigneEtablissement: View {
    let etablissement: Etablissement
    var precision: String?
    var enCours = false

    var body: some View {
        HStack(spacing: 8) {
            VStack(alignment: .leading, spacing: 4) {
                Text(etablissement.tenantName).foregroundStyle(.primary)
                if let precision {
                    Text(precision).font(.footnote).foregroundStyle(.secondary)
                }
            }
            Spacer(minLength: 8)
            if enCours {
                ProgressView()
            } else {
                Image(systemName: "chevron.right")
                    .font(.footnote.weight(.semibold))
                    .foregroundStyle(.tertiary)
                    .accessibilityHidden(true)
            }
        }
        .frame(minHeight: 48)
        .contentShape(Rectangle())
    }
}
