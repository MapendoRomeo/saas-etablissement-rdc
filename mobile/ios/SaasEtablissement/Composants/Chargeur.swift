import SaasKit
import SwiftUI

/// Charge une donnée de l'API : la copie locale s'affiche d'abord, puis la version à jour.
@MainActor
final class Chargeur<Valeur: Sendable>: ObservableObject {
    @Published private(set) var lecture: Lecture<Valeur>?
    @Published private(set) var erreur: ErreurApi?
    @Published private(set) var enCours = false

    private var ressource: Ressource<Valeur>

    init(_ ressource: Ressource<Valeur>) {
        self.ressource = ressource
    }

    var valeur: Valeur? { lecture?.valeur }

    func charger() async {
        guard !enCours else { return }
        enCours = true
        defer { enCours = false }
        if lecture == nil { lecture = await ressource.enCache() }
        do {
            lecture = try await ressource.charger()
            erreur = nil
        } catch {
            let echec = ErreurApi.depuis(error)
            guard echec != .annulee else { return }
            if let statut = echec.refus?.statut, statut == 403 || statut == 404 { lecture = nil }
            erreur = echec
        }
    }

    /// Change de sujet (autre enfant, autre période) : rien de l'ancien ne doit rester visible.
    func remplacer(par nouvelle: Ressource<Valeur>) async {
        ressource = nouvelle
        lecture = nil
        erreur = nil
        enCours = false
        await charger()
    }
}

/// Enveloppe commune des écrans de consultation : attente, erreur, données et fraîcheur.
struct VueChargee<Valeur: Sendable, Contenu: View>: View {
    @ObservedObject var chargeur: Chargeur<Valeur>
    @ViewBuilder let contenu: (Valeur) -> Contenu

    var body: some View {
        Group {
            if let lecture = chargeur.lecture {
                contenu(lecture.valeur)
                    .safeAreaInset(edge: .top, spacing: 0) { fraicheur(lecture) }
            } else if let erreur = chargeur.erreur {
                EtatErreur(erreur: erreur) { Task { await chargeur.charger() } }
            } else {
                Squelette()
            }
        }
        .task { await chargeur.charger() }
        .refreshable {
            // Tâche indépendante : la mise à jour de la vue annulerait sinon le rafraîchissement.
            await Task { await chargeur.charger() }.value
        }
    }

    @ViewBuilder
    private func fraicheur(_ lecture: Lecture<Valeur>) -> some View {
        if let erreur = chargeur.erreur, !erreur.estReseau {
            Bandeau(ton: .alerte, symbole: "exclamationmark.triangle", phrase: MessagesErreur.texte(erreur))
        } else if lecture.provientDuCache, !chargeur.enCours {
            Bandeau(
                ton: .alerte, symbole: "wifi.slash",
                phrase: "Hors ligne. Données du \(FormatDate.courtAvecHeure(lecture.misAJourLe))."
            )
        }
    }
}
