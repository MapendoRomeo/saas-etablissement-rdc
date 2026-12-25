import SaasKit
import SwiftUI

/// Recherche dans toute l'école, en consultation. Le serveur la limite au périmètre du compte.
struct RechercheElevesView: View {
    private let service: ServiceScolarite
    @StateObject private var chargeur: Chargeur<Page<EleveTrouve>>
    @State private var saisie = ""
    @State private var demandee = ""

    init(service: ServiceScolarite) {
        self.service = service
        _chargeur = StateObject(wrappedValue: Chargeur(service.eleves(recherche: "")))
    }

    var body: some View {
        VueChargee(
            chargeur: chargeur,
            horsLigne: "La recherche demande une connexion Internet. Une classe déjà ouverte se relit sans réseau."
        ) { page in
            if page.items.isEmpty {
                if demandee.isEmpty {
                    EtatVide(phrase: "Aucun élève n’est encore inscrit dans l’établissement.", symbole: "person.3")
                } else {
                    EtatVide(
                        phrase: "Aucun élève ne correspond à « \(demandee) ». Vérifiez l’orthographe ou essayez le matricule.",
                        symbole: "magnifyingglass", action: ("Effacer la recherche", { saisie = "" })
                    )
                }
            } else {
                List {
                    ForEach(page.items) { LigneEleveTrouve(eleve: $0) }
                    if page.aUneSuite {
                        Text("\(page.items.count) élèves affichés sur \(page.total). Précisez la recherche.")
                            .font(.subheadline)
                            .foregroundStyle(.secondary)
                    }
                }
                .listStyle(.plain)
            }
        }
        .searchable(text: $saisie, prompt: "Nom ou matricule")
        .autocorrectionDisabled()
        .task(id: saisie) { await chercher() }
        .navigationTitle("Chercher un élève")
        .navigationBarTitleDisplayMode(.inline)
    }

    /// Une frappe annule la précédente : la demande part quand la saisie s'arrête.
    private func chercher() async {
        let voulue = saisie.trimmingCharacters(in: .whitespaces)
        guard voulue != demandee else { return }
        try? await Task.sleep(nanoseconds: 350_000_000)
        guard !Task.isCancelled else { return }
        demandee = voulue
        await chargeur.remplacer(par: service.eleves(recherche: voulue))
    }
}

struct LigneEleveTrouve: View {
    let eleve: EleveTrouve

    var body: some View {
        HStack(spacing: 12) {
            Initiales(nom: eleve.displayName)
            VStack(alignment: .leading, spacing: 4) {
                Text(eleve.displayName)
                Text(eleve.detail).font(.subheadline.monospacedDigit()).foregroundStyle(.secondary)
            }
        }
        .accessibilityElement(children: .combine)
    }
}
