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

private struct ResumeEnfant: View {
    @ObservedObject var session: SessionDeTravail
    @ObservedObject var famille: ModeleFamille
    let enfant: Enfant

    @StateObject private var bulletins: Chargeur<[Bulletin]>
    @StateObject private var presences: Chargeur<HistoriquePresences>
    @StateObject private var emploi: Chargeur<EmploiDuTemps>
    @StateObject private var finances: Chargeur<FinancesEnfant>
    private let jour = JourCalendaire(date: Date())

    init(session: SessionDeTravail, famille: ModeleFamille, enfant: Enfant) {
        self.session = session
        self.famille = famille
        self.enfant = enfant
        let jour = JourCalendaire(date: Date())
        let debutDuMois = JourCalendaire(annee: jour.annee, mois: jour.mois, jour: 1)
        _bulletins = StateObject(wrappedValue: Chargeur(session.famille.bulletins(enfant: enfant.id)))
        _presences = StateObject(wrappedValue: Chargeur(session.famille.presences(enfant: enfant.id, du: debutDuMois, au: jour)))
        _emploi = StateObject(wrappedValue: Chargeur(session.famille.emploiDuTemps(enfant: enfant.id)))
        _finances = StateObject(wrappedValue: Chargeur(session.famille.finances(enfant: enfant.id)))
    }

    var body: some View {
        List {
            Section { SelecteurEnfant(famille: famille, enfant: enfant) }

            Section("Dernier bulletin") {
                Bloc(chargeur: bulletins) { liste in
                    if let dernier = liste.first {
                        NavigationLink(value: RouteEnfant(enfant: enfant.id, rubrique: .bulletins)) {
                            VStack(alignment: .leading, spacing: 4) {
                                Text(dernier.titre).font(.headline)
                                if let resultat = dernier.resultat { Text(resultat).monospacedDigit() }
                            }
                        }
                    } else {
                        Text("Aucun bulletin publié.").foregroundStyle(.secondary)
                    }
                }
            }

            Section("Ce mois-ci") {
                Bloc(chargeur: presences) { historique in
                    NavigationLink(value: RouteEnfant(enfant: enfant.id, rubrique: .presences)) {
                        Text("Absences : \(historique.summary.absent + historique.summary.justified) · Retards : \(historique.summary.late)")
                            .monospacedDigit()
                    }
                }
            }

            Section("Prochain cours") {
                Bloc(chargeur: emploi) { semaine in
                    NavigationLink(value: RouteEnfant(enfant: enfant.id, rubrique: .emploiDuTemps)) {
                        if let prochain = semaine.prochainCours(jour: jour, heure: HeureLocale(date: Date())) {
                            VStack(alignment: .leading, spacing: 4) {
                                if prochain.jour != jour {
                                    Text(prochain.jour.titre).font(.subheadline).foregroundStyle(.secondary)
                                }
                                LigneCours(cours: prochain.cours, montrerClasse: false)
                            }
                        } else {
                            Text("Aucun cours programmé.").foregroundStyle(.secondary)
                        }
                    }
                }
            }

            Section("Situation financière") {
                Bloc(chargeur: finances) { finances in
                    NavigationLink(value: RouteEnfant(enfant: enfant.id, rubrique: .finances)) {
                        SoldesView(totaux: finances.currencyTotals)
                    }
                }
            }
        }
        .task { await charger() }
        .refreshable {
            await Task {
                await famille.charger()
                await charger()
            }.value
        }
        .safeAreaInset(edge: .top, spacing: 0) {
            if famille.provientDuCache, let date = famille.misAJourLe {
                Bandeau(ton: .alerte, symbole: "wifi.slash", phrase: "Données du \(FormatDate.courtAvecHeure(date)).")
            }
        }
    }

    private func charger() async {
        await bulletins.charger()
        await presences.charger()
        await emploi.charger()
        await finances.charger()
    }
}

/// Partie d'un écran qui se charge seule : son échec n'empêche pas de lire le reste.
private struct Bloc<Valeur: Sendable, Contenu: View>: View {
    @ObservedObject var chargeur: Chargeur<Valeur>
    @ViewBuilder let contenu: (Valeur) -> Contenu

    var body: some View {
        if let valeur = chargeur.valeur {
            contenu(valeur)
        } else if let erreur = chargeur.erreur {
            Text(MessagesErreur.texte(erreur)).font(.subheadline).foregroundStyle(.secondary)
            Button("Réessayer") { Task { await chargeur.charger() } }
        } else {
            Text("Chargement…").foregroundStyle(.secondary)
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
