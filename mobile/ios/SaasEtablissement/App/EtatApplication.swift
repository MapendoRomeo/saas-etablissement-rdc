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

    @Published private(set) var phase: Phase = .demarrage
    /// Explication affichée au-dessus du formulaire de connexion.
    @Published private(set) var avis: String?
    @Published private(set) var estVerrouillee = false

    let reseau = SurveillantReseau()
    let preferences = Preferences()

    private var services: Services?
    private let protection = FenetreDeProtection()
    private var passageEnArrierePlan: Date?

    /// Au-delà, le retour dans l'application redemande la biométrie si elle est activée.
    private static let delaiVerrouillage: TimeInterval = 60

    init() {
        do {
            services = try Services(surFermeture: { [weak self] motif in
                await self?.sessionFermee(motif)
            })
        } catch let erreur as ConfigurationApi.Erreur {
            phase = .configurationInvalide(erreur.message)
        } catch {
            phase = .configurationInvalide(ConfigurationApi.Erreur.invalide.message)
        }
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
        let travail = SessionDeTravail(session: session, services: services, reseau: reseau, preferences: preferences)
        phase = .ouverte(travail)
        travail.demarrer()
    }

    // MARK: Fermeture

    private func sessionFermee(_ motif: MotifFermeture) async {
        guard let services else { return }
        let travail = session
        travail?.arreter()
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
        travailler(nouvelle)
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
