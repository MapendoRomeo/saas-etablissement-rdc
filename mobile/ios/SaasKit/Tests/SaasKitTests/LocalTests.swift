import XCTest
#if canImport(FoundationNetworking)
import FoundationNetworking
#endif
@testable import SaasKit

final class LocalTests: XCTestCase {
    private var racine: URL!

    override func setUpWithError() throws {
        racine = FileManager.default.temporaryDirectory.appendingPathComponent("saaskit-" + UUID().uuidString)
    }

    override func tearDownWithError() throws {
        try? FileManager.default.removeItem(at: racine)
    }

    private struct Classe: Codable, Equatable, Sendable { let className: String }

    private func lecteur(_ serveur: ServeurSimule, horloge: HorlogeSimulee = HorlogeSimulee()) async throws -> LecteurApi {
        let sessions = GestionnaireSession(client: Exemple.client(serveur), coffre: CoffreMemoire(), horloge: horloge.lecture)
        try await sessions.ouvrir(Exemple.session(accesExpireLe: horloge.maintenant.addingTimeInterval(86_400)))
        return LecteurApi(
            client: ClientAuthentifie(client: Exemple.client(serveur), jetons: sessions),
            cache: CacheLecture(stockage: EspaceLocal(racine: racine).cache),
            horloge: horloge.lecture
        )
    }

    func testUneLectureHorsLigneRendLaDerniereVersionEtSaDate() async throws {
        let horloge = HorlogeSimulee()
        let serveur = ServeurSimule { _, _ in .json(#"{"class_name":"1re A"}"#) }
        let ressource = try await lecteur(serveur, horloge: horloge).ressource(RequeteApi(.get, "/api/v1/c"), Classe.self)

        let absente = await ressource.enCache()
        XCTAssertNil(absente)
        let fraiche = try await ressource.charger()
        XCTAssertEqual(fraiche, Lecture(valeur: Classe(className: "1re A"), misAJourLe: horloge.maintenant, provientDuCache: false))

        let datePremiere = horloge.maintenant
        horloge.avancer(3_600)
        serveur.repondre { _, _ in throw URLError(.notConnectedToInternet) }
        let reprise = try await ressource.charger()
        XCTAssertEqual(reprise, Lecture(valeur: Classe(className: "1re A"), misAJourLe: datePremiere, provientDuCache: true))
    }

    func testUnDroitRetireEffaceLaCopieLocale() async throws {
        let serveur = ServeurSimule { _, _ in .json(#"{"class_name":"1re A"}"#) }
        let ressource = try await lecteur(serveur).ressource(RequeteApi(.get, "/api/v1/c"), Classe.self)
        _ = try await ressource.charger()
        serveur.repondre { _, _ in .erreur(403, "FORBIDDEN") }
        do {
            _ = try await ressource.charger()
            XCTFail("Un refus était attendu.")
        } catch {
            XCTAssertEqual(ErreurApi.depuis(error).code, .interdit)
        }
        let copie = await ressource.enCache()
        XCTAssertNil(copie)
    }

    func testUneErreurDuServeurNEstPasMasqueeParLeCache() async throws {
        let serveur = ServeurSimule { _, _ in .json(#"{"class_name":"1re A"}"#) }
        let ressource = try await lecteur(serveur).ressource(RequeteApi(.get, "/api/v1/c"), Classe.self)
        _ = try await ressource.charger()
        serveur.repondre { _, _ in .json(#"{"inattendu":true}"#) }
        await assertEchec(try await ressource.charger(), .illisible(statut: 200, reference: nil))
        let copie = await ressource.enCache()
        XCTAssertEqual(copie?.valeur.className, "1re A")
    }

    func testUneReponseInchangeeNEstPasRetelechargee() async throws {
        let horloge = HorlogeSimulee()
        let serveur = ServeurSimule { requete, _ in
            requete.value(forHTTPHeaderField: "If-None-Match") == "\"v1\""
                ? .init(statut: 304, entetes: ["ETag": "\"v1\""])
                : .json(#"{"class_name":"1re A"}"#, entetes: ["ETag": "\"v1\""])
        }
        let ressource = try await lecteur(serveur, horloge: horloge).ressource(RequeteApi(.get, "/api/v1/c"), Classe.self)
        _ = try await ressource.charger()
        horloge.avancer(60)
        let relue = try await ressource.charger()
        XCTAssertEqual(relue, Lecture(valeur: Classe(className: "1re A"), misAJourLe: horloge.maintenant, provientDuCache: false))
        XCTAssertEqual(serveur.requetes.count, 2)

        // Sans copie locale, un 304 serait une réponse vide : il n'est alors pas demandé.
        let vierge = ServeurSimule { _, _ in .init(statut: 304) }
        let autre = try await lecteur(vierge).ressource(RequeteApi(.get, "/api/v1/d"), Classe.self)
        await assertEchec(try await autre.charger(), .illisible(statut: 304, reference: nil))
        XCTAssertNil(vierge.requetes.first?.value(forHTTPHeaderField: "If-None-Match"))
    }

    func testDeuxRequetesDifferentesNePartagentPasLeurCache() {
        let a = RequeteApi(.get, "/api/v1/c", parametres: parametresDefinis(["a": "1", "b": "2"]))
        let memeOrdreInverse = RequeteApi(.get, "/api/v1/c", parametres: parametresDefinis(["b": "2", "a": "1"]))
        let autre = RequeteApi(.get, "/api/v1/c", parametres: parametresDefinis(["a": "1"]))
        XCTAssertEqual(LecteurApi.cle(a), LecteurApi.cle(memeOrdreInverse))
        XCTAssertNotEqual(LecteurApi.cle(a), LecteurApi.cle(autre))
        XCTAssertEqual(CacheLecture.nomFichier("").count, 21)
    }

    func testChangerDeProprietaireEffaceLesDonneesPrecedentes() throws {
        let espace = EspaceLocal(racine: racine)
        let lumiere = Proprietaire(userId: Exemple.utilisateur, tenantId: Exemple.lumiere.tenantId)
        let saintJoseph = Proprietaire(userId: Exemple.utilisateur, tenantId: Exemple.saintJoseph.tenantId)

        XCTAssertFalse(try espace.ouvrir(pour: lumiere))
        try espace.saisies.ecrire(Data("x".utf8), nom: "file.json")
        XCTAssertFalse(try espace.ouvrir(pour: lumiere), "Le même propriétaire retrouve ses données.")
        XCTAssertNotNil(try espace.saisies.lire("file.json"))

        XCTAssertTrue(try espace.ouvrir(pour: saintJoseph))
        XCTAssertNil(try espace.saisies.lire("file.json"))
        XCTAssertEqual(espace.proprietaire, saintJoseph)

        try espace.toutEffacer()
        XCTAssertNil(espace.proprietaire)
        XCTAssertFalse(FileManager.default.fileExists(atPath: racine.path))
    }

    /// Une réponse lente arrive parfois après un changement d'école ou une déconnexion.
    func testUneReponseEnRetardNEcritPasChezLEcoleSuivante() async throws {
        let espace = EspaceLocal(racine: racine)
        try espace.ouvrir(pour: Proprietaire(userId: Exemple.utilisateur, tenantId: Exemple.lumiere.tenantId))
        let quittee = CacheLecture(stockage: espace.cache)
        try await quittee.enregistrer(Data("Lumière".utf8), cle: "classes", le: Date())
        let avant = await quittee.lire(cle: "classes")
        XCTAssertNotNil(avant)

        try espace.ouvrir(pour: Proprietaire(userId: Exemple.utilisateur, tenantId: Exemple.saintJoseph.tenantId))
        let suivante = CacheLecture(stockage: espace.cache)
        try? await quittee.enregistrer(Data("Lumière".utf8), cle: "classes", le: Date())
        let melangee = await suivante.lire(cle: "classes")
        XCTAssertNil(melangee, "Les classes de l'école quittée s'afficheraient dans la nouvelle.")
        try await suivante.enregistrer(Data("Saint-Joseph".utf8), cle: "classes", le: Date())
        let siennes = await suivante.lire(cle: "classes")
        XCTAssertEqual(siennes?.donnees, Data("Saint-Joseph".utf8))

        try espace.toutEffacer()
        try? await suivante.enregistrer(Data("Saint-Joseph".utf8), cle: "classes", le: Date())
        XCTAssertFalse(FileManager.default.fileExists(atPath: racine.path), "Déconnecté, plus rien ne reste sur l'appareil.")
    }

    /// Des réponses s'écrivent encore quand la personne change d'école ou se déconnecte : l'effacement n'échoue
    /// pas à moitié, et rien de l'école quittée ne revient ensuite.
    func testEffacerPendantDesEcrituresNeLaisseRien() async throws {
        let espace = EspaceLocal(racine: racine)
        for essai in 1...80 {
            try espace.ouvrir(pour: Proprietaire(userId: Exemple.utilisateur, tenantId: Exemple.lumiere.tenantId))
            let ecritures = [espace.cache, espace.copie, espace.saisies].map { magasin in
                Task.detached { for rang in 0..<40 { try? magasin.ecrire(Data("Lumière".utf8), nom: "\(rang).json") } }
            }
            try await Task.sleep(nanoseconds: 300_000)
            if essai.isMultiple(of: 2) {
                try espace.toutEffacer()
            } else {
                try espace.ouvrir(pour: Proprietaire(userId: Exemple.utilisateur, tenantId: Exemple.saintJoseph.tenantId))
            }
            for ecriture in ecritures { await ecriture.value }
            let reste = (try? FileManager.default.contentsOfDirectory(atPath: racine.path)) ?? []
            XCTAssertEqual(reste, essai.isMultiple(of: 2) ? [] : ["proprietaire.json"], "Essai \(essai)")
        }
    }
}
