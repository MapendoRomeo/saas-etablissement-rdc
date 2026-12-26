import Foundation
#if canImport(FoundationNetworking)
import FoundationNetworking
#endif

/// Fournit un jeton d'accès valide et le renouvelle quand le serveur le refuse.
public protocol FournisseurJeton: Sendable {
    func jetonAcces() async throws -> JetonAcces
    /// Appelé après un `401` obtenu avec `jetonRefuse` ; renvoie un jeton différent ou échoue.
    func renouveler(apresRefusDe jetonRefuse: JetonAcces) async throws -> JetonAcces
}

/// Client JSON de l'API : construit les requêtes, lit les réponses et traduit les erreurs.
public struct ClientApi: Sendable {
    public let configuration: ConfigurationApi
    private let transport: TransportHttp
    private let agent: String

    public init(configuration: ConfigurationApi, transport: TransportHttp, agent: String) {
        self.configuration = configuration
        self.transport = transport
        self.agent = agent
    }

    /// Envoie une requête sans authentification et ignore le corps de la réponse.
    public func envoyer(_ requete: RequeteApi) async throws {
        _ = try await executer(requete, jeton: nil)
    }

    public func envoyer<T: Decodable>(_ requete: RequeteApi, reponse: T.Type) async throws -> T {
        try lire(try await executer(requete, jeton: nil), reponse)
    }

    /// Exécute la requête et ne renvoie que des réponses `2xx`.
    /// `304` compte comme une réussite quand la requête portait une empreinte.
    func executer(_ requete: RequeteApi, jeton: String?) async throws -> ReponseBrute {
        let demande = try construire(requete, jeton: jeton)
        let donnees: Data
        let http: HTTPURLResponse
        do {
            (donnees, http) = try await transport.envoyer(demande)
        } catch {
            throw ErreurApi.depuis(error)
        }
        let brute = ReponseBrute(donnees, http)
        guard (200..<300).contains(brute.statut) || (brute.statut == 304 && requete.empreinteConnue != nil) else {
            throw Self.erreur(brute)
        }
        return brute
    }

    func lire<T: Decodable>(_ brute: ReponseBrute, _ type: T.Type) throws -> T {
        do {
            return try CodageJson.decoder(type, depuis: brute.donnees)
        } catch {
            throw ErreurApi.illisible(statut: brute.statut, reference: brute.reference)
        }
    }

    private func construire(_ requete: RequeteApi, jeton: String?) throws -> URLRequest {
        let url = try configuration.url(chemin: requete.chemin, parametres: requete.parametres)
        var demande = URLRequest(url: url)
        demande.httpMethod = requete.methode.rawValue
        demande.setValue("application/json, application/pdf", forHTTPHeaderField: "Accept")
        demande.setValue("fr", forHTTPHeaderField: "Accept-Language")
        demande.setValue(agent, forHTTPHeaderField: "User-Agent")
        if let corps = requete.corps {
            demande.httpBody = corps
            demande.setValue("application/json", forHTTPHeaderField: "Content-Type")
        }
        if let cle = requete.cleIdempotence {
            demande.setValue(cle, forHTTPHeaderField: "Idempotency-Key")
        }
        if let confirmation = requete.confirmation {
            demande.setValue(confirmation, forHTTPHeaderField: "X-Step-Up-Token")
        }
        if let empreinte = requete.empreinteConnue {
            demande.setValue(empreinte, forHTTPHeaderField: "If-None-Match")
        }
        if let jeton {
            demande.setValue("Bearer " + jeton, forHTTPHeaderField: "Authorization")
        }
        return demande
    }

    private struct CorpsErreur: Decodable {
        let code: String?
        let details: [String]?
        let requestId: String?
        let data: Donnees?

        /// Une forme inattendue est ignorée : elle ne doit pas cacher le code du refus.
        struct Donnees: Decodable {
            let valeurs: [String: ValeurJson]

            init(from decoder: Decoder) throws {
                valeurs = (try? decoder.singleValueContainer().decode([String: ValeurJson].self)) ?? [:]
            }
        }
    }

    /// Lecture d'une adresse signée, sans aucun en-tête d'authentification.
    static func recuperer(_ url: URL, transport: TransportHttp) async throws -> ReponseBrute {
        let brute: ReponseBrute
        do {
            let (donnees, http) = try await transport.envoyer(URLRequest(url: url))
            brute = ReponseBrute(donnees, http)
        } catch {
            throw ErreurApi.depuis(error)
        }
        guard (200..<300).contains(brute.statut) else {
            throw ErreurApi.illisible(statut: brute.statut, reference: nil)
        }
        return brute
    }

    static func erreur(_ brute: ReponseBrute) -> ErreurApi {
        guard let corps = try? CodageJson.decoder(CorpsErreur.self, depuis: brute.donnees),
              let code = corps.code, !code.isEmpty
        else { return .illisible(statut: brute.statut, reference: brute.reference) }
        return .refus(RefusApi(
            statut: brute.statut,
            code: CodeErreur(rawValue: code),
            details: corps.details ?? [],
            reference: corps.requestId ?? brute.reference,
            reessayerApres: brute.reessayerApres,
            donnees: corps.data?.valeurs ?? [:]
        ))
    }
}

struct ReponseBrute: Sendable {
    let donnees: Data
    let statut: Int
    let reference: String?
    let reessayerApres: Int?
    let typeContenu: String?
    /// `Content-Disposition` : nom de fichier proposé.
    let disposition: String?
    /// `ETag` : empreinte de la réponse, renvoyée pour éviter de la retélécharger.
    let empreinte: String?

    init(_ donnees: Data, _ http: HTTPURLResponse) {
        self.donnees = donnees
        statut = http.statusCode
        reference = http.value(forHTTPHeaderField: "x-request-id")
        reessayerApres = http.value(forHTTPHeaderField: "Retry-After").flatMap { Int($0) }
        typeContenu = http.value(forHTTPHeaderField: "Content-Type")
        disposition = http.value(forHTTPHeaderField: "Content-Disposition")
        empreinte = http.value(forHTTPHeaderField: "ETag")
    }
}

/// Client des routes protégées : ajoute le jeton d'accès et, sur `401`, rejoue une seule
/// fois la requête avec un jeton renouvelé.
public struct ClientAuthentifie: Sendable {
    private let client: ClientApi
    private let jetons: FournisseurJeton

    public init(client: ClientApi, jetons: FournisseurJeton) {
        self.client = client
        self.jetons = jetons
    }

    public func envoyer(_ requete: RequeteApi) async throws {
        _ = try await executer(requete)
    }

    public func envoyer<T: Decodable>(_ requete: RequeteApi, reponse: T.Type) async throws -> T {
        try client.lire(try await executer(requete), reponse)
    }

    /// Réponse JSON d'origine, conservée telle quelle par le cache de lecture.
    public func donnees(_ requete: RequeteApi) async throws -> Data {
        try await executer(requete).donnees
    }

    func executer(_ requete: RequeteApi) async throws -> ReponseBrute {
        let jeton = try await jetons.jetonAcces()
        do {
            return try await client.executer(requete, jeton: jeton.valeur)
        } catch let erreur as ErreurApi {
            guard Self.estRefusDeSession(erreur) else { throw erreur }
        }
        let nouveau = try await jetons.renouveler(apresRefusDe: jeton)
        do {
            return try await client.executer(requete, jeton: nouveau.valeur)
        } catch let erreur as ErreurApi {
            // Un jeton tout juste émis et déjà refusé : la session a été fermée côté serveur.
            throw Self.estRefusDeSession(erreur) ? ErreurApi.sessionExpiree : erreur
        }
    }

    /// Lien signé par notre API : il porte sa propre autorisation, la session n'est pas présentée.
    func ouvrirLienSigne(_ chemin: String) async throws -> ReponseBrute {
        try await client.executer(RequeteApi(.get, chemin), jeton: nil)
    }

    /// Seul `SESSION_INVALID` justifie un renouvellement : un autre `401` (code MFA refusé,
    /// identité à confirmer) concerne la demande, pas la session.
    static func estRefusDeSession(_ erreur: ErreurApi) -> Bool {
        erreur.refus?.statut == 401 && erreur.code == .sessionInvalide
    }
}
