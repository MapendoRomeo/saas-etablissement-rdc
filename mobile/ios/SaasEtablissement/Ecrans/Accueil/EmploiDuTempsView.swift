import SaasKit
import SwiftUI

/// Semaine de cours, un jour à la fois.
struct EmploiDuTempsView: View {
    let titre: String
    let montrerClasse: Bool
    let montrerEnseignant: Bool
    @StateObject private var chargeur: Chargeur<EmploiDuTemps>
    @State private var jour = JourCalendaire(date: Date()).jourDeSemaine

    init(
        ressource: Ressource<EmploiDuTemps>, titre: String = "Emploi du temps", montrerClasse: Bool, montrerEnseignant: Bool? = nil
    ) {
        self.titre = titre
        self.montrerClasse = montrerClasse
        self.montrerEnseignant = montrerEnseignant ?? !montrerClasse
        _chargeur = StateObject(wrappedValue: Chargeur(ressource))
    }

    var body: some View {
        VueChargee(chargeur: chargeur) { emploi in
            if emploi.entries.isEmpty {
                EtatVide(phrase: "Aucun emploi du temps n’est publié.", symbole: "calendar")
            } else {
                List {
                    Section {
                        ForEach(emploi.cours(duJour: jourAffiche(emploi))) { cours in
                            LigneCours(cours: cours, montrerClasse: montrerClasse, montrerEnseignant: montrerEnseignant)
                        }
                    } header: {
                        Picker("Jour", selection: Binding(get: { jourAffiche(emploi) }, set: { jour = $0 })) {
                            ForEach(emploi.joursOccupes, id: \.self) { numero in
                                Text(EmploiDuTemps.nomDuJour(numero).prefix(3))
                                    .accessibilityLabel(EmploiDuTemps.nomDuJour(numero))
                                    .tag(numero)
                            }
                        }
                        .pickerStyle(.segmented)
                        .textCase(nil)
                        .padding(.vertical, 8)
                    }
                }
                .listStyle(.plain)
            }
        }
        .navigationTitle(titre)
        .navigationBarTitleDisplayMode(.inline)
    }

    /// Un jour sans cours (le dimanche, souvent) ouvre le prochain jour qui en a.
    private func jourAffiche(_ emploi: EmploiDuTemps) -> Int {
        let jours = emploi.joursOccupes
        if jours.contains(jour) { return jour }
        return jours.first { $0 > jour } ?? jours.first ?? jour
    }
}

struct LigneCours: View {
    let cours: EmploiDuTemps.Cours
    var montrerClasse = false
    var montrerEnseignant = false

    /// Un cours est un aplat de la couleur de sa matière, la même que dans les notes et sur le site.
    var body: some View {
        let aplat = Aplat.matiere(cours.subject.name)
        VStack(alignment: .leading, spacing: 4) {
            Text(cours.subject.name).font(.headline)
            Text([cours.horaire, cours.room?.name].compactMap { $0 }.joined(separator: " · "))
                .font(.subheadline.monospacedDigit())
            if montrerClasse, let classe = cours.classe { Text(classe.displayName).font(.subheadline) }
            if montrerEnseignant, let enseignant = cours.teacher { Text(enseignant.displayName).font(.subheadline) }
        }
        .foregroundStyle(aplat.encre)
        .frame(maxWidth: .infinity, alignment: .leading)
        .padding(12)
        .background(aplat.fond, in: RoundedRectangle(cornerRadius: 16))
        .listRowSeparator(.hidden)
        .accessibilityElement(children: .combine)
    }
}
