import SwiftUI

/// Pastille d'une personne : ses initiales sur une couleur qui lui reste. Elle aide à retrouver
/// une ligne ; le nom est toujours écrit à côté, donc VoiceOver l'ignore.
struct Initiales: View {
    let nom: String
    @ScaledMetric(relativeTo: .body) private var cote: CGFloat = 40

    private var lettres: String {
        let mots = nom.split(separator: " ")
        let premiere = mots.first?.prefix(1) ?? ""
        let derniere = mots.count > 1 ? (mots.last?.prefix(1) ?? "") : ""
        return (premiere + derniere).uppercased()
    }

    var body: some View {
        let aplat = Aplat.de(nom)
        Text(lettres)
            .font(.subheadline.weight(.semibold))
            .foregroundStyle(aplat.encre)
            .frame(width: cote, height: cote)
            .background(aplat.fond, in: Circle())
            .accessibilityHidden(true)
    }
}
