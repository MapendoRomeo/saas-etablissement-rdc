import SaasKit
import SwiftUI

/// UX-ATT-06 : la classe, les documents et l'assiduité d'un élève, pour la direction et la surveillance.
struct FicheEleveView: View {
    @ObservedObject var session: SessionDeTravail
    let eleve: ReferenceEleve
    let classe: ReferenceClasse?
    @State private var depot = false

    var body: some View {
        AssiduiteView(
            horsLigne: "L’assiduité d’un élève n’est pas gardée sur cet appareil. Connectez-vous à Internet pour la lire.",
            lire: { session.presences.historique(eleve: eleve.id, du: $0, au: $1) }
        ) {
            Section {
                IdentiteEleve(eleve: eleve, classe: classe, photos: session.photos)
            }
        }
        // Hors de la liste : avant la rentrée, l'assiduité ne se lit pas encore, et c'est là que les papiers arrivent.
        .safeAreaInset(edge: .top, spacing: 0) { if session.ecrans.contains(.documents) { dossier } }
        .navigationTitle(eleve.displayName)
        .navigationBarTitleDisplayMode(.inline)
        .sheet(isPresented: $depot) { DepotDocumentView(session: session, sujet: sujet) }
    }

    private var sujet: SujetDeDocument { SujetDeDocument(eleve) }

    private var dossier: some View {
        VStack(spacing: 0) {
            AccesEnTete(titre: "Documents", symbole: "folder") { DocumentsView(session: session, sujet: sujet) }
            if session.profil?.deposeDesDocuments(pour: sujet) == true {
                Button { depot = true } label: {
                    Label("Ajouter un document", systemImage: "plus")
                        .frame(maxWidth: .infinity, minHeight: Mesure.cibleTactile, alignment: .leading)
                        .contentShape(Rectangle())
                }
                .padding(.horizontal, Mesure.marge)
                .background(Color(uiColor: .systemBackground))
            }
        }
        .partieFixe()
    }
}

/// Photo, classe et matricule ; l'un sous l'autre aux grandes tailles de texte.
struct IdentiteEleve: View {
    let eleve: ReferenceEleve
    let classe: ReferenceClasse?
    let photos: PhotosDesEleves
    @Environment(\.dynamicTypeSize) private var taille

    var body: some View {
        let disposition = taille.isAccessibilitySize
            ? AnyLayout(VStackLayout(alignment: .leading, spacing: 12))
            : AnyLayout(HStackLayout(spacing: 16))
        disposition {
            VignetteEleve(eleve: eleve.id, nom: eleve.displayName, photos: photos, taille: .fiche)
            VStack(alignment: .leading, spacing: 4) {
                Text(eleve.displayName).font(.headline)
                Text(classe?.displayName ?? "Sans classe")
                if let matricule = eleve.matricule {
                    Text(matricule).font(.subheadline.monospacedDigit()).foregroundStyle(.secondary)
                }
            }
        }
        .accessibilityElement(children: .combine)
    }
}
