import XCTest
@testable import SaasEtablissement

@MainActor
final class ApplicationTests: XCTestCase {
    /// L'identifiant de la tâche de fond doit être déclaré, sinon le système la refuse.
    func testLaTacheDeFondEstDeclaree() throws {
        let declares = try XCTUnwrap(Bundle.main.object(forInfoDictionaryKey: "BGTaskSchedulerPermittedIdentifiers") as? [String])
        XCTAssertTrue(declares.contains(TacheDeFond.identifiant))
        let modes = try XCTUnwrap(Bundle.main.object(forInfoDictionaryKey: "UIBackgroundModes") as? [String])
        XCTAssertTrue(modes.contains("fetch"))
    }

    func testLaRaisonDeFaceIDEstRenseignee() {
        XCTAssertNotNil(Bundle.main.object(forInfoDictionaryKey: "NSFaceIDUsageDescription"))
    }

    /// Sans cette phrase, iOS ferme l'application au premier geste. Le lieu, lui, n'est jamais demandé.
    func testSeulLAppareilPhotoEstDemande() {
        XCTAssertNotNil(Bundle.main.object(forInfoDictionaryKey: "NSCameraUsageDescription"))
        for cle in ["NSLocationWhenInUseUsageDescription", "NSPhotoLibraryUsageDescription", "NSPhotoLibraryAddUsageDescription"] {
            XCTAssertNil(Bundle.main.object(forInfoDictionaryKey: cle), cle)
        }
    }

    func testChaqueOngletAUnSymboleExistant() {
        for symbole in ["house", "person.3", "checklist", "square.and.pencil", "person.2", "creditcard", "bell",
                        "person.crop.circle", "ellipsis.circle", "graduationcap.fill", "wifi.slash", "lock", "eye",
                        "clock", "calendar", "calendar.badge.exclamationmark", "doc.text", "doc.text.magnifyingglass",
                        "folder", "arrow.triangle.2.circlepath", "exclamationmark.triangle", "xmark.octagon", "iphone",
                        "hourglass", "book", "gearshape", "line.3.horizontal.decrease.circle", "faceid", "touchid",
                        "banknote", "bell.badge", "magnifyingglass", "checkmark.circle", "chevron.right", "key", "pencil",
                        "camera", "photo", "doc", "plus", "lock.fill"] {
            XCTAssertNotNil(UIImage(systemName: symbole), symbole)
        }
    }

    func testLAvisDeSessionFermeeAnnonceLesSaisiesConservees() {
        XCTAssertFalse(EtatApplication.avisDeSessionFermee(saisies: 0).contains("saisie"))
        XCTAssertTrue(EtatApplication.avisDeSessionFermee(saisies: 1).contains("Votre saisie en attente est conservée"))
        XCTAssertTrue(EtatApplication.avisDeSessionFermee(saisies: 3).contains("Vos 3 saisies en attente sont conservées"))
    }

    func testLaDeconnexionOublieLeCompteMaisPasLePremierLancement() throws {
        let nom = "tests.preferences"
        let defauts = try XCTUnwrap(UserDefaults(suiteName: nom))
        defer { defauts.removePersistentDomain(forName: nom) }
        let preferences = Preferences(defauts)
        preferences.dejaLancee = true
        preferences.verrouillageLocal = true
        preferences.dernierEmail = "enseignant@exemple.test"
        preferences.enfantChoisi = UUID()
        preferences.oublierLeCompte()
        XCTAssertTrue(preferences.dejaLancee)
        XCTAssertFalse(preferences.verrouillageLocal)
        XCTAssertNil(preferences.dernierEmail)
        XCTAssertNil(preferences.enfantChoisi)
    }
}
