import SaasKit
import SwiftUI

struct EnfantsView: View {
    @EnvironmentObject private var session: SessionDeTravail

    var body: some View {
        ListeDesEnfants(session: session, famille: session.modeleFamille)
    }
}

/// Possède son propre chemin pour qu'une notification ouvre directement la bonne rubrique.
private struct ListeDesEnfants: View {
    @ObservedObject var session: SessionDeTravail
    @ObservedObject var famille: ModeleFamille
    @State private var routeDemandee: RouteEnfant?

    var body: some View {
        AvecEnfant(famille: famille) { _ in
            List(famille.enfants ?? []) { enfant in
                NavigationLink(value: RouteEnfant(enfant: enfant.id)) {
                    VStack(alignment: .leading, spacing: 4) {
                        Text(enfant.student.displayName).font(.headline)
                        if let classe = enfant.classe {
                            Text(classe.displayName).font(.subheadline).foregroundStyle(.secondary)
                        }
                        AlertesEnfant(enfant: enfant)
                    }
                    .padding(.vertical, 4)
                    .accessibilityElement(children: .combine)
                }
            }
            .listStyle(.plain)
            .refreshable { await Task { await famille.charger() }.value }
        }
        .navigationTitle("Enfants")
        .navigationDestination(for: RouteEnfant.self) { DestinationEnfant(session: session, route: $0) }
        .navigationDestination(isPresented: Binding(
            get: { routeDemandee != nil }, set: { if !$0 { routeDemandee = nil } }
        )) {
            if let routeDemandee { DestinationEnfant(session: session, route: routeDemandee) }
        }
        .onAppear { suivre(session.destination) }
        .onChange(of: session.destination) { suivre($0) }
    }

    private func suivre(_ destination: DestinationNotification?) {
        guard let destination else { return }
        switch destination {
        case .bulletins(let enfant): routeDemandee = RouteEnfant(enfant: enfant, rubrique: .bulletins)
        case .notes(let enfant): routeDemandee = RouteEnfant(enfant: enfant, rubrique: .notes)
        case .presences(let enfant): routeDemandee = RouteEnfant(enfant: enfant, rubrique: .presences)
        case .finances(let enfant): routeDemandee = RouteEnfant(enfant: enfant, rubrique: .finances)
        case .emploiDuTemps(let enfant): routeDemandee = RouteEnfant(enfant: enfant, rubrique: .emploiDuTemps)
        }
        session.destination = nil
    }
}

struct AlertesEnfant: View {
    let enfant: Enfant

    var body: some View {
        if let alertes = enfant.alerts {
            if alertes.facturesEnRetard > 0 {
                StatutEnLigne(
                    texte: Pluriel.texte(alertes.facturesEnRetard, "facture") + " en retard", ton: .alerte, symbole: "clock"
                )
            }
            if alertes.absences30Jours > 0 {
                StatutEnLigne(texte: Pluriel.texte(alertes.absences30Jours, "absence") + " en 30 jours")
            }
        }
    }
}

struct DossierEnfantView: View {
    @ObservedObject var famille: ModeleFamille
    let id: UUID

    var body: some View {
        List {
            if let enfant = famille.enfant(id) {
                Section {
                    LabeledContent("Classe", value: enfant.classe?.displayName ?? "Non inscrit")
                    if let annee = enfant.year { LabeledContent("Année scolaire", value: annee.name) }
                    if let matricule = enfant.student.matricule {
                        LabeledContent("Matricule") { Text(matricule).font(.body.monospaced()) }
                    }
                }
            }
            Section {
                ForEach(RubriqueEnfant.allCases, id: \.self) { rubrique in
                    NavigationLink(value: RouteEnfant(enfant: id, rubrique: rubrique)) {
                        Label(rubrique.libelle, systemImage: rubrique.symbole)
                    }
                }
            }
        }
        .navigationTitle(famille.enfant(id)?.student.displayName ?? "Dossier")
        .navigationBarTitleDisplayMode(.inline)
    }
}
