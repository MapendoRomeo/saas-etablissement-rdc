// Les images demandent UIKit ; ailleurs, seules les réponses de l'école inventée se vérifient.
#if os(iOS)
@testable import SaasKit
import SwiftUI
import UIKit
import XCTest
@testable import SaasEtablissement

/// Une image de chaque écran, pour voir l'application sans iPhone. L'application est la vraie, l'école est
/// inventée. `CAPTURES_DIR` dit où les écrire ; sans elle, rien n'est dessiné.
@MainActor
final class CapturesTests: XCTestCase {
    private enum Situation: Hashable {
        case sansSession, parent, parentSansEnfant, parentSansReseau, parentHorsLigne, parentServiceEnPanne
        case eleve, enseignant, enseignantHorsLigne, enseignantEnConflit, direction, comptable

        var compte: EcoleInventee.Compte? {
            switch self {
            case .sansSession: return nil
            case .parent, .parentSansEnfant, .parentSansReseau, .parentHorsLigne, .parentServiceEnPanne: return .parent
            case .eleve: return .eleve
            case .enseignant, .enseignantHorsLigne, .enseignantEnConflit: return .enseignant
            case .direction: return .direction
            case .comptable: return .comptable
            }
        }

        var estHorsLigne: Bool { self == .parentHorsLigne || self == .enseignantHorsLigne }
    }

    private struct Ecran {
        let nom: String
        let situation: Situation
        /// Routes sans lesquelles il n'a pas tout son contenu.
        var attend: Set<String> = []
        /// Hauteurs d'écran à montrer, quand il défile.
        var pages = 1
        /// Chargé : photographié aussi sur le plus petit écran.
        var dense = false
        let vue: @MainActor (BancDEcole) async throws -> AnyView
    }

    /// Un chargement, dessiné sous une ou plusieurs apparences.
    private struct Passe {
        let apparences: [(nom: String, style: UIUserInterfaceStyle)]
        var texte = UIContentSizeCategory.large
        var taille: CGSize?
        /// Un texte agrandi repousse le bas d'un écran qui défile : autant de fois plus de hauteurs à montrer.
        var allongement = 1
    }

    /// La plus utile d'abord : si le temps manque, il ne manque que la suite.
    private static let passes = [
        Passe(apparences: [("clair", .light), ("sombre", .dark)]),
        // Le plus étroit des iPhone servis par iOS 16, un iPhone SE en affichage agrandi, sous sa barre d'état.
        Passe(apparences: [("petit-ecran", .light)], taille: CGSize(width: 320, height: 548)),
        Passe(apparences: [("tres-grand-texte", .light)], texte: .accessibilityExtraLarge, allongement: 2),
    ]

    /// Avec la publication du dossier, la CI ne s'allonge pas de plus de trois minutes.
    private static let duree: TimeInterval = 140

    private var bancs: [Situation: BancDEcole] = [:]
    /// Faux tant qu'un écran ouvert par un lien ou par une feuille n'est pas apparu.
    private var estOuvert = true

    override func tearDown() async throws {
        UIView.setAnimationsEnabled(true)
        bancs.values.forEach { $0.fermer() }
        bancs = [:]
    }

    func testPhotographierLesEcrans() async throws {
        guard let chemin = ProcessInfo.processInfo.environment["CAPTURES_DIR"], !chemin.isEmpty else {
            throw XCTSkip("Aucune image demandée : CAPTURES_DIR n’est pas définie.")
        }
        guard #available(iOS 17.0, *) else { throw XCTSkip("Avant iOS 17, la taille du texte ne s’impose pas à une fenêtre.") }
        let dossier = URL(fileURLWithPath: chemin, isDirectory: true)
        try FileManager.default.createDirectory(at: dossier, withIntermediateDirectories: true)
        UIView.setAnimationsEnabled(false)

        let limite = Date().addingTimeInterval(Self.duree)
        var absentes: [String] = []
        for passe in Self.passes {
            for (rang, ecran) in ecrans.enumerated() where passe.taille == nil || ecran.dense {
                let nom = String(format: "%02d-", rang + 1) + ecran.nom
                guard Date() < limite else {
                    absentes += passe.apparences.map { "\(nom)-\($0.nom)" }
                    continue
                }
                do {
                    try await photographier(ecran, passe, dossier.appendingPathComponent(nom).path)
                } catch {
                    XCTFail("\(nom) : \(error)")
                }
            }
        }
        for (situation, banc) in bancs { XCTAssertEqual(banc.serveur.inconnues, [], "\(situation)") }
        guard !absentes.isEmpty else { return }
        try absentes.joined(separator: "\n").write(to: dossier.appendingPathComponent("non-prises.txt"), atomically: true, encoding: .utf8)
        throw XCTSkip("Machine trop lente : \(absentes.count) images manquent, nommées dans non-prises.txt.")
    }

    // MARK: Écrans

    private var ecrans: [Ecran] {
        connexion + famille + enseignant + direction + etats
    }

    private var connexion: [Ecran] {
        let email = "direction@exemple.test"
        let defi = DefiMfa(ticket: "t", expireLe: Date().addingTimeInterval(600), email: email)
        return [
            sansSession("connexion", dense: true) { $0.revenirALaConnexion() },
            Ecran(nom: "mot-de-passe-oublie", situation: .sansSession) { _ in
                self.estOuvert = false
                return AnyView(ConnexionView().sheet(isPresented: .constant(true)) {
                    MotDePasseOublieView(email: email).onAppear { self.estOuvert = true }
                })
            },
            sansSession("second-facteur") { try await $0.poursuivre(.mfa(defi)) },
            sansSession("second-facteur-a-activer", attend: ["POST /auth/mfa/enroll"]) { try await $0.poursuivre(.enrolementMfa(defi)) },
            sansSession("codes-de-secours") {
                $0.montrerCodesDeSecours(EnrolementConfirme(codesDeSecours: (1...8).map { "AAAAA-0000\($0)" }, suite: .mfa(defi)))
            },
            sansSession("choix-de-l-ecole") {
                try await $0.poursuivre(.choixEtablissement(ChoixEtablissement(
                    ticket: "t", expireLe: defi.expireLe, email: email, etablissements: EcoleInventee.ecoles
                )))
            },
        ]
    }

    private var famille: [Ecran] {
        let enfant = EcoleInventee.enfant
        func rubrique(_ nom: String, _ rubrique: RubriqueEnfant, depuis onglet: Onglet, _ route: String) -> Ecran {
            ouvert("enfant-" + nom, .parent, depuis: onglet, attend: [route]) { _ in RouteEnfant(enfant: enfant, rubrique: rubrique) }
        }
        return [
            onglet("parent-accueil", .parent, .accueil, attend: ["GET /family/children", "GET /family/children/{id}/timetable"], dense: true),
            onglet("parent-enfants", .parent, .enfants, attend: ["GET /family/children"]),
            onglet(
                "parent-paiements", .parent, .paiements, attend: ["GET /family/children/{id}/finance", "GET /finance/discounts"],
                pages: 3, dense: true
            ),
            onglet("parent-notifications", .parent, .notifications, attend: ["GET /notifications", "GET /notifications/preferences"]),
            onglet("parent-profil", .parent, .profil),
            ouvert("enfant-dossier", .parent, depuis: .enfants) {
                EcranDirect(DestinationEnfant(session: $0, route: RouteEnfant(enfant: enfant)))
            },
            rubrique("notes", .notes, depuis: .enfants, "GET /family/children/{id}/marks"),
            rubrique("bulletins", .bulletins, depuis: .accueil, "GET /family/children/{id}/report-cards"),
            rubrique("absences", .presences, depuis: .accueil, "GET /family/children/{id}/attendance"),
            rubrique("emploi-du-temps", .emploiDuTemps, depuis: .enfants, "GET /family/children/{id}/timetable"),
            rubrique("documents", .documents, depuis: .enfants, "GET /documents"),
            ouvert("reglages-des-notifications", .parent, depuis: .profil, attend: ["GET /notifications/preferences"], pages: 2, dense: true) {
                EcranDirect(PreferencesNotificationsView(service: $0.notifications))
            },
            ouvert("mot-de-passe", .parent, depuis: .profil) { EcranDirect(MotDePasseView(service: $0.compte)) },
            ouvert("appareils", .parent, depuis: .profil, attend: ["GET /auth/sessions"]) { EcranDirect(AppareilsView(service: $0.compte)) },
            onglet("eleve-accueil", .eleve, .accueil, attend: ["GET /family/children", "GET /family/children/{id}/timetable"]),
            onglet("eleve-notifications", .eleve, .notifications, attend: ["GET /notifications"]),
            onglet("eleve-profil", .eleve, .profil),
        ]
    }

    private var enseignant: [Ecran] {
        [
            onglet("enseignant-journee", .enseignant, .accueil, attend: Self.journee, pages: 2, dense: true),
            onglet("enseignant-classes", .enseignant, .classes, attend: ["GET /academics/classes"]),
            onglet("enseignant-presences", .enseignant, .presences, attend: ["GET /attendance/today"]),
            onglet("enseignant-presences-par-cours", .enseignant, .presences, attend: ["GET /attendance/lessons"], moment: .cours),
            onglet("enseignant-notes", .enseignant, .notes, attend: ["GET /assessment/courses"]),
            onglet("enseignant-plus", .enseignant, .plus),
            ouvert("classe", .enseignant, depuis: .classes, attend: ["GET /academics/classes/{id}/students", "GET /students/photos"]) {
                try await Self.premier($0.scolarite.classes()).reference
            },
            ouvert(
                "appel-de-la-journee", .enseignant, depuis: .presences, attend: ["POST /attendance/sessions", "GET /students/photos"],
                pages: 2, dense: true
            ) { try await Self.appelDeLaJournee($0) },
            ouvert("appel-d-un-cours", .enseignant, depuis: .presences, attend: ["POST /attendance/sessions"], moment: .cours) {
                let journee = try await $0.presences.cours(EcoleInventee.aujourdhui).charger().valeur
                return RouteAppel(try XCTUnwrap(journee.items.first { $0.session == nil }), jour: journee.date)
            },
            ouvert("evaluations-d-un-cours", .enseignant, depuis: .notes, attend: ["GET /assessment/evaluations"]) {
                try await Self.premier($0.notes.cours())
            },
            ouvert("saisie-des-notes", .enseignant, depuis: .notes, attend: ["GET /assessment/evaluations/{id}/marks"], pages: 2, dense: true) {
                let cours = try await Self.premier($0.notes.cours())
                return try await Self.premier($0.notes.evaluations(cours: cours.id))
            },
            ouvert("fiches-de-paie", .enseignant, depuis: .plus, attend: ["GET /payroll/me/payslips"], dense: true) {
                EcranDirect(FichesDePaieView(session: $0))
            },
        ]
    }

    private var direction: [Ecran] {
        [
            onglet("direction-journee", .direction, .accueil, attend: Self.journee),
            onglet("direction-classes", .direction, .classes, attend: ["GET /academics/classes"]),
            onglet("direction-presences", .direction, .presences, attend: ["GET /attendance/today"]),
            onglet("direction-notes", .direction, .notes, attend: ["GET /assessment/courses"]),
            onglet("direction-plus", .direction, .plus),
            ouvert("justificatifs", .direction, depuis: .presences, attend: ["GET /attendance/justifications"], dense: true) {
                EcranDirect(JustificatifsView(session: $0))
            },
            ouvert("chercher-un-eleve", .direction, depuis: .classes, attend: ["GET /students"]) {
                EcranDirect(RechercheElevesView(session: $0))
            },
            ouvert("fiche-d-un-eleve", .direction, depuis: .classes, attend: ["GET /attendance/students/{id}/history"]) {
                let classe = try await Self.premier($0.scolarite.classes()).reference
                let eleve = try await Self.premier($0.presences.eleves(classe: classe.id)).student
                await $0.chargerLesPhotos(classe: classe.id)
                return EcranDirect(FicheEleveView(session: $0, eleve: eleve, classe: classe))
            },
            ouvert("documents", .direction, depuis: .plus, attend: ["GET /documents", "GET /documents/settings"], pages: 2, dense: true) {
                EcranDirect(DocumentsView(session: $0))
            },
            depotDUnDocument,
            ouvert("semaines-a-consulter", .direction, depuis: .classes, attend: ["GET /timetable/overview"]) {
                EcranDirect(EmploisConsultablesView(service: $0.scolarite))
            },
            ouvert("changer-d-ecole", .direction, depuis: .plus) { EcranDirect(EtablissementsView(session: $0)) },
            onglet("comptable-accueil", .comptable, .accueil),
        ]
    }

    private struct AppareilPhotoPresent: AccesAppareilPhoto {
        let existe = true
        func autoriser() async -> Bool { false }
    }

    /// Le simulateur n'a pas d'appareil photo ; un téléphone en a un, et son bouton se voit ici.
    private var depotDUnDocument: Ecran {
        Ecran(nom: "ajouter-un-document", situation: .direction, attend: ["GET /documents/settings"], pages: 2, dense: true) { banc in
            let session = try banc.session()
            self.estOuvert = false
            return AnyView(PlusView().environmentObject(session).sheet(isPresented: .constant(true)) {
                DepotDocumentView(session: session, appareilPhoto: AppareilPhotoPresent()).onAppear { self.estOuvert = true }
            })
        }
    }

    /// Rien à montrer, réseau coupé, service en panne, saisies en attente ou en conflit.
    private var etats: [Ecran] {
        let absences = RouteEnfant(enfant: EcoleInventee.enfant, rubrique: .presences)
        let lectureDesAbsences: Set = ["GET /family/children/{id}/attendance"]
        return [
            onglet("vide-aucun-enfant", .parentSansEnfant, .accueil, attend: ["GET /family/children"]),
            onglet("vide-aucune-notification", .parentSansEnfant, .notifications, attend: ["GET /notifications"]),
            ouvert("panne-du-reseau", .parentSansReseau, depuis: .accueil, attend: lectureDesAbsences) { _ in absences },
            ouvert("panne-du-service", .parentServiceEnPanne, depuis: .accueil, attend: lectureDesAbsences) { _ in absences },
            onglet(
                "hors-ligne-parent", .parentHorsLigne, .accueil, attend: ["GET /family/children", "GET /family/children/{id}/timetable"]
            ),
            onglet(
                "hors-ligne-paiements", .parentHorsLigne, .paiements, attend: ["GET /family/children/{id}/finance", "GET /finance/discounts"]
            ),
            onglet("hors-ligne-journee", .enseignantHorsLigne, .accueil, attend: Self.journee),
            ouvert("hors-ligne-appel", .enseignantHorsLigne, depuis: .presences, attend: ["POST /attendance/sessions"], dense: true) {
                try await Self.appelDeLaJournee($0)
            },
            ouvert("hors-ligne-fiches-de-paie", .enseignantHorsLigne, depuis: .plus, attend: ["GET /payroll/me/payslips"]) {
                EcranDirect(FichesDePaieView(session: $0))
            },
            ouvert("hors-ligne-documents", .enseignantHorsLigne, depuis: .plus, attend: ["GET /documents"]) {
                EcranDirect(DocumentsView(session: $0))
            },
            ouvert("saisies-en-attente", .enseignantHorsLigne, depuis: .plus) { _ in EcranDirect(SynchronisationView()) },
            ouvert("saisie-en-conflit", .enseignantEnConflit, depuis: .plus) { _ in EcranDirect(SynchronisationView()) },
        ]
    }

    private static let journee: Set = ["GET /attendance/today", "GET /timetable/me", "GET /assessment/evaluations"]

    private static func premier<Element: Sendable>(_ ressource: Ressource<[Element]>) async throws -> Element {
        let elements = try await ressource.charger().valeur
        return try XCTUnwrap(elements.first)
    }

    private static func appelDeLaJournee(_ session: SessionDeTravail) async throws -> RouteAppel {
        let journee = try await session.presences.journee(EcoleInventee.aujourdhui).charger().valeur
        let classe = try XCTUnwrap(journee.classes.first)
        return RouteAppel(classe, .journaliere(classe: classe.id, date: journee.date))
    }

    private func sansSession(
        _ nom: String, attend: Set<String> = [], dense: Bool = false, _ etape: @escaping @MainActor (EtatApplication) async throws -> Void
    ) -> Ecran {
        Ecran(nom: nom, situation: .sansSession, attend: attend, dense: dense) { banc in
            try await etape(banc.application)
            return AnyView(RacineView())
        }
    }

    /// L'application entière, sur un de ses onglets.
    private func onglet(
        _ nom: String, _ situation: Situation, _ onglet: Onglet, attend: Set<String> = [], pages: Int = 1, dense: Bool = false,
        moment: MomentAppel = .journee
    ) -> Ecran {
        Ecran(nom: nom, situation: situation, attend: attend, pages: pages, dense: dense) { banc in
            let session = try banc.session()
            session.momentAppel = moment
            session.onglet = onglet
            return AnyView(RacineView())
        }
    }

    /// Un écran ouvert depuis un onglet, par une valeur que l'application reconnaît ou par un lien direct.
    private func ouvert(
        _ nom: String, _ situation: Situation, depuis onglet: Onglet, attend: Set<String> = [], pages: Int = 1, dense: Bool = false,
        moment: MomentAppel = .journee, _ etape: @escaping @MainActor (SessionDeTravail) async throws -> any Hashable
    ) -> Ecran {
        Ecran(nom: nom, situation: situation, attend: attend, pages: pages, dense: dense) { banc in
            let session = try banc.session()
            session.momentAppel = moment
            session.onglet = onglet
            let etape = try await etape(session)
            self.estOuvert = !(etape is EcranDirect)
            return AnyView(OuvertDepuis(session: session, onglet: onglet, etape: etape) { self.estOuvert = true })
        }
    }

    // MARK: Situations

    private func banc(_ situation: Situation) async throws -> BancDEcole {
        if let banc = bancs[situation] { return banc }
        let banc = try BancDEcole(situation.compte)
        bancs[situation] = banc
        if situation == .parentSansEnfant {
            banc.serveur.remplacer("GET /family/children", par: ["items": [Any]()])
            banc.serveur.remplacer("GET /notifications", par: ["items": [Any](), "page": 1, "page_size": 25, "total": 0])
            banc.serveur.remplacer("GET /notifications/count", par: ["unread": 0])
            banc.application.push.ecarterLaProposition()
        }
        try await banc.ouvrir()
        switch situation {
        case .parentSansReseau: banc.serveur.panne = .reseauCoupe
        case .parentServiceEnPanne: banc.serveur.panne = .erreurDuService
        case .parentHorsLigne: try await perdreLeReseau(parent: banc)
        case .enseignantHorsLigne: try await perdreLeReseau(enseignant: banc)
        case .enseignantEnConflit: try await provoquerUnConflit(banc)
        default: break
        }
        return banc
    }

    private func perdreLeReseau(parent banc: BancDEcole) async throws {
        let famille = try banc.session().famille, enfant = EcoleInventee.enfant
        _ = try await famille.enfants().charger()
        _ = try await famille.emploiDuTemps(enfant: enfant).charger()
        _ = try await famille.finances(enfant: enfant).charger()
        _ = try await famille.remises(enfant: enfant).charger()
        banc.serveur.panne = .reseauCoupe
    }

    /// L'enseignant a ouvert sa journée et une feuille, puis le réseau tombe et il finit son appel.
    private func perdreLeReseau(enseignant banc: BancDEcole) async throws {
        let session = try banc.session()
        _ = try await session.scolarite.monEmploiDuTemps().charger()
        _ = try await session.notes.aCompleter().charger()
        let route = try await Self.appelDeLaJournee(session)
        let feuille = try await session.presences.ouvrir(route.seance)
        banc.serveur.panne = .reseauCoupe
        banc.application.reseau.actualiser(false)
        var appel = AppelEnCours(seance: route.seance, feuille: feuille.lignes, file: await session.file.courant)
        appel.marquerLesAutresPresents()
        try await session.enregistrer(
            appel.aEnregistrer(), sujet: "Présences · \(route.classe.displayName) · \(route.jour.court)", transmettre: route.seance
        )
    }

    private func provoquerUnConflit(_ banc: BancDEcole) async throws {
        let session = try banc.session()
        let evaluations = try await session.notes.aCompleter().charger().valeur
        let evaluation = try XCTUnwrap(evaluations.last)
        let grille = try await session.notes.grille(evaluation: evaluation.id).charger().valeur
        var notes = NotesEnCours(grille: grille, file: await session.file.courant)
        notes.definir("16", pour: notes.lignes[0].id)
        try await session.enregistrer(
            notes.aEnregistrer, sujet: "Notes · \(evaluation.classe.displayName) · \(evaluation.subject.name) · \(evaluation.title)"
        )
        try await banc.attendre { session.etatFile.nombreATraiter > 0 }
    }

    // MARK: Images

    @available(iOS 17.0, *)
    private func photographier(_ ecran: Ecran, _ passe: Passe, _ chemin: String) async throws {
        let banc = try await banc(ecran.situation)
        estOuvert = true
        let vue = try await ecran.vue(banc)
        banc.serveur.oublier()
        // Le téléphone de l'essai est en ligne et le redit quand il veut.
        if ecran.situation.estHorsLigne { banc.application.reseau.actualiser(false) }

        let fenetre = try await fenetre(passe)
        defer {
            fenetre.isHidden = true
            fenetre.rootViewController = nil
        }
        let controleur = UIHostingController(rootView: vue
            .environmentObject(banc.application)
            .environmentObject(banc.application.reseau)
            .environmentObject(banc.application.push)
            .environment(\.locale, Locale(identifier: "fr_CD")))
        fenetre.rootViewController = controleur
        fenetre.makeKeyAndVisible()
        fenetre.layoutIfNeeded()
        if passe.taille != nil {
            // Un iPhone SE n'a ni encoche ni barre du bas, contrairement au simulateur.
            let marges = fenetre.safeAreaInsets
            controleur.additionalSafeAreaInsets = UIEdgeInsets(top: -marges.top, left: -marges.left, bottom: -marges.bottom, right: -marges.right)
        }

        do {
            try await banc.attendre { self.estOuvert && ecran.attend.isSubset(of: banc.serveur.demandes) }
        } catch {
            XCTFail("\(ecran.nom), \(passe.apparences[0].nom) : contenu jamais demandé, seulement \(banc.serveur.demandes.sorted())")
        }
        // La dernière réponse est partie : le temps qu'elle soit lue et dessinée.
        try await Task.sleep(nanoseconds: 100_000_000)
        await attendreLeCalme(fenetre)
        let hauteurs = ecran.pages > 1 ? ecran.pages * passe.allongement : 1
        for page in 1...hauteurs {
            if page > 1 {
                guard defiler(fenetre) else { break }
                await attendreLeCalme(fenetre)
            }
            for apparence in passe.apparences {
                if fenetre.overrideUserInterfaceStyle != apparence.style {
                    fenetre.overrideUserInterfaceStyle = apparence.style
                    await attendreLeCalme(fenetre)
                }
                let nom = chemin + (page == 1 ? "" : "-page-\(page)") + "-\(apparence.nom)"
                let image = dessiner(fenetre, echelle: 2, aJour: true)
                XCTAssertFalse(estVide(image), "Image vide : \(nom)")
                try XCTUnwrap(image.pngData()).write(to: URL(fileURLWithPath: nom + ".png"))
            }
        }
    }

    @available(iOS 17.0, *)
    private func fenetre(_ passe: Passe) async throws -> UIWindow {
        var scene: UIWindowScene?
        let limite = Date().addingTimeInterval(20)
        while scene == nil, Date() < limite {
            scene = UIApplication.shared.connectedScenes.compactMap { $0 as? UIWindowScene }.first
            if scene == nil { try await Task.sleep(nanoseconds: 100_000_000) }
        }
        let ouverte = try XCTUnwrap(scene, "L’application hôte n’a pas ouvert de fenêtre.")
        let fenetre = UIWindow(windowScene: ouverte)
        fenetre.traitOverrides.preferredContentSizeCategory = passe.texte
        fenetre.overrideUserInterfaceStyle = passe.apparences[0].style
        if let taille = passe.taille {
            let ecran = fenetre.frame.size
            fenetre.frame = CGRect(
                x: (ecran.width - taille.width) / 2, y: (ecran.height - taille.height) / 2, width: taille.width, height: taille.height
            )
        }
        return fenetre
    }

    /// Attend trois images de suite identiques, trois secondes au plus : un écran qui bouge se photographie aussi.
    private func attendreLeCalme(_ fenetre: UIWindow) async {
        let limite = Date().addingTimeInterval(3)
        var derniere: Data?
        var identiques = 0
        while identiques < 2, Date() < limite {
            try? await Task.sleep(nanoseconds: 50_000_000)
            // Le clavier se dessine hors de la fenêtre : il laisserait un vide à sa place.
            fenetre.endEditing(true)
            let image = dessiner(fenetre, echelle: 0.5, aJour: false).pngData()
            identiques = image == derniere ? identiques + 1 : 0
            derniere = image
        }
    }

    /// Descend d'une hauteur d'écran, en gardant une ligne de la précédente.
    /// - Returns: `false` s'il n'y a rien de plus à voir.
    private func defiler(_ fenetre: UIWindow) -> Bool {
        func chercher(_ vue: UIView) -> UIScrollView? {
            if vue.isHidden { return nil }
            if let trouvee = vue as? UIScrollView,
               trouvee.contentSize.height + trouvee.adjustedContentInset.top + trouvee.adjustedContentInset.bottom > trouvee.bounds.height + 1 {
                return trouvee
            }
            for enfant in vue.subviews {
                if let trouvee = chercher(enfant) { return trouvee }
            }
            return nil
        }
        guard let liste = chercher(fenetre) else { return false }
        let marges = liste.adjustedContentInset
        let hauteur = liste.bounds.height - marges.top - marges.bottom - 44
        let fin = liste.contentSize.height + marges.bottom - liste.bounds.height
        let suivant = min(liste.contentOffset.y + hauteur, fin)
        guard suivant > liste.contentOffset.y + 1 else { return false }
        liste.setContentOffset(CGPoint(x: liste.contentOffset.x, y: suivant), animated: false)
        return true
    }

    private func dessiner(_ fenetre: UIWindow, echelle: CGFloat, aJour: Bool) -> UIImage {
        let format = UIGraphicsImageRendererFormat()
        format.scale = echelle
        format.opaque = true
        // En couleurs étendues, chaque image pèserait trois fois plus.
        format.preferredRange = .standard
        return UIGraphicsImageRenderer(bounds: fenetre.bounds, format: format).image { _ in
            fenetre.drawHierarchy(in: fenetre.bounds, afterScreenUpdates: aJour)
        }
    }

    /// Jugé sur l'image publiée, entre les barres du haut et du bas, qu'un écran encore vide a déjà. Le texte et ses
    /// contours donnent des dizaines de teintes ; un écran qui n'a rien dessiné, une ou deux.
    private func estVide(_ image: UIImage) -> Bool {
        guard let image = image.cgImage, let pixels = image.dataProvider?.data as Data? else { return true }
        let milieu = stride(from: image.height / 5 * image.bytesPerRow, to: image.height * 4 / 5 * image.bytesPerRow, by: 148)
        let teintes = pixels.withUnsafeBytes { octets in Set(milieu.map { octets.loadUnaligned(fromByteOffset: $0, as: UInt32.self) }) }
        return teintes.count < 12
    }
}

/// Écran que l'application ouvre par un lien qui porte sa vue, et non une valeur.
private struct EcranDirect: Hashable {
    let vue: AnyView
    private let id = UUID()

    @MainActor
    init<Vue: View>(_ vue: Vue) { self.vue = AnyView(vue) }

    static func == (gauche: EcranDirect, droite: EcranDirect) -> Bool { gauche.id == droite.id }
    func hash(into hasher: inout Hasher) { hasher.combine(id) }
}

/// Un écran par-dessus son onglet, avec le bouton de retour et la barre d'onglets. `EspacePrincipalView` ne
/// laisse pas poser d'avance ce qu'un onglet a ouvert : seule cette charpente est refaite ici, à l'identique.
private struct OuvertDepuis: View {
    @ObservedObject var session: SessionDeTravail
    let onglet: Onglet
    let etape: any Hashable
    let apparu: () -> Void
    @EnvironmentObject private var reseau: SurveillantReseau
    @State private var chemin = NavigationPath()

    var body: some View {
        TabView(selection: .constant(onglet)) {
            ForEach(session.onglets, id: \.self) { un in
                NavigationStack(path: un == onglet ? $chemin : .constant(NavigationPath())) {
                    if un == onglet {
                        racine
                            .navigationDestination(for: EcranDirect.self) { $0.vue.onAppear(perform: apparu) }
                            .task { if chemin.isEmpty { chemin.append(etape) } }
                    }
                }
                .safeAreaInset(edge: .top, spacing: 0) { bandeau }
                .tabItem { Label(un.libelle, systemImage: un.symbole) }
                .badge(pastille(un))
                .tag(un)
            }
        }
        .environmentObject(session)
    }

    @ViewBuilder
    private var racine: some View {
        switch onglet {
        case .accueil: if session.espace.estFamilial { AccueilFamilleView() } else { AccueilPersonnelView() }
        case .classes: ClassesView()
        case .presences: PresencesView()
        case .notes: NotesView()
        case .enfants: EnfantsView()
        default: PlusView()
        }
    }

    private func pastille(_ onglet: Onglet) -> Int {
        switch onglet {
        case .notifications: return session.nonLues
        case .plus: return session.etatFile.nombreATraiter + session.nonLues
        case .profil: return session.etatFile.nombreATraiter
        default: return 0
        }
    }

    @ViewBuilder
    private var bandeau: some View {
        if !reseau.estEnLigne {
            Bandeau(
                ton: .alerte, symbole: "wifi.slash",
                phrase: session.etatFile.enAttente.isEmpty
                    ? "Vous êtes hors ligne."
                    : "Vous êtes hors ligne. Vos saisies sont conservées et seront synchronisées."
            )
        }
    }
}
#endif
