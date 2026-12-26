import Foundation
#if canImport(FoundationNetworking)
import FoundationNetworking
#endif

/// Envoi d'un document, du premier geste jusqu'à ce que le serveur l'ait reçu et vérifié. Un envoi coupé se reprend
/// là où il en était : le serveur reconnaît le document à son identifiant, la reprise n'en crée pas un second.
public actor DepotDeDocument {
    public struct Contenu: Equatable, Sendable {
        public let sujet: SujetDeDocument
        /// Code du type de document.
        public let categorie: String
        public let titre: String
        /// `nil` : type toujours réservé, le serveur l'impose.
        public let acces: AccesAuDocument?
        public let fichier: FichierADeposer

        public init(sujet: SujetDeDocument, categorie: String, titre: String, acces: AccesAuDocument?, fichier: FichierADeposer) {
            self.sujet = sujet
            self.categorie = categorie
            // Comme le serveur : le titre rendu se compare alors à celui-ci.
            self.titre = titre.split(whereSeparator: \.isWhitespace).joined(separator: " ")
            self.acces = acces
            self.fichier = fichier
        }
    }

    /// Document ouvert par le serveur, qui attend son fichier à une adresse signée.
    private struct Attente {
        let id: UUID
        let adresse: URL
        let entetes: [String: String]
        var expireLe: Date
        /// Le fichier est peut-être arrivé alors que la réponse s'est perdue.
        var envoiTente = false
    }

    private let contenu: Contenu
    private let documents: ServiceDocuments
    private let horloge: @Sendable () -> Date
    private var attente: Attente?
    /// Une demande est restée sans réponse : le serveur a pu ouvrir un document dont l'application ignore l'identifiant.
    private var demandeSansReponse = false

    init(_ contenu: Contenu, documents: ServiceDocuments, horloge: @escaping @Sendable () -> Date) {
        self.contenu = contenu
        self.documents = documents
        self.horloge = horloge
    }

    /// Envoie le document, ou reprend l'envoi que le réseau a coupé.
    /// - Parameter progression: part du fichier réellement partie, de 0 à 1.
    /// - Returns: le document reçu, dont l'analyse commence.
    public func envoyer(progression: @escaping @Sendable (Double) -> Void) async throws -> DocumentDepose {
        try await documents.protecteur.proteger { try await self.mener(progression) }
    }

    private func mener(_ progression: @escaping @Sendable (Double) -> Void) async throws -> DocumentDepose {
        if let attente, attente.envoiTente, let recu = try await confirmerSIlEstArrive(attente.id) { return recu }
        let attente = try await ouvrir()
        try await transmettre(attente, progression)
        return try await documents.confirmer(attente.id)
    }

    /// Retire du serveur ce qu'un envoi abandonné y a laissé. Sans réseau, il l'oublie de lui-même après un jour,
    /// et personne d'autre que son auteur ne le voit d'ici là.
    public func abandonner() async {
        if let attente { try? await documents.supprimer(attente.id) } else if demandeSansReponse { try? await oublierLesDemandesPerdues() }
        attente = nil
    }

    private func confirmerSIlEstArrive(_ id: UUID) async throws -> DocumentDepose? {
        do {
            return try await documents.confirmer(id)
        } catch let erreur as ErreurApi where erreur.code == .fichierNonArrive {
            return nil
        } catch let erreur as ErreurApi where erreur.statut == 404 {
            // Oublié par le serveur entre-temps : l'envoi repart du début.
            attente = nil
            return nil
        }
    }

    private func ouvrir() async throws -> Attente {
        if let attente {
            if attente.expireLe > horloge() { return attente }
            // L'adresse signée ne sert plus, et le document qui l'attendait ferait un second.
            try await documents.supprimer(attente.id)
            self.attente = nil
        }
        if demandeSansReponse { try await oublierLesDemandesPerdues() }
        demandeSansReponse = true
        do {
            let ouvert = try await documents.ouvrir(contenu)
            demandeSansReponse = false
            let nouvelle = Attente(
                id: ouvert.document.id, adresse: ouvert.adresse, entetes: ouvert.upload.headers,
                expireLe: horloge().addingTimeInterval(ouvert.upload.expiresIn - Self.marge)
            )
            attente = nouvelle
            return nouvelle
        } catch let erreur as ErreurApi where (400..<500).contains(erreur.refus?.statut ?? 0) {
            // Refus clair : rien n'a été ouvert.
            demandeSansReponse = false
            throw erreur
        }
    }

    /// L'adresse vaut quinze minutes ; un envoi commencé avant la fin va à son terme.
    private static let marge: TimeInterval = 30

    private func transmettre(_ attente: Attente, _ progression: @escaping @Sendable (Double) -> Void) async throws {
        self.attente?.envoiTente = true
        do {
            try await documents.deposer(contenu.fichier, a: attente.adresse, entetes: attente.entetes, progression: progression)
        } catch let erreur as ErreurApi {
            // Le stockage ne reconnaît plus cette adresse : la reprise en demandera une autre.
            if erreur.statut == 403 { self.attente?.expireLe = .distantPast }
            throw erreur
        }
    }

    /// Documents ouverts sans que l'application en ait reçu l'identifiant. Le serveur ne montre les envois inachevés
    /// qu'à leur auteur : seuls les siens, aux mêmes dossier, type, titre et poids, peuvent disparaître ici.
    private func oublierLesDemandesPerdues() async throws {
        for perdu in try await documents.inacheves(contenu) { try await documents.supprimer(perdu.id) }
        demandeSansReponse = false
    }
}

/// Réponse de `POST /documents` : le document, et où envoyer son fichier.
struct DocumentOuvert: Decodable {
    struct Envoi: Decodable {
        let url: String
        let headers: [String: String]
        let expiresIn: Double
    }

    let document: DocumentDepose
    let upload: Envoi
}

extension ServiceDocuments {
    static let racine = "/api/v1/documents"

    // MARK: Consultation

    /// Une page des documents que le compte peut lire, du plus récent au plus ancien. Rien n'en est gardé sur
    /// l'appareil : un titre dit déjà la santé ou la situation d'un élève.
    public func page(_ numero: Int, _ filtre: FiltreDocuments) async throws -> Page<DocumentDepose> {
        let recherche = filtre.recherche.trimmingCharacters(in: .whitespacesAndNewlines)
        return try await client.envoyer(
            RequeteApi(.get, Self.racine, parametres: parametresDefinis([
                "q": recherche.isEmpty ? nil : recherche, "category": filtre.categorie, "owner_type": filtre.entite?.rawValue,
                "owner_id": filtre.sujet?.texteApi, "page": String(numero), "page_size": "25",
            ])),
            reponse: Page<DocumentDepose>.self
        )
    }

    public func document(_ id: UUID) async throws -> DocumentDepose {
        try await client.envoyer(RequeteApi(.get, chemin(id)), reponse: DocumentDepose.self)
    }

    public func reglages() async throws -> ReglagesDocuments {
        try await client.envoyer(RequeteApi(.get, Self.racine + "/settings"), reponse: ReglagesDocuments.self)
    }

    /// Relance une analyse que le serveur a abandonnée.
    public func relancerLAnalyse(_ id: UUID) async throws -> DocumentDepose {
        try await client.envoyer(RequeteApi(.post, chemin(id) + "/scan"), reponse: DocumentDepose.self)
    }

    // MARK: Dépôt

    public func depot(
        _ contenu: DepotDeDocument.Contenu, horloge: @escaping @Sendable () -> Date = { Date() }
    ) -> DepotDeDocument {
        DepotDeDocument(contenu, documents: self, horloge: horloge)
    }

    private struct Demande: Encodable {
        let ownerType: String
        let ownerId: String?
        let category: String
        let title: String
        let originalFilename: String
        let mimeType: String
        let sizeBytes: Int
        let accessLevel: String?
    }

    func ouvrir(_ contenu: DepotDeDocument.Contenu) async throws -> (document: DocumentDepose, adresse: URL, upload: DocumentOuvert.Envoi) {
        let fichier = contenu.fichier
        let ouvert = try await client.envoyer(
            RequeteApi.json(.post, Self.racine, Demande(
                ownerType: contenu.sujet.entite.rawValue, ownerId: contenu.sujet.id?.texteApi, category: contenu.categorie,
                title: contenu.titre, originalFilename: fichier.nomDeFichier(titre: contenu.titre), mimeType: fichier.genre.rawValue,
                sizeBytes: fichier.donnees.count, accessLevel: contenu.acces?.rawValue
            )),
            reponse: DocumentOuvert.self
        )
        // Le fichier d'un élève ne part jamais en clair.
        guard let adresse = URL(string: ouvert.upload.url), Self.estAutorisee(adresse, configuration) else {
            throw ErreurApi.illisible(statut: 201, reference: nil)
        }
        return (ouvert.document, adresse, ouvert.upload)
    }

    /// L'adresse porte sa propre autorisation : le jeton de session n'est pas envoyé au stockage.
    func deposer(
        _ fichier: FichierADeposer, a adresse: URL, entetes: [String: String], progression: @escaping @Sendable (Double) -> Void
    ) async throws {
        var requete = URLRequest(url: adresse)
        requete.httpMethod = RequeteApi.Methode.put.rawValue
        for (nom, valeur) in entetes { requete.setValue(valeur, forHTTPHeaderField: nom) }
        let statut: Int
        do {
            statut = try await transport.deposer(fichier.donnees, requete, progression: progression).1.statusCode
        } catch {
            throw ErreurApi.depuis(error)
        }
        guard (200..<300).contains(statut) else { throw ErreurApi.illisible(statut: statut, reference: nil) }
    }

    /// Fait vérifier ce qui est réellement arrivé. Rejouée, la demande rend le document tel qu'il est.
    func confirmer(_ id: UUID) async throws -> DocumentDepose {
        try await client.envoyer(RequeteApi(.post, chemin(id) + "/complete"), reponse: DocumentDepose.self)
    }

    func supprimer(_ id: UUID) async throws {
        do {
            try await client.envoyer(RequeteApi(.delete, chemin(id)))
        } catch let erreur as ErreurApi where erreur.statut == 404 {}
    }

    func inacheves(_ contenu: DepotDeDocument.Contenu) async throws -> [DocumentDepose] {
        try await client.envoyer(
            RequeteApi(.get, Self.racine, parametres: parametresDefinis([
                "owner_type": contenu.sujet.entite.rawValue, "owner_id": contenu.sujet.id?.texteApi, "category": contenu.categorie,
                "status": "pending", "page_size": "100",
            ])),
            reponse: Page<DocumentDepose>.self
        ).items.filter {
            $0.scan.state == .nonRecu && $0.title == contenu.titre && $0.sizeBytes == contenu.fichier.donnees.count
        }
    }

    private func chemin(_ id: UUID) -> String { Self.racine + "/" + id.texteApi }
}
