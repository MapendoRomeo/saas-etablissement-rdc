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

    public func documents(enfant: UUID) -> Ressource<[DocumentPartage]> {
        lecteur.ressource(
            RequeteApi(.get, "/api/v1/documents", parametres: parametresDefinis([
                "owner_type": "student", "owner_id": enfant.texteApi,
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
    case document(UUID)

    var chemin: String {
        switch self {
        case .bulletin(let id): return "/api/v1/report-cards/\(id.texteApi)/pdf"
        case .facture(let id): return "/api/v1/finance/invoices/\(id.texteApi)/pdf"
        case .recu(let id): return "/api/v1/finance/receipts/\(id.texteApi)/pdf"
        case .document(let id): return "/api/v1/documents/\(id.texteApi)/download"
        }
    }
}

public struct FichierTelecharge: Equatable, Sendable {
    public let donnees: Data
    public let nom: String
}

/// Télécharge un document, soit directement, soit par l'URL signée renvoyée par l'API.
public struct ServiceDocuments: Sendable {
    private let client: ClientAuthentifie
    private let configuration: ConfigurationApi
    private let transport: TransportHttp

    public init(client: ClientAuthentifie, configuration: ConfigurationApi, transport: TransportHttp) {
        self.client = client
        self.configuration = configuration
        self.transport = transport
    }

    private struct LienSigne: Decodable { let url: String }

    public func telecharger(_ document: DocumentDistant, nom: String) async throws -> FichierTelecharge {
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
