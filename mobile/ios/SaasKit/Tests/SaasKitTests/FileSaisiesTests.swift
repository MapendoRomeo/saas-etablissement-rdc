import XCTest
@testable import SaasKit

/// Magasin en mémoire partagé entre deux « lancements » de l'application.
final class StockageMemoire: StockageFichiers, @unchecked Sendable {
    struct DisquePlein: Error {}
    private let verrou = NSLock()
    private var fichiers: [String: Data] = [:]
    var enPanne = false

    func lire(_ nom: String) throws -> Data? { verrou.withLock { fichiers[nom] } }
    func ecrire(_ donnees: Data, nom: String) throws {
        if enPanne { throw DisquePlein() }
        verrou.withLock { fichiers[nom] = donnees }
    }
    func supprimer(_ nom: String) throws { verrou.withLock { fichiers[nom] = nil } }
    func toutSupprimer() throws { verrou.withLock { fichiers = [:] } }
}

enum Appel {
    static let classe = UUID(uuidString: "01900000-0000-7000-8000-00000000c1a5")!
    static let seance = SeanceAppel.journaliere(classe: classe, date: JourCalendaire("2026-10-17")!)
    static let proprietaire = Proprietaire(userId: Exemple.utilisateur, tenantId: Exemple.lumiere.tenantId)
    static func inscription(_ n: Int) -> UUID {
        UUID(uuidString: "01900000-0000-7000-8000-" + String(repeating: "0", count: 12 - String(n).count) + String(n))!
    }

    static func presence(_ n: Int, _ statut: StatutPresence, base: Int? = nil, minutes: Int? = nil) -> FileSaisies.Nouvelle {
        .init(
            contenu: .presence(SaisiePresence(seance: seance, enrollmentId: inscription(n), status: statut, minutesLate: minutes)),
            versionDeBase: base, eleve: "Élève \(n)"
        )
    }

    static let evaluation = UUID(uuidString: "01900000-0000-7000-8000-0000000000e1")!

    static func note(_ n: Int, _ valeur: String?, base: Int? = nil) -> FileSaisies.Nouvelle {
        .init(
            contenu: .note(SaisieNote(
                evaluationId: evaluation, enrollmentId: inscription(n),
                score: valeur.map { Decimale(Decimal(string: $0)!) }, isAbsent: false
            )),
            versionDeBase: base, eleve: "Élève \(n)"
        )
    }
}

final class FileSaisiesTests: XCTestCase {
    private let stockage = StockageMemoire()
    private let horloge = HorlogeSimulee()

    private func ouvrir(_ proprietaire: Proprietaire = Appel.proprietaire) -> FileSaisies {
        FileSaisies(stockage: stockage, proprietaire: proprietaire, horloge: horloge.lecture)
    }

    private func resultat(_ saisie: Saisie, _ corps: String) throws -> ResultatPush {
        try CodageJson.decoder(
            ResultatPush.self,
            depuis: Data(#"{"client_mutation_id":"\#(saisie.id.texteApi)",\#(corps)}"#.utf8)
        )
    }

    func testLesSaisiesSurviventALaFermetureDeLApplication() async throws {
        let premiere = ouvrir()
        try await premiere.enregistrer([Appel.presence(1, .present), Appel.presence(2, .absent)], sujet: "1re A", transmettre: Appel.seance)
        let avant = await premiere.courant

        let relue = await ouvrir().courant
        XCTAssertEqual(relue, avant)
        XCTAssertEqual(relue.enAttente.count, 2)
        XCTAssertEqual(relue.transmissions.map(\.seance), [Appel.seance])
        XCTAssertFalse(relue.estAJour)
    }

    func testUneSaisieEnCoursDEnvoiEstReprisAvecLeMemeIdentifiant() async throws {
        let premiere = ouvrir()
        try await premiere.enregistrer([Appel.presence(1, .present)], sujet: "1re A")
        let lot = try await premiere.prendreLot(maximum: 10)
        XCTAssertEqual(lot.first?.etat, .enCours)

        // L'application est tuée avant la réponse.
        let reprise = try await ouvrir().prendreLot(maximum: 10)
        XCTAssertEqual(reprise.map(\.id), lot.map(\.id))
        XCTAssertEqual(reprise.first?.tentatives, 2)
    }

    func testUneSaisieJamaisEnvoyeeEstRemplaceeEtGardeSaVersionDeBase() async throws {
        let file = ouvrir()
        try await file.enregistrer([Appel.presence(1, .absent, base: 4)], sujet: "1re A")
        try await file.enregistrer([Appel.presence(1, .present, base: 9)], sujet: "1re A")
        let saisies = await file.courant.saisies
        XCTAssertEqual(saisies.count, 1)
        XCTAssertEqual(saisies.first?.contenu.texte, "Présent")
        XCTAssertEqual(saisies.first?.versionDeBase, 4)
    }

    func testUneSaisiePartieSansReponseEstRejoueeAvantLaNouvelleValeur() async throws {
        let file = ouvrir()
        try await file.enregistrer([Appel.presence(1, .absent, base: 4)], sujet: "1re A")
        let partie = try await file.prendreLot(maximum: 10)
        try await file.remettreEnAttente(Set(partie.map(\.id)), code: nil)

        try await file.enregistrer([Appel.presence(1, .present, base: 4)], sujet: "1re A")
        let rejouee = try await file.prendreLot(maximum: 10)
        XCTAssertEqual(rejouee.map(\.id), partie.map(\.id), "Une seule saisie par clé, la plus ancienne d'abord.")

        // Le serveur l'avait déjà appliquée : la nouvelle valeur s'appuie sur la version 5.
        try await file.appliquer([resultat(rejouee[0], #""status":"duplicate","version":5"#)], lot: rejouee)
        let suivante = try await file.prendreLot(maximum: 10)
        XCTAssertEqual(suivante.count, 1)
        XCTAssertEqual(suivante.first?.contenu.texte, "Présent")
        XCTAssertEqual(suivante.first?.versionDeBase, 5)
        XCTAssertNotEqual(suivante.first?.id, partie.first?.id)
    }

    func testUneNouvelleSaisieApresSynchronisationPartDeLaVersionRecue() async throws {
        let file = ouvrir()
        try await file.enregistrer([Appel.note(1, "14.5")], sujet: "Maths")
        let lot = try await file.prendreLot(maximum: 10)
        try await file.appliquer([resultat(lot[0], #""status":"applied","version":1"#)], lot: lot)
        try await file.enregistrer([Appel.note(1, "15")], sujet: "Maths")
        let suivante = await file.courant.saisies
        XCTAssertEqual(suivante.count, 1)
        XCTAssertEqual(suivante.first?.versionDeBase, 1)
    }

    func testUnConflitMontreLaValeurDuServeurSansRienChoisir() async throws {
        let file = ouvrir()
        try await file.enregistrer([Appel.note(1, "14.5", base: 2)], sujet: "Maths")
        let lot = try await file.prendreLot(maximum: 10)
        try await file.appliquer([
            resultat(lot[0], #""status":"conflict","code":"VERSION_CONFLICT","server":{"score":"15.00","is_absent":false,"version":7,"status":"draft"}"#),
        ], lot: lot)
        let etat = await file.courant
        let conflit = try XCTUnwrap(etat.aTraiter.first)
        XCTAssertEqual(conflit.etat, .conflit)
        XCTAssertEqual(conflit.contenu.texte, "14,5")
        XCTAssertEqual(conflit.valeurServeur?.texte(comme: conflit.contenu), "15")
        XCTAssertEqual(etat.nombreATraiter, 1)
        let rien = try await file.prendreLot(maximum: 10)
        XCTAssertTrue(rien.isEmpty, "Un conflit n'est jamais renvoyé automatiquement.")

        try await file.renvoyer(conflit.id)
        let renvoi = try await file.prendreLot(maximum: 10)
        XCTAssertEqual(renvoi.first?.versionDeBase, 7)
        XCTAssertNotEqual(renvoi.first?.id, conflit.id)
    }

    func testGarderLaValeurDuServeurLuiEstConfirmePourEtreJournalise() async throws {
        let file = ouvrir()
        try await file.enregistrer([Appel.presence(1, .absent, base: 1)], sujet: "1re A")
        let lot = try await file.prendreLot(maximum: 10)
        try await file.appliquer([
            resultat(lot[0], #""status":"conflict","server":{"status":"late","minutes_late":10,"note":"Bus","version":2,"updated_by":{"user_id":"\#(Exemple.utilisateur.texteApi)","label":"M. Kalala"},"updated_at":"2026-10-17T07:35:00Z"}"#),
        ], lot: lot)
        let conflit = await file.courant.aTraiter[0]
        XCTAssertEqual(conflit.valeurServeur?.texte(comme: conflit.contenu), "Retard de 10 min")
        XCTAssertEqual(conflit.valeurServeur?.auteur, "M. Kalala")

        try await file.accepterServeur(conflit.id)
        let decision = try await file.prendreLot(maximum: 10)
        XCTAssertEqual(decision.map(\.contenu), [.presence(SaisiePresence(
            seance: Appel.seance, enrollmentId: Appel.inscription(1), status: .retard, minutesLate: 10, note: "Bus"
        ))])
        XCTAssertEqual(decision.first?.versionDeBase, 2)
    }

    func testRetirerUneSaisieRefuseeNEnvoieRien() async throws {
        let file = ouvrir()
        try await file.enregistrer([Appel.note(1, "14")], sujet: "Maths")
        let lot = try await file.prendreLot(maximum: 10)
        try await file.appliquer([resultat(lot[0], #""status":"rejected","code":"GRADE_PERIOD_LOCKED""#)], lot: lot)
        try await file.accepterServeur(lot[0].id)
        let estAJour = await file.courant.estAJour
        XCTAssertTrue(estAJour)
    }

    func testUnConflitSurUneValeurIdentiqueSeRegleSeul() async throws {
        let file = ouvrir()
        try await file.enregistrer([Appel.presence(1, .absent, base: 1)], sujet: "1re A")
        let lot = try await file.prendreLot(maximum: 10)
        try await file.appliquer([
            resultat(lot[0], #""status":"conflict","server":{"status":"absent","version":3}"#),
        ], lot: lot)
        let saisie = await file.courant.saisies.first
        XCTAssertEqual(saisie?.etat, .synchronisee)
        XCTAssertEqual(saisie?.versionDeBase, 3)
    }

    /// Même note, commentaires différents : quelqu'un doit choisir, et voir les deux.
    func testDeuxCommentairesDifferentsSontUnConflit() async throws {
        let file = ouvrir()
        let note = SaisieNote(evaluationId: Appel.evaluation, enrollmentId: Appel.inscription(1), score: Decimale(14), isAbsent: false, comment: "Bien")
        try await file.enregistrer([.init(contenu: .note(note), versionDeBase: 1, eleve: "Élève 1")], sujet: "Maths")
        let lot = try await file.prendreLot(maximum: 10)
        try await file.appliquer([
            resultat(lot[0], #""status":"conflict","server":{"score":"14.00","is_absent":false,"comment":"Peut mieux faire","version":3}"#),
        ], lot: lot)
        let etat = await file.courant
        let conflit = try XCTUnwrap(etat.aTraiter.first)
        XCTAssertEqual(conflit.motsDifferents?.sien, "Bien")
        XCTAssertEqual(conflit.motsDifferents?.serveur, "Peut mieux faire")
        try await file.accepterServeur(conflit.id)
        let retenue = await file.courant.saisies.first?.contenu.commentaire
        XCTAssertEqual(retenue, "Peut mieux faire")
    }

    func testUnRefusNEmpechePasLesAutresSaisies() async throws {
        let file = ouvrir()
        try await file.enregistrer([Appel.note(1, "14"), Appel.note(2, "15"), Appel.note(3, "16")], sujet: "Maths")
        let lot = try await file.prendreLot(maximum: 10)
        try await file.appliquer([
            resultat(lot[2], #""status":"applied","version":1"#),
            resultat(lot[0], #""status":"rejected","code":"GRADE_PERIOD_LOCKED","message":"La période est verrouillée.""#),
        ], lot: lot)
        let etat = await file.courant
        XCTAssertEqual(etat.saisies.map(\.etat), [.refusee, .enAttente, .synchronisee], "Sans résultat, la saisie reste à envoyer.")
        XCTAssertEqual(etat.saisies[0].codeErreur, "GRADE_PERIOD_LOCKED")
    }

    func testLaClotureAttendQueToutesLesSaisiesDeLaSeanceSoientAcceptees() async throws {
        let file = ouvrir()
        try await file.enregistrer([Appel.presence(1, .present), Appel.presence(2, .absent)], sujet: "1re A", transmettre: Appel.seance)
        var pretes = await file.transmissionsPretes()
        XCTAssertTrue(pretes.isEmpty)
        let lot = try await file.prendreLot(maximum: 10)
        try await file.appliquer([
            resultat(lot[0], #""status":"applied","version":1"#),
            resultat(lot[1], #""status":"conflict","server":{"status":"present","version":4}"#),
        ], lot: lot)
        pretes = await file.transmissionsPretes()
        XCTAssertTrue(pretes.isEmpty, "Un conflit bloque la clôture.")
        try await file.accepterServeur(lot[1].id)
        let decision = try await file.prendreLot(maximum: 10)
        try await file.appliquer([resultat(decision[0], #""status":"duplicate","version":4"#)], lot: decision)
        pretes = await file.transmissionsPretes()
        XCTAssertEqual(pretes.map(\.seance), [Appel.seance])
    }

    func testLesSaisiesDUnAutreProprietaireSontIgnorees() async throws {
        try await ouvrir().enregistrer([Appel.presence(1, .present)], sujet: "1re A")
        let autre = Proprietaire(userId: Exemple.utilisateur, tenantId: Exemple.saintJoseph.tenantId)
        let vue = await ouvrir(autre).courant
        XCTAssertTrue(vue.saisies.isEmpty)
    }

    func testUnFichierIllisibleEstMisDeCoteEtSignale() async throws {
        try stockage.ecrire(Data("{abîmé".utf8), nom: FileSaisies.fichier)
        let file = ouvrir()
        let signale = await file.contientUnFichierIllisible
        XCTAssertTrue(signale)
        XCTAssertEqual(try stockage.lire(FileSaisies.fichierIllisible), Data("{abîmé".utf8))
        try await file.enregistrer([Appel.presence(1, .present)], sujet: "1re A")
        let nombre = await ouvrir().courant.saisies.count
        XCTAssertEqual(nombre, 1)
    }

    func testUnDisquePleinEstSignaleAuLieuDePerdreLaSaisieEnSilence() async throws {
        let file = ouvrir()
        stockage.enPanne = true
        do {
            try await file.enregistrer([Appel.presence(1, .present)], sujet: "1re A")
            XCTFail("L'échec d'écriture doit remonter à l'écran.")
        } catch {
            XCTAssertTrue(error is StockageMemoire.DisquePlein)
        }
        let etat = await file.courant
        XCTAssertTrue(etat.saisies.isEmpty)
    }

    func testLesSaisiesEnvoyeesSontOublieesApresRechargementOuDeuxJours() async throws {
        let file = ouvrir()
        try await file.enregistrer([Appel.presence(1, .present)], sujet: "1re A")
        let lot = try await file.prendreLot(maximum: 10)
        try await file.appliquer([resultat(lot[0], #""status":"applied","version":1"#)], lot: lot)

        try await file.oublierSynchronisees(prefixe: "presence/", avant: horloge.maintenant.addingTimeInterval(-1))
        var nombre = await file.courant.saisies.count
        XCTAssertEqual(nombre, 1, "Une lecture commencée avant l'envoi ne contient pas encore la valeur.")
        try await file.oublierSynchronisees(prefixe: "note/", avant: horloge.maintenant)
        nombre = await file.courant.saisies.count
        XCTAssertEqual(nombre, 1)

        horloge.avancer(3 * 86_400)
        nombre = await ouvrir().courant.saisies.count
        XCTAssertEqual(nombre, 0)
        try await file.oublierSynchronisees(prefixe: "presence/", avant: horloge.maintenant)
        nombre = await file.courant.saisies.count
        XCTAssertEqual(nombre, 0)
    }

    func testViderEffaceAussiLesSaisiesNonEnvoyees() async throws {
        let file = ouvrir()
        try await file.enregistrer([Appel.presence(1, .present)], sujet: "1re A")
        try await file.vider()
        XCTAssertNil(try stockage.lire(FileSaisies.fichier))
        let estAJour = await file.courant.estAJour
        XCTAssertTrue(estAJour)
    }

    func testChaqueChangementEstPublie() async throws {
        let file = ouvrir()
        var flux = await file.changements().makeAsyncIterator()
        let initial = await flux.next()
        XCTAssertEqual(initial?.saisies.count, 0)
        try await file.enregistrer([Appel.presence(1, .present)], sujet: "1re A")
        let suivant = await flux.next()
        XCTAssertEqual(suivant?.enAttente.count, 1)
    }
}
