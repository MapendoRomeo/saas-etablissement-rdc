import QuickLook
import SaasKit
import SwiftUI

/// Télécharge un document puis l'ouvre dans la visionneuse du système (QuickLook).
@MainActor
final class LecteurDocument: ObservableObject {
    @Published var url: URL? {
        // Visionneuse refermée : un bulletin ou une fiche de paie n'a plus à rester sur l'appareil.
        didSet { if let ancienne = oldValue, ancienne != url { Documents.effacer(ancienne) } }
    }
    @Published var erreur: String?
    @Published private(set) var enCours: DocumentDistant?

    private let service: ServiceDocuments

    init(service: ServiceDocuments) { self.service = service }

    func ouvrir(_ document: DocumentDistant, nom: String) async {
        guard enCours == nil else { return }
        enCours = document
        defer { enCours = nil }
        do {
            url = try Documents.enregistrer(try await service.telecharger(document, nom: nom))
        } catch {
            guard ErreurApi.depuis(error) != .annulee else { return }
            erreur = MessagesErreur.texte(error)
        }
    }
}

struct BoutonDocument<Contenu: View>: View {
    @ObservedObject var lecteur: LecteurDocument
    let document: DocumentDistant
    let nom: String
    @ViewBuilder let contenu: Contenu

    var body: some View {
        Button { Task { await lecteur.ouvrir(document, nom: nom) } } label: {
            HStack(spacing: 8) {
                contenu.foregroundStyle(.primary)
                Spacer(minLength: 8)
                if lecteur.enCours == document {
                    ProgressView()
                } else {
                    Image(systemName: "doc.text.magnifyingglass")
                        .foregroundStyle(Color.accentColor)
                        .accessibilityHidden(true)
                }
            }
            .contentShape(Rectangle())
        }
        .disabled(lecteur.enCours != nil)
        .accessibilityHint("Ouvre le document")
    }
}

extension View {
    func visionneuse(_ lecteur: LecteurDocument) -> some View {
        modifier(Visionneuse(lecteur: lecteur))
    }
}

private struct Visionneuse: ViewModifier {
    @ObservedObject var lecteur: LecteurDocument

    func body(content: Content) -> some View {
        content
            .quickLookPreview($lecteur.url)
            .alert("Document indisponible", isPresented: Binding(
                get: { lecteur.erreur != nil }, set: { if !$0 { lecteur.erreur = nil } }
            )) {
                Button("Fermer", role: .cancel) {}
            } message: {
                Text(lecteur.erreur ?? "")
            }
    }
}
