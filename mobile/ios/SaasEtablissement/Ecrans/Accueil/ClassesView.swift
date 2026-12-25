import SaasKit
import SwiftUI

struct ClassesView: View {
    @EnvironmentObject private var session: SessionDeTravail

    var body: some View {
        ListeDesClasses(service: session.scolarite)
            .safeAreaInset(edge: .top, spacing: 0) {
                if session.ecrans.contains(.rechercheEleves) {
                    AccesEnTete(titre: "Chercher un élève", symbole: "magnifyingglass") {
                        RechercheElevesView(service: session.scolarite)
                    }
                }
            }
            .navigationTitle("Classes")
            .navigationDestination(for: ReferenceClasse.self) { ClasseView(session: session, classe: $0) }
    }
}

private struct ListeDesClasses: View {
    @StateObject private var chargeur: Chargeur<[Classe]>
    @State private var recherche = ""

    init(service: ServiceScolarite) {
        _chargeur = StateObject(wrappedValue: Chargeur(service.classes()))
    }

    var body: some View {
        VueChargee(chargeur: chargeur) { classes in
            let visibles = classes.filter { recherche.isEmpty || $0.displayName.localizedStandardContains(recherche) }
            if classes.isEmpty {
                EtatVide(phrase: "Aucune classe ne vous est accessible pour cette année.", symbole: "person.3")
            } else if visibles.isEmpty {
                EtatVide(phrase: "Aucune classe ne correspond.", action: ("Effacer la recherche", { recherche = "" }))
            } else {
                List(visibles) { classe in
                    NavigationLink(value: classe.reference) {
                        VStack(alignment: .leading, spacing: 4) {
                            Text(classe.displayName).font(.headline)
                            Text(detail(classe)).font(.subheadline).foregroundStyle(.secondary)
                        }
                        .padding(.vertical, 4)
                    }
                }
                .listStyle(.plain)
            }
        }
        .searchable(text: $recherche, prompt: "Rechercher une classe")
    }

    private func detail(_ classe: Classe) -> String {
        [classe.studentCount.map { Pluriel.texte($0, "élève") }, classe.homeroomTeacher.map { "titulaire \($0.displayName)" }]
            .compactMap { $0 }
            .joined(separator: " · ")
    }
}

private struct ClasseView: View {
    let classe: ReferenceClasse
    private let session: SessionDeTravail
    @StateObject private var chargeur: Chargeur<[EleveInscrit]>
    @State private var recherche = ""

    init(session: SessionDeTravail, classe: ReferenceClasse) {
        self.session = session
        self.classe = classe
        _chargeur = StateObject(wrappedValue: Chargeur(session.presences.eleves(classe: classe.id)))
    }

    var body: some View {
        VueChargee(chargeur: chargeur) { eleves in
            let visibles = eleves.filter { recherche.isEmpty || $0.student.displayName.localizedStandardContains(recherche) }
            List {
                if session.profil?.aLeModule("timetable") ?? true {
                    Section {
                        NavigationLink("Emploi du temps") {
                            EmploiDuTempsView(ressource: session.scolarite.emploiDuTemps(classe: classe.id), montrerClasse: false)
                        }
                    }
                }
                Section(Pluriel.texte(eleves.count, "élève")) {
                    ForEach(visibles) { eleve in
                        HStack(spacing: 12) {
                            Initiales(nom: eleve.student.displayName)
                            VStack(alignment: .leading, spacing: 4) {
                                Text(eleve.student.displayName)
                                if let matricule = eleve.student.matricule {
                                    Text(matricule).font(.footnote.monospacedDigit()).foregroundStyle(.secondary)
                                }
                            }
                        }
                        .accessibilityElement(children: .combine)
                    }
                    if visibles.isEmpty {
                        Text(eleves.isEmpty ? "Aucun élève n’est inscrit dans cette classe." : "Aucun élève ne correspond.")
                            .foregroundStyle(.secondary)
                    }
                }
            }
        }
        .searchable(text: $recherche, prompt: "Rechercher un élève")
        .navigationTitle(classe.displayName)
        .navigationBarTitleDisplayMode(.inline)
    }
}
