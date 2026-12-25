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

    // MARK: Documents

    private struct Jeton: FournisseurJeton {
        let acces = JetonAcces(valeur: "acces", proprietaire: Proprietaire(userId: UUID(), tenantId: UUID()))
        func jetonAcces() async throws -> JetonAcces { acces }
        func renouveler(apresRefusDe jetonRefuse: JetonAcces) async throws -> JetonAcces { acces }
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

    func testUnDocumentRefermeQuitteLAppareil() async throws {
        let configuration = try ConfigurationApi(adresse: "https://api.test", autoriserHttpLocal: false)
        let client = ClientApi(configuration: configuration, transport: Serveur(), agent: "Tests")
        let lecteur = LecteurDocument(service: ServiceDocuments(
            client: ClientAuthentifie(client: client, jetons: Jeton()), configuration: configuration, transport: Serveur()
        ))
        await lecteur.ouvrir(.fichePaie(UUID()), nom: "Fiche de paie Décembre 2026")
        XCTAssertNil(lecteur.erreur)
        let url = try XCTUnwrap(lecteur.url)
        XCTAssertEqual(url.lastPathComponent, "Fiche de paie Décembre 2026.pdf")
        XCTAssertTrue(FileManager.default.fileExists(atPath: url.path))
        lecteur.url = nil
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
