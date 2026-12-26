import XCTest
#if canImport(FoundationNetworking)
import FoundationNetworking
#endif
@testable import SaasKit

final class MoteurSynchronisationTests: XCTestCase {
    private let horloge = HorlogeSimulee()

    private struct Banc {
        let file: FileSaisies
        let moteur: MoteurSynchronisation
    }

    private func banc(_ serveur: ServeurSimule) async throws -> Banc {
        let sessions = GestionnaireSession(client: Exemple.client(serveur), coffre: CoffreMemoire(), horloge: horloge.lecture)
        try await sessions.ouvrir(Exemple.session(accesExpireLe: horloge.maintenant.addingTimeInterval(7 * 86_400)))
        let file = FileSaisies(stockage: StockageMemoire(), proprietaire: Appel.proprietaire, horloge: horloge.lecture)
        let client = ClientAuthentifie(client: Exemple.client(serveur), jetons: sessions)
        return Banc(file: file, moteur: MoteurSynchronisation(client: client, file: file, horloge: horloge.lecture, alea: { 1 }))
    }

    /// Répond « appliquée, version 1 » à chaque saisie reçue.
    private static func toutAccepter(_ requete: URLRequest) -> ServeurSimule.Reponse {
        let mutations = requete.corpsJson["mutations"] as? [[String: Any]] ?? []
        let resultats = mutations.map { #"{"client_mutation_id":"\#($0["client_mutation_id"] as? String ?? "")","status":"applied","version":1}"# }
        return .json(#"{"results":[\#(resultats.joined(separator: ","))]}"#)
    }

    /// Sans cas par défaut : un nouveau type de saisie oblige à relire cette règle (US-22-08).
    func testAucuneDonneeFinanciereNEntreDansLaFileHorsLigne() {
        func nature(_ contenu: ContenuSaisie) -> String {
            switch contenu {
            case .presence: return "présence"
            case .note: return "note"
            }
        }
        XCTAssertEqual([Appel.presence(1, .absent), Appel.note(2, "14.50")].map { nature($0.contenu) }, ["présence", "note"])
    }

    func testLEnvoiRespecteLeContratDeSynchronisation() async throws {
        let serveur = ServeurSimule { requete, _ in Self.toutAccepter(requete) }
        let banc = try await banc(serveur)
        try await banc.file.enregistrer([Appel.presence(1, .retard, base: 3, minutes: 12)], sujet: "1re A")
        try await banc.file.enregistrer([Appel.note(2, "14.50"), Appel.note(3, nil)], sujet: "Maths")
        let bilan = await banc.moteur.synchroniser()
        XCTAssertEqual(bilan, BilanSynchronisation(envoyees: 3, erreur: nil))

        let envoi = try XCTUnwrap(serveur.requetes(vers: "/api/v1/sync/push").first)
        let mutations = try XCTUnwrap(envoi.corpsJson["mutations"] as? [[String: Any]])
        XCTAssertEqual(mutations.map { $0["type"] as? String }, ["attendance.record", "mark.record", "mark.record"])
        XCTAssertEqual(mutations[0]["base_version"] as? Int, 3)
        XCTAssertTrue(mutations[1]["base_version"] is NSNull, "La version absente est transmise à null.")
        XCTAssertEqual(mutations[0]["recorded_at"] as? String, "2026-10-17T08:00:00Z")

        let presence = try XCTUnwrap(mutations[0]["payload"] as? [String: Any])
        XCTAssertEqual(presence["class_id"] as? String, Appel.classe.texteApi)
        XCTAssertEqual(presence["date"] as? String, "2026-10-17")
        XCTAssertEqual(presence["session_type"] as? String, "daily")
        XCTAssertEqual(presence["enrollment_id"] as? String, Appel.inscription(1).texteApi)
        XCTAssertEqual(presence["status"] as? String, "late")
        XCTAssertEqual(presence["minutes_late"] as? Int, 12)
        XCTAssertNil(presence["half_day"])

        let note = try XCTUnwrap(mutations[1]["payload"] as? [String: Any])
        XCTAssertEqual(note["evaluation_id"] as? String, Appel.evaluation.texteApi)
        XCTAssertEqual(note["score"] as? String, "14.5")
        XCTAssertEqual(note["is_absent"] as? Bool, false)
        let effacee = try XCTUnwrap(mutations[2]["payload"] as? [String: Any])
        XCTAssertTrue(effacee["score"] is NSNull, "Une note effacée est envoyée explicitement.")
        XCTAssertTrue(effacee["comment"] is NSNull, "Sans lui, le serveur garderait l'ancien commentaire.")

        let etat = await banc.file.courant
        XCTAssertTrue(etat.estAJour)
        XCTAssertEqual(etat.derniereSynchronisation, horloge.maintenant)
    }

    func testHorsLigneToutResteEnFileEtLaRepriseEstEspacee() async throws {
        let serveur = ServeurSimule { _, _ in throw URLError(.notConnectedToInternet) }
        let banc = try await banc(serveur)
        try await banc.file.enregistrer([Appel.presence(1, .present)], sujet: "1re A")
        let identifiant = await banc.file.courant.saisies[0].id

        let premier = await banc.moteur.synchroniser()
        XCTAssertEqual(premier.erreur, .horsLigne)
        var etat = await banc.file.courant
        XCTAssertEqual(etat.saisies[0].etat, .enAttente)
        XCTAssertNil(etat.derniereSynchronisation)

        // Le délai n'est pas écoulé : aucun nouvel appel automatique.
        _ = await banc.moteur.synchroniser()
        XCTAssertEqual(serveur.requetes.count, 1)

        serveur.repondre { requete, _ in Self.toutAccepter(requete) }
        horloge.avancer(6)
        let reprise = await banc.moteur.synchroniser()
        XCTAssertEqual(reprise.envoyees, 1)
        etat = await banc.file.courant
        XCTAssertTrue(etat.estAJour)
        let envois = serveur.requetes(vers: "/api/v1/sync/push").map { ($0.corpsJson["mutations"] as? [[String: Any]])?.first?["client_mutation_id"] as? String }
        XCTAssertEqual(envois, [identifiant.texteApi, identifiant.texteApi], "Même identifiant : le serveur reconnaît le doublon.")
    }

    func testUneDemandeExpliciteNAttendPasLeDelai() async throws {
        let serveur = ServeurSimule { _, _ in throw URLError(.timedOut) }
        let banc = try await banc(serveur)
        try await banc.file.enregistrer([Appel.presence(1, .present)], sujet: "1re A")
        _ = await banc.moteur.synchroniser()
        serveur.repondre { requete, _ in Self.toutAccepter(requete) }
        let bilan = await banc.moteur.synchroniser(forcer: true)
        XCTAssertEqual(bilan.envoyees, 1)
    }

    func testDeuxDemandesSimultaneesNEnvoientQuUneFois() async throws {
        let serveur = ServeurSimule { requete, _ in
            try await Task.sleep(nanoseconds: 30_000_000)
            return Self.toutAccepter(requete)
        }
        let banc = try await banc(serveur)
        try await banc.file.enregistrer([Appel.presence(1, .present)], sujet: "1re A")
        async let un = banc.moteur.synchroniser()
        async let deux = banc.moteur.synchroniser()
        let bilans = await [un, deux]
        XCTAssertEqual(bilans.map(\.envoyees), [1, 1])
        XCTAssertEqual(serveur.requetes(vers: "/api/v1/sync/push").count, 1)
    }

    func testUneGrandeFilePartParLotsDeCent() async throws {
        let serveur = ServeurSimule { requete, _ in Self.toutAccepter(requete) }
        let banc = try await banc(serveur)
        try await banc.file.enregistrer((1...230).map { Appel.presence($0, .present) }, sujet: "Toutes les classes")
        let bilan = await banc.moteur.synchroniser()
        XCTAssertEqual(bilan.envoyees, 230)
        let tailles = serveur.requetes(vers: "/api/v1/sync/push").map { ($0.corpsJson["mutations"] as? [Any])?.count }
        XCTAssertEqual(tailles, [100, 100, 30])
    }

    func testUnLotRefuseEstReduitPourIsolerLaSaisieFautive() async throws {
        let fautive = Appel.inscription(3).texteApi
        let serveur = ServeurSimule { requete, _ in
            let corps = String(decoding: requete.httpBody ?? Data(), as: UTF8.self)
            return corps.contains(fautive) ? .erreur(422, "VALIDATION_ERROR") : Self.toutAccepter(requete)
        }
        let banc = try await banc(serveur)
        try await banc.file.enregistrer((1...5).map { Appel.presence($0, .present) }, sujet: "1re A")
        let bilan = await banc.moteur.synchroniser()
        XCTAssertNil(bilan.erreur)
        let etat = await banc.file.courant
        XCTAssertEqual(etat.saisies.filter { $0.etat == .synchronisee }.count, 4)
        XCTAssertEqual(etat.aTraiter.map(\.eleve), ["Élève 3"])
        XCTAssertEqual(etat.aTraiter.first?.codeErreur, .validation)
    }

    func testUneReponseSansResultatNeBouclePas() async throws {
        let serveur = ServeurSimule { _, _ in .json(#"{"results":[]}"#) }
        let banc = try await banc(serveur)
        try await banc.file.enregistrer([Appel.presence(1, .present)], sujet: "1re A")
        let bilan = await banc.moteur.synchroniser()
        XCTAssertNotNil(bilan.erreur)
        XCTAssertEqual(serveur.requetes.count, 1)
        let enAttente = await banc.file.courant.enAttente.count
        XCTAssertEqual(enAttente, 1)
    }

    func testUneSessionRevoqueeConserveLesSaisies() async throws {
        let serveur = ServeurSimule { _, _ in .erreur(401, "SESSION_INVALID") }
        let banc = try await banc(serveur)
        try await banc.file.enregistrer([Appel.presence(1, .present)], sujet: "1re A")
        let bilan = await banc.moteur.synchroniser()
        XCTAssertEqual(bilan.erreur, .sessionExpiree)
        let enAttente = await banc.file.courant.enAttente.count
        XCTAssertEqual(enAttente, 1)
    }

    // MARK: Clôture de l'appel

    func testUnAppelCompletEstCloturéApresSesSaisies() async throws {
        let seance = "01900000-0000-7000-8000-00000000005e"
        let serveur = ServeurSimule { requete, _ in
            switch requete.url?.path {
            case "/api/v1/sync/push": return Self.toutAccepter(requete)
            case "/api/v1/attendance/sessions": return .json(#"{"id":"\#(seance)","status":"open"}"#, statut: 200)
            default: return .json(#"{"id":"\#(seance)","status":"submitted"}"#)
            }
        }
        let banc = try await banc(serveur)
        try await banc.file.enregistrer([Appel.presence(1, .present)], sujet: "1re A", transmettre: Appel.seance)
        let bilan = await banc.moteur.synchroniser()
        XCTAssertNil(bilan.erreur)
        XCTAssertEqual(serveur.requetes.map { $0.url?.path ?? "" }, [
            "/api/v1/sync/push", "/api/v1/attendance/sessions", "/api/v1/attendance/sessions/\(seance)/submit",
        ])
        let etat = await banc.file.courant
        XCTAssertTrue(etat.estAJour)
    }

    func testUnAppelDejaTransmisNEstPasCloturéDeuxFois() async throws {
        let serveur = ServeurSimule { requete, _ in
            requete.url?.path == "/api/v1/sync/push"
                ? Self.toutAccepter(requete)
                : .json(#"{"id":"01900000-0000-7000-8000-00000000005e","status":"submitted"}"#)
        }
        let banc = try await banc(serveur)
        try await banc.file.enregistrer([Appel.presence(1, .present)], sujet: "1re A", transmettre: Appel.seance)
        _ = await banc.moteur.synchroniser()
        XCTAssertEqual(serveur.requetes.count, 2)
        let restantes = await banc.file.courant.transmissions
        XCTAssertTrue(restantes.isEmpty)
    }

    func testUneClotureRefuseeEstSignaleeEtPeutEtreReessayee() async throws {
        let serveur = ServeurSimule { requete, _ in
            switch requete.url?.path {
            case "/api/v1/sync/push": return Self.toutAccepter(requete)
            case "/api/v1/attendance/sessions": return .json(#"{"id":"01900000-0000-7000-8000-00000000005e","status":"open"}"#)
            default: return .erreur(422, "ATTENDANCE_INCOMPLETE")
            }
        }
        let banc = try await banc(serveur)
        try await banc.file.enregistrer([Appel.presence(1, .present)], sujet: "1re A", transmettre: Appel.seance)
        _ = await banc.moteur.synchroniser()
        let refusee = try await { let etat = await banc.file.courant; return try XCTUnwrap(etat.transmissionsRefusees.first) }()
        XCTAssertEqual(refusee.codeErreur, "ATTENDANCE_INCOMPLETE")

        let avant = serveur.requetes.count
        _ = await banc.moteur.synchroniser()
        XCTAssertEqual(serveur.requetes.count, avant, "Un refus définitif n'est pas rejoué seul.")
        try await banc.file.reessayer(transmission: refusee.id)
        _ = await banc.moteur.synchroniser()
        XCTAssertGreaterThan(serveur.requetes.count, avant)
    }

    // MARK: Délais

    func testLeDelaiDeRepriseCroitEstPlafonneEtSuitLeConseilDuServeur() {
        let delais = (1...12).map { MoteurSynchronisation.attente(echecs: $0, conseil: nil, alea: 1) }
        XCTAssertEqual(Array(delais.prefix(4)), [5, 10, 20, 40])
        XCTAssertEqual(delais.last, 900)
        XCTAssertEqual(MoteurSynchronisation.attente(echecs: 1, conseil: nil, alea: 0), 2.5)
        XCTAssertEqual(MoteurSynchronisation.attente(echecs: 1, conseil: 60, alea: 1), 60)
        XCTAssertEqual(MoteurSynchronisation.attente(echecs: 5_000, conseil: nil, alea: 1), 900)
    }
}
