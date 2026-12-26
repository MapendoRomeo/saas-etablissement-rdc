import Combine
import SaasKit
import UIKit
import UserNotifications

/// Accord de la personne, tel que le système le garde.
enum AutorisationPush {
    case aDemander, accordee, refusee
}

/// Ce que l'application demande à iOS ; remplacé dans les tests.
@MainActor
protocol CentreDeNotifications {
    func autorisation() async -> AutorisationPush
    /// Pose la question du système. Il ne la pose qu'une fois.
    func demander() async
    /// Demande un jeton à Apple ; il arrive par `DelegueApplication`.
    func inscrire()
    func desinscrire()
    func effacerLesMessages()
}

struct CentreApple: CentreDeNotifications {
    func autorisation() async -> AutorisationPush {
        switch await UNUserNotificationCenter.current().notificationSettings().authorizationStatus {
        case .notDetermined: return .aDemander
        case .denied: return .refusee
        default: return .accordee
        }
    }

    func demander() async {
        // La réponse se relit dans `autorisation` : un refus n'est pas une erreur.
        _ = try? await UNUserNotificationCenter.current().requestAuthorization(options: [.alert, .sound])
    }

    func inscrire() { UIApplication.shared.registerForRemoteNotifications() }

    func desinscrire() { UIApplication.shared.unregisterForRemoteNotifications() }

    func effacerLesMessages() { UNUserNotificationCenter.current().removeAllDeliveredNotifications() }
}

/// Notifications sur l'écran du téléphone (US-22-07) : accord, inscription de l'appareil, message touché.
/// Le système ne pose sa question qu'après un geste de la personne, et le jeton n'est jamais journalisé.
@MainActor
final class NotificationsPush: NSObject, ObservableObject {
    static let partage = NotificationsPush(centre: CentreApple(), preferences: Preferences())

    /// `nil` tant que le système n'a pas répondu.
    @Published private(set) var autorisation: AutorisationPush?
    /// Accord donné, mais Apple ou le service n'a pas pu inscrire l'appareil.
    @Published private(set) var inscriptionEchouee = false
    @Published private(set) var propositionEcartee: Bool

    /// Notification touchée, gardée jusqu'à ce qu'une session puisse l'ouvrir.
    private(set) var touchee: UUID?
    var quandTouchee: (() -> Void)?
    var quandRecue: (() -> Void)?

    private let centre: CentreDeNotifications
    private let preferences: Preferences
    private var service: EnregistrementPush?
    private var jetonInscrit: Data?
    /// Rang de la session : la réponse obtenue pour la précédente est ignorée.
    private var rang = 0

    init(centre: CentreDeNotifications, preferences: Preferences) {
        self.centre = centre
        self.preferences = preferences
        propositionEcartee = preferences.propositionPushEcartee
        super.init()
    }

    // MARK: Session

    /// L'appareil s'inscrit pour chaque session ouverte : le serveur l'a retiré avec la précédente.
    func ouvrir(_ service: EnregistrementPush) {
        rang += 1
        self.service = service
        jetonInscrit = nil
        inscriptionEchouee = false
    }

    /// Sans session, l'appareil ne reçoit plus rien, même si le serveur n'a pas pu être prévenu.
    func fermer() {
        rang += 1
        service = nil
        jetonInscrit = nil
        inscriptionEchouee = false
        centre.desinscrire()
    }

    /// Déconnexion demandée : la personne suivante ne doit pas trouver les messages de celle-ci.
    func oublier() {
        touchee = nil
        propositionEcartee = false
        centre.effacerLesMessages()
    }

    // MARK: Accord et inscription

    /// Relu à chaque ouverture et à chaque retour : l'accord se change dans les Réglages, et Apple
    /// renouvelle ses jetons.
    func actualiser() async {
        let etat = await centre.autorisation()
        autorisation = etat
        guard service != nil else { return }
        switch etat {
        case .aDemander: break
        case .accordee: centre.inscrire()
        case .refusee: await retirer()
        }
    }

    func activer() async {
        await centre.demander()
        await actualiser()
    }

    func ecarterLaProposition() {
        preferences.propositionPushEcartee = true
        propositionEcartee = true
    }

    /// Jeton remis par Apple, nouveau ou non.
    func recevoir(jeton: Data) async {
        guard let service, jeton != jetonInscrit else { return }
        let demande = rang
        jetonInscrit = jeton
        do {
            let appareil = try await service.enregistrer(jetonAppareil: jeton)
            guard demande == rang else { return }
            preferences.appareilInscrit = appareil
            inscriptionEchouee = false
        } catch {
            guard demande == rang else { return }
            // Refait au prochain retour dans l'application, ou dès que le réseau revient.
            jetonInscrit = nil
            inscriptionEchouee = true
        }
    }

    func inscriptionRefusee() {
        inscriptionEchouee = service != nil
    }

    /// Notifications coupées dans les Réglages : inutile qu'Apple apprenne encore qu'un message existe.
    private func retirer() async {
        inscriptionEchouee = false
        guard let appareil = preferences.appareilInscrit, let service else { return }
        let demande = rang
        do {
            try await service.retirer(appareil)
        } catch {
            // Absent du serveur, il est déjà retiré ; sinon, refait au prochain retour.
            guard ErreurApi.depuis(error).refus?.statut == 404 else { return }
        }
        guard demande == rang else { return }
        preferences.appareilInscrit = nil
        jetonInscrit = nil
    }

    // MARK: Message

    func toucher(_ notification: UUID) {
        touchee = notification
        quandTouchee?()
    }

    /// La notification est ouverte, ou la personne y renonce.
    func classer() { touchee = nil }
}

extension NotificationsPush: UNUserNotificationCenterDelegate {
    /// Application ouverte : le même titre neutre s'affiche en haut de l'écran.
    nonisolated func userNotificationCenter(
        _ center: UNUserNotificationCenter, willPresent notification: UNNotification,
        withCompletionHandler completionHandler: @escaping (UNNotificationPresentationOptions) -> Void
    ) {
        Task { @MainActor in self.quandRecue?() }
        completionHandler([.banner, .list, .sound])
    }

    nonisolated func userNotificationCenter(
        _ center: UNUserNotificationCenter, didReceive response: UNNotificationResponse,
        withCompletionHandler completionHandler: @escaping () -> Void
    ) {
        if let touchee = MessagePush.notification(response.notification.request.content.userInfo) {
            Task { @MainActor in self.toucher(touchee) }
        }
        completionHandler()
    }
}

/// SwiftUI ne transmet ni le jeton d'Apple, ni le message qui a lancé l'application.
final class DelegueApplication: NSObject, UIApplicationDelegate {
    func application(
        _ application: UIApplication, didFinishLaunchingWithOptions launchOptions: [UIApplication.LaunchOptionsKey: Any]? = nil
    ) -> Bool {
        // Avant la fin du lancement, sinon le message touché application fermée serait perdu.
        UNUserNotificationCenter.current().delegate = NotificationsPush.partage
        return true
    }

    func application(_ application: UIApplication, didRegisterForRemoteNotificationsWithDeviceToken deviceToken: Data) {
        Task { await NotificationsPush.partage.recevoir(jeton: deviceToken) }
    }

    func application(_ application: UIApplication, didFailToRegisterForRemoteNotificationsWithError error: Error) {
        NotificationsPush.partage.inscriptionRefusee()
    }
}

extension EnvironnementPush {
    /// Même réglage de construction que le droit `aps-environment` (project.yml).
    static var deCetteConstruction: EnvironnementPush {
        EnvironnementPush(droit: Bundle.main.object(forInfoDictionaryKey: "ApsEnvironment") as? String)
    }
}
