import SaasKit
import SwiftUI
import UIKit
import XCTest
@testable import SaasEtablissement

/// Zones à toucher, texte agrandi et noms lus par VoiceOver, mesurés sur les vraies vues. Il n'y a
/// pas d'application lancée : l'ordre de lecture se vérifie sur un appareil.
@MainActor
final class AccessibiliteTests: XCTestCase {
    /// Le plus étroit des iPhone servis par iOS 16.
    private let largeur: CGFloat = 320
    private static let id = "01900000-0000-7000-8000-0000000000aa"

    private func taille<Vue: View>(_ vue: Vue, texte: DynamicTypeSize = .large) -> CGSize {
        UIHostingController(rootView: vue.environment(\.dynamicTypeSize, texte))
            .sizeThatFits(in: CGSize(width: largeur, height: .greatestFiniteMagnitude))
    }

    private func lire<T: Decodable>(_ type: T.Type, _ json: String) throws -> T {
        try CodageJson.decoder(type, depuis: Data(json.utf8))
    }

    // MARK: Exemples, à la forme du serveur

    private func fiche() throws -> FicheDePaie {
        try lire(FicheDePaie.self, """
        {"id":"\(Self.id)","number":"PAI-2026-00001","period_label":"Décembre 2026","period_start":"2026-12-01","currency":"CDF",
         "net_minor":1250000,"payment_status":"paid","payment_date":"2026-12-28"}
        """)
    }

    private func justificatif() throws -> Justificatif {
        try lire(Justificatif.self, """
        {"id":"\(Self.id)","student":{"id":"\(Self.id)","matricule":"ELV-2026-00001","display_name":"Mukendi Kabeya Jean-Baptiste"},
         "class":{"id":"\(Self.id)","display_name":"1re Électronique A"},"start_date":"2026-10-12","end_date":"2026-10-14",
         "reason":"Rendez-vous médical","document_id":"\(Self.id)","submitted_by":null,"created_at":null,"unjustified_count":2}
        """)
    }

    private func remise() throws -> Remise {
        try lire(Remise.self, """
        {"id":"\(Self.id)","year":{"id":"\(Self.id)","name":"2026-2027"},"fee":null,"percentage":"25","amount_minor":null,"currency":null,
         "applied":[],"reason":"Deuxième enfant inscrit","status":"approved","decided_at":"2026-12-25T10:12:00Z","decision_note":"Accord."}
        """)
    }

    private func facture() throws -> FinancesEnfant.Facture {
        try lire(FinancesEnfant.Facture.self, """
        {"id":"\(Self.id)","number":"FAC-2026-00012","currency":"CDF","total_minor":12500000,"paid_minor":0,"balance_minor":12500000,
         "status":"issued","overdue":true,"payment_plan":{"amount_minor":12500000,"reason":"Accord de la direction","granted_at":"2026-12-25T10:12:00Z"},
         "installments":[{"sequence":1,"label":"Échéance 1","due_date":"2027-01-15","amount_minor":12500000,"paid_minor":0,"overdue":true}]}
        """)
    }

    private func reglage(impose: Bool) throws -> PreferencesNotifications.Reglage {
        try lire(PreferencesNotifications.Reglage.self, """
        {"notification_type":"invoice.issued","label":"Nouvelle facture","description":"Une facture a été émise pour votre enfant.",
         "category":"finance","locked_channels":\(impose ? #"["in_app"]"# : "[]"),"in_app":true,"email":false,"push":true}
        """)
    }

    private func eleve() throws -> EleveTrouve {
        try lire(EleveTrouve.self, """
        {"id":"\(Self.id)","matricule":"ELV-2026-00001","display_name":"Mukendi Kabeya Jean-Baptiste","class":null}
        """)
    }

    /// Lignes et commandes des écrans, telles que les listes les montrent.
    private func vues() throws -> [(nom: String, vue: AnyView)] {
        var vues: [(nom: String, vue: AnyView)] = []
        func ajouter<Vue: View>(_ nom: String, _ vue: Vue) { vues.append((nom, AnyView(vue))) }
        let etablissement = Etablissement(membershipId: UUID(), tenantId: UUID(), tenantName: "Institut technique de la Gombe")
        ajouter("bouton principal", BoutonPrincipal(titre: "Enregistrer l’appel") {})
        ajouter("accès en tête de liste", AccesEnTete(titre: "Justificatifs d’absence", symbole: "doc.text") { EmptyView() })
        ajouter("établissement", LigneEtablissement(etablissement: etablissement))
        ajouter("statut d’appel", SelecteurDeStatut(eleve: "Mukendi", choisi: .absent, complet: false) { _ in })
        ajouter("bandeau avec action", Bandeau(ton: .alerte, symbole: "clock", phrase: "Données d’hier.", action: ("Actualiser", {})))
        ajouter("justificatif", LigneJustificatif(justificatif: try justificatif()))
        for impose in [false, true] {
            ajouter(
                impose ? "réglage imposé" : "réglage",
                LigneReglage(type: try reglage(impose: impose), canal: .application, actif: true, enCours: false) { _ in }
            )
        }
        ajouter("élève trouvé", LigneEleveTrouve(eleve: try eleve()))
        ajouter("fiche de paie", LigneFicheDePaie(fiche: try fiche()))
        ajouter("remise", LigneRemise(remise: try remise()))
        ajouter("facture", LigneFacture(facture: try facture()))
        ajouter("échéancier", EcheancierAccorde(facture: try facture()))
        return vues
    }

    // MARK: Zones à toucher

    /// Ce qui se touche hors d'une liste ; dans une liste, le système donne 44 points à la ligne.
    func testCeQuiSeToucheFaitAuMoins44Points() throws {
        let touchables: Set = [
            "bouton principal", "accès en tête de liste", "établissement", "statut d’appel", "bandeau avec action", "justificatif",
        ]
        let mesurees = try vues().filter { touchables.contains($0.nom) }
        XCTAssertEqual(mesurees.count, touchables.count)
        for (nom, vue) in mesurees {
            let mesure = taille(vue)
            XCTAssertGreaterThanOrEqual(mesure.height, Mesure.cibleTactile, nom)
            XCTAssertGreaterThanOrEqual(mesure.width, Mesure.cibleTactile, nom)
        }
        // Quatre statuts côte à côte : chacun garde ses 44 points de large.
        let selecteur = SelecteurDeStatut(eleve: "Mukendi", choisi: nil, complet: false) { _ in }
        XCTAssertGreaterThanOrEqual(taille(selecteur).width, 4 * Mesure.cibleTactile)
    }

    func testChaqueLigneDUneListeFaitAuMoins44Points() throws {
        let lignes = try vues()
        let liste = List { ForEach(lignes.indices, id: \.self) { rang in Button {} label: { lignes[rang].vue } } }
        for cellule in try cellules(de: liste) {
            XCTAssertGreaterThanOrEqual(cellule.bounds.height, Mesure.cibleTactile - 0.5)
        }
    }

    // MARK: Texte agrandi

    func testAuPlusGrandTexteRienNeSortDeLEcranEtToutGrandit() throws {
        for (nom, vue) in try vues() {
            let normale = taille(vue), agrandie = taille(vue, texte: .accessibility5)
            XCTAssertLessThanOrEqual(agrandie.width, largeur + 1, nom)
            XCTAssertGreaterThan(agrandie.height, normale.height, nom)
        }
    }

    /// Aux grandes tailles, le montant passe sous l'intitulé au lieu d'être écrasé à côté.
    func testUnMontantPasseSousSonIntituleAuxGrandesTailles() {
        let ligne = IntituleEtValeur { Text("Échéance 1") } valeur: { Text("125\u{00A0}000\u{00A0}CDF") }
        let uneLigne = taille(Text("Échéance 1"), texte: .accessibility1).height
        XCTAssertLessThan(taille(ligne).height, 1.5 * taille(Text("Échéance 1")).height)
        XCTAssertGreaterThanOrEqual(taille(ligne, texte: .accessibility1).height, 2 * uneLigne)
    }

    // MARK: Noms

    /// Un bouton sans nom se lit « bouton » : rien ne dit ce qu'il fait.
    func testChaqueCommandeAUnNom() throws {
        try activerLArbreDAccessibilite()
        let lignes = try vues()
        let colonne = ScrollView { VStack { ForEach(lignes.indices, id: \.self) { rang in lignes[rang].vue } } }
        let lus = elements(afficher(colonne))
        guard !lus.isEmpty else { throw XCTSkip("Ce simulateur ne construit pas l’arbre d’accessibilité dans un test unitaire.") }
        for element in lus {
            let nom = element.accessibilityLabel ?? ""
            XCTAssertFalse(nom.trimmingCharacters(in: .whitespaces).isEmpty, "Élément lu sans nom : \(element)")
        }
        let noms = lus.compactMap { $0.accessibilityLabel }
        XCTAssertTrue(noms.contains("Absent, Mukendi"), "Une lettre seule ne dit ni le statut, ni l’élève : \(noms)")
    }

    // MARK: Outils

    private var fenetre: UIWindow?

    override func tearDown() async throws {
        fenetre?.isHidden = true
        fenetre = nil
    }

    private func afficher<Vue: View>(_ vue: Vue) -> UIView {
        let controleur = UIHostingController(rootView: vue)
        let scene = UIApplication.shared.connectedScenes.compactMap { $0 as? UIWindowScene }.first
        let fenetre = scene.map { UIWindow(windowScene: $0) } ?? UIWindow(frame: .zero)
        fenetre.frame = CGRect(x: 0, y: 0, width: largeur, height: 2_000)
        fenetre.rootViewController = controleur
        fenetre.makeKeyAndVisible()
        self.fenetre = fenetre
        fenetre.layoutIfNeeded()
        RunLoop.main.run(until: Date().addingTimeInterval(0.3))
        return controleur.view
    }

    private func cellules<Vue: View>(de liste: Vue) throws -> [UIView] {
        func collection(_ vue: UIView) -> UICollectionView? {
            if let trouvee = vue as? UICollectionView { return trouvee }
            for enfant in vue.subviews {
                if let trouvee = collection(enfant) { return trouvee }
            }
            return nil
        }
        guard let trouvee = collection(afficher(liste)) else { throw XCTSkip("Cette version d’iOS dessine ses listes autrement.") }
        trouvee.layoutIfNeeded()
        XCTAssertFalse(trouvee.visibleCells.isEmpty)
        return trouvee.visibleCells
    }

    private func elements(_ racine: NSObject) -> [NSObject] {
        if racine.isAccessibilityElement { return [racine] }
        let nombre = racine.accessibilityElementCount()
        let contenus = nombre == NSNotFound ? [] : (0..<nombre).compactMap { racine.accessibilityElement(at: $0) as? NSObject }
        let enfants = contenus.isEmpty ? ((racine as? UIView)?.subviews ?? []) : contenus
        return enfants.flatMap { elements($0) }
    }

    /// Le système ne construit cet arbre que si une aide en a besoin, VoiceOver ou un robot de test.
    private func activerLArbreDAccessibilite() throws {
        let racine = ProcessInfo.processInfo.environment["IPHONE_SIMULATOR_ROOT"] ?? ""
        guard let bibliotheque = dlopen(racine + "/usr/lib/libAccessibility.dylib", RTLD_NOW),
              let fonction = dlsym(bibliotheque, "_AXSSetAutomationEnabled")
        else { throw XCTSkip("L’arbre d’accessibilité ne peut pas être demandé sur ce simulateur.") }
        unsafeBitCast(fonction, to: (@convention(c) (Int32) -> Void).self)(1)
    }
}
