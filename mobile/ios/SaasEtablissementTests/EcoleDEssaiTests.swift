@testable import SaasKit
import XCTest
@testable import SaasEtablissement

/// Les tests d'interface jugent des écrans : une réponse illisible de l'école d'essai leur montrerait une
/// erreur à la place. Chaque lecture de leur parcours est donc faite ici, partout où tournent les tests.
@MainActor
final class EcoleDEssaiTests: XCTestCase {
    private struct Centre: CentreDeNotifications {
        func autorisation() async -> AutorisationPush { .aDemander }
        func demander() async {}
        func inscrire() {}
        func desinscrire() {}
        func effacerLesMessages() {}
    }

    private var ouvertes: [EtatApplication] = []

    override func tearDown() async throws { ouvertes.forEach { $0.session?.arreter() } }

    /// Lance l'application comme le fait un test d'interface.
    private func lancer(_ arguments: String...) async throws -> EtatApplication {
        let essai = try XCTUnwrap(EcoleDEssai(arguments: ["SaasEtablissement", EcoleDEssai.argument] + arguments))
        let push = NotificationsPush(centre: Centre(), preferences: essai.preferences)
        let application = EtatApplication(push: push, preferences: essai.preferences) { try essai.services(surFermeture: $0) }
        ouvertes.append(application)
        await application.demarrer()
        return application
    }

    private func session(_ application: EtatApplication) async throws -> SessionDeTravail {
        let session = try XCTUnwrap(application.session)
        await session.chargerProfil()
        XCTAssertNil(session.erreurProfil)
        return session
    }

    func testSansSonArgumentLApplicationEstLaVraie() {
        XCTAssertNil(EcoleDEssai(arguments: ["SaasEtablissement"]))
        XCTAssertNil(EcoleDEssai(arguments: ["SaasEtablissement", "enseignant"]))
    }

    func testLaConnexionMeneALaJournee() async throws {
        let application = try await lancer()
        guard case .connexion = application.phase else { return XCTFail("L'écran de connexion devait s'ouvrir.") }
        let service = try XCTUnwrap(application.authentification)
        try await application.poursuivre(service.connecter(email: "enseignant@exemple.test", motDePasse: "Essai-mot-2026"))
        let onglets = try await session(application).onglets
        XCTAssertEqual(onglets, [.accueil, .classes, .presences, .notes, .plus])
    }

    func testChaqueEcranDUnEnseignantRecoitSaReponse() async throws {
        let session = try await session(lancer("enseignant"))
        let jour = JourCalendaire(date: Date())
        XCTAssertEqual(session.profil?.nomAffiche, "Kalala Grâce")
        let semaine = try await session.scolarite.monEmploiDuTemps().charger().valeur
        XCTAssertEqual(semaine.cours(duJour: jour.jourDeSemaine).count, 3, "L'accueil n'est vide aucun jour.")
        let journee = try await session.presences.journee(jour).charger().valeur
        XCTAssertEqual(journee.classes.map(\.classe.displayName), ["1re Électronique A", "2e Commerciale"])
        let cours = try await session.presences.cours(jour).charger().valeur
        XCTAssertEqual(cours.lesSiens.count, 1)
        let appel = ModeleAppel(session: session, route: RouteAppel(journee.classes[0], .journaliere(classe: journee.classes[0].id, date: jour)))
        await appel.charger()
        XCTAssertEqual(appel.appel?.lignes.map(\.eleve.displayName), ["Kabila Aline", "Mukendi Jean-Baptiste", "Ngoy Ruth"])
        XCTAssertTrue(appel.modifiable)
        // Quitter l'appel l'enregistre : la saisie part et rien ne reste à vérifier.
        let premiere = try XCTUnwrap(appel.appel?.lignes.first).id
        appel.definir(.absent, pour: premiere)
        await appel.enregistrer(incomplet: true)
        await session.synchroniser(forcer: true)
        XCTAssertEqual(session.etatFile.nombreATraiter, 0)

        let matieres = try await session.notes.cours().charger().valeur
        let matiere = try XCTUnwrap(matieres.first)
        XCTAssertEqual(matiere.subject.name, "Mathématiques")
        let evaluations = try await session.notes.evaluations(cours: matiere.id).charger().valeur
        let grille = try await session.notes.grille(evaluation: XCTUnwrap(evaluations.first).id).charger().valeur
        XCTAssertEqual(grille.marks.map(\.comment), ["Bon début", nil, nil])
        let aCompleter = try await session.notes.aCompleter().charger().valeur
        XCTAssertEqual(aCompleter.map(\.title), ["Interrogation 1"])
        let classes = try await session.scolarite.classes().charger().valeur
        XCTAssertEqual(classes.count, 1)
        await session.photos.charger(classe: classes[0].id)
        XCTAssertTrue(session.ecrans.contains(.documents))
        let documents = try await session.documents.page(1, FiltreDocuments())
        XCTAssertEqual(documents.items.map(\.estReserve), [false, true])
        let reglages = try await session.documents.reglages()
        XCTAssertEqual(reglages.categories(pour: .eleve).count, 2)
        try await notifications(session)
    }

    func testChaqueEcranDUnParentRecoitSaReponse() async throws {
        let session = try await session(lancer("parent"))
        XCTAssertEqual(session.onglets, [.accueil, .enfants, .paiements, .notifications, .profil])
        await session.modeleFamille.charger()
        let enfant = try XCTUnwrap(session.modeleFamille.enfant)
        XCTAssertEqual(RubriqueEnfant.accessibles(enfant, session.profil), RubriqueEnfant.allCases)
        let famille = session.famille
        let notes = try await famille.notes(enfant: enfant.id, periode: nil).charger().valeur
        XCTAssertEqual(notes.subjects.first?.evaluations.first?.comment, "Bon début")
        let bulletins = try await famille.bulletins(enfant: enfant.id).charger().valeur
        XCTAssertEqual(bulletins.map(\.titre), ["1er semestre"])
        let assiduite = try await famille.presences(enfant: enfant.id, du: nil, au: nil).charger().valeur
        XCTAssertEqual(assiduite.absencesEtRetards.count, 2)
        _ = try await famille.emploiDuTemps(enfant: enfant.id).charger()
        let finances = try await famille.finances(enfant: enfant.id).charger().valeur
        XCTAssertEqual(finances.invoices.first?.echeancesOrdinaires.count, 3)
        XCTAssertEqual(finances.invoices.first?.deductions.map(\.libelle), ["Remise déjà comprise"])
        let remises = try await famille.remises(enfant: enfant.id).charger().valeur
        XCTAssertEqual(remises.count, 1)
        let documents = try await famille.documents(enfant: enfant.id).charger().valeur
        XCTAssertEqual(documents.map(\.nom), ["Règlement intérieur"])
        try await notifications(session)
    }

    private func notifications(_ session: SessionDeTravail) async throws {
        let page = try await session.notifications.page(1, nonLuesSeulement: false).charger().valeur
        XCTAssertEqual(page.items.map(\.estLue), [false, true])
        let reglages = try await session.notifications.preferences().charger().valeur
        XCTAssertFalse(reglages.canauxEnService.contains(.telephone))
        await session.actualiserCompteur()
        XCTAssertEqual(session.nonLues, 1)
    }
}
