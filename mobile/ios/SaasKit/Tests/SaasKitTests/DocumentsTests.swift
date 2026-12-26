import XCTest
#if canImport(FoundationNetworking)
import FoundationNetworking
#endif
@testable import SaasKit

/// Documents du personnel (UX-DOC-01, UX-DOC-02) et photos des élèves : requêtes exactes, réponses réelles du serveur,
/// envoi coupé puis repris, rien de gardé ni d'envoyé qui ne doive l'être.
final class DocumentsTests: XCTestCase {
    private static let a = "01900000-0000-7000-8000-0000000000aa"
    private static let b = "01900000-0000-7000-8000-0000000000bb"
    private static let c = "01900000-0000-7000-8000-0000000000cc"
    private let eleve = UUID(uuidString: "01900000-0000-7000-8000-0000000000aa")!
    private var racine: URL!

    override func setUpWithError() throws {
        racine = FileManager.default.temporaryDirectory.appendingPathComponent("documents-" + UUID().uuidString)
    }

    override func tearDownWithError() throws {
        try? FileManager.default.removeItem(at: racine)
    }

    private func client(_ serveur: TransportHttp) async throws -> ClientAuthentifie {
        let api = ClientApi(configuration: Exemple.configuration, transport: serveur, agent: "Tests")
        let sessions = GestionnaireSession(client: api, coffre: CoffreMemoire())
        try await sessions.ouvrir(Exemple.session(accesExpireLe: Date().addingTimeInterval(86_400)))
        return ClientAuthentifie(client: api, jetons: sessions)
    }

    private func documents(_ serveur: TransportHttp) async throws -> ServiceDocuments {
        ServiceDocuments(client: try await client(serveur), configuration: Exemple.configuration, transport: serveur)
    }

    private func parametres(_ requete: URLRequest?) -> [String: String] {
        guard let url = requete?.url, let composants = URLComponents(url: url, resolvingAgainstBaseURL: false) else { return [:] }
        return Dictionary(uniqueKeysWithValues: (composants.queryItems ?? []).map { ($0.name, $0.value ?? "") })
    }

    /// « POST /documents », sans le préfixe de l'API ; l'adresse entière pour le stockage.
    private static func route(_ requete: URLRequest) -> String {
        let url = requete.url!
        let chemin = url.host == "api.test" ? url.path.replacingOccurrences(of: "/api/v1", with: "") : url.absoluteString
        return (requete.httpMethod ?? "") + " " + chemin
    }

    // MARK: Réponses du serveur

    private static func document(
        _ id: String = a, titre: String = "Acte de naissance", etat: String = "clean", message: String = "Fichier contrôlé, prêt à être téléchargé.",
        acces: String = "staff", sensible: Bool = false, proprietaire: String = #"{"type":"student","id":"\#(a)","label":"Kabila Aline","year_id":null}"#,
        taille: Int = 812_000, fichier: String = "acte.jpg"
    ) -> String {
        """
        {"id":"\(id)","title":"\(titre)","category":"identity","category_label":"Pièce d'identité","original_filename":"\(fichier)",
         "mime_type":"image/jpeg","size_bytes":\(taille),"access_level":"\(acces)","sensitive":\(sensible),
         "status":"\(etat == "clean" ? "available" : "uploaded")","scan":{"state":"\(etat)","message":"\(message)"},"owner":\(proprietaire),
         "uploaded_by":{"user_id":"\(b)","label":"Secrétariat"},"created_at":"2026-12-26T08:00:00.123456Z","scanned_at":null,
         "can_download":\(etat == "clean"),"can_delete":true,"can_rescan":\(etat == "failed")}
        """
    }

    private static func liste(_ documents: [String], total: Int? = nil) -> String {
        "{\"items\":[" + documents.joined(separator: ",") + "],\"page\":1,\"page_size\":25,\"total\":\(total ?? documents.count)}"
    }

    // MARK: Liste

    func testLaListeDemandeSesFiltresEtDitTout() async throws {
        let proprietaires = [
            #"{"type":"employee","id":"\#(Self.b)","label":"Nzuzi Albert","year_id":null}"#,
            #"{"type":"class","id":"\#(Self.c)","label":"1re A","year_id":null}"#, #"{"type":"school","id":null,"label":null,"year_id":null}"#,
        ]
        let corps = Self.liste([
            Self.document(acces: "restricted", sensible: true), Self.document(Self.b, proprietaire: proprietaires[0]),
            Self.document(Self.c, acces: "family", sensible: true, proprietaire: proprietaires[1]),
            Self.document("01900000-0000-7000-8000-0000000000dd", proprietaire: proprietaires[2]),
        ], total: 130)
        let serveur = ServeurSimule { _, _ in .json(corps, entetes: ["ETag": "\"v1\""]) }
        let service = try await documents(serveur)
        let page = try await service.page(2, FiltreDocuments(recherche: " acte kabila ", categorie: "identity", entite: .eleve))
        XCTAssertEqual(serveur.requetes.map(Self.route), ["GET /documents"])
        XCTAssertEqual(parametres(serveur.requetes.first), [
            "q": "acte kabila", "category": "identity", "owner_type": "student", "page": "2", "page_size": "25",
        ])
        XCTAssertEqual(page.total, 130)
        XCTAssertTrue(page.aUneSuite)
        XCTAssertEqual(page.items.map(\.rattachement), [
            "Élève\u{00A0}: Kabila Aline", "Personnel\u{00A0}: Nzuzi Albert", "Classe\u{00A0}: 1re A", "Établissement",
        ])
        // Une pièce sensible partagée avec la famille garde son cadenas pour l'équipe.
        XCTAssertEqual(page.items.map(\.estReserve), [true, false, true, false])
        XCTAssertEqual(page.items.first?.sizeBytes.map(FormatTaille.texte), "793\u{00A0}Ko")
        XCTAssertFalse(FileManager.default.fileExists(atPath: racine.path), "Rien d'un document ne reste sur l'appareil.")
    }

    func testLeDossierDUnEleveNeDemandeQueLeSien() async throws {
        let serveur = ServeurSimule { _, _ in .json(Self.liste([])) }
        _ = try await documents(serveur).page(1, FiltreDocuments(entite: .eleve, sujet: eleve))
        XCTAssertEqual(parametres(serveur.requetes.first), ["owner_type": "student", "owner_id": Self.a, "page": "1", "page_size": "25"])
    }

    func testChaqueEtatDAnalyseSeDitEtUnRefusDitPourquoi() async throws {
        let etats: [(code: String, libelle: String)] = [
            ("clean", "Disponible"), ("pending", "Analyse en cours"), ("awaiting_upload", "Envoi non terminé"),
            ("unavailable", "Analyse en attente"), ("failed", "Analyse échouée"), ("infected", "Bloqué"), ("rejected", "Refusé"),
            ("etat_futur", "État inconnu"),
        ]
        for (code, libelle) in etats {
            let serveur = ServeurSimule { _, _ in .json(Self.document(etat: code, message: "Fichier refusé : il n'est pas complet.")) }
            let lu = try await documents(serveur).document(eleve)
            XCTAssertEqual(lu.libelleEtat, libelle)
            XCTAssertEqual(lu.motif, code == "clean" ? nil : "Fichier refusé : il n’est pas complet.", code)
            XCTAssertEqual(lu.canDownload, code == "clean")
        }
    }

    private static let reglages = """
    {"max_size_bytes":20971520,"mime_types":[{"code":"application/pdf","label":"PDF"},{"code":"image/jpeg","label":"JPEG"}],
     "categories":[{"code":"identity","label":"Pièce d'identité","owner_types":["student","employee"],"sensitive":true},
       {"code":"school_record","label":"Dossier scolaire","owner_types":["student"],"sensitive":false},
       {"code":"regulation","label":"Règlement ou circulaire","owner_types":["school","class"],"sensitive":false},
       {"code":"other","label":"Autre document","owner_types":[],"sensitive":false}],
     "storage_available":true,"scanner_available":true}
    """

    func testLesTypesProposesSuiventLeDossierChoisi() async throws {
        let serveur = ServeurSimule { _, _ in .json(Self.reglages) }
        let reglages = try await documents(serveur).reglages()
        XCTAssertEqual(serveur.requetes.map(Self.route), ["GET /documents/settings"])
        XCTAssertEqual(reglages.maxSizeBytes, 20 * 1_048_576)
        XCTAssertEqual(reglages.categories(pour: .eleve).map(\.code), ["identity", "school_record", "other"])
        XCTAssertEqual(reglages.categories(pour: .classe).map(\.code), ["regulation", "other"])
        XCTAssertEqual(reglages.categories(pour: .eleve).map(\.sensitive), [true, false, false])
    }

    // MARK: Fichier

    /// JPEG synthétique : JFIF, Exif et XMP qui portent un lieu, celui qu'une GoPro range à sa façon, un commentaire, une
    /// table, des pixels où FF se rencontre, une seconde table, un second passage.
    private static func jpeg(avecMetadonnees: Bool = true) -> Data {
        var octets: [UInt8] = [0xFF, 0xD8]
        func ajouter(_ marque: UInt8, _ contenu: [UInt8]) {
            let taille = contenu.count + 2
            octets.append(contentsOf: [0xFF, marque, UInt8(taille >> 8), UInt8(taille & 0xFF)])
            octets.append(contentsOf: contenu)
        }
        func ajouter(_ marque: UInt8, _ contenu: String) { ajouter(marque, Array(contenu.utf8)) }
        ajouter(0xE0, "JFIF\0")
        if avecMetadonnees {
            ajouter(0xE1, "Exif\0\0GPS-SECRET")
            ajouter(0xE1, "http://ns.adobe.com/xap/1.0/ LIEU-SECRET")
            ajouter(0xE6, "GoPro POSITION-SECRETE")
            ajouter(0xED, "Photoshop VILLE-SECRETE")
            ajouter(0xFE, "APPAREIL-SECRET")
        }
        ajouter(0xDB, [0, 1, 2])
        ajouter(0xDA, [1, 1, 0])
        octets.append(contentsOf: [7, 0xFF, 0x00, 8, 0xFF, 0xD3, 9])
        ajouter(0xC4, [0xFF, 0xD9])
        ajouter(0xDA, [2])
        octets.append(contentsOf: [10, 11, 0xFF, 0xD9])
        return Data(octets)
    }

    private static func contient(_ donnees: Data, _ texte: String) -> Bool { donnees.range(of: Data(texte.utf8)) != nil }

    func testUnePhotoPartSansLieuNiAppareil() throws {
        let brute = Self.jpeg()
        // Une vidéo ou une seconde photo collée derrière porte, elle aussi, son lieu.
        let suivie = brute + Self.jpeg() + Data("ftypmp42 VIDEO-SECRETE".utf8)
        for photo in [brute, suivie] {
            let fichier = try FichierADeposer(photo, maximum: 1_000_000)
            XCTAssertEqual(fichier.genre, .jpeg)
            for secret in ["GPS", "LIEU", "POSITION", "VILLE", "APPAREIL", "VIDEO", "Exif", "SECRET"] {
                XCTAssertFalse(Self.contient(fichier.donnees, secret), secret)
            }
            XCTAssertEqual(fichier.donnees, Self.jpeg(avecMetadonnees: false), "Les tables, les pixels et les deux passages restent.")
        }
        XCTAssertTrue(Self.contient(brute, "GPS-SECRET"), "L'exemple en porte bien un.")
    }

    func testUnePhotoCoupeeOuAbimeeEstRefusee() {
        let entiere = Self.jpeg()
        for taille in 3..<entiere.count {
            XCTAssertThrowsError(try FichierADeposer(entiere.prefix(taille), maximum: 1_000_000)) {
                XCTAssertEqual($0 as? FichierADeposer.Refus, .abime, "\(taille) octets")
            }
        }
    }

    func testLeGenreVientDesOctetsEtNonDuNom() throws {
        let pdf = try FichierADeposer(Data("%PDF-1.7\n%%EOF".utf8), nom: "Bulletin 2025.v2.pdf", maximum: 100)
        XCTAssertEqual(pdf.genre, .pdf)
        XCTAssertEqual(pdf.nom, "Bulletin 2025.v2")
        XCTAssertNil(try FichierADeposer(Data("%PDF-%%EOF".utf8), nom: ".pdf", maximum: 100).nom)

        func refus(_ donnees: Data, _ maximum: Int = 1_000) -> FichierADeposer.Refus? {
            do {
                _ = try FichierADeposer(donnees, nom: "acte.pdf", maximum: maximum)
                return nil
            } catch { return error as? FichierADeposer.Refus }
        }
        XCTAssertEqual(refus(Data("<html>".utf8)), .genre)
        XCTAssertEqual(refus(Data()), .vide)
        let lourd = Data("%PDF-".utf8) + Data(count: 25 * 1_048_576)
        XCTAssertEqual(refus(lourd, 20 * 1_048_576)?.message, "Ce fichier pèse 25\u{00A0}Mo : 20\u{00A0}Mo au plus.")
    }

    /// Un PDF reçu à moitié ne serait refusé qu'après son envoi, long sur un réseau lent (`pdf_complet`, module-document).
    func testUnPdfCoupeEstRefuseAvantLEnvoi() throws {
        let entier = Data("%PDF-1.7\n".utf8) + Data(count: 5_000) + Data("\n%%EOF\n".utf8)
        XCTAssertEqual(try FichierADeposer(entier, maximum: 10_000).donnees, entier)
        XCTAssertNoThrow(try FichierADeposer(entier + Data(count: 1_000), maximum: 10_000), "Le serveur admet un reste après la fin.")
        for coupe in [entier.prefix(4_000), Data("%PDF-1.7\n%%EOF".utf8) + Data(count: 5_000)] {
            XCTAssertThrowsError(try FichierADeposer(coupe, maximum: 10_000)) { XCTAssertEqual($0 as? FichierADeposer.Refus, .abime) }
        }
    }

    func testLePoidsSeLitEnFrancais() {
        XCTAssertEqual([10, 320 * 1_024, 1_048_575, 1_468_006, 20 * 1_048_576].map(FormatTaille.texte), [
            "1\u{00A0}Ko", "320\u{00A0}Ko", "1024\u{00A0}Ko", "1,4\u{00A0}Mo", "20\u{00A0}Mo",
        ])
    }

    // MARK: Dépôt

    private static let adresse = "https://stockage.test/depot/1?signature=s"

    private static func ouverture(_ id: String = a, adresse: String = adresse) -> String {
        """
        {"document":\(document(id, etat: "awaiting_upload")),
         "upload":{"method":"PUT","url":"\(adresse)","headers":{"Content-Type":"image/jpeg"},"expires_in":900}}
        """
    }

    private static let enAnalyse = document(etat: "pending", message: "Analyse antivirus en cours.")

    private func contenu(titre: String = "Acte de naissance", acces: AccesAuDocument? = .equipe) throws -> DepotDeDocument.Contenu {
        DepotDeDocument.Contenu(
            sujet: SujetDeDocument(entite: .eleve, id: eleve, nom: "Kabila Aline"), categorie: "school_record", titre: titre, acces: acces,
            fichier: try FichierADeposer(Self.jpeg(), maximum: 1_000_000)
        )
    }

    /// Serveur et stockage sans panne ; `particulier` répond d'abord, selon le rang de la requête.
    private func serveur(
        _ particulier: @escaping @Sendable (String, Int) throws -> ServeurSimule.Reponse? = { _, _ in nil }
    ) -> ServeurSimule {
        ServeurSimule { requete, rang in
            let route = Self.route(requete)
            if let reponse = try particulier(route, rang) { return reponse }
            switch route {
            case "POST /documents": return .json(Self.ouverture(), statut: 201)
            case "PUT " + Self.adresse: return .init()
            case "POST /documents/\(Self.a)/complete": return .json(Self.enAnalyse)
            case let route where route.hasPrefix("DELETE "): return .init(statut: 204)
            default: return .erreur(404, "NOT_FOUND")
            }
        }
    }

    private static let envoiEntier = ["POST /documents", "PUT " + adresse, "POST /documents/\(a)/complete"]

    func testUnDepotOuvreEnvoiePuisFaitVerifierLeFichier() async throws {
        let serveur = serveur()
        let contenu = try contenu(titre: "  Acte  de naissance 2026/2027 ")
        let recu = try await documents(serveur).depot(contenu).envoyer { _ in }
        XCTAssertEqual(recu.libelleEtat, "Analyse en cours")
        XCTAssertEqual(serveur.requetes.map(Self.route), Self.envoiEntier)

        let demande = serveur.requetes[0].corpsJson
        XCTAssertEqual(demande["owner_type"] as? String, "student")
        XCTAssertEqual(demande["owner_id"] as? String, Self.a)
        XCTAssertEqual(demande["category"] as? String, "school_record")
        XCTAssertEqual(demande["title"] as? String, "Acte de naissance 2026/2027")
        XCTAssertEqual(demande["original_filename"] as? String, "Acte de naissance 2026-2027.jpg", "Le serveur couperait le nom à la barre.")
        XCTAssertEqual(demande["mime_type"] as? String, "image/jpeg")
        XCTAssertEqual(demande["size_bytes"] as? Int, contenu.fichier.donnees.count)
        XCTAssertEqual(demande["access_level"] as? String, "staff")

        let envoi = serveur.requetes[1]
        XCTAssertEqual(envoi.httpBody, contenu.fichier.donnees)
        XCTAssertFalse(Self.contient(try XCTUnwrap(envoi.httpBody), "SECRET"))
        XCTAssertEqual(envoi.value(forHTTPHeaderField: "Content-Type"), "image/jpeg")
        XCTAssertNil(envoi.value(forHTTPHeaderField: "Authorization"), "Le stockage ne reçoit jamais la session.")
    }

    func testUnTypeToujoursReserveLaisseLeServeurDecider() async throws {
        let serveur = serveur()
        _ = try await documents(serveur).depot(try contenu(acces: nil)).envoyer { _ in }
        XCTAssertNil(serveur.requetes[0].corpsJson["access_level"], "Tout autre niveau serait refusé.")
    }

    func testLaProgressionEstCelleDuTransport() async throws {
        struct Mesure: TransportHttp {
            let serveur: ServeurSimule
            func envoyer(_ requete: URLRequest) async throws -> (Data, HTTPURLResponse) { try await serveur.envoyer(requete) }
            func deposer(
                _ fichier: Data, _ requete: URLRequest, progression: @escaping @Sendable (Double) -> Void
            ) async throws -> (Data, HTTPURLResponse) {
                for part in [0.25, 0.75, 1] { progression(part) }
                return try await serveur.envoyer(requete)
            }
        }
        let parts = Journal<Double>()
        _ = try await documents(Mesure(serveur: serveur())).depot(try contenu()).envoyer { parts.ajouter($0) }
        XCTAssertEqual(parts.tout, [0.25, 0.75, 1])
    }

    // MARK: Réseau instable

    /// Le réseau tombe pendant l'envoi : la reprise renvoie le fichier au même document.
    func testUnEnvoiCoupeSeReprendSurLeMemeDocument() async throws {
        let serveur = serveur { route, rang in
            if route.hasPrefix("PUT "), rang == 2 { throw URLError(.networkConnectionLost) }
            // Le serveur n'a rien reçu : il le dit à la première vérification.
            if route.hasSuffix("/complete"), rang == 3 { return .erreur(409, "UPLOAD_MISSING") }
            return nil
        }
        let depot = try await documents(serveur).depot(try contenu())
        await assertEchec(try await depot.envoyer { _ in }, .horsLigne)
        let recu = try await depot.envoyer { _ in }
        XCTAssertEqual(recu.id, eleve)
        XCTAssertEqual(serveur.requetes.map(Self.route), [
            "POST /documents", "PUT " + Self.adresse, "POST /documents/\(Self.a)/complete", "PUT " + Self.adresse, "POST /documents/\(Self.a)/complete",
        ], "Un seul document ouvert, une seule adresse.")
    }

    /// Le fichier est arrivé, mais la réponse s'est perdue : rien n'est renvoyé, rien n'est doublé.
    func testUneReponsePerdueNeRenvoiePasLeFichier() async throws {
        for perdue in [2, 3] {
            let serveur = serveur { _, rang in
                if rang == perdue { throw URLError(.timedOut) }
                return nil
            }
            let depot = try await documents(serveur).depot(try contenu())
            await assertEchec(try await depot.envoyer { _ in }, .delaiDepasse)
            let recu = try await depot.envoyer { _ in }
            XCTAssertEqual(recu.libelleEtat, "Analyse en cours")
            XCTAssertEqual(serveur.requetes.filter { $0.httpMethod == "PUT" }.count, 1, "Requête perdue : \(perdue)")
            XCTAssertEqual(serveur.requetes.map(Self.route).filter { $0 == "POST /documents" }.count, 1)
        }
    }

    /// Le serveur a ouvert un document dont l'identifiant s'est perdu : il est retiré avant d'en ouvrir un autre.
    func testUneDemandeSansReponseNeLaissePasDeSecondDocument() async throws {
        let poids = try contenu().fichier.donnees.count
        let perdu = Self.document(Self.b, etat: "awaiting_upload", taille: poids)
        // Un autre envoi de la même personne, resté en route : il n'est pas à cet écran.
        let autre = Self.document(Self.c, titre: "Bulletin", etat: "awaiting_upload", taille: poids)
        let serveur = serveur { route, rang in
            if rang == 1 { throw URLError(.timedOut) }
            return route == "GET /documents" ? .json(Self.liste([perdu, autre])) : nil
        }
        let depot = try await documents(serveur).depot(try contenu())
        await assertEchec(try await depot.envoyer { _ in }, .delaiDepasse)
        _ = try await depot.envoyer { _ in }
        XCTAssertEqual(serveur.requetes.map(Self.route), ["POST /documents", "GET /documents", "DELETE /documents/\(Self.b)"] + Self.envoiEntier)
        XCTAssertEqual(parametres(serveur.requetes[1]), [
            "owner_type": "student", "owner_id": Self.a, "category": "school_record", "status": "pending", "page_size": "100",
        ])
    }

    func testUneAdressePerimeeEstRemplaceeSansSecondDocument() async throws {
        let horloge = HorlogeSimulee()
        let serveur = serveur { route, rang in
            if route.hasPrefix("PUT "), rang == 2 { throw URLError(.networkConnectionLost) }
            if route.hasSuffix("/complete"), rang == 3 { return .erreur(409, "UPLOAD_MISSING") }
            return nil
        }
        let depot = try await documents(serveur).depot(try contenu(), horloge: horloge.lecture)
        await assertEchec(try await depot.envoyer { _ in }, .horsLigne)
        horloge.avancer(16 * 60)
        _ = try await depot.envoyer { _ in }
        XCTAssertEqual(serveur.requetes.map(Self.route).suffix(4), ["DELETE /documents/\(Self.a)"] + Self.envoiEntier)

        // Le stockage la refuse avant l'heure : même suite, au geste suivant.
        let refusee = self.serveur { route, rang in
            if route.hasPrefix("PUT "), rang == 2 { return .init(statut: 403) }
            if route.hasSuffix("/complete"), rang == 3 { return .erreur(409, "UPLOAD_MISSING") }
            return nil
        }
        let second = try await documents(refusee).depot(try contenu())
        await assertEchec(try await second.envoyer { _ in }, .illisible(statut: 403, reference: nil))
        _ = try await second.envoyer { _ in }
        XCTAssertEqual(refusee.requetes.map(Self.route).suffix(4), ["DELETE /documents/\(Self.a)"] + Self.envoiEntier)
    }

    func testAbandonnerRetireCeQuiAttendaitSurLeServeur() async throws {
        let serveur = serveur { route, _ in
            if route.hasPrefix("PUT ") { throw URLError(.networkConnectionLost) }
            return nil
        }
        let depot = try await documents(serveur).depot(try contenu())
        await assertEchec(try await depot.envoyer { _ in }, .horsLigne)
        await depot.abandonner()
        XCTAssertEqual(serveur.requetes.last.map(Self.route), "DELETE /documents/\(Self.a)")

        // Rien n'a été ouvert : il n'y a rien à retirer.
        let refuse = self.serveur { _, _ in .erreur(403, "FORBIDDEN") }
        let jamaisOuvert = try await documents(refuse).depot(try contenu())
        _ = try? await jamaisOuvert.envoyer { _ in }
        await jamaisOuvert.abandonner()
        XCTAssertEqual(refuse.requetes.count, 1)
    }

    func testLeFichierNePartJamaisEnClair() async throws {
        let serveur = serveur { route, _ in
            route == "POST /documents" ? .json(Self.ouverture(adresse: "http://stockage.test/depot/1"), statut: 201) : nil
        }
        await assertEchec(try await documents(serveur).depot(try contenu()).envoyer { _ in }, .illisible(statut: 201, reference: nil))
        XCTAssertTrue(serveur.requetes.allSatisfy { $0.httpMethod != "PUT" })
    }

    func testUnRefusDuServeurSeDitEnFrancais() {
        let attendus: [CodeErreur: String] = [
            "UPLOAD_MISSING": "Le fichier n’est pas arrivé jusqu’à l’école. Reprenez l’envoi.",
            "FILE_TYPE_MISMATCH": "Fichier refusé : ce n’est ni un PDF, ni une image. Choisissez-en un autre.",
            "FILE_SIZE_MISMATCH": "Fichier refusé : il est arrivé incomplet. Choisissez-le à nouveau.",
            "TOO_MANY_UPLOADS": "Trop d’envois sont restés en cours. Réessayez dans un quart d’heure.",
        ]
        for (code, message) in attendus { XCTAssertEqual(MessagesErreur.texte(RefusApi(statut: 409, code: code)), message) }
    }

    // MARK: Droits

    private func profil(_ roles: [String], _ droits: [String], limites: [String] = [], modules: [String]? = nil) throws -> ProfilUtilisateur {
        func textes(_ valeurs: [String]) -> String { "[" + valeurs.map { "\"\($0)\"" }.joined(separator: ",") + "]" }
        // Un rôle créé par l'école n'est pas un rôle du système.
        let codes = roles.map { role -> String in
            let genre = role == "SECRETAIRE" ? "custom" : "system"
            return #"{"kind":"\#(genre)","code":"\#(role)","name":"\#(role)"}"#
        }
        let souscrits = modules.map(textes) ?? "null"
        return try CodageJson.decoder(ProfilUtilisateur.self, depuis: Data("""
        {"user":{"id":"\(Self.a)","email":"a@b.cd"},"tenant":{"id":"\(Self.a)","name":"École Lumière"},"is_owner":false,
         "roles":[\(codes.joined(separator: ","))],"permissions":\(textes(droits)),"limited_permissions":\(textes(limites)),
         "modules":\(souscrits),"person":null,
         "profiles":{"teacher_id":null,"student_id":null,"guardian_id":null,"employee_id":null},"current_year":null,"periods":[]}
        """.utf8))
    }

    func testLesDocumentsSontPourLEquipeJamaisPourUneFamille() throws {
        let depot = ["document.read", "document.upload", "student.read"]
        let secretaire = try profil(["SECRETAIRE"], depot)
        XCTAssertEqual(NavigationParRole.ecrans(.consultation, secretaire), [.documents])
        XCTAssertTrue(secretaire.deposeDesDocuments())
        let surveillant = try profil(["SURVEILLANT"], ["document.read", "student.read"])
        XCTAssertTrue(NavigationParRole.ecrans(.surveillance, surveillant).contains(.documents))
        XCTAssertFalse(surveillant.deposeDesDocuments(), "Il lit, il ne dépose pas.")

        for role in ["PARENT", "ELEVE"] {
            for modules in [nil, ["school", "documents"]] {
                let famille = try profil([role], ["document.read", "student.read"], modules: modules)
                for espace in Espace.allCases { XCTAssertFalse(NavigationParRole.ecrans(espace, famille).contains(.documents), "\(role), \(espace)") }
                XCTAssertFalse(NavigationParRole.peutOuvrir(.documents, famille))
                XCTAssertFalse(famille.deposeDesDocuments())
            }
        }
        let sansModule = try profil(["SECRETAIRE"], depot, modules: ["school", "people"])
        XCTAssertEqual(NavigationParRole.ecrans(.consultation, sansModule), [])
        XCTAssertFalse(sansModule.deposeDesDocuments())
        XCTAssertEqual(NavigationParRole.ecrans(.consultation, try profil(["PERSONNEL"], ["student.read"])), [])
    }

    /// Dans une petite école, la secrétaire a souvent ses propres enfants inscrits.
    func testUneSecretaireQuiEstAussiParenteGardeSonTravail() throws {
        let droits = ["document.read", "document.upload", "student.read"]
        let elle = try profil(["SECRETAIRE", "PARENT"], droits)
        XCTAssertEqual(NavigationParRole.espaces(elle), [.parent, .consultation])
        XCTAssertFalse(NavigationParRole.ecrans(.parent, elle).contains(.documents), "Son espace Parent reste celui de ses enfants.")
        XCTAssertTrue(NavigationParRole.ecrans(.consultation, elle).contains(.documents))
        XCTAssertEqual(NavigationParRole.espaces(try profil(["PARENT"], droits)), [.parent])
        XCTAssertEqual(NavigationParRole.espaces(try profil(["PERSONNEL", "PARENT"], ["student.read"])), [.parent], "Rien à y faire : pas d'espace vide.")
        XCTAssertEqual(NavigationParRole.espaces(try profil(["SURVEILLANT", "PARENT"], droits)), [.surveillance, .parent])
    }

    func testCeQueChacunPeutRattacherEtReserver() throws {
        let directeur = try profil(
            ["DIRECTEUR"], ["document.upload", "student.read", "academic.class.read", "employee.read", "contract.read", "student.update"]
        )
        XCTAssertEqual(directeur.sujetsDeDocument, [.eleve, .classe, .employe, .etablissement])
        XCTAssertEqual(directeur.acces(pour: .eleve), [.equipe, .famille, .reserve])
        XCTAssertEqual(directeur.acces(pour: .classe), [.equipe, .famille])
        XCTAssertEqual(directeur.acces(pour: .employe), [.equipe])
        // Un enseignant ne dépose ni pour toute l'école, ni une pièce qu'il ne pourrait pas relire.
        let enseignant = try profil(
            ["ENSEIGNANT"], ["document.upload", "student.read", "academic.class.read"], limites: ["document.upload", "student.read"]
        )
        XCTAssertEqual(enseignant.sujetsDeDocument, [.eleve, .classe])
        XCTAssertEqual(enseignant.acces(pour: .eleve), [.equipe, .famille])
        // L'annuaire du personnel n'ouvre pas ses dossiers : le serveur refuserait.
        let bibliothecaire = try profil(["BIBLIOTHECAIRE"], ["document.upload", "student.read", "academic.class.read", "employee.read"])
        XCTAssertEqual(bibliothecaire.sujetsDeDocument, [.eleve, .classe, .etablissement])
        let sansRien = try profil(["SECRETAIRE"], ["document.read", "document.upload"], limites: ["document.upload"])
        XCTAssertFalse(sansRien.deposeDesDocuments(), "Aucun dossier où déposer : pas de bouton.")
        // La fiche d'un élève ne propose pas ce que le serveur refuserait.
        let sansEleves = try profil(["SECRETAIRE"], ["document.upload", "academic.class.read"])
        let fiche = SujetDeDocument(entite: .eleve, id: UUID(), nom: "Kabila Aline")
        XCTAssertTrue(sansEleves.deposeDesDocuments())
        XCTAssertFalse(sansEleves.deposeDesDocuments(pour: fiche))
        XCTAssertTrue(enseignant.deposeDesDocuments(pour: fiche))
    }

    func testUnDocumentRefuseMeneALaListe() throws {
        func ecran(_ type: String) throws -> OuvertureNotification {
            let notification = try CodageJson.decoder(NotificationRecue.self, depuis: Data("""
            {"id":"\(Self.a)","notification_type":"\(type)","title":"T","body":"C","link":"/documents","data":{"document_id":"\(Self.b)"},
             "read_at":null,"created_at":"2026-12-26T08:00:00Z"}
            """.utf8))
            return NavigationParRole.ouverture(notification, try profil(["SECRETAIRE"], ["document.read", "document.upload"]))
        }
        XCTAssertEqual(try ecran("document.rejected"), .ecran(.documents))
        XCTAssertEqual(try ecran("document.available"), .refusee, "Celle-là s'adresse aux familles.")
    }

    // MARK: À qui rattacher un document

    func testLaRechercheDitDeQuiIlSAgit() async throws {
        let serveur = ServeurSimule { requete, _ in
            switch requete.url?.path {
            case "/api/v1/students":
                return .json(#"{"items":[{"id":"\#(Self.a)","matricule":"ELV-1","display_name":"Kabila Aline","class":{"id":"\#(Self.b)","display_name":"1re A"},"photo_version":null}],"page":1,"page_size":50,"total":80}"#)
            case "/api/v1/staff/employees":
                return .json(#"{"items":[{"id":"\#(Self.b)","display_name":"Nzuzi Albert","employee_number":"EMP-7"}],"page":1,"page_size":50,"total":1}"#)
            default:
                return .json(#"{"items":[{"id":"\#(Self.c)","display_name":"1re A","student_count":31,"homeroom_teacher":null},{"id":"\#(Self.b)","display_name":"2e B","student_count":null,"homeroom_teacher":null}]}"#)
            }
        }
        let client = try await client(serveur)
        let scolarite = ServiceScolarite(lecteur: LecteurApi(client: client, cache: CacheLecture(stockage: EspaceLocal(racine: racine).cache)))
        let eleves = try await scolarite.sujets(.eleve, recherche: " kab ").charger().valeur
        XCTAssertEqual(eleves.lignes.map(\.sujet), [SujetDeDocument(entite: .eleve, id: eleve, nom: "Kabila Aline")])
        XCTAssertEqual(eleves.lignes.map(\.detail), ["1re A · ELV-1"], "Deux homonymes se distinguent.")
        XCTAssertEqual(eleves.total, 80)
        XCTAssertEqual(parametres(serveur.requetes.last), ["q": "kab", "page_size": "50"])
        let personnel = try await scolarite.sujets(.employe, recherche: "nzuzi").charger().valeur
        XCTAssertEqual(personnel.lignes.map(\.detail), ["EMP-7"])
        XCTAssertEqual(personnel.lignes.map(\.sujet.entite), [.employe])
        XCTAssertFalse(FileManager.default.fileExists(atPath: racine.path), "Une recherche ne laisse rien sur l'appareil.")
        let classes = try await scolarite.sujets(.classe, recherche: "1re").charger().valeur
        XCTAssertEqual(classes.lignes.map(\.sujet.nom), ["1re A"])
        XCTAssertEqual(classes.lignes.map(\.detail), ["31 élèves"])
    }

    // MARK: Photos des élèves

    private static let version = "1f2e3d4c5b6a7988"

    private func photos(_ serveur: ServeurSimule) async throws -> ServicePhotos {
        let (client, cache) = (try await client(serveur), CacheLecture(stockage: EspaceLocal(racine: racine).cache))
        return ServicePhotos(client: client, lecteur: LecteurApi(client: client, cache: cache), cache: cache)
    }

    private func serveurDePhotos() -> ServeurSimule {
        ServeurSimule { requete, _ in
            switch Self.route(requete) {
            case "GET /students/photos": return .json(#"{"items":[{"student_id":"\#(Self.a)","photo_version":"\#(Self.version)"}]}"#)
            case "GET /students/\(Self.a)/photo":
                return .init(corps: Data("photo".utf8), entetes: ["Content-Type": "image/jpeg", "ETag": "\"\(Self.version)99\""])
            default: return .init(statut: 204)
            }
        }
    }

    func testUnePhotoNEstTelechargeeQuUneFoisEtSeRelitSansReseau() async throws {
        let serveur = serveurDePhotos()
        let photos = try await photos(serveur)
        let versions = try await photos.versions(classe: eleve).charger().valeur
        XCTAssertEqual(versions, [eleve: Self.version])
        XCTAssertEqual(parametres(serveur.requetes.first), ["class_id": Self.a])
        let premiere = await photos.image(de: eleve, version: Self.version)
        XCTAssertEqual(premiere, Data("photo".utf8))

        serveur.repondre { _, _ in throw URLError(.notConnectedToInternet) }
        let (relue, liste) = (await photos.image(de: eleve, version: Self.version), try await photos.versions(classe: eleve).charger())
        XCTAssertEqual(relue, premiere)
        XCTAssertEqual(liste.valeur, versions, "L'appel sans réseau garde ses photos.")
        XCTAssertEqual(serveur.requetes(vers: "/api/v1/students/\(Self.a)/photo").count, 1)
        let autre = await photos.image(de: eleve, version: "autre")
        XCTAssertNil(autre, "L'ancienne photo ne passe pas pour la nouvelle.")
    }

    func testUnePhotoRetireeOuInterditeQuitteLAppareil() async throws {
        let fichiers = { (try? FileManager.default.contentsOfDirectory(atPath: EspaceLocal(racine: self.racine).cache.dossier.path)) ?? [] }
        let retraits: [ServeurSimule.Reponse] = [.init(statut: 204), .erreur(404, "NOT_FOUND"), .erreur(403, "FORBIDDEN")]
        for retrait in retraits {
            let serveur = serveurDePhotos()
            let photos = try await photos(serveur)
            _ = await photos.image(de: eleve, version: Self.version)
            XCTAssertEqual(fichiers().count, 1)
            serveur.repondre { _, _ in retrait }
            let image = await photos.image(de: eleve, version: "suivante")
            XCTAssertNil(image)
            XCTAssertEqual(fichiers(), [], "\(retrait.statut)")
        }
        let photos = try await photos(serveurDePhotos())
        _ = await photos.image(de: eleve, version: Self.version)
        await photos.oublier(eleve)
        XCTAssertEqual(fichiers(), [])
    }

    func testLaDeconnexionEffaceLesPhotos() async throws {
        let espace = EspaceLocal(racine: racine)
        try espace.ouvrir(pour: Exemple.session(accesExpireLe: Date()).proprietaire)
        let photos = try await photos(serveurDePhotos())
        _ = await photos.image(de: eleve, version: Self.version)
        XCTAssertTrue(FileManager.default.fileExists(atPath: espace.cache.dossier.path))
        // Session refusée par le serveur, puis déconnexion.
        try espace.effacerLectures()
        XCTAssertFalse(FileManager.default.fileExists(atPath: espace.cache.dossier.path))
        try espace.toutEffacer()
        XCTAssertFalse(FileManager.default.fileExists(atPath: racine.path))
    }
}
