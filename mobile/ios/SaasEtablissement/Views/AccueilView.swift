import SwiftUI

/// Écran d'accueil minimal du squelette (sprint S1 — EN-01-01).
/// Les parcours réels seront livrés au fil des sprints (US-22-*).
struct AccueilView: View {
    var body: some View {
        VStack(alignment: .leading, spacing: 12) {
            Text("SaaS de gestion d'établissements scolaires")
                .font(.system(size: 32, weight: .semibold))
                .foregroundStyle(DesignTokens.neutral950)
                .accessibilityAddTraits(.isHeader)

            Text("Le socle iOS est en place (sprint S1 — EN-01-01). Les parcours mobiles seront livrés au fil des sprints.")
                .font(.system(size: 16))
                .foregroundStyle(DesignTokens.neutral700)
        }
        .padding(24)
        .frame(maxWidth: .infinity, maxHeight: .infinity, alignment: .center)
        .background(DesignTokens.neutral50)
    }
}

#Preview {
    AccueilView()
}
