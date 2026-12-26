import XCTest
#if canImport(FoundationNetworking)
import FoundationNetworking
#endif
@testable import SaasKit

/// Lignes de `GET /sync/pull`, telles que module-sync les produit.
private enum Ligne {
    static let cours = UUID(uuidString: "01900000-0000-7000-8000-0000000000c0")!

    static let classe = """
    {"id":"\(Appel.classe.texteApi)","display_name":"1re A","status":"active","updated_at":"2026-09-01T00:00:00Z",
     "courses":[{"class_subject_id":"\(cours.texteApi)","subject":{"id":"\(cours.texteApi)","name":"Mathématiques"}}]}
    """

    static let seance = """
    {"id":"\(cours.texteApi)","class_id":"\(Appel.classe.texteApi)","date":"2026-10-17","session_type":"daily","half_day":null,"slot_id":null,"status":"submitted","version":2}
    """

    static let evaluation = """
    {"id":"\(Appel.evaluation.texteApi)","title":"Examen 1","class_subject_id":"\(cours.texteApi)",
     "class":{"id":"\(Appel.classe.texteApi)","display_name":"1re A"},"subject":{"id":"\(cours.texteApi)","name":"Mathématiques"},
     "period":{"id":"\(cours.texteApi)","name":"Période 1","status":"open"},"category":{"id":"\(cours.texteApi)","name":"Examen","kind":"exam"},
     "evaluation_date":"2026-10-12","max_score":"20.00","weight":"1.00","status":"open","version":1,"entered_count":1,"student_count":2}
    """

    static let note = """
    {"mark_id":"\(Appel.evaluation.texteApi)","evaluation_id":"\(Appel.evaluation.texteApi)","enrollment_id":"\(Appel.inscription(1).texteApi)",
     "score":"14.50","is_absent":false,"comment":null,"status":"draft","version":2}
    """

    static func eleve(_ n: Int, _ nom: String, actif: Bool = true) -> String {
        """
        {"enrollment_id":"\(Appel.inscription(n).texteApi)","class_id":"\(Appel.classe.texteApi)","gender":"F","active":\(actif),
         "student":{"id":"\(Appel.inscription(n).texteApi)","matricule":"ELV-\(n)","display_name":"\(nom)"},"updated_at":"2026-09-01T00:00:00Z"}
        """
    }

    static func presence(_ n: Int, _ statut: String, jour: String = "2026-10-17") -> String {
        """
        {"session_id":"\(cours.texteApi)","class_id":"\(Appel.classe.texteApi)","date":"\(jour)","session_type":"daily","half_day":null,"slot_id":null,
         "enrollment_id":"\(Appel.inscription(n).texteApi)","status":"\(statut)","minutes_late":null,"note":null,"version":3}
        """
    }

    static func page(
        curseur: String?, suite: Bool = false, retire: Bool = false,
        classes: [String] = [], eleves: [String] = [], evaluations: [String] = [], seances: [String] = [],
        presences: [String] = [], notes: [String] = [], supprimees: [String] = []
    ) -> ServeurSimule.Reponse {
        func liste(_ lignes: [String]) -> String { "[" + lignes.joined(separator: ",") + "]" }
        return .json("""
        {"cursor":\(curseur.map { "\"\($0)\"" } ?? "null"),"has_more":\(suite),"revoked":\(retire),"server_time":"2026-10-17T08:00:00Z",
         "classes":\(liste(classes)),"students":\(liste(eleves)),"evaluations":\(liste(evaluations)),"sessions":\(liste(seances)),
         "attendance":\(liste(presences)),"marks":\(liste(notes)),"deleted":\(liste(supprimees))}
        """)
    }
}

final class CopieHorsLigneTests: XCTestCase {
    private let horloge = HorlogeSimulee()
    private let stockage = StockageMemoire()

    private struct Banc {
        let client: ClientAuthentifie
        let copie: CopieHorsLigne
    }

    private func banc(_ serveur: ServeurSimule) async throws -> Banc {
        let sessions = GestionnaireSession(client: Exemple.client(serveur), coffre: CoffreMemoire(), horloge: horloge.lecture)
        try await sessions.ouvrir(Exemple.session(accesExpireLe: horloge.maintenant.addingTimeInterval(7 * 86_400)))
        let client = ClientAuthentifie(client: Exemple.client(serveur), jetons: sessions)
        return Banc(client: client, copie: CopieHorsLigne(client: client, stockage: stockage, horloge: horloge.lecture))
    }

    func testUneClasseJamaisOuverteEstDisponibleHorsLigne() async throws {
        let serveur = ServeurSimule { requete, _ in
            requete.url?.query == nil
                ? Ligne.page(curseur: "c1", suite: true, classes: [Ligne.classe], eleves: [
                    Ligne.eleve(1, "Ébale Aline"), Ligne.eleve(2, "Ilunga Marie"), Ligne.eleve(3, "Dikizeyiko Jean"),
                ])
                : Ligne.page(
                    curseur: "c2", evaluations: [Ligne.evaluation], seances: [Ligne.seance],
                    presences: [Ligne.presence(1, "absent"), Ligne.presence(2, "present"), Ligne.presence(2, "absent", jour: "2026-01-10")],
                    notes: [Ligne.note]
                )
        }
        let banc = try await banc(serveur)
        let avant = await banc.copie.journee(Appel.seance.date)
        XCTAssertNil(avant, "Une copie incomplète ne doit pas passer pour la liste entière.")
        let retire = try await banc.copie.actualiser()
        XCTAssertFalse(retire)
        XCTAssertEqual(serveur.requetes.compactMap { $0.url?.query }, ["cursor=c1"])

        // Nouveau lancement, sans réseau.
        serveur.repondre { _, _ in throw URLError(.notConnectedToInternet) }
        let relance = try await self.banc(serveur)
        let journee = await relance.copie.journee(Appel.seance.date)
        XCTAssertEqual(journee?.valeur.classes.map(\.studentCount), [3])
        XCTAssertEqual(journee?.valeur.classes.first?.session?.absent, 1)
        XCTAssertEqual(journee?.valeur.classes.first?.session?.status, .transmise)

        let presences = ServicePresences(
            client: relance.client,
            lecteur: LecteurApi(client: relance.client, cache: CacheLecture(stockage: StockageMemoire())),
            cache: CacheLecture(stockage: StockageMemoire()), copie: relance.copie, horloge: horloge.lecture
        )
        let feuille = try await presences.ouvrir(Appel.seance)
        XCTAssertTrue(feuille.provientDuCache)
        XCTAssertEqual(feuille.lignes.map(\.student.displayName), ["Dikizeyiko Jean", "Ébale Aline", "Ilunga Marie"])
        XCTAssertEqual(feuille.lignes.map(\.status), [nil, .absent, .present])
        XCTAssertEqual(feuille.lignes[1].version, 3)

        let notes = ServiceNotes(
            lecteur: LecteurApi(client: relance.client, cache: CacheLecture(stockage: StockageMemoire())), copie: relance.copie
        )
        let mesCours = try await notes.cours().charger()
        XCTAssertEqual(mesCours.valeur.map(\.subject.name), ["Mathématiques"])
        let evaluations = try await notes.evaluations(cours: Ligne.cours).charger()
        XCTAssertEqual(evaluations.valeur.map(\.title), ["Examen 1"])
        let grille = try await notes.grille(evaluation: Appel.evaluation).charger()
        XCTAssertTrue(grille.valeur.editable)
        XCTAssertEqual(grille.valeur.marks.map { $0.score?.valeur }, [nil, Decimal(string: "14.5"), nil])
    }

    func testLaFeuilleOuverteEnLigneRestePrioritaireSiElleEstPlusRecente() async throws {
        let serveur = ServeurSimule { _, _ in Ligne.page(curseur: "c1", classes: [Ligne.classe], eleves: [Ligne.eleve(1, "Kabila Aline")]) }
        let banc = try await banc(serveur)
        try await banc.copie.actualiser()
        let presences = ServicePresences(
            client: banc.client, lecteur: LecteurApi(client: banc.client, cache: CacheLecture(stockage: StockageMemoire())),
            cache: CacheLecture(stockage: stockage), copie: banc.copie, horloge: horloge.lecture
        )
        horloge.avancer(60)
        serveur.repondre { _, _ in
            .json("""
            {"id":"\(Ligne.cours.texteApi)","class":{"id":"\(Appel.classe.texteApi)","display_name":"1re A"},"date":"2026-10-17","session_type":"daily","status":"open","editable":true,"version":1,
             "records":[{"enrollment_id":"\(Appel.inscription(1).texteApi)","student":{"id":"\(Appel.inscription(1).texteApi)","matricule":"ELV-1","display_name":"Kabila Aline"},"status":"absent","minutes_late":null,"note":null,"version":1}]}
            """, statut: 201)
        }
        let enLigne = try await presences.ouvrir(Appel.seance)
        XCTAssertFalse(enLigne.provientDuCache)
        XCTAssertEqual(enLigne.estModifiable, true)
        XCTAssertEqual(serveur.requetes.last?.corpsJson["class_id"] as? String, Appel.classe.texteApi)

        serveur.repondre { _, _ in throw URLError(.timedOut) }
        let copie = try await presences.ouvrir(Appel.seance)
        XCTAssertEqual(copie.lignes[0].status, .absent)
        XCTAssertTrue(copie.provientDuCache)
    }

    func testUnElevePartiEtUneEvaluationSupprimeeDisparaissent() async throws {
        let serveur = ServeurSimule { _, _ in
            Ligne.page(
                curseur: "c1", classes: [Ligne.classe],
                eleves: [Ligne.eleve(1, "Kabila Aline"), Ligne.eleve(2, "Ilunga Marie")], evaluations: [Ligne.evaluation]
            )
        }
        let banc = try await banc(serveur)
        try await banc.copie.actualiser()
        serveur.repondre { _, _ in
            Ligne.page(
                curseur: "c2", eleves: [Ligne.eleve(2, "Ilunga Marie", actif: false)],
                supprimees: [#"{"type":"evaluation","id":"\#(Appel.evaluation.texteApi)"}"#]
            )
        }
        try await banc.copie.actualiser()
        let feuille = await banc.copie.feuille(Appel.seance)
        XCTAssertEqual(feuille?.lignes.map(\.student.displayName), ["Kabila Aline"])
        let evaluations = await banc.copie.evaluations(cours: Ligne.cours)
        XCTAssertEqual(evaluations?.valeur, [])
    }

    func testUnAccesRetireEffaceLaCopieEtRepartDeZero() async throws {
        let serveur = ServeurSimule { _, _ in Ligne.page(curseur: "c1", classes: [Ligne.classe], eleves: [Ligne.eleve(1, "Kabila Aline")]) }
        let banc = try await banc(serveur)
        try await banc.copie.actualiser()
        serveur.repondre { requete, _ in
            requete.url?.query == nil ? Ligne.page(curseur: "c9") : Ligne.page(curseur: nil, suite: true, retire: true)
        }
        let retire = try await banc.copie.actualiser()
        XCTAssertTrue(retire)
        let feuille = await banc.copie.feuille(Appel.seance)
        XCTAssertNil(feuille)
        let journee = await banc.copie.journee(Appel.seance.date)
        XCTAssertEqual(journee?.valeur.classes, [])
    }

    func testUnRetraitTotalNeBouclePas() async throws {
        let serveur = ServeurSimule { _, _ in Ligne.page(curseur: nil, retire: true) }
        let banc = try await banc(serveur)
        let retire = try await banc.copie.actualiser()
        XCTAssertTrue(retire)
        XCTAssertEqual(serveur.requetes.count, 1)
        let journee = await banc.copie.journee(Appel.seance.date)
        XCTAssertNil(journee)
    }

    func testUneCoupureReprendALaPageSuivante() async throws {
        let serveur = ServeurSimule { requete, _ in
            if requete.url?.query == nil { return Ligne.page(curseur: "c1", suite: true, classes: [Ligne.classe]) }
            throw URLError(.networkConnectionLost)
        }
        let banc = try await banc(serveur)
        await assertEchec(try await banc.copie.actualiser(), .horsLigne)
        serveur.repondre { _, _ in Ligne.page(curseur: "c2") }
        try await banc.copie.actualiser()
        XCTAssertEqual(serveur.requetes.last?.url?.query, "cursor=c1")
        let journee = await banc.copie.journee(Appel.seance.date)
        XCTAssertEqual(journee?.valeur.classes.map(\.classe.displayName), ["1re A"])
    }

    func testLaPlusRecenteDesDeuxCopiesEstMontree() async {
        let maintenant = horloge.maintenant
        func lecture(_ texte: String, _ age: TimeInterval) -> Lecture<String> {
            Lecture(valeur: texte, misAJourLe: maintenant.addingTimeInterval(-age), provientDuCache: true)
        }
        let (ecranAncien, ecranRecent, tirage) = (lecture("écran", 3_600), lecture("écran", 10), lecture("tirage", 60))
        let ancienne = Ressource(enCache: { ecranAncien }, charger: { throw ErreurApi.horsLigne }).avecCopie { tirage }
        let recente = Ressource(enCache: { ecranRecent }, charger: { throw ErreurApi.horsLigne }).avecCopie { tirage }
        let a = try? await ancienne.charger().valeur
        let b = try? await recente.charger().valeur
        XCTAssertEqual(a, "tirage")
        XCTAssertEqual(b, "écran")
        let refusee = Ressource<String>(enCache: { nil }, charger: { throw ErreurApi.sessionExpiree }).avecCopie { tirage }
        await assertEchec(try await refusee.charger(), .sessionExpiree)
    }
}
