import SaasKit
import SwiftUI

/// Appels du jour : une ligne par classe accessible, avec son état.
struct PresencesView: View {
    @EnvironmentObject private var session: SessionDeTravail
    @State private var jour = JourCalendaire(date: Date())

    var body: some View {
        ListeDesAppels(session: session, jour: jour)
            .id(jour)
            .navigationTitle("Présences")
            .toolbar {
                ToolbarItem(placement: .primaryAction) {
                    DatePicker(
                        "Jour de l’appel",
                        selection: Binding(get: { jour.midi }, set: { jour = JourCalendaire(date: $0) }),
                        in: ...Date(),
                        displayedComponents: .date
                    )
                    .labelsHidden()
                }
            }
            .navigationDestination(for: RouteAppel.self) { AppelView(session: session, route: $0) }
    }
}

struct RouteAppel: Hashable {
    let classe: ReferenceClasse
    let jour: JourCalendaire
    /// Feuille existante, pour un compte qui consulte sans pouvoir saisir.
    let feuille: UUID?
}

private struct ListeDesAppels: View {
    @ObservedObject var session: SessionDeTravail
    let jour: JourCalendaire
    @StateObject private var chargeur: Chargeur<JourneeAppels>

    init(session: SessionDeTravail, jour: JourCalendaire) {
        self.session = session
        self.jour = jour
        _chargeur = StateObject(wrappedValue: Chargeur(session.presences.journee(jour)))
    }

    var body: some View {
        VueChargee(chargeur: chargeur) { journee in
            if journee.classes.isEmpty {
                EtatVide(phrase: "Aucune classe ne vous est confiée pour l’appel.", symbole: "checklist")
            } else {
                List(journee.classes) { classe in
                    NavigationLink(value: RouteAppel(classe: classe.classe, jour: jour, feuille: classe.session?.id)) {
                        LigneAppelDuJour(classe: classe, enAttente: enAttente(classe))
                    }
                }
                .listStyle(.plain)
            }
        }
        .safeAreaInset(edge: .top, spacing: 0) {
            Text(jour.titre)
                .font(.subheadline)
                .foregroundStyle(.secondary)
                .frame(maxWidth: .infinity, alignment: .leading)
                .padding(.horizontal, Mesure.marge)
                .padding(.vertical, 8)
                .background(Color(uiColor: .systemBackground))
        }
    }

    private func enAttente(_ classe: ClasseDuJour) -> Bool {
        let seance = SeanceAppel.journaliere(classe: classe.id, date: jour)
        return session.etatFile.transmissions.contains { $0.seance == seance }
            || session.etatFile.enAttente.contains { saisie in
                if case .presence(let presence) = saisie.contenu { return presence.seance == seance }
                return false
            }
    }
}

struct LigneAppelDuJour: View {
    let classe: ClasseDuJour
    let enAttente: Bool

    var body: some View {
        VStack(alignment: .leading, spacing: 4) {
            Text(classe.classe.displayName).font(.headline)
            HStack(spacing: 8) {
                Text(Pluriel.texte(classe.studentCount, "élève"))
                    .font(.subheadline)
                    .foregroundStyle(.secondary)
                statut
            }
        }
        .padding(.vertical, 4)
        .accessibilityElement(children: .combine)
    }

    @ViewBuilder
    private var statut: some View {
        if enAttente {
            StatutEnLigne(texte: "À synchroniser", ton: .alerte, symbole: "arrow.triangle.2.circlepath")
        } else if let session = classe.session, session.status != .ouverte {
            StatutEnLigne(texte: "\(Pluriel.texte(session.absent, "absent")), \(Pluriel.texte(session.late, "retard"))")
        } else {
            StatutEnLigne(texte: "Appel à faire", ton: .alerte, symbole: "clock")
        }
    }
}
