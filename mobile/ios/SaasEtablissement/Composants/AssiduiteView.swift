import SaasKit
import SwiftUI

/// Absences et retards d'un élève sur l'année ou sur des dates choisies : pour sa famille
/// (UX-PAR-03) et pour l'équipe (UX-ATT-06).
struct AssiduiteView<Entete: View>: View {
    private let lire: (PlageAssiduite) -> Ressource<HistoriquePresences>
    private let horsLigne: String?
    private let entete: Entete
    @StateObject private var chargeur: Chargeur<HistoriquePresences>
    @State private var plage = PlageAssiduite.annee
    @State private var choixDesDates = false
    @Environment(\.ouverturesDeNotification) private var ouvertures

    init(
        horsLigne: String? = nil, lire: @escaping (JourCalendaire?, JourCalendaire?) -> Ressource<HistoriquePresences>,
        @ViewBuilder entete: () -> Entete
    ) {
        let selon: (PlageAssiduite) -> Ressource<HistoriquePresences> = { plage in
            let bornes = plage.bornes(aujourdHui: JourCalendaire(date: Date()))
            return lire(bornes.du, bornes.au)
        }
        self.lire = selon
        self.horsLigne = horsLigne
        self.entete = entete()
        _chargeur = StateObject(wrappedValue: Chargeur(selon(.annee)))
    }

    var body: some View {
        VueChargee(chargeur: chargeur, horsLigne: horsLigne) { historique in
            List {
                entete
                Section(titre) {
                    if let taux = historique.summary.rate {
                        LabeledContent("Taux de présence", value: FormatPourcentage.texte(taux.valeur))
                    }
                    let (sansMotif, avecMotif) = (historique.summary.nonJustifiees, historique.summary.justifiees)
                    LabeledContent(sansMotif.intitule, value: sansMotif.valeur)
                    LabeledContent(avecMotif.intitule, value: avecMotif.valeur)
                    LabeledContent("Retards", value: String(historique.summary.late))
                }
                Section {
                    if historique.absencesEtRetards.isEmpty {
                        Text("Aucune absence ni retard.").foregroundStyle(.secondary)
                    }
                    ForEach(Array(historique.absencesEtRetards.enumerated()), id: \.offset) { _, evenement in
                        LigneAssiduite(evenement: evenement)
                    }
                } header: {
                    Text("Détail")
                } footer: {
                    if let explication = historique.horsTotal { Text(explication) }
                }
            }
        }
        .toolbar {
            ToolbarItem(placement: .primaryAction) {
                Menu {
                    Button("Toute l’année") { plage = .annee }
                    Button("30 derniers jours") { plage = .trenteJours }
                    Button("Choisir les dates") { choixDesDates = true }
                } label: {
                    Label("Période", systemImage: "calendar")
                }
            }
        }
        .sheet(isPresented: $choixDesDates) { ChoixDesDates { plage = $0 } }
        .onChange(of: ouvertures) { _ in choixDesDates = false }
        .onChange(of: plage) { nouvelle in Task { await chargeur.remplacer(par: lire(nouvelle)) } }
    }

    private var titre: String {
        switch plage {
        case .annee: return "Toute l’année"
        case .trenteJours: return "30 derniers jours"
        case .dates:
            let bornes = plage.bornes(aujourdHui: JourCalendaire(date: Date()))
            return "Du \(bornes.du?.court ?? "") au \(bornes.au?.court ?? "")"
        }
    }
}

private struct ChoixDesDates: View {
    let choisir: (PlageAssiduite) -> Void
    @Environment(\.dismiss) private var fermer
    @State private var du = JourCalendaire(date: Date()).ajoutant(jours: -6).midi
    @State private var au = Date()

    var body: some View {
        NavigationStack {
            Form {
                DatePicker("Du", selection: $du, in: ...Date(), displayedComponents: .date)
                DatePicker("Au", selection: $au, in: ...Date(), displayedComponents: .date)
                BoutonPrincipal(titre: "Afficher ces dates") {
                    choisir(.dates(du: JourCalendaire(date: du), au: JourCalendaire(date: au)))
                    fermer()
                }
            }
            .navigationTitle("Choisir les dates")
            .navigationBarTitleDisplayMode(.inline)
            .toolbar { ToolbarItem(placement: .cancellationAction) { Button("Annuler") { fermer() } } }
        }
        .presentationDetents([.medium, .large])
    }
}

struct LigneAssiduite: View {
    let evenement: HistoriquePresences.Evenement

    var body: some View {
        VStack(alignment: .leading, spacing: 4) {
            Text(evenement.date.titre)
            StatutEnLigne(
                texte: evenement.texte, ton: evenement.status.ton,
                symbole: evenement.status == .justifie ? "checkmark.circle" : "exclamationmark.circle"
            )
            Text(evenement.moment).font(.subheadline).foregroundStyle(.secondary)
            if let remarque = evenement.note, !remarque.isEmpty { Text(remarque).font(.subheadline) }
        }
        .accessibilityElement(children: .combine)
    }
}
