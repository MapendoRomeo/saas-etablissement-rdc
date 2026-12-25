import Combine
import SaasKit
import SwiftUI

/// Tout ce qui appartient à une session ouverte dans un établissement. Changer de compte ou
/// d'établissement en crée une nouvelle : rien n'est partagé entre les deux.
@MainActor
final class SessionDeTravail: ObservableObject {
    let ouverte: SessionOuverte
    let compte: ServiceCompte
    let famille: ServiceFamille
    let presences: ServicePresences
    let notes: ServiceNotes
    let scolarite: ServiceScolarite
    let notifications: ServiceNotifications
    let documents: ServiceDocuments
    let file: FileSaisies

    @Published private(set) var profil: ProfilUtilisateur?
    @Published private(set) var erreurProfil: ErreurApi?
    @Published private(set) var espace: Espace = .consultation
    @Published var onglet: Onglet = .accueil
    /// Destination demandée par une notification, consommée par l'onglet « Enfants ».
    @Published var destination: DestinationNotification?

    @Published private(set) var etatFile = EtatFile()
    @Published private(set) var synchronisationEnCours = false
    @Published private(set) var erreurSynchronisation: ErreurApi?
    @Published private(set) var saisiesIllisibles = false
    @Published private(set) var nonLues = 0

    let modeleFamille: ModeleFamille

    private let moteur: MoteurSynchronisation
    private let copie: CopieHorsLigne
    private let cache: CacheLecture
    private let reseau: SurveillantReseau
    private let preferences: Preferences
    private var taches: [Task<Void, Never>] = []
    private var reprise: Task<Void, Never>?

    init(session: SessionOuverte, services: Services, reseau: SurveillantReseau, preferences: Preferences) {
        ouverte = session
        self.reseau = reseau
        self.preferences = preferences
        let client = ClientAuthentifie(client: services.client, jetons: services.sessions)
        cache = CacheLecture(stockage: services.local.cache)
        copie = CopieHorsLigne(client: client, stockage: services.local.copie)
        let lecteur = LecteurApi(client: client, cache: cache)
        compte = ServiceCompte(client: client, lecteur: lecteur)
        famille = ServiceFamille(lecteur: lecteur)
        presences = ServicePresences(client: client, lecteur: lecteur, cache: cache, copie: copie)
        notes = ServiceNotes(lecteur: lecteur, copie: copie)
        scolarite = ServiceScolarite(lecteur: lecteur)
        notifications = ServiceNotifications(client: client, lecteur: lecteur)
        documents = ServiceDocuments(client: client, configuration: services.configuration, transport: services.transport)
        file = FileSaisies(stockage: services.local.saisies, proprietaire: session.proprietaire)
        moteur = MoteurSynchronisation(client: client, file: file)
        modeleFamille = ModeleFamille(service: famille, preferences: preferences)
    }

    // MARK: Cycle de vie

    func demarrer() {
        guard taches.isEmpty else { return }
        let file = file
        taches.append(Task { [weak self] in
            if await file.contientUnFichierIllisible { self?.saisiesIllisibles = true }
            for await etat in await file.changements() {
                guard let self else { return }
                self.etatFile = etat
            }
        })
        let connexions = reseau.$estEnLigne.values
        taches.append(Task { [weak self] in
            for await enLigne in connexions where enLigne {
                guard let self else { return }
                await self.actualiser()
            }
        })
    }

    func arreter() {
        taches.forEach { $0.cancel() }
        taches = []
        reprise?.cancel()
        reprise = nil
    }

    /// Retour au premier plan : la session est revérifiée par le premier appel.
    func reprendre() {
        guard !taches.isEmpty else { return }
        lancer { await $0.actualiser() }
    }

    private func lancer(_ operation: @escaping @MainActor (SessionDeTravail) async -> Void) {
        taches.append(Task { [weak self] in
            guard let self else { return }
            await operation(self)
        })
    }

    private func actualiser() async {
        await chargerProfil()
        await synchroniser()
        await actualiserCompteur()
        await preparerHorsLigne()
    }

    func chargerProfil() async {
        let ressource = compte.profil()
        if profil == nil, let copie = await ressource.enCache() { appliquer(copie.valeur) }
        do {
            appliquer(try await ressource.charger().valeur)
            erreurProfil = nil
        } catch {
            let erreur = ErreurApi.depuis(error)
            if erreur != .annulee { erreurProfil = erreur }
        }
    }

    private func appliquer(_ nouveau: ProfilUtilisateur) {
        let memorise = profil == nil ? preferences.espace : espace
        profil = nouveau
        adopter(NavigationParRole.espaceActif(nouveau, memorise: memorise), selon: nouveau)
    }

    // MARK: Navigation

    var onglets: [Onglet] {
        profil.map { NavigationParRole.onglets(espace, $0) } ?? []
    }

    /// Écrans hors onglets ouverts à ce compte.
    var ecrans: Set<Ecran> {
        profil.map { NavigationParRole.ecrans(espace, $0) } ?? []
    }

    func choisir(_ nouvel: Espace) {
        guard let profil else { return }
        preferences.espace = nouvel
        adopter(nouvel, selon: profil)
        onglet = onglets.first ?? .profil
    }

    private func adopter(_ nouvel: Espace, selon profil: ProfilUtilisateur) {
        espace = nouvel
        let disponibles = NavigationParRole.onglets(nouvel, profil)
        if !disponibles.contains(onglet) { onglet = disponibles.first ?? .profil }
    }

    /// Ouvre l'écran lié à une notification ; il recharge ses données, donc revérifie les droits.
    func ouvrir(_ notification: NotificationRecue) -> Bool {
        guard let cible = DestinationNotification(notification), let profil,
              let familial = NavigationParRole.espaces(profil).first(where: { NavigationParRole.onglets($0, profil).contains(.enfants) })
        else { return false }
        if !onglets.contains(.enfants) { choisir(familial) }
        destination = cible
        onglet = .enfants
        return true
    }

    // MARK: Synchronisation

    /// Une saisie ou la transmission de cet appel attend encore sur l'appareil.
    func appelEnAttente(classe: UUID, jour: JourCalendaire) -> Bool {
        let seance = SeanceAppel.journaliere(classe: classe, date: jour)
        return etatFile.transmissions.contains { $0.seance == seance }
            || etatFile.enAttente.contains { saisie in
                if case .presence(let presence) = saisie.contenu { return presence.seance == seance }
                return false
            }
    }

    /// - Parameter forcer: demande explicite de l'utilisateur.
    func synchroniser(forcer: Bool = false) async {
        guard forcer || !etatFile.enAttente.isEmpty || !etatFile.transmissions.isEmpty else { return }
        synchronisationEnCours = true
        let bilan = await moteur.synchroniser(forcer: forcer)
        synchronisationEnCours = false
        erreurSynchronisation = bilan.erreur == .annulee ? nil : bilan.erreur
        await programmerReprise()
    }

    private func programmerReprise() async {
        reprise?.cancel()
        guard let prochain = await moteur.prochainEssai else { return }
        let attente = max(1, prochain.timeIntervalSinceNow)
        reprise = Task { [weak self] in
            try? await Task.sleep(nanoseconds: UInt64(attente * 1_000_000_000))
            guard !Task.isCancelled else { return }
            await self?.synchroniser()
        }
    }

    /// Enregistre sur l'appareil puis envoie sans faire attendre l'écran.
    func enregistrer(_ saisies: [FileSaisies.Nouvelle], sujet: String, transmettre: SeanceAppel? = nil) async throws {
        try await file.enregistrer(saisies, sujet: sujet, transmettre: transmettre)
        etatFile = await file.courant
        if reseau.estEnLigne { lancer { await $0.synchroniser() } }
    }

    func accepterServeur(_ saisie: Saisie) async throws {
        try await file.accepterServeur(saisie.id)
        etatFile = await file.courant
        lancer { await $0.synchroniser() }
    }

    func renvoyer(_ saisie: Saisie) async throws {
        try await file.renvoyer(saisie.id)
        etatFile = await file.courant
        await synchroniser(forcer: true)
    }

    func reessayer(_ transmission: TransmissionAppel) async throws {
        try await file.reessayer(transmission: transmission.id)
        etatFile = await file.courant
        await synchroniser(forcer: true)
    }

    func abandonner(_ transmission: TransmissionAppel) async throws {
        try await file.abandonner(transmission: transmission.id)
        etatFile = await file.courant
    }

    /// Tire ce qui a changé depuis la dernière fois, pour travailler sans réseau. Si un accès a
    /// été retiré, les lectures déjà faites disparaissent aussi de l'appareil.
    private func preparerHorsLigne() async {
        guard let profil, reseau.estEnLigne, profil.peut("attendance.create") || profil.peut("grade.create") else { return }
        guard (try? await copie.actualiser()) == true else { return }
        try? await cache.vider()
        // Relu aussitôt : sans profil en cache, l'application serait inutilisable hors ligne.
        await chargerProfil()
    }

    // MARK: Notifications

    func actualiserCompteur() async {
        if let nombre = try? await notifications.nombreNonLues() { nonLues = nombre }
    }

    func notificationLue() { nonLues = max(0, nonLues - 1) }

    func toutesNotificationsLues() { nonLues = 0 }
}
