import SaasKit
import SwiftUI
import UIKit

/// Marges et tailles partagées (direction-artistique § 4).
enum Mesure {
    static let marge: CGFloat = 16
    static let cibleTactile: CGFloat = 44
    static let colonneConnexion: CGFloat = 360
}

extension View {
    /// Bandeau ou barre qui reste en place au-dessus d'une liste. Aux plus grandes tailles de texte, elle
    /// prendrait tout l'écran d'un petit iPhone et cacherait la liste ; ses lignes, elles, grandissent sans limite.
    func partieFixe() -> some View { dynamicTypeSize(...DynamicTypeSize.accessibility1) }
}

/// Rien à montrer : une phrase qui dit pourquoi, et une action quand il y en a une.
struct EtatVide: View {
    let phrase: String
    var symbole: String?
    var action: (titre: String, effet: () -> Void)?

    var body: some View {
        VStack(spacing: 16) {
            if let symbole {
                Image(systemName: symbole)
                    .font(.title2)
                    .foregroundStyle(.secondary)
                    .accessibilityHidden(true)
            }
            Text(phrase)
                .font(.body)
                .foregroundStyle(.secondary)
                .multilineTextAlignment(.center)
            if let action {
                Button(action.titre, action: action.effet)
                    .buttonStyle(.bordered)
                    .frame(minHeight: Mesure.cibleTactile)
            }
        }
        .frame(maxWidth: Mesure.colonneConnexion)
        .padding(24)
        .frame(maxWidth: .infinity, maxHeight: .infinity)
    }
}

/// Échec du chargement d'un écran entier : la cause, la suite possible, la référence à copier.
struct EtatErreur: View {
    let erreur: ErreurApi
    let reessayer: () -> Void

    var body: some View {
        VStack(spacing: 16) {
            Image(systemName: erreur.estReseau ? "wifi.slash" : "exclamationmark.triangle")
                .font(.title2)
                .foregroundStyle(.secondary)
                .accessibilityHidden(true)
            Text(MessagesErreur.texte(erreur))
                .font(.body)
                .multilineTextAlignment(.center)
            Button("Réessayer", action: reessayer)
                .buttonStyle(.bordered)
                .frame(minHeight: Mesure.cibleTactile)
            if let reference {
                Button {
                    UIPasteboard.general.string = reference
                } label: {
                    Label("Copier la référence", systemImage: "doc.on.doc")
                }
                .font(.footnote)
                .frame(minHeight: Mesure.cibleTactile)
            }
        }
        .frame(maxWidth: Mesure.colonneConnexion)
        .padding(24)
        .frame(maxWidth: .infinity, maxHeight: .infinity)
    }

    private var reference: String? {
        switch erreur {
        case .refus(let refus) where refus.statut >= 500: return refus.reference
        case .illisible(_, let reference): return reference
        default: return nil
        }
    }
}

/// Lignes grises aux dimensions du contenu, immobiles, montrées seulement si l'attente dure.
struct Squelette: View {
    var lignes = 6
    @State private var visible = false

    var body: some View {
        List(0..<lignes, id: \.self) { _ in
            VStack(alignment: .leading, spacing: 8) {
                Text("Nom et prénom de l’élève")
                Text("Détail de la ligne").font(.subheadline)
            }
            .padding(.vertical, 4)
        }
        .listStyle(.plain)
        .redacted(reason: .placeholder)
        .opacity(visible ? 1 : 0)
        .accessibilityElement(children: .ignore)
        .accessibilityLabel("Chargement en cours")
        .task {
            try? await Task.sleep(nanoseconds: 300_000_000)
            visible = true
        }
    }
}

/// Bandeau d'état, un seul à la fois : icône, phrase, action éventuelle.
struct Bandeau: View {
    let ton: TonStatut
    let symbole: String
    let phrase: String
    var action: (titre: String, effet: () -> Void)?

    var body: some View {
        HStack(alignment: .firstTextBaseline, spacing: 8) {
            Image(systemName: symbole)
                .foregroundStyle(ton.texte)
                .accessibilityHidden(true)
            Text(phrase)
                .font(.footnote)
                .foregroundStyle(.primary)
                .frame(maxWidth: .infinity, alignment: .leading)
            if let action {
                Button(action.titre, action: action.effet)
                    .font(.footnote.weight(.semibold))
                    .frame(minHeight: Mesure.cibleTactile)
            }
        }
        .padding(.horizontal, Mesure.marge)
        .padding(.vertical, 8)
        .frame(minHeight: 40)
        .background(ton.fond)
        .accessibilityElement(children: .combine)
        .partieFixe()
    }
}

/// Accès à un écran voisin, en haut d'une liste : il reste là même si elle est vide ou en erreur.
struct AccesEnTete<Destination: View>: View {
    let titre: String
    let symbole: String
    @ViewBuilder let destination: () -> Destination

    var body: some View {
        NavigationLink(destination: destination) {
            HStack(spacing: 8) {
                Label(titre, systemImage: symbole)
                Spacer(minLength: 8)
                Image(systemName: "chevron.right")
                    .font(.footnote.weight(.semibold))
                    .foregroundStyle(.tertiary)
                    .accessibilityHidden(true)
            }
            .frame(minHeight: Mesure.cibleTactile)
            .contentShape(Rectangle())
        }
        .padding(.horizontal, Mesure.marge)
        .background(Color(uiColor: .systemBackground))
    }
}

/// Intitulé à gauche, valeur à droite ; l'un sous l'autre aux grandes tailles de texte, où ils ne
/// tiendraient plus côte à côte.
struct IntituleEtValeur<Intitule: View, Valeur: View>: View {
    @ViewBuilder let intitule: Intitule
    @ViewBuilder let valeur: Valeur
    @Environment(\.dynamicTypeSize) private var taille

    var body: some View {
        if taille.isAccessibilitySize {
            VStack(alignment: .leading, spacing: 4) {
                intitule
                valeur
            }
        } else {
            HStack(alignment: .firstTextBaseline, spacing: 8) {
                intitule
                Spacer(minLength: 0)
                // Servie d'abord : l'intitulé passe à la ligne, jamais un montant coupé en deux.
                valeur.layoutPriority(1)
            }
        }
    }
}

/// Statut sur fond coloré : un seul par fiche.
struct Etiquette: View {
    let texte: String
    let ton: TonStatut
    var symbole: String?

    var body: some View {
        HStack(spacing: 4) {
            if let symbole { Image(systemName: symbole).accessibilityHidden(true) }
            Text(texte)
        }
        .font(.footnote.weight(.semibold))
        .foregroundStyle(ton.texte)
        .padding(.horizontal, 8)
        .padding(.vertical, 4)
        .background(ton.fond, in: Capsule())
    }
}

/// Statut dans une ligne : icône colorée et mot en texte normal ; un état ordinaire reste neutre.
struct StatutEnLigne: View {
    let texte: String
    var ton: TonStatut = .neutre
    var symbole: String?

    var body: some View {
        HStack(spacing: 4) {
            if let symbole, ton != .neutre {
                Image(systemName: symbole).foregroundStyle(ton.texte).accessibilityHidden(true)
            }
            Text(texte).foregroundStyle(ton == .neutre ? Color.secondary : Color.primary)
        }
        .font(.subheadline)
    }
}

/// Bouton plein : un seul par écran. L'indicateur d'attente reste dans le bouton.
struct BoutonPrincipal: View {
    let titre: String
    var titreEnCours: String?
    var enCours = false
    let action: () -> Void

    var body: some View {
        Button(action: action) {
            HStack(spacing: 8) {
                if enCours { ProgressView().tint(.white) }
                Text(enCours ? (titreEnCours ?? titre) : titre).fontWeight(.semibold)
            }
            .frame(maxWidth: .infinity, minHeight: 28)
        }
        .buttonStyle(.borderedProminent)
        .buttonBorderShape(.capsule)
        .controlSize(.large)
        .tint(Couleurs.bouton)
        .disabled(enCours)
    }
}

/// Message d'erreur dans un formulaire, annoncé par VoiceOver dès son apparition.
struct MessageDErreur: View {
    let texte: String

    var body: some View {
        Label {
            Text(texte).foregroundStyle(.primary)
        } icon: {
            Image(systemName: "exclamationmark.circle").foregroundStyle(TonStatut.danger.texte)
        }
        .font(.subheadline)
        .frame(maxWidth: .infinity, alignment: .leading)
        .onAppear { UIAccessibility.post(notification: .announcement, argument: texte) }
    }
}
