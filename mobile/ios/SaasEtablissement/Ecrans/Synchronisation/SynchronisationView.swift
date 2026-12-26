import SaasKit
import SwiftUI

/// UX-OFF-01 : ce qui attend, ce qui demande une décision, ce qui a été envoyé.
struct SynchronisationView: View {
    @EnvironmentObject private var session: SessionDeTravail
    @EnvironmentObject private var reseau: SurveillantReseau

    var body: some View {
        List {
            Section {
                LabeledContent("Connexion", value: reseau.estEnLigne ? "En ligne" : "Hors ligne")
                LabeledContent(
                    "Dernière synchronisation",
                    value: session.etatFile.derniereSynchronisation.map { FormatDate.proche($0) } ?? "Aucune"
                )
                if let erreur = session.erreurSynchronisation {
                    MessageDErreur(texte: MessagesErreur.texte(erreur)).id(MessagesErreur.texte(erreur))
                }
            }

            ForEach(session.etatFile.aTraiter) { saisie in
                Section {
                    ResolutionView(session: session, saisie: saisie)
                } header: {
                    VStack(alignment: .leading, spacing: 2) {
                        Text(saisie.etat == .conflit ? "Conflit" : "Saisie refusée")
                        Text("\(saisie.eleve) · \(saisie.sujet)").textCase(nil)
                    }
                }
            }

            ForEach(session.etatFile.transmissionsRefusees) { transmission in
                Section("Appel non transmis") {
                    Text(transmission.sujet)
                    Text(MessagesSynchronisation.refus(transmission.codeErreur, transmission.seance))
                        .font(.subheadline).foregroundStyle(.secondary)
                    Button("Réessayer") { Task { try? await session.reessayer(transmission) } }
                    Button("Ne plus transmettre", role: .destructive) { Task { try? await session.abandonner(transmission) } }
                }
            }

            if !groupes(session.etatFile.enAttente).isEmpty {
                Section("En attente") {
                    ForEach(groupes(session.etatFile.enAttente), id: \.sujet) { groupe in
                        LabeledContent(groupe.sujet, value: Pluriel.texte(groupe.nombre, "saisie"))
                    }
                }
            }

            let envoyees = groupes(session.etatFile.saisies.filter { $0.etat == .synchronisee })
            if !envoyees.isEmpty {
                Section("Envoyées récemment") {
                    ForEach(envoyees, id: \.sujet) { groupe in
                        LabeledContent(groupe.sujet, value: Pluriel.texte(groupe.nombre, "saisie"))
                    }
                }
            }

            Section {
                Button {
                    Task { await session.synchroniser(forcer: true) }
                } label: {
                    HStack(spacing: 8) {
                        if session.synchronisationEnCours { ProgressView() }
                        Text(session.synchronisationEnCours ? "Synchronisation…" : "Tout synchroniser")
                    }
                }
                .disabled(session.synchronisationEnCours || !reseau.estEnLigne)
            } footer: {
                Text(session.etatFile.estAJour
                    ? "Toutes vos saisies sont enregistrées sur le serveur."
                    : "Vos saisies restent sur cet appareil jusqu’à leur envoi. Se déconnecter les effacerait.")
            }
        }
        .navigationTitle("Synchronisation")
        .navigationBarTitleDisplayMode(.inline)
    }

    private struct Groupe {
        let sujet: String
        let nombre: Int
    }

    private func groupes(_ saisies: [Saisie]) -> [Groupe] {
        Dictionary(grouping: saisies, by: \.sujet)
            .map { Groupe(sujet: $0.key, nombre: $0.value.count) }
            .sorted { $0.sujet < $1.sujet }
    }
}
