import SaasKit
import SwiftUI
import UIKit

/// Un document à déposer : ce que la personne choisit, son envoi, puis son analyse. Le fichier ne vit qu'en mémoire ;
/// il est oublié dès que le serveur l'a reçu, ou que la personne renonce.
@MainActor
final class ModeleDepot: ObservableObject {
    enum Etape: Equatable {
        case saisie
        /// Part du fichier réellement partie, de 0 à 1 ; à 1, le serveur vérifie ce qu'il a reçu.
        case envoi(Double)
        /// Coupé par le réseau : la reprise ne crée pas de second document.
        case interrompu(ErreurApi)
        case recu(DocumentDepose)
    }

    @Published private(set) var etape = Etape.saisie
    @Published private(set) var reglages: ReglagesDocuments?
    @Published private(set) var erreurDesReglages: ErreurApi?
    /// Un rattachement change ce qui en dépend : une classe n'a pas de pièce d'identité.
    @Published var entite: EntiteDeDocument {
        didSet { if entite != oldValue { (sujet, categorie, acces) = (entite == .etablissement ? .etablissement : nil, nil, .equipe) } }
    }
    @Published var sujet: SujetDeDocument?
    @Published var categorie: String?
    @Published var acces = AccesAuDocument.equipe
    @Published private(set) var fichier: FichierADeposer?
    @Published private(set) var apercu: UIImage?
    @Published private(set) var preparation = false
    @Published private(set) var appareilPhotoRefuse = false
    @Published private(set) var erreur: String?
    @Published private var nomSaisi: String?

    /// Ouvert depuis la fiche d'un élève : le document ne peut aller que dans son dossier.
    let sujetImpose: Bool
    let entites: [EntiteDeDocument]
    private let profil: ProfilUtilisateur?
    private let service: ServiceDocuments
    private let appareilPhoto: AccesAppareilPhoto
    private let attente: UInt64
    private var depot: DepotDeDocument?
    private var envoi: Task<DocumentDepose, Error>?

    /// Limite du serveur.
    private static let longueurDuNom = 160

    /// - Parameter attente: temps entre deux relectures de l'analyse.
    init(
        service: ServiceDocuments, profil: ProfilUtilisateur?, sujet: SujetDeDocument? = nil,
        appareilPhoto: AccesAppareilPhoto = AppareilPhotoDuTelephone(), attente: UInt64 = 3_000_000_000
    ) {
        self.service = service
        self.profil = profil
        self.appareilPhoto = appareilPhoto
        self.attente = attente
        self.sujet = sujet
        sujetImpose = sujet != nil
        entites = profil?.sujetsDeDocument ?? []
        entite = sujet?.entite ?? entites.first ?? .eleve
        if sujet == nil, entite == .etablissement { self.sujet = .etablissement }
    }

    func chargerLesReglages() async {
        guard reglages == nil else { return }
        erreurDesReglages = nil
        do {
            reglages = try await service.reglages()
        } catch {
            let echec = ErreurApi.depuis(error)
            if echec != .annulee { erreurDesReglages = echec }
        }
    }

    // MARK: Ce que le document contient

    var categories: [ReglagesDocuments.Categorie] { reglages?.categories(pour: entite) ?? [] }

    private var type: ReglagesDocuments.Categorie? { categories.first { $0.code == categorie } }

    /// Identité, santé, contrat ou salaires : le serveur le réserve toujours, il n'y a rien à choisir.
    var estToujoursReserve: Bool { type?.sensitive == true }

    var choixDAcces: [AccesAuDocument] { profil?.acces(pour: entite) ?? [.equipe] }

    /// Nom d'origine du fichier ; une photo n'en a pas, le type et la personne le remplacent.
    var nomPropose: String {
        if let nom = fichier?.nom { return String(nom.prefix(Self.longueurDuNom)) }
        guard let type else { return "" }
        let personne = entite == .etablissement ? nil : sujet?.nom
        return String([type.label, personne].compactMap { $0 }.joined(separator: " - ").prefix(Self.longueurDuNom))
    }

    /// Le nom proposé suit le type et la personne tant que rien n'a été écrit à la place.
    var nom: String {
        get { nomSaisi ?? nomPropose }
        set { if newValue != nom { nomSaisi = String(newValue.prefix(Self.longueurDuNom)) } }
    }

    // MARK: Fichier

    var aUnAppareilPhoto: Bool { appareilPhoto.existe }

    /// L'accord se demande au moment du geste. Refusé, il reste à choisir une image ou un fichier.
    /// - Returns: `true` si l'appareil photo peut s'ouvrir.
    func demanderLAppareilPhoto() async -> Bool {
        let accord = await appareilPhoto.autoriser()
        appareilPhotoRefuse = !accord
        return accord
    }

    func recevoir(photo: UIImage) async {
        await preparer { try LecteurDeFichier.preparer(photo, maximum: $0) }
    }

    /// Restée dans iCloud, une image met du temps à venir : l'écran le montre, et rien d'autre ne se choisit entre-temps.
    /// - Parameter lire: rend `nil` si le système n'a pas pu la donner.
    func recevoir(image lire: () async -> Data?) async {
        guard !preparation else { return }
        (preparation, erreur) = (true, nil)
        let image = await lire()
        preparation = false
        guard let image else {
            erreur = "Cette image n’a pas pu être lue. Si elle est restée dans iCloud, vérifiez votre connexion."
            return
        }
        await preparer { try LecteurDeFichier.preparer(image, nom: nil, maximum: $0) }
    }

    func recevoir(fichier url: URL) async {
        await preparer { try LecteurDeFichier.lire(url, maximum: $0) }
    }

    func signaler(_ probleme: String) { erreur = probleme }

    func retirerLeFichier() { (fichier, apercu, erreur) = (nil, nil, nil) }

    private func preparer(_ lire: @escaping @Sendable (Int) throws -> FichierADeposer) async {
        guard let maximum = reglages?.maxSizeBytes, !preparation else { return }
        preparation = true
        defer { preparation = false }
        erreur = nil
        do {
            // Redresser et alléger une photo prend un instant : l'écran reste vivant.
            let pret = try await Task.detached(priority: .userInitiated) { try lire(maximum) }.value
            (fichier, apercu) = (pret, pret.genre == .jpeg ? UIImage(data: pret.donnees) : nil)
        } catch let refus as FichierADeposer.Refus {
            erreur = refus.message
        } catch {
            erreur = "Ce fichier n’a pas pu être lu. Choisissez-en un autre."
        }
    }

    // MARK: Envoi

    /// Un envoi en route, ou coupé, serait perdu en quittant l'écran.
    var estEnCours: Bool {
        switch etape {
        case .envoi, .interrompu: return true
        case .saisie, .recu: return false
        }
    }

    func envoyer() async {
        guard etape == .saisie else { return }
        guard let fichier else { return erreur = "Prenez une photo, ou choisissez une image ou un fichier." }
        guard let sujet else { return erreur = Self.sujetManquant(entite) }
        guard let type else { return erreur = "Choisissez le type de document." }
        let titre = nom.trimmingCharacters(in: .whitespacesAndNewlines)
        erreur = nil
        depot = service.depot(DepotDeDocument.Contenu(
            sujet: sujet, categorie: type.code, titre: titre.isEmpty ? nomPropose : titre,
            acces: estToujoursReserve ? nil : acces, fichier: fichier
        ))
        await transmettre()
    }

    func reprendre() async {
        guard case .interrompu = etape else { return }
        await transmettre()
    }

    private func transmettre() async {
        guard let depot else { return }
        etape = .envoi(0)
        // Personne ne touche l'écran pendant l'envoi : en veille, iOS le couperait peu après, et il repartirait du début.
        UIApplication.shared.isIdleTimerDisabled = true
        defer { UIApplication.shared.isIdleTimerDisabled = false }
        let envoi = Task {
            try await depot.envoyer { part in Task { @MainActor [weak self] in self?.avancer(part) } }
        }
        self.envoi = envoi
        do {
            let recu = try await envoi.value
            guard self.depot === depot else { return }
            oublierLeFichier()
            etape = .recu(recu)
        } catch {
            // Abandonné entre-temps : l'écran est déjà passé à autre chose.
            guard self.depot === depot else { return }
            await interrompre(ErreurApi.depuis(error), depot)
        }
    }

    private func avancer(_ part: Double) {
        if case .envoi(let partie) = etape, part > partie { etape = .envoi(part) }
    }

    private func interrompre(_ echec: ErreurApi, _ depot: DepotDeDocument) async {
        // Le réseau, le service, ou une adresse de stockage périmée : le même envoi peut aboutir.
        if echec.estPassagere || echec.refus == nil || echec.code == .fichierNonArrive {
            etape = .interrompu(echec)
            return
        }
        self.depot = nil
        etape = .saisie
        // Un élève que la recherche montre peut être hors des classes où ce compte dépose.
        erreur = echec.refus?.statut == 404
            ? "Votre compte ne peut rien ajouter à ce dossier. Adressez-vous à l’administration de l’école."
            : MessagesErreur.texte(echec)
        if echec.code == "FILE_TYPE_MISMATCH" || echec.code == "FILE_SIZE_MISMATCH" {
            (fichier, apercu) = (nil, nil)
        } else {
            await depot.abandonner()
        }
    }

    /// Arrête l'envoi, retire du serveur ce qu'il y a laissé et oublie le fichier.
    func abandonner() async {
        let (abandonne, enRoute) = (depot, envoi)
        enRoute?.cancel()
        oublierLeFichier()
        etape = .saisie
        _ = await enRoute?.result
        await abandonne?.abandonner()
    }

    private func oublierLeFichier() {
        (depot, envoi, fichier, apercu, nomSaisi) = (nil, nil, nil, nil, nil)
    }

    // MARK: Analyse

    /// Relit le document jusqu'au résultat de son analyse ; l'écran refermé l'arrête, pas l'analyse.
    func suivreLAnalyse() async {
        while !Task.isCancelled, case .recu(let document) = etape, document.scan.state == .enAnalyse {
            try? await Task.sleep(nanoseconds: attente)
            guard !Task.isCancelled else { return }
            if let relu = try? await service.document(document.id) { adopter(relu) }
        }
    }

    func relancerLAnalyse() async {
        guard case .recu(let document) = etape else { return }
        erreur = nil
        do {
            adopter(try await service.relancerLAnalyse(document.id))
        } catch {
            erreur = MessagesErreur.texte(error)
        }
    }

    private func adopter(_ relu: DocumentDepose) {
        if case .recu(let courant) = etape, courant.id == relu.id { etape = .recu(relu) }
    }

    /// Un autre papier pour la même personne : il reste à choisir le fichier et son type.
    func recommencer() {
        (categorie, acces, erreur, etape) = (nil, .equipe, nil, .saisie)
    }

    private static func sujetManquant(_ entite: EntiteDeDocument) -> String {
        switch entite {
        case .classe: return "Choisissez la classe concernée."
        case .employe: return "Choisissez la personne concernée."
        default: return "Choisissez l’élève concerné."
        }
    }
}
