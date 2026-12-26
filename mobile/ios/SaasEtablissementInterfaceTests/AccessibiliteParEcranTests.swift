import XCTest

/// L'application lancée devant une école d'essai (`EcoleDEssai`), parcourue comme par une personne et soumise,
/// écran par écran, à l'audit d'accessibilité du système (US-25-04).
///
/// Font échouer le test : un élément lu sans nom, un rôle mal annoncé. Les autres règles sont écrites dans le
/// journal et jointes au résultat, sans l'arrêter, chacune pour une raison :
/// - zone à toucher : les sélecteurs et le calendrier du système font moins de 44 points ; les commandes de
///   l'application sont mesurées dans `AccessibiliteTests` ;
/// - contraste : le gris secondaire et les barres du système en sortent ; la palette de l'application est
///   mesurée dans `DesignTokensTests` ;
/// - texte agrandi, texte coupé : les barres du système ne grandissent pas ; les lignes de l'application sont
///   mesurées au plus grand réglage dans `AccessibiliteTests` ;
/// - texte dans une image : les initiales d'un élève et les pictogrammes en ont la forme, leur nom est lu à côté.
@MainActor
final class AccessibiliteParEcranTests: XCTestCase {
    private lazy var application = XCUIApplication()
    private var ecrans: [String] = []

    override func setUp() async throws { continueAfterFailure = true }

    override func tearDown() async throws { application.terminate() }

    private func lancer(_ compte: String? = nil) {
        application.launchArguments = ["-ecole-d-essai"] + (compte.map { [$0] } ?? [])
        application.launch()
    }

    /// Le premier élément dont le nom lu commence par ce texte, quel que soit son genre.
    private func element(_ debut: String) -> XCUIElement {
        application.descendants(matching: .any).matching(NSPredicate(format: "label BEGINSWITH %@", debut)).firstMatch
    }

    private func attendre(_ element: XCUIElement, _ quoi: String, ligne: UInt = #line) {
        XCTAssertTrue(element.waitForExistence(timeout: 20), "Introuvable : \(quoi)", line: ligne)
    }

    private func toucher(_ debut: String, ligne: UInt = #line) {
        let cible = element(debut)
        attendre(cible, debut, ligne: ligne)
        cible.tap()
    }

    private func onglet(_ nom: String, ligne: UInt = #line) {
        let cible = application.tabBars.buttons[nom]
        attendre(cible, "onglet \(nom)", ligne: ligne)
        cible.tap()
    }

    private func revenir(ligne: UInt = #line) {
        let retour = application.navigationBars.buttons.element(boundBy: 0)
        attendre(retour, "retour", ligne: ligne)
        retour.tap()
    }

    private static func est(_ element: XCUIElement?, dans zone: CGRect?) -> Bool {
        guard let zone, let cadre = element?.frame else { return false }
        return zone.contains(CGPoint(x: cadre.midX, y: cadre.midY))
    }

    /// Attend l'écran par ce qu'il montre, puis l'audite.
    private func auditer(_ ecran: String, quand visible: String, ligne: UInt = #line) throws {
        attendre(element(visible), "\(ecran) : \(visible)", ligne: ligne)
        // Le clavier est au système : ses touches ne se jugent pas ici.
        let clavier = application.keyboards.firstMatch
        let touches: CGRect? = clavier.exists ? clavier.frame : nil
        var (bloquants, autres): ([String], [String]) = ([], [])
        try application.performAccessibilityAudit(for: .all) { constat in
            let texte = "\(ecran) · \(constat.compactDescription) · \(constat.element?.description ?? "élément non précisé")"
            let arrete = constat.auditType == .sufficientElementDescription || constat.auditType == .trait
            if arrete, !Self.est(constat.element, dans: touches) {
                bloquants.append(texte)
            } else {
                autres.append(texte)
            }
            // Tout est relevé d'un coup, puis jugé : le premier constat ne cache pas les suivants.
            return true
        }
        ecrans.append(ecran)
        XCTAssertEqual(bloquants, [], "Un élément se lit sans nom ou avec un mauvais rôle.", line: ligne)
        if !autres.isEmpty {
            print("Accessibilité, à regarder sans bloquer :\n" + autres.joined(separator: "\n"))
            let piece = XCTAttachment(string: autres.joined(separator: "\n"))
            piece.name = "Constats · \(ecran)"
            piece.lifetime = .keepAlways
            add(piece)
        }
    }

    func testLaConnexion() throws {
        lancer()
        try auditer("Connexion", quand: "Se connecter")
        // L'audit ne juge pas un nom, seulement son absence.
        XCTAssertTrue(application.buttons["Afficher le mot de passe"].exists, "Le bouton du champ dit ce qu'il fait.")
        application.buttons["Se connecter"].firstMatch.tap()
        try auditer("Connexion, champs oubliés", quand: "Indiquez")

        let adresse = application.textFields.firstMatch
        adresse.tap()
        adresse.typeText("enseignant@exemple.test")
        let motDePasse = application.secureTextFields.firstMatch
        motDePasse.tap()
        // La touche d'envoi du clavier valide le formulaire, comme le bouton.
        motDePasse.typeText("Essai-mot-2026\n")
        attendre(application.navigationBars["Ma journée"], "Ma journée")
        XCTAssertEqual(ecrans.count, 2)
    }

    func testLeTravailDUnEnseignant() throws {
        lancer("enseignant")
        try auditer("Ma journée", quand: "Kalala Grâce")

        onglet("Présences")
        try auditer("Présences", quand: "1re Électronique A")
        toucher("1re Électronique A")
        try auditer("Appel d'une classe", quand: "Absent, Kabila Aline")
        // Une lettre seule ne dit ni le statut, ni l'élève.
        application.buttons["Absent, Kabila Aline"].firstMatch.tap()
        XCTAssertTrue(application.buttons["Absent, Kabila Aline"].firstMatch.isSelected, "Le statut choisi s'annonce.")
        revenir()

        onglet("Notes")
        try auditer("Cours", quand: "Mathématiques")
        toucher("Mathématiques")
        try auditer("Évaluations", quand: "Interrogation 1")
        toucher("Interrogation 1")
        try auditer("Saisie des notes", quand: "Note de Kabila Aline")

        onglet("Plus")
        try auditer("Profil", quand: "Changer mon mot de passe")
        toucher("Changer mon mot de passe")
        try auditer("Mot de passe", quand: "Mot de passe actuel")
        revenir()

        toucher("Documents")
        try auditer("Documents", quand: "Acte de naissance")
        toucher("Ajouter un document")
        try auditer("Dépôt d'un document", quand: "Choisir un fichier")
        XCTAssertEqual(ecrans.count, 10)
    }

    func testLeDossierDUnEnfant() throws {
        lancer("parent")
        try auditer("Accueil d'un parent", quand: "Dernier bulletin")

        onglet("Enfants")
        try auditer("Enfants", quand: "Kabila Aline")
        toucher("Kabila Aline")
        try auditer("Dossier d'un enfant", quand: "Bulletins")
        toucher("Notes")
        try auditer("Notes d'un enfant", quand: "Interrogation 1")
        revenir()
        toucher("Absences et retards")
        try auditer("Absences d'un enfant", quand: "Taux de présence")

        onglet("Paiements")
        try auditer("Paiements", quand: "FAC-2026-00001")
        onglet("Notifications")
        try auditer("Notifications", quand: "Réunion des parents")
        onglet("Profil")
        try auditer("Profil d'un parent", quand: "Changer mon mot de passe")
        XCTAssertEqual(ecrans.count, 8)
    }
}
