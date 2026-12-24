import SaasKit
import SwiftUI

/// UX-PAR-01 : l'essentiel d'un enfant. Changer d'enfant recharge tout l'écran.
struct AccueilFamilleView: View {
    @EnvironmentObject private var session: SessionDeTravail

    var body: some View {
        AvecEnfant(famille: session.modeleFamille) { enfant in
            ResumeEnfant(session: session, famille: session.modeleFamille, enfant: enfant)
                .id(enfant.id)
        }
        .navigationTitle("Accueil")
        .navigationDestination(for: RouteEnfant.self) { DestinationEnfant(session: session, route: $0) }
    }
}

/// Quatre lignes, dont trois arrivent avec la liste des enfants : sur un réseau lent, l'écran
/// ne demande qu'une réponse de plus, l'emploi du temps.
private struct ResumeEnfant: View {
    @ObservedObject var session: SessionDeTravail
    @ObservedObject var famille: ModeleFamille
    let enfant: Enfant
    @StateObject private var emploi: Chargeur<EmploiDuTemps>
    private let jour = JourCalendaire(date: Date())

    init(session: SessionDeTravail, famille: ModeleFamille, enfant: Enfant) {
        self.session = session
        self.famille = famille
        self.enfant = enfant
        _emploi = StateObject(wrappedValue: Chargeur(session.famille.emploiDuTemps(enfant: enfant.id)))
    }

    var body: some View {
        List {
            Section { SelecteurEnfant(famille: famille, enfant: enfant) }
            Section {
                LigneResume(enfant: enfant, rubrique: .bulletins, libelle: "Dernier bulletin") { dernierBulletin }
                LigneResume(enfant: enfant, rubrique: .presences, libelle: "Assiduité, 30 derniers jours") { assiduite }
                LigneResume(enfant: enfant, rubrique: .emploiDuTemps, libelle: "Prochain cours") { prochainCours }
                if enfant.financesAccessibles {
                    LigneResume(enfant: enfant, rubrique: .finances, libelle: "Solde dû") { soldes }
                }
            }
        }
        .task { await emploi.charger() }
        .refreshable {
            await Task {
                await famille.charger()
                await emploi.charger()
            }.value
        }
        .safeAreaInset(edge: .top, spacing: 0) {
            if famille.provientDuCache, let date = famille.misAJourLe {
                Bandeau(ton: .alerte, symbole: "wifi.slash", phrase: "Données du \(FormatDate.courtAvecHeure(date)).")
            }
        }
    }

    @ViewBuilder
    private var dernierBulletin: some View {
        if let bulletin = enfant.latestReportCard {
            Text([bulletin.titre, bulletin.resultat].compactMap { $0 }.joined(separator: " · "))
        } else {
            Text("Aucun bulletin publié")
        }
        if let nouveaux = enfant.alerts?.bulletinsNonLus, nouveaux > 0 {
            StatutEnLigne(texte: Pluriel.texte(nouveaux, "bulletin") + " à lire", ton: .info, symbole: "doc.text")
        }
    }

    @ViewBuilder
    private var assiduite: some View {
        if let alertes = enfant.alerts {
            Text(
                Pluriel.texte(alertes.absences30Jours, "absence non justifiée", "absences non justifiées")
                    + " · " + Pluriel.texte(alertes.retards30Jours, "retard")
            )
        } else {
            Text("Non communiquée")
        }
    }

    @ViewBuilder
    private var prochainCours: some View {
        if let semaine = emploi.valeur {
            if let prochain = semaine.prochainCours(jour: jour, heure: HeureLocale(date: Date())) {
                Text(prochain.cours.subject.name)
                Text((prochain.jour == jour ? "" : prochain.jour.titre + " · ") + prochain.cours.horaire)
                    .font(.subheadline)
                    .foregroundStyle(.secondary)
            } else {
                Text("Aucun cours programmé")
            }
        } else if let erreur = emploi.erreur {
            Text(MessagesErreur.texte(erreur)).font(.subheadline).foregroundStyle(.secondary)
        } else {
            Text("Chargement…").foregroundStyle(.secondary)
        }
    }

    /// Une devise par ligne, sans total : elles ne s'additionnent pas. Seul un retard est coloré.
    @ViewBuilder
    private var soldes: some View {
        let dus = (enfant.balances ?? []).filter { $0.balanceMinor > 0 }
        if dus.isEmpty { Text("Aucun solde dû") }
        ForEach(dus) { solde in
            Text(solde.montant.texte).accessibilityLabel(solde.montant.texteAccessible)
            if solde.overdueMinor > 0 {
                Text("Dont \(solde.enRetard.texte) en retard").font(.subheadline).foregroundStyle(TonStatut.alerte.texte)
            }
        }
    }
}

/// Libellé, valeur, chevron.
private struct LigneResume<Valeur: View>: View {
    let enfant: Enfant
    let rubrique: RubriqueEnfant
    let libelle: String
    @ViewBuilder let valeur: () -> Valeur

    var body: some View {
        NavigationLink(value: RouteEnfant(enfant: enfant.id, rubrique: rubrique)) {
            VStack(alignment: .leading, spacing: 4) {
                Text(libelle).font(.subheadline).foregroundStyle(.secondary)
                valeur()
            }
            .monospacedDigit()
            .padding(.vertical, 4)
        }
    }
}

/// Soldes par devise, jamais additionnés entre eux.
struct SoldesView: View {
    let totaux: [FinancesEnfant.Total]

    var body: some View {
        if totaux.isEmpty {
            Text("Aucune facture.").foregroundStyle(.secondary)
        } else {
            VStack(alignment: .leading, spacing: 8) {
                ForEach(totaux) { total in
                    VStack(alignment: .leading, spacing: 4) {
                        Text(total.solde.unitesMineures > 0 ? "Solde dû" : "Solde")
                            .font(.subheadline).foregroundStyle(.secondary)
                        Text(total.solde.texte)
                            .font(.headline.monospacedDigit())
                            .accessibilityLabel(total.solde.texteAccessible)
                        if total.overdueMinor > 0 {
                            StatutEnLigne(texte: "Dont \(total.enRetard.texte) en retard", ton: .alerte, symbole: "clock")
                        }
                    }
                }
            }
        }
    }
}
