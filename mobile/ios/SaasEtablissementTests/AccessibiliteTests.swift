@testable import SaasKit
import SwiftUI
import UIKit
import XCTest
@testable import SaasEtablissement

/// Zones à toucher et texte agrandi, mesurés sur les vraies vues. Les noms lus par VoiceOver le sont écran
/// par écran, dans l'application lancée (`AccessibiliteParEcranTests`).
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

    private func absence() throws -> HistoriquePresences.Evenement {
        try lire(HistoriquePresences.Evenement.self, """
        {"date":"2026-10-05","session_type":"course","half_day":null,"slot_label":"2e heure","start_time":"08:20","subject_name":"Mathématiques",
         "status":"absent","minutes_late":null,"note":"Parti sans prévenir","counted":false}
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

    private func document(_ etat: String) throws -> DocumentDepose {
        try lire(DocumentDepose.self, """
        {"id":"\(Self.id)","title":"Pièce d'identité - Mukendi Kabeya Jean-Baptiste","category_label":"Pièce d'identité","original_filename":"a.jpg",
         "size_bytes":812000,"access_level":"restricted","sensitive":true,"scan":{"state":"\(etat)","message":"Fichier refusé : il est endommagé ou incomplet."},
         "owner":{"type":"student","id":"\(Self.id)","label":"Mukendi Kabeya Jean-Baptiste"},"created_at":"2026-12-26T08:00:00Z",
         "can_download":\(etat == "clean"),"can_rescan":false}
        """)
    }

    private func ligneDAppel() throws -> AppelEnCours.Ligne {
        let feuille = try lire(FeuilleAppel.self, """
        {"id":"\(Self.id)","class":{"id":"\(Self.id)","display_name":"1re A"},"date":"2026-10-05","session_type":"daily","status":"open","editable":true,
         "records":[{"enrollment_id":"\(Self.id)","student":{"id":"\(Self.id)","matricule":"ELV-1","display_name":"Mukendi Kabeya Jean-Baptiste"},
          "status":"late","minutes_late":10,"note":"Transport","version":1}]}
        """)
        let seance = SeanceAppel.journaliere(classe: UUID(), date: JourCalendaire(date: Date()))
        return try XCTUnwrap(AppelEnCours(seance: seance, feuille: feuille.records, file: EtatFile()).lignes.first)
    }

    private func sujetTrouve() throws -> SujetsTrouves.Ligne {
        SujetsTrouves.Ligne(sujet: SujetDeDocument(try eleve().reference), detail: "1re Électronique A · ELV-2026-00001")
    }

    private struct SansServeur: TransportHttp, FournisseurJeton {
        func envoyer(_ requete: URLRequest) async throws -> (Data, HTTPURLResponse) { throw URLError(.notConnectedToInternet) }
        func jetonAcces() async throws -> JetonAcces { throw URLError(.notConnectedToInternet) }
        func renouveler(apresRefusDe jetonRefuse: JetonAcces) async throws -> JetonAcces { throw URLError(.notConnectedToInternet) }
    }

    /// Aucune photo : les initiales, comme pour la plupart des élèves.
    private func photos() throws -> PhotosDesEleves {
        let configuration = try ConfigurationApi(adresse: "https://api.test", autoriserHttpLocal: false)
        let client = ClientAuthentifie(client: ClientApi(configuration: configuration, transport: SansServeur(), agent: "Tests"), jetons: SansServeur())
        let cache = CacheLecture(stockage: StockageDossier(dossier: FileManager.default.temporaryDirectory.appendingPathComponent("sans-photo")))
        return PhotosDesEleves(service: ServicePhotos(client: client, lecteur: LecteurApi(client: client, cache: cache), cache: cache))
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
        ajouter("proposition de notifications", ExplicationPush())
        let photos = try photos()
        ajouter("élève trouvé", LigneEleveTrouve(eleve: try eleve(), photos: photos))
        ajouter("identité d’un élève", IdentiteEleve(eleve: try eleve().reference, classe: nil, photos: photos))
        ajouter("élève à l’appel", LigneEleve(ligne: try ligneDAppel(), photos: photos, modifiable: true) { _ in } ouvrir: {})
        ajouter("document disponible", LigneDocument(document: try document("clean")))
        ajouter("document refusé", LigneDocument(document: try document("rejected")))
        ajouter("fichier choisi", FichierChoisi(fichier: try FichierADeposer(Data("%PDF-%%EOF".utf8), nom: "Acte", maximum: 100), apercu: nil))
        ajouter("envoi en cours", AvancementDeLEnvoi(part: 0.4))
        ajouter("dossier à choisir", LigneSujet(ligne: try sujetTrouve()))
        ajouter("fiche de paie", LigneFicheDePaie(fiche: try fiche()))
        ajouter("remise", LigneRemise(remise: try remise()))
        ajouter("facture", LigneFacture(facture: try facture()))
        ajouter("échéancier", EcheancierAccorde(facture: try facture()))
        ajouter("absence", LigneAssiduite(evenement: try absence()))
        return vues
    }

    // MARK: Zones à toucher

    /// Ce qui se touche hors d'une liste ; dans une liste, le système donne 44 points à la ligne.
    func testCeQuiSeToucheFaitAuMoins44Points() throws {
        let touchables: Set = [
            "bouton principal", "accès en tête de liste", "établissement", "statut d’appel", "bandeau avec action", "justificatif",
            "dossier à choisir", "élève à l’appel",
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

    /// Les réglages que l'on rencontre vraiment : 100, 130 et 200 % environ, en clair puis en sombre.
    func testLesDocumentsTiennentA100130Et200PourCent() throws {
        let noms: Set = [
            "document disponible", "document refusé", "fichier choisi", "envoi en cours", "dossier à choisir", "identité d’un élève",
            "élève à l’appel",
        ]
        let mesurees = try vues().filter { noms.contains($0.nom) }
        XCTAssertEqual(mesurees.count, noms.count)
        for (nom, vue) in mesurees {
            var precedente: CGFloat = 0
            for texte in [DynamicTypeSize.large, .xxxLarge, .accessibility2] {
                let clair = taille(vue.environment(\.colorScheme, .light), texte: texte)
                XCTAssertEqual(taille(vue.environment(\.colorScheme, .dark), texte: texte), clair, "\(nom), \(texte)")
                XCTAssertLessThanOrEqual(clair.width, largeur + 1, "\(nom), \(texte)")
                XCTAssertGreaterThanOrEqual(clair.height, precedente, "\(nom), \(texte)")
                precedente = clair.height
            }
        }
    }

    /// Une partie fixe ne défile pas : au plus grand texte, elle cacherait la liste qu'elle surmonte.
    func testUnBandeauLaisseLaPlaceALaListeAuPlusGrandTexte() {
        let phrase = "Vous êtes hors ligne. Vos saisies sont conservées et seront synchronisées."
        let bandeau = Bandeau(ton: .alerte, symbole: "wifi.slash", phrase: phrase)
        XCTAssertLessThan(taille(bandeau, texte: .accessibility5).height, 200)
    }

    /// Aux grandes tailles, le montant passe sous l'intitulé au lieu d'être écrasé à côté.
    func testUnMontantPasseSousSonIntituleAuxGrandesTailles() {
        let ligne = IntituleEtValeur { Text("Échéance 1") } valeur: { Text("125\u{00A0}000\u{00A0}CDF") }
        let uneLigne = taille(Text("Échéance 1"), texte: .accessibility1).height
        XCTAssertLessThan(taille(ligne).height, 1.5 * taille(Text("Échéance 1")).height)
        XCTAssertGreaterThanOrEqual(taille(ligne, texte: .accessibility1).height, 2 * uneLigne)
    }

    /// Coupé en deux, un montant se lit mal, ou se lit faux.
    func testUnMontantResteSurUneLigneQuandLaPlaceManque() {
        let montant = Text("125\u{00A0}000\u{00A0}CDF")
        let ligne = IntituleEtValeur { Color.clear.frame(height: 1) } valeur: { montant }
        let place = CGSize(width: 1.5 * taille(montant).width, height: .greatestFiniteMagnitude)
        XCTAssertLessThan(UIHostingController(rootView: ligne).sizeThatFits(in: place).height, 1.5 * taille(montant).height)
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
        self.fenetre?.isHidden = true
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
}
