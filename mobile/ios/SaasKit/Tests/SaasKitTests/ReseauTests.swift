import XCTest
#if canImport(FoundationNetworking)
import FoundationNetworking
#endif
@testable import SaasKit

final class ReseauTests: XCTestCase {
    // MARK: Configuration

    func testUneAdresseAbsenteOuVideEstSignalee() {
        for adresse in [nil, "", "   "] {
            XCTAssertThrowsError(try ConfigurationApi(adresse: adresse, autoriserHttpLocal: true)) {
                XCTAssertEqual($0 as? ConfigurationApi.Erreur, .absente)
            }
        }
    }

    func testHttpNEstToleréQueVersLaMachineLocaleEnDeveloppement() throws {
        XCTAssertNoThrow(try ConfigurationApi(adresse: "http://localhost:8081", autoriserHttpLocal: true))
        XCTAssertNoThrow(try ConfigurationApi(adresse: "https://api.exemple.test", autoriserHttpLocal: false))
        for (adresse, local) in [("http://localhost:8081", false), ("http://api.exemple.test", true), ("http://localhost.exemple.test", true)] {
            XCTAssertThrowsError(try ConfigurationApi(adresse: adresse, autoriserHttpLocal: local), adresse) {
                XCTAssertEqual($0 as? ConfigurationApi.Erreur, .nonSecurisee)
            }
        }
    }

    func testUneAdresseMalFormeeEstRefusee() {
        for adresse in ["api.exemple.test", "ftp://api.exemple.test", "https://", "https://a:b@api.test", "https://api.test?x=1"] {
            XCTAssertThrowsError(try ConfigurationApi(adresse: adresse, autoriserHttpLocal: true), adresse)
        }
    }

    func testLUrlConserveLePrefixeEtEncodeLesParametres() throws {
        let configuration = try ConfigurationApi(adresse: "https://exemple.test/ecole/", autoriserHttpLocal: false)
        let url = try configuration.url(
            chemin: "/api/v1/recherche",
            parametres: parametresDefinis(["q": "Kabeya & fils +1", "absent": nil])
        )
        XCTAssertEqual(url.absoluteString, "https://exemple.test/ecole/api/v1/recherche?q=Kabeya%20%26%20fils%20%2B1")
        XCTAssertTrue(configuration.estInterne(url))
        XCTAssertFalse(configuration.estInterne(try XCTUnwrap(URL(string: "https://stockage.test/a.pdf"))))
        XCTAssertFalse(configuration.estInterne(try XCTUnwrap(URL(string: "https://exemple.test:8443/a.pdf"))))
    }

    // MARK: Erreurs

    func testUnRefusDuServeurEstTypeEtTraduitSansAfficherSonTexte() async {
        let serveur = ServeurSimule { _, _ in .erreur(401, "INVALID_CREDENTIALS") }
        do {
            try await Exemple.client(serveur).envoyer(RequeteApi(.post, "/api/v1/auth/login"))
            XCTFail("Un refus était attendu.")
        } catch {
            let refus = ErreurApi.depuis(error).refus
            XCTAssertEqual(refus?.code, .identifiantsInvalides)
            XCTAssertEqual(refus?.statut, 401)
            XCTAssertEqual(refus?.reference, "req_1")
            XCTAssertEqual(MessagesErreur.texte(error), "Adresse e-mail ou mot de passe incorrect.")
        }
    }

    func testLeDelaiDAttenteEstAnnonceEnClair() async {
        let serveur = ServeurSimule { _, _ in .erreur(429, "TOO_MANY_ATTEMPTS", entetes: ["Retry-After": "90"]) }
        do {
            try await Exemple.client(serveur).envoyer(RequeteApi(.post, "/api/v1/auth/login"))
            XCTFail("Un refus était attendu.")
        } catch {
            XCTAssertEqual(ErreurApi.depuis(error).refus?.reessayerApres, 90)
            XCTAssertEqual(MessagesErreur.texte(error), "Trop de tentatives. Réessayez dans 2 minutes.")
        }
        XCTAssertEqual(MessagesErreur.delai(nil), "dans quelques instants")
        XCTAssertEqual(MessagesErreur.delai(1), "dans 1 seconde")
        XCTAssertEqual(MessagesErreur.delai(45), "dans 45 secondes")
    }

    func testUnCodeInconnuDonneUnMessageGeneriqueSelonLeStatut() {
        let conflit = RefusApi(statut: 409, code: "CODE_FUTUR")
        XCTAssertEqual(MessagesErreur.texte(conflit), "Cette information a été modifiée entre-temps. Actualisez puis réessayez.")
        let panne = RefusApi(statut: 500, code: "INTERNAL_ERROR", reference: "req_42")
        XCTAssertTrue(MessagesErreur.texte(panne).contains("req_42"))
    }

    func testUneReponseQuiNEstPasDuJsonResteUneErreurLisible() async {
        let serveur = ServeurSimule { _, _ in
            .init(statut: 502, corps: Data("<html>Bad gateway</html>".utf8), entetes: ["x-request-id": "req_9"])
        }
        await assertEchec(
            try await Exemple.client(serveur).envoyer(RequeteApi(.get, "/api/v1/x")),
            .illisible(statut: 502, reference: "req_9")
        )
    }

    func testLesErreursReseauSontDistinguees() {
        XCTAssertEqual(ErreurApi.depuis(URLError(.notConnectedToInternet)), .horsLigne)
        XCTAssertEqual(ErreurApi.depuis(URLError(.cannotConnectToHost)), .horsLigne)
        XCTAssertEqual(ErreurApi.depuis(URLError(.timedOut)), .delaiDepasse)
        XCTAssertEqual(ErreurApi.depuis(URLError(.cancelled)), .annulee)
        XCTAssertEqual(ErreurApi.depuis(CancellationError()), .annulee)
        XCTAssertEqual(ErreurApi.depuis(URLError(.secureConnectionFailed)), .reseau)
    }

    func testSeulesLesErreursPassageresJustifientUneNouvelleTentative() {
        XCTAssertTrue(ErreurApi.horsLigne.estPassagere)
        XCTAssertTrue(ErreurApi.refus(RefusApi(statut: 503, code: "MFA_UNAVAILABLE")).estPassagere)
        XCTAssertTrue(ErreurApi.refus(RefusApi(statut: 429, code: .tropDeRequetes)).estPassagere)
        XCTAssertFalse(ErreurApi.refus(RefusApi(statut: 422, code: .validation)).estPassagere)
        XCTAssertFalse(ErreurApi.refus(RefusApi(statut: 403, code: .interdit)).estPassagere)
        XCTAssertFalse(ErreurApi.sessionExpiree.estPassagere)
    }

    func testLesDetailsDeValidationPerdentLeNomTechniqueDuChamp() {
        let refus = RefusApi(statut: 422, code: .validation, details: [
            "email : L'adresse e-mail est obligatoire.", "Une phrase seule.", "Note de Jean : trop élevée",
        ])
        XCTAssertEqual(MessagesErreur.details(refus), [
            "L'adresse e-mail est obligatoire.", "Une phrase seule.", "Note de Jean : trop élevée",
        ])
    }

    // MARK: Requêtes

    func testLesEnTetesAttendusSontEnvoyes() async throws {
        let serveur = ServeurSimule { _, _ in .json("{}") }
        struct Corps: Encodable { let studentId: String }
        let requete = try RequeteApi.json(.post, "/api/v1/x", Corps(studentId: "1"), cleIdempotence: "cle-1")
        try await Exemple.client(serveur).envoyer(requete)
        let envoyee = try XCTUnwrap(serveur.requetes.first)
        XCTAssertEqual(envoyee.httpMethod, "POST")
        XCTAssertEqual(envoyee.value(forHTTPHeaderField: "Idempotency-Key"), "cle-1")
        XCTAssertEqual(envoyee.value(forHTTPHeaderField: "Content-Type"), "application/json")
        XCTAssertNil(envoyee.value(forHTTPHeaderField: "Authorization"))
        XCTAssertEqual(envoyee.corpsJson["student_id"] as? String, "1")
    }
}
