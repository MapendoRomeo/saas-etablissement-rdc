import SaasKit
import SwiftUI

struct EnfantsView: View {
    @EnvironmentObject private var session: SessionDeTravail

    var body: some View {
        ListeDesEnfants(session: session, famille: session.modeleFamille)
    }
}

private struct ListeDesEnfants: View {
    @ObservedObject var session: SessionDeTravail
    @ObservedObject var famille: ModeleFamille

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
                            AlertesEnfant(enfant: enfant, profil: session.profil)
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
        .modifier(DossierDemande(session: session))
    }
}

/// Ouvre la rubrique que désigne une notification, par-dessus l'écran d'un onglet.
struct DossierDemande: ViewModifier {
    @ObservedObject var session: SessionDeTravail
    @Environment(\.dossierDemande) private var demande
    @State private var route: RouteEnfant?
    @State private var suivie = false

    func body(content: Content) -> some View {
        content
            .navigationDestination(isPresented: Binding(get: { route != nil }, set: { if !$0 { route = nil } })) {
                if let route { DestinationEnfant(session: session, route: route) }
            }
            .onAppear {
                // Une fois par page neuve : en refermant le dossier, on retrouve cet écran.
                guard !suivie else { return }
                suivie = true
                route = demande
            }
    }
}

struct AlertesEnfant: View {
    let enfant: Enfant
    let profil: ProfilUtilisateur?

    var body: some View {
        if let alertes = enfant.alerts {
            if let factures = alertes.facturesEnRetard, factures > 0, profil?.aLeModule("finance") ?? true {
                StatutEnLigne(texte: Pluriel.texte(factures, "facture") + " en retard", ton: .alerte, symbole: "clock")
            }
            if alertes.absences30Jours > 0, let absences = enfant.absences, profil?.aLeModule("attendance") ?? true {
                StatutEnLigne(texte: "En 30 jours : \(absences.texte)")
            }
        }
    }
}

struct DossierEnfantView: View {
    @ObservedObject var session: SessionDeTravail
    @ObservedObject var famille: ModeleFamille
    let id: UUID

    var body: some View {
        let rubriques = RubriqueEnfant.accessibles(famille.enfant(id), session.profil)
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
                ForEach(rubriques, id: \.self) { LienDeRubrique(enfant: id, rubrique: $0) }
                if rubriques.isEmpty { AucuneRubrique() }
            }
        }
        .navigationTitle(famille.enfant(id)?.student.displayName ?? "Dossier")
        .navigationBarTitleDisplayMode(.inline)
    }
}

/// L'école n'a que les modules de base : rien d'un élève ne se lit ici.
struct AucuneRubrique: View {
    var body: some View {
        Text("L’école ne publie encore rien dans l’application. Adressez-vous à son secrétariat.").foregroundStyle(.secondary)
    }
}

struct LienDeRubrique: View {
    let enfant: UUID
    let rubrique: RubriqueEnfant

    var body: some View {
        NavigationLink(value: RouteEnfant(enfant: enfant, rubrique: rubrique)) {
            Label(rubrique.libelle, systemImage: rubrique.symbole)
        }
    }
}
