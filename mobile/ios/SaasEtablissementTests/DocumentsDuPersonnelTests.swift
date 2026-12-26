@testable import SaasKit
import SwiftUI
import UIKit
import XCTest
#if canImport(FoundationNetworking)
import FoundationNetworking
#endif
#if canImport(ImageIO)
import ImageIO
#endif
@testable import SaasEtablissement

/// Un papier photographié jusqu'au dossier d'un élève (UX-DOC-02), et la liste où le retrouver (UX-DOC-01). Seuls le
/// serveur, le stockage et l'accord donné à l'appareil photo sont remplacés.
@MainActor
final class DocumentsDuPersonnelTests: XCTestCase {
    nonisolated private static let id = "01900000-0000-7000-8000-0000000000aa"
    private static let aline = SujetDeDocument(entite: .eleve, id: UUID(uuidString: id), nom: "Kabila Aline")
    private static let depot = "https://stockage.test/depot/1"

    // MARK: Banc

    /// Répond à « MÉTHODE /chemin » et note chaque requête. Un envoi peut rester en route tant que le test le veut.
    private final class Serveur: TransportHttp, @unchecked Sendable {
        private let verrou = NSLock()
        private var reponses: [String: (String, Int)] = [:]
        private var journal: [(route: String, requete: URLRequest)] = []
        private var coupures: Set<String> = []
        private var retenu = false

        subscript(route: String) -> (String, Int)? {
            get { verrou.withLock { reponses[route] } }
            set { verrou.withLock { reponses[route] = newValue } }
        }

        func couper(_ route: String, _ oui: Bool = true) { verrou.withLock { _ = oui ? coupures.insert(route).inserted : coupures.remove(route) != nil } }
        func retenir(_ oui: Bool) { verrou.withLock { retenu = oui } }
        var routes: [String] { verrou.withLock { journal.map(\.route) } }
        func derniere(_ route: String) -> URLRequest? { verrou.withLock { journal.last { $0.route == route }?.requete } }

        func envoyer(_ requete: URLRequest) async throws -> (Data, HTTPURLResponse) {
            let url = try XCTUnwrap(requete.url)
            let chemin = url.host == "api.test" ? url.path.replacingOccurrences(of: "/api/v1", with: "") : url.absoluteString
            let route = (requete.httpMethod ?? "") + " " + chemin
            let (reponse, coupee) = verrou.withLock { () -> ((String, Int)?, Bool) in
                journal.append((route, requete))
                return (reponses[route], coupures.contains(route))
            }
            if coupee { throw URLError(.networkConnectionLost) }
            let (corps, statut) = reponse ?? (requete.httpMethod == "DELETE" ? ("", 204) : (DocumentsDuPersonnelTests.refus("NOT_FOUND"), 404))
            let http = HTTPURLResponse(url: url, statusCode: statut, httpVersion: "HTTP/1.1", headerFields: ["Content-Type": "application/json"])
            return (Data(corps.utf8), try XCTUnwrap(http))
        }

        func deposer(
            _ fichier: Data, _ requete: URLRequest, progression: @escaping @Sendable (Double) -> Void
        ) async throws -> (Data, HTTPURLResponse) {
            progression(0.4)
            while verrou.withLock({ retenu }) { try await Task.sleep(nanoseconds: 2_000_000) }
            var demande = requete
            demande.httpBody = fichier
            return try await envoyer(demande)
        }
    }

    private struct Jeton: FournisseurJeton {
        let acces = JetonAcces(valeur: "acces", proprietaire: Proprietaire(userId: UUID(), tenantId: UUID()))
        func jetonAcces() async throws -> JetonAcces { acces }
        func renouveler(apresRefusDe jetonRefuse: JetonAcces) async throws -> JetonAcces { acces }
    }

    private struct AppareilPhoto: AccesAppareilPhoto {
        let existe: Bool
        let accord: Bool

        nonisolated init(existe: Bool = true, accord: Bool = true) { (self.existe, self.accord) = (existe, accord) }

        func autoriser() async -> Bool { accord }
    }

    private static let configuration = try! ConfigurationApi(adresse: "https://api.test", autoriserHttpLocal: false)

    private func client(_ serveur: Serveur) -> ClientAuthentifie {
        ClientAuthentifie(client: ClientApi(configuration: Self.configuration, transport: serveur, agent: "Tests"), jetons: Jeton())
    }

    private func service(_ serveur: Serveur) -> ServiceDocuments {
        ServiceDocuments(client: client(serveur), configuration: Self.configuration, transport: serveur)
    }

    /// Serveur et stockage sans panne ; l'analyse est en cours.
    private func serveur() -> Serveur {
        let serveur = Serveur()
        serveur["GET /documents/settings"] = (Self.reglages, 200)
        serveur["POST /documents"] = ("""
        {"document":\(Self.document("awaiting_upload")),"upload":{"method":"PUT","url":"\(Self.depot)","headers":{"Content-Type":"image/jpeg"},"expires_in":900}}
        """, 201)
        serveur["PUT " + Self.depot] = ("", 200)
        serveur["POST /documents/\(Self.id)/complete"] = (Self.document("pending"), 200)
        serveur["GET /documents/\(Self.id)"] = (Self.document("clean"), 200)
        return serveur
    }

    private func modele(
        _ serveur: Serveur, sujet: SujetDeDocument? = nil, appareilPhoto: AppareilPhoto = AppareilPhoto()
    ) async throws -> ModeleDepot {
        let modele = ModeleDepot(service: service(serveur), profil: try Self.profil(), sujet: sujet, appareilPhoto: appareilPhoto, attente: 1_000_000)
        await modele.chargerLesReglages()
        XCTAssertNotNil(modele.reglages)
        return modele
    }

    /// Une photo prête à partir, dans le dossier d'un élève.
    private func modelePret(_ serveur: Serveur) async throws -> ModeleDepot {
        let modele = try await modele(serveur, sujet: Self.aline)
        await modele.recevoir(photo: Self.photo())
        modele.categorie = "school_record"
        return modele
    }

    private static func photo(_ largeur: CGFloat = 64, _ hauteur: CGFloat = 48) -> UIImage {
        let cadre = CGRect(x: 0, y: 0, width: largeur, height: hauteur)
        let format = UIGraphicsImageRendererFormat()
        format.scale = 1
        return UIGraphicsImageRenderer(size: cadre.size, format: format).image { contexte in
            UIColor.white.setFill()
            contexte.fill(cadre)
        }
    }

    private func attendre(_ quoi: String, _ condition: () -> Bool) async {
        let limite = Date().addingTimeInterval(20)
        while !condition(), Date() < limite { try? await Task.sleep(nanoseconds: 2_000_000) }
        XCTAssertTrue(condition(), quoi)
    }

    // MARK: Réponses du serveur

    nonisolated private static func refus(_ code: String) -> String {
        #"{"code":"\#(code)","message":"m","details":[],"request_id":"r","trace_id":"t"}"#
    }

    private static let reglages = """
    {"max_size_bytes":20971520,"mime_types":[],"categories":[
       {"code":"identity","label":"Pièce d'identité","owner_types":["student","employee"],"sensitive":true},
       {"code":"school_record","label":"Dossier scolaire","owner_types":["student"],"sensitive":false},
       {"code":"regulation","label":"Règlement ou circulaire","owner_types":["school","class"],"sensitive":false}],
     "storage_available":true,"scanner_available":true}
    """

    private static func document(_ etat: String, _ id: String = id, titre: String = "Acte", message: String = "m") -> String {
        """
        {"id":"\(id)","title":"\(titre)","category_label":"Dossier scolaire","original_filename":"acte.jpg","size_bytes":1024,"access_level":"staff",
         "sensitive":false,"scan":{"state":"\(etat)","message":"\(message)"},"owner":{"type":"student","id":"\(id)","label":"Kabila Aline"},
         "created_at":"2026-12-26T08:00:00Z","can_download":\(etat == "clean"),"can_rescan":\(etat == "failed")}
        """
    }

    private static func profil() throws -> ProfilUtilisateur {
        let droits = [
            "document.read", "document.upload", "student.read", "student.update", "academic.class.read", "employee.read", "contract.read",
        ]
        return try CodageJson.decoder(ProfilUtilisateur.self, depuis: Data("""
        {"user":{"id":"\(id)","email":"secretariat@exemple.test"},"tenant":{"id":"\(id)","name":"École Lumière"},"is_owner":false,
         "roles":[{"kind":"custom","code":"SECRETAIRE","name":"Secrétaire"}],"permissions":[\(droits.map { "\"\($0)\"" }.joined(separator: ","))],
         "modules":null,"person":null,"profiles":{"teacher_id":null,"student_id":null,"guardian_id":null,"employee_id":null},
         "current_year":null,"periods":[]}
        """.utf8))
    }

    private static func corps(_ requete: URLRequest?) -> [String: Any] {
        requete?.httpBody.flatMap { try? JSONSerialization.jsonObject(with: $0) } as? [String: Any] ?? [:]
    }

    // MARK: Du papier au dossier

    func testUnPapierPhotographieEntreAuDossierDUnEleve() async throws {
        let serveur = serveur()
        let modele = try await modele(serveur)
        XCTAssertEqual(modele.entites, [.eleve, .classe, .employe, .etablissement])
        XCTAssertEqual(modele.entite, .eleve, "Le cas de tous les jours est déjà choisi.")
        let accord = await modele.demanderLAppareilPhoto()
        XCTAssertTrue(accord)
        await modele.recevoir(photo: Self.photo())
        XCTAssertEqual(modele.fichier?.genre, .jpeg)
        XCTAssertNotNil(modele.apercu, "La personne vérifie que son papier est lisible.")

        modele.sujet = Self.aline
        modele.categorie = "identity"
        XCTAssertEqual(modele.nom, "Pièce d'identité - Kabila Aline", "Une photo n'a pas de nom : il se propose.")
        XCTAssertTrue(modele.estToujoursReserve)
        modele.categorie = "school_record"
        XCTAssertEqual(modele.nom, "Dossier scolaire - Kabila Aline", "Le nom suit le type tant que rien n'est écrit.")
        XCTAssertEqual(modele.choixDAcces, [.equipe, .famille, .reserve])
        modele.acces = .famille
        modele.nom = "Acte de naissance"

        await modele.envoyer()
        guard case .recu(let recu) = modele.etape else { return XCTFail("\(modele.etape), \(modele.erreur ?? "")") }
        XCTAssertEqual(recu.scan.state, .enAnalyse)
        XCTAssertNil(modele.fichier, "Reçue par l'école, la photo n'a plus à rester en mémoire.")
        XCTAssertNil(modele.apercu)
        XCTAssertFalse(modele.estEnCours, "Fermer l'écran n'arrête plus rien.")
        let demande = Self.corps(serveur.derniere("POST /documents"))
        XCTAssertEqual(demande["title"] as? String, "Acte de naissance")
        XCTAssertEqual(demande["access_level"] as? String, "family")
        let envoyee = try XCTUnwrap(serveur.derniere("PUT " + Self.depot)?.httpBody)
        XCTAssertEqual(demande["size_bytes"] as? Int, envoyee.count)
        XCTAssertNil(envoyee.range(of: Data("GPS".utf8)))
        XCTAssertNil(envoyee.range(of: Data("Exif".utf8)))

        await modele.suivreLAnalyse()
        guard case .recu(let analyse) = modele.etape else { return XCTFail("\(modele.etape)") }
        XCTAssertEqual(analyse.libelleEtat, "Disponible")
        XCTAssertNil(analyse.motif)
    }

    func testUnePieceDIdentiteResteReserveeQuoiQuIlArrive() async throws {
        let serveur = serveur()
        let modele = try await modelePret(serveur)
        modele.acces = .famille
        modele.categorie = "identity"
        await modele.envoyer()
        let demande = Self.corps(serveur.derniere("POST /documents"))
        XCTAssertEqual(demande["category"] as? String, "identity")
        XCTAssertNil(demande["access_level"], "Le choix fait pour un autre type ne suit pas : le serveur réserve.")
    }

    func testUnRefusDeLAppareilPhotoLaisseLeChoixDUnFichier() async throws {
        let modele = try await modele(serveur(), sujet: Self.aline, appareilPhoto: AppareilPhoto(accord: false))
        XCTAssertFalse(modele.appareilPhotoRefuse, "Rien n'est demandé avant le geste.")
        let accord = await modele.demanderLAppareilPhoto()
        XCTAssertFalse(accord)
        XCTAssertTrue(modele.appareilPhotoRefuse)

        let pdf = FileManager.default.temporaryDirectory.appendingPathComponent(UUID().uuidString, isDirectory: true)
            .appendingPathComponent("Bulletin 2025.pdf")
        try FileManager.default.createDirectory(at: pdf.deletingLastPathComponent(), withIntermediateDirectories: true)
        defer { try? FileManager.default.removeItem(at: pdf.deletingLastPathComponent()) }
        try Data("%PDF-1.7\n%%EOF".utf8).write(to: pdf)
        await modele.recevoir(fichier: pdf)
        XCTAssertEqual(modele.fichier?.genre, .pdf)
        XCTAssertEqual(modele.nom, "Bulletin 2025", "Un fichier garde son nom.")
        XCTAssertNil(modele.apercu)

        try Data("<html>".utf8).write(to: pdf)
        modele.retirerLeFichier()
        await modele.recevoir(fichier: pdf)
        XCTAssertNil(modele.fichier)
        XCTAssertEqual(modele.erreur, FichierADeposer.Refus.genre.message)
        await modele.recevoir(image: { nil })
        XCTAssertEqual(modele.erreur?.hasPrefix("Cette image n’a pas pu être lue."), true)
        let sansAppareil = try await self.modele(serveur(), appareilPhoto: AppareilPhoto(existe: false))
        XCTAssertFalse(sansAppareil.aUnAppareilPhoto, "Sans appareil photo, le bouton n'existe pas.")
    }

    func testUneImageResteeDansICloudSeVoitArriver() async throws {
        let modele = try await modele(serveur(), sujet: Self.aline)
        let (arrivee, donner) = AsyncStream<Data>.makeStream()
        let choix = Task {
            await modele.recevoir(image: {
                for await image in arrivee { return image }
                return nil
            })
        }
        await attendre("Rien ne dit que l'image arrive.") { modele.preparation }
        await modele.recevoir(image: { Data("<html>".utf8) })
        XCTAssertNil(modele.erreur, "Un second choix ne se glisse pas entre-temps.")
        donner.yield(try LecteurDeFichier.preparer(Self.photo(), maximum: 20_971_520).donnees)
        await choix.value
        XCTAssertFalse(modele.preparation)
        XCTAssertEqual(modele.fichier?.genre, .jpeg)
    }

    func testCeQuIlManqueSeDitAvantTouteRequete() async throws {
        let serveur = serveur()
        let modele = try await modele(serveur)
        var messages: [String?] = []
        await modele.envoyer()
        messages.append(modele.erreur)
        await modele.recevoir(photo: Self.photo())
        await modele.envoyer()
        messages.append(modele.erreur)
        modele.sujet = Self.aline
        await modele.envoyer()
        messages.append(modele.erreur)
        XCTAssertEqual(messages, [
            "Prenez une photo, ou choisissez une image ou un fichier.", "Choisissez l’élève concerné.", "Choisissez le type de document.",
        ])
        XCTAssertEqual(serveur.routes, ["GET /documents/settings"])
    }

    func testChangerDeDossierOublieCeQuiEnDependait() async throws {
        let modele = try await modele(serveur())
        (modele.sujet, modele.categorie, modele.acces) = (Self.aline, "identity", .reserve)
        modele.entite = .classe
        XCTAssertNil(modele.sujet)
        XCTAssertNil(modele.categorie)
        XCTAssertEqual(modele.acces, .equipe)
        XCTAssertEqual(modele.categories.map(\.code), ["regulation"])
        modele.entite = .etablissement
        XCTAssertEqual(modele.sujet, .etablissement, "Toute l'école : il n'y a personne à choisir.")
        modele.categorie = "regulation"
        XCTAssertEqual(modele.nomPropose, "Règlement ou circulaire")
    }

    // MARK: Réseau instable

    func testLaProgressionEstCelleDeCeQuiEstParti() async throws {
        let serveur = serveur()
        let modele = try await modelePret(serveur)
        serveur.retenir(true)
        let envoi = Task { await modele.envoyer() }
        await attendre("La part partie ne se voit pas.") { modele.etape == .envoi(0.4) }
        XCTAssertTrue(modele.estEnCours, "Quitter l'écran demande confirmation.")
        serveur.retenir(false)
        await envoi.value
        XCTAssertFalse(modele.estEnCours)
    }

    /// Personne ne touche l'écran pendant l'envoi : le téléphone se mettrait en veille, et iOS couperait l'envoi peu après.
    func testLeTelephoneResteEveillePendantLEnvoi() async throws {
        let serveur = serveur()
        let modele = try await modelePret(serveur)
        serveur.retenir(true)
        let envoi = Task { await modele.envoyer() }
        await attendre("L'envoi ne commence pas.") { modele.etape == .envoi(0.4) }
        XCTAssertTrue(UIApplication.shared.isIdleTimerDisabled)
        serveur.couper("PUT " + Self.depot)
        serveur.retenir(false)
        await envoi.value
        XCTAssertEqual(modele.etape, .interrompu(.horsLigne))
        XCTAssertFalse(UIApplication.shared.isIdleTimerDisabled, "Plus rien ne part : le téléphone redevient comme avant.")
    }

    func testUnEnvoiCoupeSeReprendDUnGesteSansDoublon() async throws {
        let serveur = serveur()
        let modele = try await modelePret(serveur)
        serveur.couper("PUT " + Self.depot)
        await modele.envoyer()
        XCTAssertEqual(modele.etape, .interrompu(.horsLigne))
        XCTAssertTrue(modele.estEnCours, "Rien n'est au dossier : quitter le dit encore.")
        XCTAssertNotNil(modele.fichier, "La photo attend la reprise.")

        serveur.couper("PUT " + Self.depot, false)
        serveur["POST /documents/\(Self.id)/complete"] = (Self.refus("UPLOAD_MISSING"), 409)
        await modele.reprendre()
        XCTAssertEqual(modele.etape.estInterrompue, true, "Le serveur n'a toujours rien : l'envoi se reprend encore.")
        serveur["POST /documents/\(Self.id)/complete"] = (Self.document("clean"), 200)
        await modele.reprendre()
        guard case .recu(let recu) = modele.etape else { return XCTFail("\(modele.etape)") }
        XCTAssertEqual(recu.scan.state, .disponible)
        XCTAssertEqual(serveur.routes.filter { $0 == "POST /documents" }.count, 1, "Un seul document, quel que soit le nombre de reprises.")
        XCTAssertNil(modele.fichier)
    }

    func testAbandonnerEffaceLaPhotoEtCeQuiAttendaitSurLeServeur() async throws {
        let serveur = serveur()
        let modele = try await modelePret(serveur)
        serveur.retenir(true)
        let envoi = Task { await modele.envoyer() }
        await attendre("L'envoi ne commence pas.") { modele.etape == .envoi(0.4) }
        await modele.abandonner()
        await envoi.value
        XCTAssertEqual(modele.etape, .saisie)
        XCTAssertNil(modele.fichier)
        XCTAssertNil(modele.apercu)
        XCTAssertNil(modele.erreur, "La personne a choisi d'arrêter : ce n'est pas une panne.")
        XCTAssertEqual(serveur.routes.last, "DELETE /documents/\(Self.id)")
        XCTAssertFalse(serveur.routes.contains("POST /documents/\(Self.id)/complete"))
    }

    // MARK: Refus et analyse

    func testUnRefusDuServeurRameneAuFormulaire() async throws {
        let serveur = serveur()
        let modele = try await modelePret(serveur)
        serveur["POST /documents"] = (Self.refus("FORBIDDEN"), 403)
        await modele.envoyer()
        XCTAssertEqual(modele.etape, .saisie)
        XCTAssertEqual(modele.erreur, "Votre rôle ne permet pas cette action. Contactez la direction de l’établissement.")
        XCTAssertNotNil(modele.fichier, "La photo reste : il suffit de changer ce qui bloque.")

        // La recherche montre un élève hors des classes où ce compte dépose : le serveur ne connaît pas ce dossier pour lui.
        serveur["POST /documents"] = (Self.refus("NOT_FOUND"), 404)
        await modele.envoyer()
        XCTAssertEqual(modele.etape, .saisie)
        XCTAssertEqual(modele.erreur, "Votre compte ne peut rien ajouter à ce dossier. Adressez-vous à l’administration de l’école.")
        XCTAssertNotNil(modele.fichier)

        let abime = self.serveur()
        abime["POST /documents/\(Self.id)/complete"] = (Self.refus("FILE_TYPE_MISMATCH"), 422)
        let second = try await modelePret(abime)
        await second.envoyer()
        XCTAssertEqual(second.erreur, "Fichier refusé : ce n’est ni un PDF, ni une image. Choisissez-en un autre.")
        XCTAssertNil(second.fichier)
    }

    func testUnFichierBloqueDitPourquoiEtSeRemplace() async throws {
        let serveur = serveur()
        serveur["GET /documents/\(Self.id)"] = (Self.document("infected", message: "Fichier bloqué : un contenu malveillant a été détecté."), 200)
        let modele = try await modelePret(serveur)
        await modele.envoyer()
        await modele.suivreLAnalyse()
        guard case .recu(let bloque) = modele.etape else { return XCTFail("\(modele.etape)") }
        XCTAssertEqual([bloque.libelleEtat, bloque.motif], ["Bloqué", "Fichier bloqué : un contenu malveillant a été détecté."])
        modele.recommencer()
        XCTAssertEqual(modele.etape, .saisie)
        XCTAssertEqual(modele.sujet, Self.aline, "Le même dossier : il reste à choisir un autre fichier.")
        XCTAssertNil(modele.categorie)
        XCTAssertNil(modele.fichier)
    }

    func testUneAnalyseEchoueeSeRelance() async throws {
        let serveur = serveur()
        serveur["GET /documents/\(Self.id)"] = (Self.document("failed"), 200)
        let modele = try await modelePret(serveur)
        await modele.envoyer()
        await modele.suivreLAnalyse()
        guard case .recu(let echouee) = modele.etape else { return XCTFail("\(modele.etape)") }
        XCTAssertEqual(echouee.canRescan, true)
        serveur["POST /documents/\(Self.id)/scan"] = (Self.refus("SCANNER_UNAVAILABLE"), 503)
        await modele.relancerLAnalyse()
        XCTAssertEqual(modele.erreur, "L’analyse des documents n’est pas en service. Le document reste bloqué.")
        serveur["POST /documents/\(Self.id)/scan"] = (Self.document("pending"), 200)
        serveur["GET /documents/\(Self.id)"] = (Self.document("clean"), 200)
        await modele.relancerLAnalyse()
        XCTAssertNil(modele.erreur)
        await modele.suivreLAnalyse()
        guard case .recu(let relancee) = modele.etape else { return XCTFail("\(modele.etape)") }
        XCTAssertEqual(relancee.scan.state, .disponible)
    }

    // MARK: Photo

    func testUneGrandePhotoSAllegeSansSeDeformer() async throws {
        let fichier = try LecteurDeFichier.preparer(Self.photo(3_000, 4_000), maximum: 20_971_520)
        #if canImport(ImageIO)
        let image = try XCTUnwrap(UIImage(data: fichier.donnees))
        XCTAssertEqual(max(image.size.width, image.size.height) * image.scale, 2_400, accuracy: 2)
        XCTAssertEqual(image.size.width / image.size.height, 0.75, accuracy: 0.01)
        XCTAssertEqual(image.imageOrientation, .up, "Redressée avant l'envoi : rien ne le dit plus au lecteur.")
        #endif
        XCTAssertEqual(fichier.genre, .jpeg)
        XCTAssertNil(fichier.nom)
    }

    func testUneCaptureTresLongueResteLisible() {
        func reduite(_ largeur: CGFloat, _ hauteur: CGFloat) -> [Int] {
            [largeur, hauteur].map { Int(($0 * LecteurDeFichier.echelle(largeur, hauteur)).rounded()) }
        }
        XCTAssertEqual(reduite(3_024, 4_032), [1_800, 2_400], "Une photo de feuille.")
        XCTAssertEqual(reduite(4_032, 2_268), [2_400, 1_350])
        XCTAssertEqual(reduite(1_170, 12_000), [1_170, 12_000], "Réduite à 2 400 points de haut, elle n'en aurait que 234 de large.")
        XCTAssertEqual(reduite(2_400, 12_000), [1_200, 6_000])
        XCTAssertEqual(reduite(640, 480), [640, 480], "Rien ne s'agrandit.")
    }

    #if canImport(ImageIO)
    /// Une vraie photo, avec la position qu'un iPhone y écrit : c'est iOS qui la relit après la préparation.
    func testUneVraiePhotoPartSansSaPosition() async throws {
        let jpeg = try XCTUnwrap(Self.photoDUnTelephone("public.jpeg"))
        // Un iPhone écrit du HEIC ; un simulateur n'en est pas toujours capable.
        for prise in [jpeg, Self.photoDUnTelephone("public.heic")].compactMap({ $0 }) {
            XCTAssertNotNil(Self.proprietes(prise)[kCGImagePropertyGPSDictionary], "La photo d'essai doit avoir une position.")
            let fichier = try LecteurDeFichier.preparer(prise, nom: nil, maximum: 20_971_520)
            XCTAssertEqual(fichier.genre, .jpeg, "Une photo HEIC devient lisible par tous.")
            let lues = Self.proprietes(fichier.donnees)
            XCTAssertNil(lues[kCGImagePropertyGPSDictionary])
            XCTAssertNil((lues[kCGImagePropertyTIFFDictionary] as? [CFString: Any])?[kCGImagePropertyTIFFModel])
            let pixels = (lues[kCGImagePropertyPixelWidth] as? Int, lues[kCGImagePropertyPixelHeight] as? Int)
            XCTAssertTrue(pixels == (300, 400), "Prise téléphone debout, elle arrive debout : \(pixels)")
        }
    }

    /// `nil` : le système n'écrit pas ce format.
    private static func photoDUnTelephone(_ format: String) -> Data? {
        let donnees = NSMutableData()
        guard let image = photo(400, 300).cgImage,
              let destination = CGImageDestinationCreateWithData(donnees as CFMutableData, format as CFString, 1, nil) else { return nil }
        let position: [CFString: Any] = [
            kCGImagePropertyGPSLatitude: 4.32, kCGImagePropertyGPSLatitudeRef: "S", kCGImagePropertyGPSLongitude: 15.31,
            kCGImagePropertyGPSLongitudeRef: "E",
        ]
        let appareil: [CFString: Any] = [kCGImagePropertyTIFFMake: "Fabricant", kCGImagePropertyTIFFModel: "Modele"]
        let proprietes: [CFString: Any] = [
            kCGImagePropertyGPSDictionary: position, kCGImagePropertyTIFFDictionary: appareil, kCGImagePropertyOrientation: 6,
        ]
        CGImageDestinationAddImage(destination, image, proprietes as CFDictionary)
        return CGImageDestinationFinalize(destination) ? donnees as Data : nil
    }

    private static func proprietes(_ donnees: Data) -> [CFString: Any] {
        guard let source = CGImageSourceCreateWithData(donnees as CFData, nil) else { return [:] }
        return CGImageSourceCopyPropertiesAtIndex(source, 0, nil) as? [CFString: Any] ?? [:]
    }
    #endif

    // MARK: Liste

    private static func liste(_ rangs: ClosedRange<Int>, total: Int, etat: String = "clean") -> String {
        let items = rangs.map { document(etat, "01900000-0000-7000-8000-" + String(format: "%012d", $0), titre: "Document \($0)") }
        return "{\"items\":[" + items.joined(separator: ",") + "],\"page\":\(rangs.lowerBound / 25 + 1),\"page_size\":25,\"total\":\(total)}"
    }

    func testLaListeSeParcourtJusquAuBout() async throws {
        let serveur = serveur()
        serveur["GET /documents"] = (Self.liste(1...25, total: 27), 200)
        let modele = ModeleDocuments(service: service(serveur))
        await modele.charger()
        XCTAssertEqual(modele.documents?.count, 25)
        XCTAssertEqual(modele.total, 27)
        XCTAssertTrue(modele.aUneSuite)
        // Un document ajouté entre-temps décale la suite : le vingt-cinquième y revient.
        serveur["GET /documents"] = (Self.liste(25...27, total: 27), 200)
        await modele.suite()
        XCTAssertEqual(modele.documents?.map(\.title), (1...27).map { "Document \($0)" })
        XCTAssertFalse(modele.aUneSuite)
        XCTAssertTrue(try XCTUnwrap(serveur.derniere("GET /documents")?.url?.query).contains("page=2"))
    }

    /// Une pièce de santé ne reste pas à l'écran de qui vient d'en perdre le droit, quelle que soit la page demandée.
    func testUnDroitPerduVideLaListe() async throws {
        for suite in [false, true] {
            let serveur = serveur()
            serveur["GET /documents"] = (Self.liste(1...25, total: 27), 200)
            let modele = ModeleDocuments(service: service(serveur))
            await modele.charger()
            XCTAssertEqual(modele.documents?.count, 25)
            serveur["GET /documents"] = (Self.refus("FORBIDDEN"), 403)
            if suite { await modele.suite() } else { await modele.charger() }
            XCTAssertNil(modele.documents, "Page suivante : \(suite)")
            XCTAssertEqual(modele.erreur?.code, .interdit)
        }
    }

    func testUnFiltreRepartDUneListeVideEtSeDit() async throws {
        let serveur = serveur()
        serveur["GET /documents"] = (Self.liste(1...3, total: 3), 200)
        let modele = ModeleDocuments(service: service(serveur))
        await modele.charger()
        XCTAssertNil(modele.resumeDuFiltre)
        (modele.filtre.categorie, modele.filtre.entite) = ("identity", .eleve)
        XCTAssertNil(modele.documents, "L'ancienne liste ne reste pas sous le nouveau filtre.")
        await attendre("La liste filtrée n'arrive pas.") { modele.documents != nil }
        XCTAssertEqual(modele.resumeDuFiltre, "Pièce d'identité · Élève")
        let demande = try XCTUnwrap(serveur.derniere("GET /documents")?.url?.query)
        XCTAssertTrue(demande.contains("category=identity") && demande.contains("owner_type=student"), demande)
        modele.effacerLeFiltre()
        XCTAssertNil(modele.resumeDuFiltre)
        await attendre("La liste entière n'arrive pas.") { modele.documents != nil }

        let dossier = ModeleDocuments(service: service(serveur), sujet: Self.aline)
        XCTAssertNil(dossier.resumeDuFiltre, "Le dossier d'un élève n'est pas un filtre à effacer.")
        await dossier.charger()
        XCTAssertTrue(try XCTUnwrap(serveur.derniere("GET /documents")?.url?.query).contains("owner_id=\(Self.id)"))
        dossier.effacerLeFiltre()
        XCTAssertEqual(dossier.filtre.sujet, Self.aline.id)
    }

    func testUneAnalyseEnCoursSeSuitJusquAuResultat() async throws {
        let serveur = serveur()
        serveur["GET /documents"] = ("{\"items\":[\(Self.document("pending"))],\"page\":1,\"page_size\":25,\"total\":1}", 200)
        let modele = ModeleDocuments(service: service(serveur), attente: 1_000_000)
        await modele.charger()
        XCTAssertTrue(modele.analyseEnCours)
        await modele.suivreLesAnalyses()
        XCTAssertEqual(modele.documents?.map(\.libelleEtat), ["Disponible"])
    }

    func testUneAnalyseQuiNeFinitPasNeSeDemandePasSansFin() async throws {
        let serveur = serveur()
        let route = "GET /documents/\(Self.id)"
        serveur["GET /documents"] = ("{\"items\":[\(Self.document("pending"))],\"page\":1,\"page_size\":25,\"total\":1}", 200)
        serveur[route] = (Self.document("pending"), 200)
        let modele = ModeleDocuments(service: service(serveur), attente: 1_000)
        await modele.charger()
        await modele.suivreLesAnalyses()
        XCTAssertEqual(serveur.routes.filter { $0 == route }.count, ModeleDocuments.relectures)
        XCTAssertEqual(modele.documents?.map(\.libelleEtat), ["Analyse en cours"])
    }

    func testSansReseauRienDAncienNEstMontre() async throws {
        let serveur = serveur()
        let service = service(serveur)
        serveur["GET /documents"] = (Self.liste(1...3, total: 3), 200)
        let enLigne = ModeleDocuments(service: service)
        await enLigne.charger()
        XCTAssertEqual(enLigne.documents?.count, 3)

        serveur.couper("GET /documents")
        let modele = ModeleDocuments(service: service)
        await modele.charger()
        XCTAssertNil(modele.documents, "Rien n'a été gardé de la lecture précédente.")
        XCTAssertEqual(modele.erreur, .horsLigne)
        await enLigne.charger()
        XCTAssertEqual(enLigne.documents?.count, 3, "Ce qui est déjà à l'écran y reste, avec un bandeau.")
        XCTAssertEqual(enLigne.erreur, .horsLigne)
    }

    // MARK: Photos des élèves

    func testLaPhotoRemplaceLesInitialesEtDisparaitAvecElle() async throws {
        let dossier = FileManager.default.temporaryDirectory.appendingPathComponent("photos-" + UUID().uuidString)
        defer { try? FileManager.default.removeItem(at: dossier) }
        let (serveur, eleve, classe) = (Serveur(), try XCTUnwrap(Self.aline.id), UUID())
        let cache = CacheLecture(stockage: StockageDossier(dossier: dossier))
        let photos = PhotosDesEleves(service: ServicePhotos(client: client(serveur), lecteur: LecteurApi(client: client(serveur), cache: cache), cache: cache))
        await photos.charger(classe: classe)
        XCTAssertEqual(photos.versions, [:], "Un échec ne s'annonce pas : les initiales restent.")

        serveur["GET /students/photos"] = (#"{"items":[{"student_id":"\#(Self.id)","photo_version":"v1"}]}"#, 200)
        await photos.charger(classe: classe)
        XCTAssertEqual(photos.versions, [eleve: "v1"])
        XCTAssertNil(photos.dejaLue(eleve))
        let illisible = await photos.image(eleve)
        XCTAssertNil(illisible, "Une image illisible laisse les initiales.")

        serveur["GET /students/photos"] = (#"{"items":[]}"#, 200)
        await photos.charger(classe: classe)
        XCTAssertEqual(photos.versions, [:], "L'école l'a retirée.")

        serveur["GET /students/photos"] = (#"{"items":[{"student_id":"\#(Self.id)","photo_version":"v1"}]}"#, 200)
        await photos.charger(classe: classe)
        serveur.couper("GET /students/photos")
        await photos.charger(classe: classe)
        XCTAssertEqual(photos.versions, [eleve: "v1"], "Sans réseau, la photo déjà vue reste.")
        serveur.couper("GET /students/photos", false)
        serveur["GET /students/photos"] = (Self.refus("NOT_FOUND"), 404)
        await photos.charger(classe: classe)
        XCTAssertEqual(photos.versions, [:], "Cette classe n'est plus ouverte à ce compte.")

        func trouve(_ version: String) throws -> EleveTrouve {
            try CodageJson.decoder(EleveTrouve.self, depuis: Data(
                #"{"id":"\#(Self.id)","matricule":null,"display_name":"Kabila Aline","class":null,"photo_version":\#(version)}"#.utf8
            ))
        }
        await photos.retenir([try trouve(#""v2""#)])
        XCTAssertEqual(photos.versions, [eleve: "v2"])
        await photos.retenir([try trouve("null")])
        XCTAssertEqual(photos.versions, [:])
    }
}

private extension ModeleDepot.Etape {
    var estInterrompue: Bool {
        if case .interrompu = self { return true }
        return false
    }
}
