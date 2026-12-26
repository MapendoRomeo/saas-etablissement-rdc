import Combine
import SaasKit
import SwiftUI

/// État global : où en est l'utilisateur entre le lancement et une session ouverte.
@MainActor
final class EtatApplication: ObservableObject {
    enum Phase {
        case demarrage
        case configurationInvalide(String)
        case connexion
        case choixEtablissement(ChoixEtablissement)
        case mfa(DefiMfa)
        case enrolementMfa(DefiMfa)
        case codesDeSecours([String], suite: EtapeConnexion)
        case ouverte(SessionDeTravail)
    }

    /// Pourquoi une notification touchée ne s'ouvre pas, et ce que la personne peut faire.
    enum Obstacle: Equatable {
        case autreEcole(Etablissement, saisiesPerdues: Int)
        /// Rien à refaire : elle n'existe plus, ou le droit est perdu.
        case definitif(String)
        case passager(String)
    }

    @Published private(set) var phase: Phase = .demarrage
    /// Explication affichée au-dessus du formulaire de connexion.
    @Published private(set) var avis: String?
    @Published private(set) var estVerrouillee = false
    @Published private(set) var ouvertureEnCours = false
    @Published private(set) var obstacle: Obstacle?

    let reseau = SurveillantReseau()
    let preferences: Preferences
    let push: NotificationsPush

    private var services: Services?
    private let protection = FenetreDeProtection()
    private var passageEnArrierePlan: Date?

    /// Au-delà, le retour dans l'application redemande la biométrie si elle est activée.
    private static let delaiVerrouillage: TimeInterval = 60
    /// Le temps qu'une feuille ou un document se referme : iOS n'ouvre rien d'autre pendant ce temps.
    private static let fermetureDUneFeuille: UInt64 = 600_000_000

    convenience init() {
        #if DEBUG
        if let essai = EcoleDEssai(arguments: ProcessInfo.processInfo.arguments) {
            self.init(push: .partage, preferences: essai.preferences) { try essai.services(surFermeture: $0) }
            return
        }
        #endif
        self.init(push: .partage, preferences: Preferences()) { try Services(surFermeture: $0) }
    }

    init(
        push: NotificationsPush, preferences: Preferences,
        services assembler: (@escaping @Sendable (MotifFermeture) async -> Void) throws -> Services
    ) {
        self.push = push
        self.preferences = preferences
        do {
            services = try assembler { [weak self] motif in
                await self?.sessionFermee(motif)
            }
        } catch let erreur as ConfigurationApi.Erreur {
            phase = .configurationInvalide(erreur.message)
        } catch {
            phase = .configurationInvalide(ConfigurationApi.Erreur.invalide.message)
        }
        push.quandTouchee = { [weak self] in Task { await self?.ouvrirLaNotification() } }
        push.quandRecue = { [weak self] in self?.session?.messageRecu() }
    }

    var session: SessionDeTravail? {
        if case .ouverte(let session) = phase { return session }
        return nil
    }

    // MARK: Lancement

    func demarrer() async {
        guard case .demarrage = phase, let services else { return }
        // Une visionneuse restée ouverte quand le système a fermé l'application.
        Documents.toutEffacer()
        if !preferences.dejaLancee {
            try? CoffreKeychain().effacer()
            preferences.dejaLancee = true
        }
        do {
            guard let session = try await services.sessions.restaurer() else {
                phase = .connexion
                await ouvrirLaNotification()
                return
            }
            if preferences.verrouillageLocal { verrouiller() }
            travailler(session)
        } catch {
            // Coffre illisible : rien n'est effacé, une connexion reste possible.
            phase = .connexion
        }
    }

    // MARK: Connexion

    var authentification: ServiceAuthentification? { services?.authentification }

    func poursuivre(_ etape: EtapeConnexion) async throws {
        switch etape {
        case .ouverte(let session): try await ouvrir(session)
        case .choixEtablissement(let choix): phase = .choixEtablissement(choix)
        case .mfa(let defi): phase = .mfa(defi)
        case .enrolementMfa(let defi): phase = .enrolementMfa(defi)
        }
    }

    func montrerCodesDeSecours(_ confirme: EnrolementConfirme) {
        phase = .codesDeSecours(confirme.codesDeSecours, suite: confirme.suite)
    }

    func ouvrir(_ session: SessionOuverte) async throws {
        guard let services else { return }
        try services.local.ouvrir(pour: session.proprietaire)
        try await services.sessions.ouvrir(session)
        preferences.dernierEmail = session.email
        preferences.dernierEtablissement = session.etablissement.tenantId
        avis = nil
        travailler(session)
    }

    func revenirALaConnexion(avis: String? = nil) {
        self.avis = avis
        phase = .connexion
    }

    private func travailler(_ session: SessionOuverte) {
        guard let services else { return }
        let travail = SessionDeTravail(
            session: session, services: services, reseau: reseau, preferences: preferences, push: push
        )
        phase = .ouverte(travail)
        travail.demarrer()
        Task { await ouvrirLaNotification() }
    }

    // MARK: Fermeture

    private func sessionFermee(_ motif: MotifFermeture) async {
        guard let services else { return }
        let travail = session
        travail?.arreter()
        push.fermer()
        switch motif {
        case .deconnexion:
            toutEffacer(services)
        case .refuseeParLeServeur:
            // Les lectures disparaissent. Les saisies non envoyées restent sur l'appareil,
            // rattachées au même compte et au même établissement : la réponse à un
            // renouvellement de session peut s'être perdue sur un réseau faible, et effacer
            // ici détruirait le travail d'un enseignant.
            try? services.local.effacerLectures()
            Documents.toutEffacer()
            deverrouiller()
            revenirALaConnexion(avis: Self.avisDeSessionFermee(saisies: travail?.etatFile.enAttente.count ?? 0))
        }
    }

    static func avisDeSessionFermee(saisies: Int) -> String {
        let base = "Votre session a expiré ou a été fermée. Connectez-vous à nouveau."
        switch saisies {
        case 0:
            return base
        case 1:
            return base + " Votre saisie en attente est conservée sur cet appareil et partira après votre reconnexion."
        default:
            return base + " Vos \(saisies) saisies en attente sont conservées sur cet appareil et partiront après votre reconnexion."
        }
    }

    func deconnecter() async {
        guard let services else { return }
        let serveurPrevenu = await services.sessions.deconnecter()
        toutEffacer(services)
        deverrouiller()
        revenirALaConnexion(avis: serveurPrevenu ? nil :
            "Vous êtes déconnecté de cet appareil. Sans connexion, le service n’a pas pu être prévenu : "
            + "fermez aussi cette session depuis « Appareils connectés » à votre prochaine connexion.")
    }

    private func toutEffacer(_ services: Services) {
        try? services.local.toutEffacer()
        preferences.oublierLeCompte()
        push.oublier()
        Documents.toutEffacer()
        TacheDeFond.annuler()
    }

    // MARK: Établissement

    func basculer(vers etablissement: Etablissement) async throws {
        guard let services else { return }
        let ancienne = session
        let nouvelle = try await services.sessions.basculer(vers: etablissement)
        ancienne?.arreter()
        try services.local.ouvrir(pour: nouvelle.proprietaire)
        Documents.toutEffacer()
        preferences.dernierEtablissement = etablissement.tenantId
        preferences.enfantChoisi = nil
        // Chaque école a sa façon de faire l'appel.
        preferences.momentAppel = nil
        travailler(nouvelle)
    }

    // MARK: Notification touchée

    /// Ouvre la notification touchée dès qu'une session le permet. Le serveur vérifie la session, l'école
    /// et le destinataire ; le profil, relu, dit si le compte a encore droit à l'écran.
    func ouvrirLaNotification() async {
        guard !ouvertureEnCours, let id = push.touchee else { return }
        guard let session else {
            if case .connexion = phase, avis == nil { avis = "Connectez-vous pour lire votre notification." }
            return
        }
        ouvertureEnCours = true
        obstacle = nil
        // L'écran d'un envoi peut être sous cette notification : elle attend que le document soit arrivé.
        while session.envoiEnCours, self.session === session { try? await Task.sleep(nanoseconds: 300_000_000) }
        session.faireDeLaPlace()
        let place = Task { try? await Task.sleep(nanoseconds: Self.fermetureDUneFeuille) }
        var constat: Obstacle?
        do {
            let notification = try await session.notifications.notification(id)
            _ = await place.value
            if self.session === session, push.touchee == id, await !session.ouvrirDepuisPush(notification) {
                constat = .definitif(MessagesErreur.accesPerdu)
            }
        } catch {
            _ = await place.value
            constat = Self.obstacle(ErreurApi.depuis(error), dans: session)
        }
        ouvertureEnCours = false
        guard self.session === session, push.touchee == id else {
            // Session changée, ou autre notification touchée pendant la lecture.
            return await ouvrirLaNotification()
        }
        obstacle = constat
        switch constat {
        case .autreEcole, .passager: break
        case .definitif, nil: push.classer()
        }
    }

    private static func obstacle(_ erreur: ErreurApi, dans session: SessionDeTravail) -> Obstacle {
        guard let refus = erreur.refus else { return .passager(MessagesErreur.texte(erreur)) }
        if refus.code == .notificationDAilleurs, let nom = refus.donnees["tenant_name"]?.texte {
            let id = refus.donnees["tenant_id"]?.identifiant
            guard let ecole = session.ouverte.etablissements.first(where: { $0.tenantId == id }) else {
                // Rattachée depuis la connexion : seule une nouvelle connexion la propose.
                return .definitif("Cette notification vient de « \(nom) ». Reconnectez-vous et choisissez cet établissement pour la lire.")
            }
            return .autreEcole(ecole, saisiesPerdues: session.saisiesNonEnvoyees)
        }
        if refus.statut == 404 {
            return .definitif("Cette notification n’existe plus, ou elle s’adresse à un autre compte.")
        }
        return erreur.estPassagere ? .passager(MessagesErreur.texte(erreur)) : .definitif(MessagesErreur.texte(erreur))
    }

    /// La nouvelle session ouvre la notification, gardée jusque-là.
    func changerPourLaNotification(vers ecole: Etablissement) async {
        guard !ouvertureEnCours else { return }
        obstacle = nil
        // Sur un réseau lent, ce changement prend des secondes : l'écran dit que la demande avance.
        ouvertureEnCours = true
        let place = Task { try? await Task.sleep(nanoseconds: Self.fermetureDUneFeuille) }
        var constat: Obstacle?
        do {
            try await basculer(vers: ecole)
        } catch {
            // Sans réseau l'échec est immédiat : l'alerte précédente se referme encore et cacherait celle-ci.
            _ = await place.value
            constat = .passager(MessagesErreur.texte(error))
        }
        ouvertureEnCours = false
        if session != nil { obstacle = constat }
    }

    func fermerLObstacle() { obstacle = nil }

    func renoncerALaNotification() {
        obstacle = nil
        push.classer()
    }

    // MARK: Verrouillage et confidentialité

    func changer(_ scene: ScenePhase) {
        switch scene {
        case .active:
            if let depart = passageEnArrierePlan, preferences.verrouillageLocal, session != nil,
               Date().timeIntervalSince(depart) > Self.delaiVerrouillage {
                verrouiller()
            }
            passageEnArrierePlan = nil
            if !estVerrouillee { protection.masquer() }
            session?.reprendre()
        case .inactive:
            if session != nil, !estVerrouillee { protection.montrer(EcranDeConfidentialite()) }
        case .background:
            passageEnArrierePlan = Date()
            if session?.etatFile.estAJour == false { TacheDeFond.programmer() }
        @unknown default:
            break
        }
    }

    private func verrouiller() {
        estVerrouillee = true
        protection.montrer(EcranVerrouille(application: self))
    }

    func deverrouiller() {
        estVerrouillee = false
        protection.masquer()
    }

    /// Lancée par le système, application fermée ou en arrière-plan.
    func synchroniserEnArrierePlan() async {
        await demarrer()
        await session?.synchroniser()
        if session?.etatFile.estAJour == false { TacheDeFond.programmer() }
    }
}
