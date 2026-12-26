import SaasKit
import SwiftUI

/// UX-TTB-01 : la semaine d'un enseignant ou d'une salle, pour la direction. Celle d'une classe
/// s'ouvre depuis la classe.
struct EmploisConsultablesView: View {
    private enum Vue: Hashable { case enseignants, salles }

    private let service: ServiceScolarite
    @StateObject private var chargeur: Chargeur<EmploisConsultables>
    @State private var vue = Vue.enseignants
    @State private var recherche = ""

    init(service: ServiceScolarite) {
        self.service = service
        _chargeur = StateObject(wrappedValue: Chargeur(service.emploisConsultables()))
    }

    var body: some View {
        VueChargee(chargeur: chargeur) { emplois in
            List {
                switch vue {
                case .enseignants:
                    lignes(emplois.teachers.map { ($0.id, $0.displayName) }, vide: "Aucun enseignant n’a encore de cours.") { un in
                        EmploiDuTempsView(ressource: service.emploiDuTemps(enseignant: un.id), titre: un.nom, montrerClasse: true)
                    }
                case .salles:
                    lignes(emplois.rooms.map { ($0.id, $0.name) }, vide: "Aucune salle n’est enregistrée.") { une in
                        EmploiDuTempsView(
                            ressource: service.emploiDuTemps(salle: une.id), titre: une.nom, montrerClasse: true, montrerEnseignant: true
                        )
                    }
                }
            }
            .listStyle(.plain)
        }
        .safeAreaInset(edge: .top, spacing: 0) {
            Picker("Emplois du temps", selection: $vue) {
                Text("Enseignants").tag(Vue.enseignants)
                Text("Salles").tag(Vue.salles)
            }
            .pickerStyle(.segmented)
            .padding(.horizontal, Mesure.marge)
            .padding(.vertical, 8)
            .background(Color(uiColor: .systemBackground))
        }
        .searchable(text: $recherche, prompt: "Nom de l’enseignant ou de la salle")
        .navigationTitle("Emplois du temps")
        .navigationBarTitleDisplayMode(.inline)
    }

    private typealias Ligne = (id: UUID, nom: String)

    @ViewBuilder
    private func lignes<Semaine: View>(
        _ tous: [Ligne], vide: String, @ViewBuilder semaine: @escaping (Ligne) -> Semaine
    ) -> some View {
        let visibles = tous.filter { recherche.isEmpty || $0.nom.localizedStandardContains(recherche) }
        if visibles.isEmpty {
            Text(tous.isEmpty ? vide : "Aucun nom ne correspond.").foregroundStyle(.secondary)
        }
        ForEach(visibles, id: \.id) { un in
            NavigationLink(un.nom) { semaine(un) }
        }
    }
}
