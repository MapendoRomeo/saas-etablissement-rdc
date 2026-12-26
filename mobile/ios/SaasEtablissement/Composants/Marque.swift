import SwiftUI

/// Signe et nom du produit, sur les écrans sans contenu scolaire.
struct Marque: View {
    @ScaledMetric(relativeTo: .title) private var cote: CGFloat = 40

    var body: some View {
        VStack(spacing: 8) {
            Image(systemName: "graduationcap.fill")
                .resizable()
                .scaledToFit()
                .frame(width: cote, height: cote)
                .foregroundStyle(Color.accentColor)
                .accessibilityHidden(true)
            Text("SaaS Établissement")
                .font(.headline)
        }
        .accessibilityElement(children: .combine)
    }
}
