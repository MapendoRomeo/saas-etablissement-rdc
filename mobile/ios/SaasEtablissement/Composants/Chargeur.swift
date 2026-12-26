import SaasKit
import SwiftUI

/// Charge une donnée de l'API : la copie locale s'affiche d'abord, puis la version à jour.
@MainActor
final class Chargeur<Valeur: Sendable>: ObservableObject {
    @Published private(set) var lecture: Lecture<Valeur>?
    @Published private(set) var erreur: ErreurApi?
    @Published private(set) var enCours = false

    private var ressource: Ressource<Valeur>
    /// Rang du sujet affiché : la réponse d'un sujet quitté entre-temps est ignorée.
    private var sujet = 0

    init(_ ressource: Ressource<Valeur>) {
        self.ressource = ressource
    }

    var valeur: Valeur? { lecture?.valeur }

    /// À dire au-dessus des données : elles datent, ou le rafraîchissement a échoué.
    var reserve: String? {
        guard let lecture else { return nil }
        if let erreur, !(erreur.estReseau && lecture.provientDuCache) { return MessagesErreur.texte(erreur) }
        guard lecture.provientDuCache, !enCours else { return nil }
        return "Hors ligne. Données du \(FormatDate.courtAvecHeure(lecture.misAJourLe))."
    }

    /// Tâche indépendante : montrer la copie locale remplace la vue qui charge, une frappe annule la
    /// précédente, et la réponse du serveur se perdrait avec elles.
    func charger() async {
        await Task { await lire() }.value
    }

    private func lire() async {
        guard !enCours else { return }
        enCours = true
        let demande = sujet
        defer { if demande == sujet { enCours = false } }
        if lecture == nil {
            let copie = await ressource.enCache()
            guard demande == sujet else { return }
            lecture = copie
        }
        do {
            let recue = try await ressource.charger()
            guard demande == sujet else { return }
            lecture = recue
            erreur = nil
        } catch {
            let echec = ErreurApi.depuis(error)
            guard demande == sujet, echec != .annulee else { return }
            if let statut = echec.refus?.statut, statut == 403 || statut == 404 { lecture = nil }
            erreur = echec
        }
    }

    /// Valeur rendue par une écriture : inutile de relire.
    func adopter(_ valeur: Valeur) {
        lecture = Lecture(valeur: valeur, misAJourLe: Date(), provientDuCache: false)
        erreur = nil
    }

    /// Change de sujet (autre enfant, autre période, autre recherche) : rien de l'ancien ne doit
    /// rester visible.
    func remplacer(par nouvelle: Ressource<Valeur>) async {
        sujet += 1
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
    /// Explication donnée sans réseau, pour ce qui n'est pas gardé sur l'appareil.
    var horsLigne: String?
    /// Lecture complémentaire, relancée avec la principale.
    var aussi: (() async -> Void)?
    @ViewBuilder let contenu: (Valeur) -> Contenu

    var body: some View {
        Group {
            if let lecture = chargeur.lecture {
                contenu(lecture.valeur)
                    .safeAreaInset(edge: .top, spacing: 0) { reserve }
            } else if chargeur.erreur == .horsLigne, let horsLigne {
                EtatVide(phrase: horsLigne, symbole: "wifi.slash", action: ("Réessayer", { Task { await charger() } }))
            } else if let erreur = chargeur.erreur {
                EtatErreur(erreur: erreur) { Task { await charger() } }
            } else {
                Squelette()
            }
        }
        .task { await charger() }
        .refreshable {
            // Tâche indépendante : la mise à jour de la vue annulerait sinon le rafraîchissement.
            await Task { await charger() }.value
        }
    }

    private func charger() async {
        await chargeur.charger()
        await aussi?()
    }

    @ViewBuilder
    private var reserve: some View {
        if let phrase = chargeur.reserve {
            Bandeau(
                ton: .alerte, symbole: chargeur.erreur?.estReseau == false ? "exclamationmark.triangle" : "wifi.slash",
                phrase: phrase
            )
        }
    }
}
