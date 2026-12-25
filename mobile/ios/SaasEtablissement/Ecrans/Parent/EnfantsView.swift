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
                    HStack(alignment: .top, spacing: 12) {
                        Initiales(nom: enfant.student.displayName)
                        VStack(alignment: .leading, spacing: 4) {
                            Text(enfant.student.displayName).font(.headline)
                            if let classe = enfant.classe {
                                Text(classe.displayName).font(.subheadline).foregroundStyle(.secondary)
                            }
                            AlertesEnfant(enfant: enfant)
                        }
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

    /// Une notification collective ne désigne aucun enfant : on ouvre celui qui est affiché.
    private func suivre(_ destination: DestinationNotification?) {
        guard let destination else { return }
        if let enfant = destination.enfant ?? famille.enfant?.id {
            routeDemandee = RouteEnfant(enfant: enfant, rubrique: RubriqueEnfant(destination.rubrique))
        }
        session.destination = nil
    }
}

struct AlertesEnfant: View {
    let enfant: Enfant

    var body: some View {
        if let alertes = enfant.alerts {
            if let factures = alertes.facturesEnRetard, factures > 0 {
                StatutEnLigne(texte: Pluriel.texte(factures, "facture") + " en retard", ton: .alerte, symbole: "clock")
            }
            if alertes.absences30Jours > 0 {
                StatutEnLigne(
                    texte: Pluriel.texte(alertes.absences30Jours, "absence non justifiée", "absences non justifiées") + " en 30 jours"
                )
            }
        }
    }
}

struct DossierEnfantView: View {
    @ObservedObject var famille: ModeleFamille
    let id: UUID
    /// L'école a souscrit le module Documents.
    let documents: Bool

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
                ForEach(RubriqueEnfant.accessibles(famille.enfant(id), documents: documents), id: \.self) { rubrique in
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
