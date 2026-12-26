import Combine
import SaasKit
import SwiftUI

/// Tout ce qui appartient à une session ouverte dans un établissement. Changer de compte ou
/// d'établissement en crée une nouvelle : rien n'est partagé entre les deux.
@MainActor
final class SessionDeTravail: ObservableObject {
    /// Page ouverte par une notification par-dessus les onglets : la refermer ramène au travail en cours.
    enum PageOuverte: Hashable, Identifiable {
        case ecran(Ecran), notifications
        /// Ses propres enfants, lus sans quitter l'espace du personnel. Sans route : la liste, pour choisir.
        case famille(RouteEnfant?)
        var id: Self { self }
    }

    /// Là où repart un onglet qu'une notification ouvre. Une page qui y était restée cacherait la
    /// nouvelle, ou garderait ses données d'avant.
    struct Depart: Equatable {
        let rang: Int
        /// Dossier à ouvrir aussitôt ; `nil` : la racine de l'onglet.
        let route: RouteEnfant?
    }

    let ouverte: SessionOuverte
    let compte: ServiceCompte
    let famille: ServiceFamille
    let presences: ServicePresences
    let notes: ServiceNotes
    let scolarite: ServiceScolarite
    let notifications: ServiceNotifications
    let documents: ServiceDocuments
    let photos: PhotosDesEleves
    let file: FileSaisies

    @Published private(set) var profil: ProfilUtilisateur?
    @Published private(set) var erreurProfil: ErreurApi?
    @Published private(set) var espace: Espace = .consultation
    @Published var onglet: Onglet = .accueil
    /// Façon de faire l'appel, gardée d'une fois sur l'autre : une école en change rarement.
    @Published var momentAppel: MomentAppel { didSet { preferences.momentAppel = momentAppel } }
    /// Jour en cours à l'école. L'application reste ouverte d'un jour à l'autre : les écrans d'appel repartent
    /// de lui, sinon ils montreraient et rempliraient la feuille de la veille.
    @Published private(set) var aujourdhui = JourCalendaire(date: Date())
    private var matin = HeureLocale(date: Date()).estLeMatin
    @Published var pageOuverte: PageOuverte?
    @Published private(set) var departs: [Onglet: Depart] = [:]
    /// Change quand une notification va s'ouvrir : un document laissé ouvert la cacherait.
    @Published private(set) var ouvertures = 0
    /// Change quand un message arrive ou s'ouvre : la liste affichée se relit.
    @Published private(set) var reception = 0
    /// Un document part, ou attend sa reprise : refermer son écran le perdrait.
    var envoiEnCours = false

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
    private let push: NotificationsPush
    private let appareil: EnregistrementPush
    private var taches: [Task<Void, Never>] = []
    private var reprise: Task<Void, Never>?

    init(
        session: SessionOuverte, services: Services, reseau: SurveillantReseau, preferences: Preferences, push: NotificationsPush
    ) {
        ouverte = session
        self.reseau = reseau
        self.preferences = preferences
        self.push = push
        momentAppel = (preferences.momentAppel ?? .journee).actuel(a: HeureLocale(date: Date()))
        let client = ClientAuthentifie(client: services.client, jetons: services.sessions)
        appareil = services.enregistrementPush(client)
        cache = CacheLecture(stockage: services.local.cache)
        copie = CopieHorsLigne(client: client, stockage: services.local.copie)
        let lecteur = LecteurApi(client: client, cache: cache)
        compte = ServiceCompte(client: client, lecteur: lecteur)
        famille = ServiceFamille(lecteur: lecteur)
        presences = ServicePresences(client: client, lecteur: lecteur, cache: cache, copie: copie)
        notes = ServiceNotes(lecteur: lecteur, copie: copie)
        scolarite = ServiceScolarite(lecteur: lecteur)
        notifications = ServiceNotifications(client: client, lecteur: lecteur)
        documents = ServiceDocuments(
            client: client, configuration: services.configuration, transport: services.transport, protecteur: services.protecteur
        )
        photos = PhotosDesEleves(service: ServicePhotos(client: client, lecteur: lecteur, cache: cache))
        file = FileSaisies(stockage: services.local.saisies, proprietaire: session.proprietaire)
        moteur = MoteurSynchronisation(client: client, file: file)
        modeleFamille = ModeleFamille(service: famille, preferences: preferences)
    }

    // MARK: Cycle de vie

    func demarrer() {
        guard taches.isEmpty else { return }
        push.ouvrir(appareil)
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
    func reprendre(le date: Date = Date()) {
        guard !taches.isEmpty else { return }
        suivreLHeure(date)
        lancer { await $0.actualiser() }
    }

    private var fuseau: TimeZone { profil?.tenant.fuseau ?? FormatDate.fuseau }

    /// Heure à l'école, qui désigne le cours en ce moment.
    var heure: HeureLocale { HeureLocale(date: Date(), fuseau: fuseau) }

    /// Une demi-journée choisie à la main reste jusqu'à la suivante : l'appel du matin se complète encore
    /// l'après-midi, et ne doit pas changer de feuille parce que le téléphone s'est verrouillé.
    private func suivreLHeure(_ date: Date = Date()) {
        let (jour, heure) = (JourCalendaire(date: date, fuseau: fuseau), HeureLocale(date: date, fuseau: fuseau))
        if jour != aujourdhui || heure.estLeMatin != matin { momentAppel = momentAppel.actuel(a: heure) }
        // Posé même sans changement : l'accueil se redessine, et « En ce moment » suit l'heure.
        (aujourdhui, matin) = (jour, heure.estLeMatin)
    }

    private func lancer(_ operation: @escaping @MainActor (SessionDeTravail) async -> Void) {
        taches.append(Task { [weak self] in
            guard let self else { return }
            await operation(self)
        })
    }

    private func actualiser() async {
        await push.actualiser()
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
        suivreLHeure()
        adopter(NavigationParRole.espaceActif(nouveau, memorise: memorise), selon: nouveau)
    }

    /// Photos des élèves d'une classe, pour qui lit leurs fiches.
    func chargerLesPhotos(classe: UUID) async {
        guard profil?.peut("student.read", module: "people") == true else { return }
        await photos.charger(classe: classe)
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
        // Sinon, revenir à cet espace rouvrirait le dossier d'une notification déjà lue.
        departs = [:]
        adopter(nouvel, selon: profil)
        onglet = onglets.first ?? .profil
    }

    private func adopter(_ nouvel: Espace, selon profil: ProfilUtilisateur) {
        espace = nouvel
        let disponibles = NavigationParRole.onglets(nouvel, profil)
        if !disponibles.contains(onglet) { onglet = disponibles.first ?? .profil }
    }

    /// Referme ce qui cacherait l'écran d'une notification touchée.
    func faireDeLaPlace() {
        pageOuverte = nil
        ouvertures += 1
    }

    /// Ouvre le dossier d'un enfant désigné par une notification, ou dit à l'appelant quoi montrer.
    /// L'écran ouvert recharge ses données, donc revérifie les droits.
    /// - Parameter relire: relit d'abord le profil et les enfants, qui datent peut-être d'avant un retrait.
    func ouvrir(_ notification: NotificationRecue, relire: Bool = false) async -> OuvertureNotification {
        if relire { await chargerProfil() }
        guard let profil else { return .message }
        let ouverture = NavigationParRole.ouverture(notification, profil)
        guard case .famille(let cible, let familial) = ouverture else { return ouverture }
        let connu = cible.enfant.map { modeleFamille.enfant($0) != nil } ?? (modeleFamille.enfant != nil)
        if relire || !connu { await modeleFamille.charger() }
        if let id = cible.enfant, modeleFamille.enfants != nil, modeleFamille.enfant(id) == nil { return .refusee }
        let route = cible.enfant(parmi: modeleFamille.enfants ?? []).map {
            RouteEnfant(enfant: $0, rubrique: RubriqueEnfant(cible.rubrique))
        }
        guard espace == familial else {
            // Changer d'espace fermerait l'appel ou les notes en cours, et l'application y resterait.
            pageOuverte = .famille(route)
            return ouverture
        }
        pageOuverte = nil
        if route == nil, cible.rubrique == .finances, onglets.contains(.paiements) {
            // Les factures d'une fratrie : l'enfant se choisit en tête de cet onglet.
            repartir(.paiements)
        } else {
            repartir(onglets.contains(.enfants) ? .enfants : .accueil, vers: route)
        }
        return ouverture
    }

    private func repartir(_ cible: Onglet, vers route: RouteEnfant? = nil) {
        departs[cible] = Depart(rang: (departs[cible]?.rang ?? 0) + 1, route: route)
        onglet = cible
    }

    /// Notification touchée sur l'écran du téléphone.
    /// - Returns: `false` si ce compte n'a plus accès à ce qu'elle désigne.
    func ouvrirDepuisPush(_ notification: NotificationRecue) async -> Bool {
        lancer { session in
            try? await session.notifications.marquerLue(notification.id, depuisPush: true)
            session.messageRecu()
        }
        switch await ouvrir(notification, relire: true) {
        case .famille: break
        case .ecran(let ecran): pageOuverte = .ecran(ecran)
        case .message where onglets.contains(.notifications):
            pageOuverte = nil
            repartir(.notifications)
        case .message: pageOuverte = .notifications
        case .refusee: return false
        }
        return true
    }

    // MARK: Synchronisation

    /// Ce que perdraient une déconnexion ou un changement d'école : des saisies, ou la seule validation d'un
    /// appel, qui part après ses présences.
    var saisiesNonEnvoyees: Int {
        let saisies = etatFile.enAttente.count + etatFile.aTraiter.count
        return etatFile.estAJour ? 0 : max(1, saisies)
    }

    /// Une saisie ou la transmission de cet appel attend encore sur l'appareil.
    func appelEnAttente(_ seance: SeanceAppel) -> Bool {
        etatFile.transmissions.contains { $0.seance == seance }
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

    /// Renvoyer cette présence corrigerait un appel validé entre-temps, par un collègue ou depuis le site,
    /// et rien ne dit encore pourquoi (BR-ATT-04).
    func exigeUnMotif(_ saisie: Saisie) async -> Bool {
        guard case .presence(let presence) = saisie.contenu, presence.reason == nil else { return false }
        if etatFile.estValidee(presence.seance) { return true }
        guard saisie.etat == .conflit else { return false }
        // Le conflit prouve que la feuille existe : la lire ne la crée pas. Sans réponse du serveur, rien ne dit
        // qu'elle est encore ouverte : le motif est demandé, et ne sert que si elle est validée.
        guard let feuille = try? await presences.ouvrir(presence.seance), !feuille.provientDuCache else { return true }
        return feuille.etat != .ouverte
    }

    func renvoyer(_ saisie: Saisie, motif: String? = nil) async throws {
        try await file.renvoyer(saisie.id, motif: motif)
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

    func messageRecu() {
        reception += 1
        lancer { await $0.actualiserCompteur() }
    }

    func actualiserCompteur() async {
        if let nombre = try? await notifications.nombreNonLues() { nonLues = nombre }
    }

    func notificationLue() { nonLues = max(0, nonLues - 1) }

    func toutesNotificationsLues() { nonLues = 0 }
}
