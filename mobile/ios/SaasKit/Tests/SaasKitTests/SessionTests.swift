import XCTest
#if canImport(FoundationNetworking)
import FoundationNetworking
#endif
@testable import SaasKit

final class SessionTests: XCTestCase {
    private let horloge = HorlogeSimulee()

    private func gestionnaire(
        _ serveur: ServeurSimule,
        coffre: CoffreMemoire,
        fermetures: Journal<MotifFermeture> = Journal()
    ) -> GestionnaireSession {
        GestionnaireSession(
            client: Exemple.client(serveur), coffre: coffre, horloge: horloge.lecture,
            surFermeture: { fermetures.ajouter($0) }
        )
    }

    // MARK: Étapes de connexion

    func testUneConnexionSimpleOuvreLaSession() async throws {
        let serveur = ServeurSimule { _, _ in .json(Exemple.jsonSession(acces: "a", rafraichissement: "r")) }
        let service = ServiceAuthentification(client: Exemple.client(serveur), horloge: horloge.lecture)
        guard case .ouverte(let session) = try await service.connecter(email: " Enseignant@Exemple.test ", motDePasse: "secret")
        else { return XCTFail("Session attendue.") }
        XCTAssertEqual(session.etablissement, Exemple.lumiere)
        XCTAssertEqual(session.accesExpireLe, horloge.maintenant.addingTimeInterval(900))
        XCTAssertEqual(serveur.requetes.first?.corpsJson["email"] as? String, "enseignant@exemple.test")
        XCTAssertEqual(serveur.requetes.first?.corpsJson["password"] as? String, "secret")
    }

    func testPlusieursEtablissementsDemandentUnChoix() async throws {
        let serveur = ServeurSimule { requete, _ in
            if requete.url?.path == "/api/v1/auth/select-tenant" {
                return .json(Exemple.jsonSession(acces: "a", rafraichissement: "r", etablissement: Exemple.saintJoseph))
            }
            return .json("""
            {"selection_required":true,"selection_ticket":"ticket","selection_expires_in":300,
             "user_id":"\(Exemple.utilisateur.texteApi)","email":"enseignant@exemple.test",
             "memberships":[{"membership_id":"\(Exemple.lumiere.membershipId.texteApi)","tenant_id":"\(Exemple.lumiere.tenantId.texteApi)","tenant_name":"École Lumière"},
                            {"membership_id":"\(Exemple.saintJoseph.membershipId.texteApi)","tenant_id":"\(Exemple.saintJoseph.tenantId.texteApi)","tenant_name":"Institut Saint-Joseph"}]}
            """)
        }
        let service = ServiceAuthentification(client: Exemple.client(serveur), horloge: horloge.lecture)
        guard case .choixEtablissement(let choix) = try await service.connecter(email: "a@b.cd", motDePasse: "x")
        else { return XCTFail("Choix attendu.") }
        XCTAssertEqual(choix.etablissements.map(\.tenantName), ["École Lumière", "Institut Saint-Joseph"])

        let session = try await service.choisir(Exemple.saintJoseph, ticket: choix.ticket)
        XCTAssertEqual(session.etablissement, Exemple.saintJoseph)
        let envoi = try XCTUnwrap(serveur.requetes(vers: "/api/v1/auth/select-tenant").first?.corpsJson)
        XCTAssertEqual(envoi["selection_ticket"] as? String, "ticket")
        XCTAssertEqual(envoi["tenant_id"] as? String, Exemple.saintJoseph.tenantId.texteApi)
    }

    func testLeSecondFacteurNEnvoieQuUnSeulMoyen() async throws {
        let serveur = ServeurSimule { requete, _ in
            requete.url?.path == "/api/v1/auth/mfa/verify"
                ? .json(Exemple.jsonSession(acces: "a", rafraichissement: "r"))
                : .json(#"{"mfa_required":true,"mfa_ticket":"defi","mfa_expires_in":300,"user_id":"\#(Exemple.utilisateur.texteApi)","email":"a@b.cd"}"#)
        }
        let service = ServiceAuthentification(client: Exemple.client(serveur), horloge: horloge.lecture)
        guard case .mfa(let defi) = try await service.connecter(email: "a@b.cd", motDePasse: "x")
        else { return XCTFail("Défi attendu.") }

        _ = try await service.verifier(.codeTemporaire("123456"), defi: defi)
        _ = try await service.verifier(.codeDeSecours(" ABCDE-FGHIJ "), defi: defi)
        let envois = serveur.requetes(vers: "/api/v1/auth/mfa/verify").map(\.corpsJson)
        XCTAssertEqual(envois[0]["code"] as? String, "123456")
        XCTAssertNil(envois[0]["recovery_code"])
        XCTAssertEqual(envois[1]["recovery_code"] as? String, "ABCDE-FGHIJ")
        XCTAssertNil(envois[1]["code"])
    }

    func testLEnrolementObligatoireRendLesCodesPuisLaSession() async throws {
        let corps = Exemple.jsonSession(acces: "a", rafraichissement: "r")
            .replacingOccurrences(of: "{\"selection_required\"", with: "{\"enabled\":true,\"recovery_codes\":[\"AAAAA-BBBBB\"],\"selection_required\"")
        let serveur = ServeurSimule { _, _ in .json(corps) }
        let service = ServiceAuthentification(client: Exemple.client(serveur), horloge: horloge.lecture)
        let defi = DefiMfa(ticket: "t", expireLe: horloge.maintenant, email: "a@b.cd")
        let confirme = try await service.confirmerEnrolement(defi, code: "123456")
        XCTAssertEqual(confirme.codesDeSecours, ["AAAAA-BBBBB"])
        guard case .ouverte = confirme.suite else { return XCTFail("Session attendue.") }
    }

    func testLesSaisiesDeConnexionSontControlees() {
        XCTAssertEqual(PreuveMfa.codeTemporaireNormalise("123 456"), "123456")
        XCTAssertNil(PreuveMfa.codeTemporaireNormalise("12345"))
        XCTAssertNil(PreuveMfa.codeTemporaireNormalise("12345a"))
        XCTAssertTrue(ServiceAuthentification.estAdressePlausible(" Jean.Kabeya@ecole.cd "))
        for adresse in ["", "jean", "jean@", "@ecole.cd", "jean@ecole", "jean@ecole.", "je an@ecole.cd", "a@b@c.cd"] {
            XCTAssertFalse(ServiceAuthentification.estAdressePlausible(adresse), adresse)
        }
        let enrolement = EnrolementMfa(manualKey: "ABCDEFGHIJ", otpauthUri: "otpauth://totp/x", issuer: "i", accountName: "a")
        XCTAssertEqual(enrolement.cleLisible, "ABCD EFGH IJ")
    }

    // MARK: Rotation

    func testUnJetonEncoreValideNEstPasRenouvele() async throws {
        let serveur = ServeurSimule { _, _ in .erreur(500, "INTERNAL_ERROR") }
        let sessions = gestionnaire(serveur, coffre: CoffreMemoire())
        try await sessions.ouvrir(Exemple.session(accesExpireLe: horloge.maintenant.addingTimeInterval(900)))
        let jeton = try await sessions.jetonAcces()
        XCTAssertEqual(jeton.valeur, "acces-1")
        XCTAssertTrue(serveur.requetes.isEmpty)
    }

    func testDesAppelsSimultanesPartagentUneSeuleRotation() async throws {
        let serveur = ServeurSimule { _, _ in
            try await Task.sleep(nanoseconds: 40_000_000)
            return .json(Exemple.jsonSession(acces: "acces-2", rafraichissement: "raf-2"))
        }
        let coffre = CoffreMemoire()
        let sessions = gestionnaire(serveur, coffre: coffre)
        try await sessions.ouvrir(Exemple.session(accesExpireLe: horloge.maintenant.addingTimeInterval(10)))

        let jetons = try await withThrowingTaskGroup(of: String.self) { groupe in
            for _ in 0..<12 { groupe.addTask { try await sessions.jetonAcces().valeur } }
            return try await groupe.reduce(into: Set<String>()) { $0.insert($1) }
        }
        XCTAssertEqual(jetons, ["acces-2"])
        XCTAssertEqual(serveur.requetes(vers: "/api/v1/auth/refresh").count, 1)
        XCTAssertEqual(serveur.requetes.first?.corpsJson["refresh_token"] as? String, "raf-1")
        XCTAssertEqual(coffre.session?.jetonRafraichissement, "raf-2")
    }

    func testUnRefusDeSessionRejoueUneSeuleFoisAvecLeNouveauJeton() async throws {
        let serveur = ServeurSimule { requete, _ in
            if requete.url?.path == "/api/v1/auth/refresh" {
                return .json(Exemple.jsonSession(acces: "acces-2", rafraichissement: "raf-2"))
            }
            return requete.value(forHTTPHeaderField: "Authorization") == "Bearer acces-2"
                ? .json(#"{"sessions":[]}"#) : .erreur(401, "SESSION_INVALID")
        }
        let sessions = gestionnaire(serveur, coffre: CoffreMemoire())
        try await sessions.ouvrir(Exemple.session(accesExpireLe: horloge.maintenant.addingTimeInterval(900)))
        let client = ClientAuthentifie(client: Exemple.client(serveur), jetons: sessions)
        try await client.envoyer(RequeteApi(.get, "/api/v1/auth/sessions"))
        XCTAssertEqual(serveur.requetes(vers: "/api/v1/auth/sessions").count, 2)
        XCTAssertEqual(serveur.requetes(vers: "/api/v1/auth/refresh").count, 1)
    }

    func testUnAutre401NeDeclenchePasDeRotation() async throws {
        let serveur = ServeurSimule { _, _ in .erreur(401, "STEP_UP_REQUIRED") }
        let sessions = gestionnaire(serveur, coffre: CoffreMemoire())
        try await sessions.ouvrir(Exemple.session(accesExpireLe: horloge.maintenant.addingTimeInterval(900)))
        let client = ClientAuthentifie(client: Exemple.client(serveur), jetons: sessions)
        do {
            try await client.envoyer(RequeteApi(.get, "/api/v1/x"))
            XCTFail("Un refus était attendu.")
        } catch {
            XCTAssertEqual(ErreurApi.depuis(error).code, "STEP_UP_REQUIRED")
        }
        XCTAssertEqual(serveur.requetes.count, 1)
    }

    func testUneSessionRevoqueeEstFermeeEtEffacee() async throws {
        let serveur = ServeurSimule { _, _ in .erreur(401, "SESSION_INVALID") }
        let coffre = CoffreMemoire()
        let fermetures = Journal<MotifFermeture>()
        let sessions = gestionnaire(serveur, coffre: coffre, fermetures: fermetures)
        try await sessions.ouvrir(Exemple.session(accesExpireLe: horloge.maintenant.addingTimeInterval(900)))
        let client = ClientAuthentifie(client: Exemple.client(serveur), jetons: sessions)

        await assertEchec(try await client.envoyer(RequeteApi(.get, "/api/v1/x")), .sessionExpiree)
        XCTAssertNil(coffre.session)
        XCTAssertEqual(fermetures.tout, [.refuseeParLeServeur])
        let courante = await sessions.sessionCourante
        XCTAssertNil(courante)
        await assertEchec(try await sessions.jetonAcces(), .sessionExpiree)
    }

    func testUnePanneReseauNeFermeJamaisLaSession() async throws {
        let serveur = ServeurSimule { _, _ in throw URLError(.notConnectedToInternet) }
        let coffre = CoffreMemoire()
        let fermetures = Journal<MotifFermeture>()
        let sessions = gestionnaire(serveur, coffre: coffre, fermetures: fermetures)
        try await sessions.ouvrir(Exemple.session(accesExpireLe: horloge.maintenant.addingTimeInterval(-10)))
        await assertEchec(try await sessions.jetonAcces(), .horsLigne)
        XCTAssertEqual(coffre.session?.jetonRafraichissement, "raf-1")
        XCTAssertTrue(fermetures.tout.isEmpty)

        // Le réseau revient : la même session reprend.
        serveur.repondre { _, _ in .json(Exemple.jsonSession(acces: "acces-2", rafraichissement: "raf-2")) }
        let jeton = try await sessions.jetonAcces()
        XCTAssertEqual(jeton.valeur, "acces-2")
    }

    func testUneDemandeEnCoursNEstPasRejoueeDansUnAutreEtablissement() async throws {
        let serveur = ServeurSimule { _, _ in .erreur(500, "INTERNAL_ERROR") }
        let sessions = gestionnaire(serveur, coffre: CoffreMemoire())
        let avant = Exemple.session(accesExpireLe: horloge.maintenant.addingTimeInterval(900))
        try await sessions.ouvrir(avant)
        let jeton = try await sessions.jetonAcces()
        try await sessions.ouvrir(Exemple.session(
            acces: "autre", rafraichissement: "autre", etablissement: Exemple.saintJoseph,
            accesExpireLe: horloge.maintenant.addingTimeInterval(900)
        ))
        await assertEchec(try await sessions.renouveler(apresRefusDe: jeton), .annulee)
        XCTAssertTrue(serveur.requetes.isEmpty)
    }

    // MARK: Reprise, bascule et déconnexion

    func testLaSessionEstRepriseHorsLigneSaufSiElleEstEchue() async throws {
        let serveur = ServeurSimule { _, _ in throw URLError(.notConnectedToInternet) }
        let valide = Exemple.session(accesExpireLe: horloge.maintenant.addingTimeInterval(-3_600))
        let reprise = try await gestionnaire(serveur, coffre: CoffreMemoire(valide)).restaurer()
        XCTAssertEqual(reprise, valide)

        let echue = Exemple.session(
            accesExpireLe: horloge.maintenant.addingTimeInterval(-3_600),
            rafraichissementExpireLe: horloge.maintenant.addingTimeInterval(-1)
        )
        let coffre = CoffreMemoire(echue)
        let absente = try await gestionnaire(serveur, coffre: coffre).restaurer()
        XCTAssertNil(absente)
        XCTAssertNil(coffre.session)
        XCTAssertTrue(serveur.requetes.isEmpty)
    }

    func testUnCoffreMomentanementIllisibleNEstPasUneDeconnexion() async {
        let coffre = CoffreMemoire(Exemple.session(accesExpireLe: horloge.maintenant))
        coffre.estVerrouille = true
        let sessions = gestionnaire(ServeurSimule { _, _ in .json("{}") }, coffre: coffre)
        do {
            _ = try await sessions.restaurer()
            XCTFail("Une erreur était attendue.")
        } catch {
            XCTAssertTrue(error is CoffreMemoire.Illisible)
        }
        XCTAssertNotNil(coffre.session)
    }

    func testLaBasculeRemplaceLaSession() async throws {
        let serveur = ServeurSimule { _, _ in
            .json(Exemple.jsonSession(acces: "acces-b", rafraichissement: "raf-b", etablissement: Exemple.saintJoseph))
        }
        let coffre = CoffreMemoire()
        let sessions = gestionnaire(serveur, coffre: coffre)
        try await sessions.ouvrir(Exemple.session(accesExpireLe: horloge.maintenant.addingTimeInterval(900)))
        let nouvelle = try await sessions.basculer(vers: Exemple.saintJoseph)
        XCTAssertEqual(nouvelle.etablissement, Exemple.saintJoseph)
        XCTAssertEqual(coffre.session?.jetonAcces, "acces-b")
        XCTAssertEqual(serveur.requetes.first?.value(forHTTPHeaderField: "Authorization"), "Bearer acces-1")
    }

    func testLaDeconnexionEffaceMemeHorsLigneEtLeDit() async throws {
        let serveur = ServeurSimule { _, _ in throw URLError(.notConnectedToInternet) }
        let coffre = CoffreMemoire()
        let fermetures = Journal<MotifFermeture>()
        let sessions = gestionnaire(serveur, coffre: coffre, fermetures: fermetures)
        try await sessions.ouvrir(Exemple.session(accesExpireLe: horloge.maintenant.addingTimeInterval(900)))
        let revoquee = await sessions.deconnecter()
        XCTAssertFalse(revoquee)
        XCTAssertNil(coffre.session)
        XCTAssertEqual(fermetures.tout, [.deconnexion])
    }

    func testLaDeconnexionRenouvelleUnJetonEchuPourRevoquerVraiment() async throws {
        let serveur = ServeurSimule { requete, _ in
            requete.url?.path == "/api/v1/auth/refresh"
                ? .json(Exemple.jsonSession(acces: "acces-2", rafraichissement: "raf-2")) : .init(statut: 204)
        }
        let coffre = CoffreMemoire()
        let sessions = gestionnaire(serveur, coffre: coffre)
        try await sessions.ouvrir(Exemple.session(accesExpireLe: horloge.maintenant.addingTimeInterval(-60)))
        let revoquee = await sessions.deconnecter()
        XCTAssertTrue(revoquee)
        XCTAssertEqual(
            serveur.requetes(vers: "/api/v1/auth/logout").first?.value(forHTTPHeaderField: "Authorization"),
            "Bearer acces-2"
        )
        XCTAssertNil(coffre.session, "Le jeton obtenu pour révoquer ne doit pas être conservé.")
    }

    func testLesJetonsNApparaissentPasDansLesDescriptions() {
        let session = Exemple.session(acces: "SECRET-ACCES", rafraichissement: "SECRET-RAF", accesExpireLe: Date())
        for texte in ["\(session)", String(reflecting: session), "\(EtapeConnexion.ouverte(session))"] {
            XCTAssertFalse(texte.contains("SECRET"), texte)
        }
        var vidage = ""
        dump(session, to: &vidage)
        XCTAssertFalse(vidage.contains("SECRET"), vidage)
    }
}
