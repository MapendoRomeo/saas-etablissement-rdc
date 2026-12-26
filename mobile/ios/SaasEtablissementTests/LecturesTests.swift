@testable import SaasKit
import SwiftUI
import UIKit
import XCTest
@testable import SaasEtablissement

/// Ce qui reste, ou non, à l'écran et sur l'appareil.
@MainActor
final class LecturesTests: XCTestCase {
    private func ressource(_ valeur: String, apres attente: UInt64 = 0) -> Ressource<String> {
        Ressource(enCache: { nil }, charger: {
            // L'annulation est ignorée : la réponse arrive quand même, comme sur un vrai réseau.
            if attente > 0 { try? await Task.sleep(nanoseconds: attente) }
            return Lecture(valeur: valeur, misAJourLe: Date(), provientDuCache: false)
        })
    }

    func testLaReponseDUneRechercheAbandonneeEstIgnoree() async {
        let chargeur = Chargeur(ressource("Kab", apres: 300_000_000))
        let premiere = Task { await chargeur.charger() }
        while !chargeur.enCours { await Task.yield() }
        await chargeur.remplacer(par: ressource("Kabeya"))
        XCTAssertEqual(chargeur.valeur, "Kabeya")
        await premiere.value
        XCTAssertEqual(chargeur.valeur, "Kabeya", "La réponse en retard ne remplace pas la recherche affichée.")
        XCTAssertFalse(chargeur.enCours)
    }

    /// Une espace ajoutée après le nom annule la frappe d'avant sans demander d'autre recherche.
    func testUneFrappeSansEffetNInterromptPasLaRechercheEnRoute() async {
        let chargeur = Chargeur(ressource(""))
        let recherche = Ressource<String>(enCache: { nil }, charger: {
            try await Task.sleep(nanoseconds: 100_000_000)
            return Lecture(valeur: "Kabeya", misAJourLe: Date(), provientDuCache: false)
        })
        let frappe = Task { await chargeur.remplacer(par: recherche) }
        while !chargeur.enCours { await Task.yield() }
        frappe.cancel()
        await frappe.value
        XCTAssertEqual(chargeur.valeur, "Kabeya", "L'écran attendrait une réponse que plus rien ne demande.")
    }

    // MARK: Copie locale

    /// Montrer la copie locale remplace la vue d'attente : le système annule la tâche de celle-ci.
    private func interrompre(_ lecture: @escaping @MainActor () async -> Void, des visible: () -> Bool) async {
        let tache = Task { await lecture() }
        while !visible() { await Task.yield() }
        tache.cancel()
        await tache.value
    }

    func testLaCopieLocaleNInterromptPasLaLectureDuServeur() async {
        let chargeur = Chargeur(Ressource<String>(
            enCache: { Lecture(valeur: "hier", misAJourLe: Date(), provientDuCache: true) },
            charger: {
                try await Task.sleep(nanoseconds: 1_000_000_000)
                return Lecture(valeur: "à jour", misAJourLe: Date(), provientDuCache: false)
            }
        ))
        await interrompre({ await chargeur.charger() }, des: { chargeur.lecture != nil })
        XCTAssertEqual(chargeur.valeur, "à jour")
        XCTAssertNil(chargeur.reserve, "En ligne, l'écran ne doit pas dire « Hors ligne ».")
    }

    func testLaCopieLocaleNInterromptNiLesEnfantsNiLesNotifications() async throws {
        let dossier = FileManager.default.temporaryDirectory.appendingPathComponent("lectures-" + UUID().uuidString)
        defer { try? FileManager.default.removeItem(at: dossier) }
        let configuration = try ConfigurationApi(adresse: "https://api.test", autoriserHttpLocal: false)
        func acces(attente: UInt64) -> (client: ClientAuthentifie, lecteur: LecteurApi) {
            let client = ClientAuthentifie(
                client: ClientApi(configuration: configuration, transport: ServeurLent(attente: attente), agent: "Tests"), jetons: Jeton()
            )
            return (client, LecteurApi(client: client, cache: CacheLecture(stockage: StockageDossier(dossier: dossier))))
        }
        // La copie d'hier, puis une réponse assez lente pour que l'annulation arrive toujours avant elle.
        let hier = acces(attente: 0), lent = acces(attente: 1_000_000_000)

        _ = try await ServiceFamille(lecteur: hier.lecteur).enfants().charger()
        let famille = ModeleFamille(service: ServiceFamille(lecteur: lent.lecteur), preferences: Preferences())
        await interrompre({ await famille.charger() }, des: { famille.enfants != nil })
        XCTAssertFalse(famille.provientDuCache, "La liste des enfants resterait celle d'hier.")

        _ = try await ServiceNotifications(client: hier.client, lecteur: hier.lecteur).page(1, nonLuesSeulement: false).charger()
        let modele = ModeleNotifications(service: ServiceNotifications(client: lent.client, lecteur: lent.lecteur))
        await interrompre({ await modele.charger() }, des: { modele.liste != nil })
        XCTAssertTrue(modele.aUneSuite, "Seule la réponse du serveur dit qu'il y a une suite.")
    }

    /// Un salaire ou un justificatif n'a pas de copie datée : seul ce message dit l'échec.
    func testUnRafraichissementEchoueSeDit() async {
        let enLigne = Chargeur(Ressource<String>(enCache: { nil }, charger: { throw URLError(.timedOut) }))
        enLigne.adopter("Fiche de décembre")
        await enLigne.charger()
        XCTAssertEqual(enLigne.valeur, "Fiche de décembre")
        XCTAssertEqual(enLigne.reserve, MessagesErreur.texte(ErreurApi.delaiDepasse))

        let copie = Lecture(valeur: "hier", misAJourLe: Date(), provientDuCache: true)
        let horsLigne = Chargeur(Ressource<String>(enCache: { copie }, charger: { copie }))
        await horsLigne.charger()
        XCTAssertEqual(horsLigne.reserve?.hasPrefix("Hors ligne. Données du "), true)
    }

    // MARK: Documents

    private struct Jeton: FournisseurJeton {
        let acces = JetonAcces(valeur: "acces", proprietaire: Proprietaire(userId: UUID(), tenantId: UUID()))
        func jetonAcces() async throws -> JetonAcces { acces }
        func renouveler(apresRefusDe jetonRefuse: JetonAcces) async throws -> JetonAcces { acces }
    }

    /// Une page vide, dont le serveur annonce la suite. Une tâche annulée coupe l'échange.
    private struct ServeurLent: TransportHttp {
        let attente: UInt64

        func envoyer(_ requete: URLRequest) async throws -> (Data, HTTPURLResponse) {
            try await Task.sleep(nanoseconds: attente)
            let reponse = HTTPURLResponse(url: try XCTUnwrap(requete.url), statusCode: 200, httpVersion: nil, headerFields: nil)
            return (Data(#"{"items":[],"page":1,"page_size":25,"total":30}"#.utf8), try XCTUnwrap(reponse))
        }
    }

    /// Demande de lien, puis PDF.
    private struct Serveur: TransportHttp {
        func envoyer(_ requete: URLRequest) async throws -> (Data, HTTPURLResponse) {
            let demandeDeLien = requete.httpMethod == "POST"
            let reponse = HTTPURLResponse(
                url: try XCTUnwrap(requete.url), statusCode: demandeDeLien ? 201 : 200, httpVersion: nil,
                headerFields: ["Content-Type": demandeDeLien ? "application/json" : "application/pdf"]
            )
            return (Data((demandeDeLien ? #"{"url":"/api/v1/downloads/jeton"}"# : "%PDF").utf8), try XCTUnwrap(reponse))
        }
    }

    private func lecteur() throws -> LecteurDocument {
        let configuration = try ConfigurationApi(adresse: "https://api.test", autoriserHttpLocal: false)
        let client = ClientApi(configuration: configuration, transport: Serveur(), agent: "Tests")
        return LecteurDocument(service: ServiceDocuments(
            client: ClientAuthentifie(client: client, jetons: Jeton()), configuration: configuration, transport: Serveur()
        ))
    }

    func testUnDocumentRefermeQuitteLAppareil() async throws {
        let lecteur = try lecteur()
        await lecteur.ouvrir(.fichePaie(UUID()), nom: "Fiche de paie Décembre 2026")
        XCTAssertNil(lecteur.erreur)
        let url = try XCTUnwrap(lecteur.url)
        XCTAssertEqual(url.lastPathComponent, "Fiche de paie Décembre 2026.pdf")
        XCTAssertTrue(FileManager.default.fileExists(atPath: url.path))
        lecteur.url = nil
        XCTAssertFalse(FileManager.default.fileExists(atPath: url.path))
    }

    /// Sur un réseau lent, la personne revient en arrière avant que le document s'ouvre : personne ne le refermera.
    func testUnDocumentArriveApresLeDepartNeRestePasSurLAppareil() async throws {
        var lecteur: LecteurDocument? = try lecteur()
        await lecteur?.ouvrir(.document(UUID()), nom: "Certificat médical")
        let url = try XCTUnwrap(lecteur?.url)
        XCTAssertTrue(FileManager.default.fileExists(atPath: url.path))
        lecteur = nil
        XCTAssertFalse(FileManager.default.fileExists(atPath: url.path))
    }

    /// La même fenêtre couvre tous les écrans, visionneuse comprise : notes, soldes, salaire.
    func testLeContenuEstMasqueDansLeSelecteurDApplications() async throws {
        let scenes = UIApplication.shared.connectedScenes.compactMap { $0 as? UIWindowScene }
        guard let scene = scenes.first else { throw XCTSkip("L’application hôte n’a pas ouvert de fenêtre.") }
        func masques() -> [UIWindow] { scene.windows.filter { !$0.isHidden && $0.windowLevel.rawValue > UIWindow.Level.alert.rawValue } }
        let protection = FenetreDeProtection()
        protection.montrer(EcranDeConfidentialite())
        XCTAssertEqual(masques().count, 1)
        protection.masquer()
        XCTAssertTrue(masques().isEmpty)
    }
}
