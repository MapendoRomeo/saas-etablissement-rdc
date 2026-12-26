import SwiftUI

/// Pastille d'une personne : ses initiales sur une couleur qui lui reste. Elle aide à retrouver
/// une ligne ; le nom est toujours écrit à côté, donc VoiceOver l'ignore.
struct Initiales: View {
    enum Taille: CGFloat {
        /// Dans une ligne déjà étroite, à côté du statut d'un appel.
        case serree = 32
        case ligne = 40
        case fiche = 72
    }

    let nom: String
    private let police: Font
    @ScaledMetric private var cote: CGFloat

    init(nom: String, taille: Taille = .ligne) {
        self.nom = nom
        police = taille == .fiche ? .title : .subheadline
        _cote = ScaledMetric(wrappedValue: taille.rawValue, relativeTo: .body)
    }

    private var lettres: String {
        let mots = nom.split(separator: " ")
        let premiere = mots.first?.prefix(1) ?? ""
        let derniere = mots.count > 1 ? (mots.last?.prefix(1) ?? "") : ""
        return (premiere + derniere).uppercased()
    }

    var body: some View {
        let aplat = Aplat.de(nom)
        Text(lettres)
            .font(police.weight(.semibold))
            .foregroundStyle(aplat.encre)
            .frame(width: cote, height: cote)
            .background(aplat.fond, in: Circle())
            .accessibilityHidden(true)
    }
}
