import Foundation

/// Lecture seule : l'accès repose sur le lien vérifié avec l'enfant (contrats-modules § 4.12).
public struct ServiceFamille: Sendable {
    private let lecteur: LecteurApi

    public init(lecteur: LecteurApi) { self.lecteur = lecteur }

    private func chemin(_ enfant: UUID, _ suite: String) -> String {
        "/api/v1/family/children/\(enfant.texteApi)/\(suite)"
    }

    public func enfants() -> Ressource<[Enfant]> {
        lecteur.ressource(RequeteApi(.get, "/api/v1/family/children"), Liste<Enfant>.self).map(\.items)
    }

    public func notes(enfant: UUID, periode: UUID?) -> Ressource<NotesEnfant> {
        lecteur.ressource(
            RequeteApi(.get, chemin(enfant, "marks"), parametres: parametresDefinis(["period_id": periode?.texteApi])),
            NotesEnfant.self
        )
    }

    public func bulletins(enfant: UUID) -> Ressource<[Bulletin]> {
        lecteur.ressource(RequeteApi(.get, chemin(enfant, "report-cards")), Liste<Bulletin>.self).map(\.items)
    }

    public func presences(enfant: UUID, du debut: JourCalendaire?, au fin: JourCalendaire?) -> Ressource<HistoriquePresences> {
        lecteur.ressource(
            RequeteApi(.get, chemin(enfant, "attendance"), parametres: parametresDefinis(["from": debut?.iso, "to": fin?.iso])),
            HistoriquePresences.self
        )
    }

    public func emploiDuTemps(enfant: UUID) -> Ressource<EmploiDuTemps> {
        lecteur.ressource(RequeteApi(.get, chemin(enfant, "timetable")), EmploiDuTemps.self)
    }

    public func finances(enfant: UUID) -> Ressource<FinancesEnfant> {
        lecteur.ressource(RequeteApi(.get, chemin(enfant, "finance")), FinancesEnfant.self)
    }

    /// Remises que l'école a accordées ou refusées à l'enfant, toutes années comprises.
    public func remises(enfant: UUID) -> Ressource<[Remise]> {
        lecteur.ressource(
            RequeteApi(.get, "/api/v1/finance/discounts", parametres: parametresDefinis([
                "student_id": enfant.texteApi, "page_size": "100",
            ])),
            Liste<Remise>.self
        ).map { $0.items.filter(\.estDecidee) }
    }

    public func documents(enfant: UUID) -> Ressource<[DocumentPartage]> {
        lecteur.ressource(
            RequeteApi(.get, "/api/v1/documents", parametres: parametresDefinis([
                "owner_type": "student", "owner_id": enfant.texteApi, "page_size": "100",
            ])),
            Liste<DocumentPartage>.self
        ).map(\.items)
    }
}

/// Document à ouvrir dans la visionneuse du système.
public enum DocumentDistant: Hashable, Sendable {
    case bulletin(UUID)
    case facture(UUID)
    case recu(UUID)
    case fichePaie(UUID)
    /// Fichier déposé par l'école, dans le stockage ; les autres sont des PDF composés par l'API.
    case document(UUID)

    var chemin: String {
        switch self {
        case .bulletin(let id): return "/api/v1/report-cards/\(id.texteApi)/pdf"
        case .facture(let id): return "/api/v1/finance/invoices/\(id.texteApi)/pdf"
        case .recu(let id): return "/api/v1/finance/receipts/\(id.texteApi)/pdf"
        case .fichePaie(let id): return "/api/v1/payroll/payslips/\(id.texteApi)/pdf"
        case .document(let id): return "/api/v1/documents/\(id.texteApi)/download"
        }
    }
}

public struct FichierTelecharge: Equatable, Sendable {
    public let donnees: Data
    public let nom: String
}

/// Télécharge un document par une adresse signée, valable quelques minutes : celle du stockage
/// pour un fichier déposé, celle de l'API pour un PDF. Le serveur revérifie la session, le droit
/// et le lien avec l'élève à l'ouverture, puis trace la consultation.
public struct ServiceDocuments: Sendable {
    let client: ClientAuthentifie
    let configuration: ConfigurationApi
    let transport: TransportHttp
    /// Laisse finir un envoi court quand le téléphone se verrouille.
    let protecteur: ProtecteurActivite

    public init(
        client: ClientAuthentifie, configuration: ConfigurationApi, transport: TransportHttp,
        protecteur: ProtecteurActivite = SansProtection()
    ) {
        self.client = client
        self.configuration = configuration
        self.transport = transport
        self.protecteur = protecteur
    }

    private struct LienSigne: Decodable { let url: String }

    public func telecharger(_ document: DocumentDistant, nom: String) async throws -> FichierTelecharge {
        if case .document = document { return try await telechargerFichierDepose(document, nom: nom) }
        guard let lien = try await demanderLien(document) else {
            return try fichier(try await client.executer(RequeteApi(.get, document.chemin)), nom: nom)
        }
        do {
            return try fichier(try await client.ouvrirLienSigne(lien), nom: nom)
        } catch let erreur as ErreurApi where erreur.code == .lienExpire {
            // Un réseau lent a pu épuiser la durée du lien : un second, une seule fois.
            guard let nouveau = try await demanderLien(document) else { throw erreur }
            return try fichier(try await client.ouvrirLienSigne(nouveau), nom: nom)
        }
    }

    private struct DemandeDeLien: Encodable { let path: String }

    private static let racineDesLiens = "/api/v1/downloads"

    /// Adresse relative à l'API ; `nil` si le serveur, plus ancien, ne signe pas encore de lien.
    private func demanderLien(_ document: DocumentDistant) async throws -> String? {
        let lien: LienSigne
        do {
            lien = try await client.envoyer(
                RequeteApi.json(.post, Self.racineDesLiens, DemandeDeLien(path: document.chemin)), reponse: LienSigne.self
            )
        } catch let erreur as ErreurApi where erreur.statut == 404 {
            return nil
        }
        guard lien.url.hasPrefix(Self.racineDesLiens + "/") else { throw ErreurApi.illisible(statut: 201, reference: nil) }
        return lien.url
    }

    private func telechargerFichierDepose(_ document: DocumentDistant, nom: String) async throws -> FichierTelecharge {
        let reponse = try await client.executer(RequeteApi(.get, document.chemin))
        guard reponse.typeContenu?.lowercased().contains("json") == true else {
            return try fichier(reponse, nom: nom)
        }
        guard let lien = try? CodageJson.decoder(LienSigne.self, depuis: reponse.donnees), let url = URL(string: lien.url),
              Self.estAutorisee(url, configuration)
        else { throw ErreurApi.illisible(statut: reponse.statut, reference: reponse.reference) }
        // Le lien porte sa propre autorisation : le jeton de session n'est pas envoyé au stockage.
        return try fichier(try await ClientApi.recuperer(url, transport: transport), nom: nom)
    }

    static func estAutorisee(_ url: URL, _ configuration: ConfigurationApi) -> Bool {
        url.scheme?.lowercased() == "https" || configuration.urlDeBase.scheme == "http"
    }

    private func fichier(_ reponse: ReponseBrute, nom: String) throws -> FichierTelecharge {
        guard !reponse.donnees.isEmpty else { throw ErreurApi.illisible(statut: reponse.statut, reference: reponse.reference) }
        let annonce = Self.nomAnnonce(reponse.disposition)
        let extensionFichier = annonce.flatMap(Self.extensionDe) ?? Self.extensionDuType(reponse.typeContenu)
        return FichierTelecharge(donnees: reponse.donnees, nom: Self.nomSur(nom, extension: extensionFichier))
    }

    static func nomAnnonce(_ entete: String?) -> String? {
        guard let entete, let debut = entete.range(of: "filename=\"") else { return nil }
        let suite = entete[debut.upperBound...]
        return suite.firstIndex(of: "\"").map { String(suite[..<$0]) }
    }

    private static func extensionDe(_ nom: String) -> String? {
        let parties = nom.split(separator: ".")
        guard parties.count > 1, let derniere = parties.last, derniere.count <= 5,
              derniere.allSatisfy({ $0.isASCII && ($0.isLetter || $0.isNumber) })
        else { return nil }
        return derniere.lowercased()
    }

    private static func extensionDuType(_ type: String?) -> String {
        let type = type?.lowercased() ?? ""
        if type.contains("png") { return "png" }
        if type.contains("jpeg") { return "jpg" }
        return "pdf"
    }

    /// Nom de fichier sans séparateur ni caractère de contrôle, quel que soit le libellé reçu.
    static func nomSur(_ nom: String, extension extensionFichier: String) -> String {
        let nettoye = nom.unicodeScalars.map { scalaire -> Character in
            CharacterSet.alphanumerics.contains(scalaire) || " -_".unicodeScalars.contains(scalaire) ? Character(scalaire) : "-"
        }
        let base = String(nettoye).trimmingCharacters(in: CharacterSet(charactersIn: " -_"))
        return String((base.isEmpty ? "document" : base).prefix(80)) + "." + extensionFichier
    }
}
