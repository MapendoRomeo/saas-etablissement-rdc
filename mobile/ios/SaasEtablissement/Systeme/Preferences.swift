import Foundation
import SaasKit

/// Réglages non sensibles de l'appareil. Aucune donnée scolaire ni jeton n'y figure.
struct Preferences {
    private let defauts: UserDefaults

    init(_ defauts: UserDefaults = .standard) {
        self.defauts = defauts
    }

    private enum Cle: String, CaseIterable {
        case dejaLancee
        case verrouillageLocal
        case dernierEmail
        case dernierEtablissement
        case enfantChoisi
        case espace
        case momentAppel
        case propositionPushEcartee
        case appareilInscrit
    }

    /// Le Keychain survit à la suppression de l'application : une réinstallation ne doit pas
    /// rouvrir la session de l'utilisateur précédent.
    var dejaLancee: Bool {
        get { defauts.bool(forKey: Cle.dejaLancee.rawValue) }
        nonmutating set { defauts.set(newValue, forKey: Cle.dejaLancee.rawValue) }
    }

    var verrouillageLocal: Bool {
        get { defauts.bool(forKey: Cle.verrouillageLocal.rawValue) }
        nonmutating set { defauts.set(newValue, forKey: Cle.verrouillageLocal.rawValue) }
    }

    /// Proposé à la reconnexion après une session expirée ; effacé à la déconnexion.
    var dernierEmail: String? {
        get { defauts.string(forKey: Cle.dernierEmail.rawValue) }
        nonmutating set { defauts.set(newValue, forKey: Cle.dernierEmail.rawValue) }
    }

    var dernierEtablissement: UUID? {
        get { defauts.string(forKey: Cle.dernierEtablissement.rawValue).flatMap(UUID.init(uuidString:)) }
        nonmutating set { defauts.set(newValue?.uuidString, forKey: Cle.dernierEtablissement.rawValue) }
    }

    var enfantChoisi: UUID? {
        get { defauts.string(forKey: Cle.enfantChoisi.rawValue).flatMap(UUID.init(uuidString:)) }
        nonmutating set { defauts.set(newValue?.uuidString, forKey: Cle.enfantChoisi.rawValue) }
    }

    var espace: Espace? {
        get { defauts.string(forKey: Cle.espace.rawValue).flatMap(Espace.init(rawValue:)) }
        nonmutating set { defauts.set(newValue?.rawValue, forKey: Cle.espace.rawValue) }
    }

    var momentAppel: MomentAppel? {
        get { defauts.string(forKey: Cle.momentAppel.rawValue).flatMap(MomentAppel.init(rawValue:)) }
        nonmutating set { defauts.set(newValue?.rawValue, forKey: Cle.momentAppel.rawValue) }
    }

    /// « Plus tard » : la proposition ne revient plus dans la liste, elle reste dans les réglages.
    var propositionPushEcartee: Bool {
        get { defauts.bool(forKey: Cle.propositionPushEcartee.rawValue) }
        nonmutating set { defauts.set(newValue, forKey: Cle.propositionPushEcartee.rawValue) }
    }

    /// Identifiant rendu par le serveur, pour retirer cet appareil ; jamais le jeton d'Apple.
    var appareilInscrit: UUID? {
        get { defauts.string(forKey: Cle.appareilInscrit.rawValue).flatMap(UUID.init(uuidString:)) }
        nonmutating set { defauts.set(newValue?.uuidString, forKey: Cle.appareilInscrit.rawValue) }
    }

    /// Efface tout ce qui rappelle le compte, en gardant la trace du premier lancement.
    func oublierLeCompte() {
        for cle in Cle.allCases where cle != .dejaLancee {
            defauts.removeObject(forKey: cle.rawValue)
        }
    }
}
