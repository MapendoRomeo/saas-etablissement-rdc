import SaasKit
import SwiftUI
import UIKit

/// Ce qui manque à cet appareil pour recevoir les messages (US-22-07) ; rien quand tout est en place.
struct EtatPush: View {
    @ObservedObject var push: NotificationsPush
    @Environment(\.openURL) private var ouvrir

    var body: some View {
        switch push.autorisation {
        case .aDemander:
            PropositionPush(push: push)
        case .refusee:
            Section {
                Text("Les notifications de cette application sont coupées sur cet appareil. Pour les recevoir, ouvrez les Réglages puis activez « Autoriser les notifications ».")
                    .font(.subheadline)
                Button("Ouvrir les Réglages") {
                    if let url = URL(string: UIApplication.openNotificationSettingsURLString) { ouvrir(url) }
                }
            }
        case .accordee where push.inscriptionEchouee:
            Section {
                Text("Cet appareil n’a pas encore pu être inscrit : il ne reçoit rien pour l’instant. L’application réessaie à chaque ouverture.")
                    .font(.subheadline)
            }
        case .accordee, nil:
            EmptyView()
        }
    }
}

/// Dit à quoi sert l'accord avant que le système ne le demande : il ne pose sa question qu'une fois.
struct PropositionPush: View {
    @ObservedObject var push: NotificationsPush
    var plusTard: (() -> Void)?

    var body: some View {
        Section {
            ExplicationPush()
            Button("Activer les notifications") { Task { await push.activer() } }
            if let plusTard { Button("Plus tard", action: plusTard) }
        }
    }
}

struct ExplicationPush: View {
    var body: some View {
        VStack(alignment: .leading, spacing: 4) {
            Text("Être prévenu quand l’application est fermée").font(.headline)
            Text("Un titre s’affiche sur l’écran de cet appareil, par exemple « Nouveau bulletin ». Jamais un nom, une note ou un montant.")
                .font(.subheadline)
                .foregroundStyle(.secondary)
        }
        .accessibilityElement(children: .combine)
    }
}
