import Foundation

/// Feuille d'appel prête à afficher, avec son origine.
public struct FeuilleChargee: Equatable, Sendable {
    public let etat: EtatSeance
    /// Droit annoncé par le serveur ; `nil` hors ligne.
    public let estModifiable: Bool?
    public let lignes: [FeuilleAppel.Ligne]
    public let misAJourLe: Date
    public let provientDuCache: Bool

    public init(
        etat: EtatSeance, estModifiable: Bool?, lignes: [FeuilleAppel.Ligne], misAJourLe: Date, provientDuCache: Bool
    ) {
        self.etat = etat
        self.estModifiable = estModifiable
        self.lignes = lignes
        self.misAJourLe = misAJourLe
        self.provientDuCache = provientDuCache
    }
}

/// Appels : lecture en ligne avec repli local. L'écriture passe toujours par `FileSaisies`,
/// avec ou sans réseau, pour n'avoir qu'un seul chemin à fiabiliser.
public struct ServicePresences: Sendable {
    private let client: ClientAuthentifie
    private let lecteur: LecteurApi
    private let cache: CacheLecture
    private let copie: CopieHorsLigne
    private let horloge: @Sendable () -> Date

    public init(
        client: ClientAuthentifie, lecteur: LecteurApi, cache: CacheLecture, copie: CopieHorsLigne,
        horloge: @escaping @Sendable () -> Date = { Date() }
    ) {
        self.client = client
        self.lecteur = lecteur
        self.cache = cache
        self.copie = copie
        self.horloge = horloge
    }

    public func journee(_ date: JourCalendaire) -> Ressource<JourneeAppels> {
        lecteur.ressource(
            RequeteApi(.get, "/api/v1/attendance/today", parametres: parametresDefinis(["date": date.iso])),
            JourneeAppels.self
        ).avecCopie { await copie.journee(date) }
    }

    /// Cours du jour et leurs appels. Sans réseau, un jour jamais ouvert se déduit de l'emploi du
    /// temps que l'enseignant a déjà lu.
    public func cours(_ date: JourCalendaire) -> Ressource<JourneeDeCours> {
        let emploi = lecteur.ressource(RequeteApi(.get, ServiceScolarite.cheminDeMonEmploi), EmploiDuTemps.self)
        return lecteur.ressource(
            RequeteApi(.get, "/api/v1/attendance/lessons", parametres: parametresDefinis(["date": date.iso])),
            JourneeDeCours.self
        ).aDefaut {
            guard let semaine = await emploi.enCache() else { return nil }
            return await copie.cours(du: date, selon: semaine)
        }
    }

    /// Assiduité d'un élève, pour l'équipe. Les remarques peuvent toucher à la santé ou à la
    /// famille : rien n'en est gardé sur l'appareil.
    public func historique(eleve: UUID, du debut: JourCalendaire?, au fin: JourCalendaire?) -> Ressource<HistoriquePresences> {
        lecteur.enLigne(
            RequeteApi(
                .get, "/api/v1/attendance/students/\(eleve.texteApi)/history",
                parametres: parametresDefinis(["from": debut?.iso, "to": fin?.iso])
            ),
            HistoriquePresences.self
        )
    }

    public func eleves(classe: UUID) -> Ressource<[EleveInscrit]> {
        lecteur.ressource(
            RequeteApi(.get, "/api/v1/academics/classes/\(classe.texteApi)/students"), Liste<EleveInscrit>.self
        ).map(\.items)
    }

    /// Ouvre la feuille d'une séance (le serveur la crée au besoin). Sans réseau : la plus
    /// récente entre la dernière feuille ouverte et la copie hors ligne de la classe.
    public func ouvrir(_ seance: SeanceAppel) async throws -> FeuilleChargee {
        let cle = "feuille/" + seance.cle
        do {
            let donnees = try await client.donnees(try MoteurSynchronisation.ouverture(seance))
            let feuille = try Self.lire(donnees)
            let maintenant = horloge()
            try? await cache.enregistrer(donnees, cle: cle, le: maintenant)
            return Self.charger(feuille, le: maintenant, provientDuCache: false)
        } catch {
            let erreur = ErreurApi.depuis(error)
            guard erreur.estReseau else { throw erreur }
            let ouverte = await cache.lire(cle: cle).flatMap { copie -> FeuilleChargee? in
                (try? Self.lire(copie.donnees)).map { Self.charger($0, le: copie.misAJourLe, provientDuCache: true) }
            }
            let tiree = await copie.feuille(seance)
            guard let ouverte, let tiree else {
                if let seule = ouverte ?? tiree { return seule }
                throw erreur
            }
            return tiree.misAJourLe > ouverte.misAJourLe ? tiree : ouverte
        }
    }

    private static func charger(_ feuille: FeuilleAppel, le date: Date, provientDuCache: Bool) -> FeuilleChargee {
        FeuilleChargee(
            etat: feuille.status, estModifiable: provientDuCache ? nil : feuille.editable,
            lignes: feuille.records, misAJourLe: date, provientDuCache: provientDuCache
        )
    }

    /// Consultation d'une feuille existante, sans la créer.
    public func consulter(_ seance: UUID) -> Ressource<FeuilleAppel> {
        lecteur.ressource(RequeteApi(.get, "/api/v1/attendance/sessions/\(seance.texteApi)"), FeuilleAppel.self)
    }

    /// Justificatifs en attente d'une décision, dans les classes que le compte traite.
    public func justificatifsATraiter() -> Ressource<Page<Justificatif>> {
        lecteur.enLigne(
            RequeteApi(.get, "/api/v1/attendance/justifications", parametres: parametresDefinis([
                "status": "pending", "page_size": "100",
            ])),
            Page<Justificatif>.self
        )
    }

    private struct Decision: Encodable {
        let status: DecisionJustificatif
        let note: String?
    }

    /// Le serveur justifie les absences couvertes dans la même opération. Un refus exige une note.
    public func traiter(_ justificatif: UUID, _ decision: DecisionJustificatif, note: String) async throws -> EffetDecision {
        let texte = note.trimmingCharacters(in: .whitespacesAndNewlines)
        return try await client.envoyer(
            RequeteApi.json(
                .post, "/api/v1/attendance/justifications/\(justificatif.texteApi)/review",
                Decision(status: decision, note: texte.isEmpty ? nil : texte)
            ),
            reponse: EffetDecision.self
        )
    }

    private static func lire(_ donnees: Data) throws -> FeuilleAppel {
        do {
            return try CodageJson.decoder(FeuilleAppel.self, depuis: donnees)
        } catch {
            throw ErreurApi.illisible(statut: 200, reference: nil)
        }
    }
}

public struct ServiceNotes: Sendable {
    private let lecteur: LecteurApi
    private let copie: CopieHorsLigne

    public init(lecteur: LecteurApi, copie: CopieHorsLigne) {
        self.lecteur = lecteur
        self.copie = copie
    }

    /// Seuls les cours affectés à l'enseignant sont renvoyés par le serveur.
    public func cours() -> Ressource<[CoursEnseigne]> {
        liste(CoursEnseigne.self, "/api/v1/assessment/courses").avecCopie { await copie.cours() }
    }

    /// Le serveur rend cent lignes au plus à la fois : toutes les pages sont lues. S'il en manque
    /// une, la liste n'est pas montrée coupée.
    private func liste<Element: Decodable & Identifiable & Sendable>(
        _ type: Element.Type, _ chemin: String, _ filtres: [URLQueryItem] = []
    ) -> Ressource<[Element]> {
        let lecteur = lecteur
        let page: @Sendable (Int) -> Ressource<PageDeListe<Element>> = { numero in
            lecteur.ressource(
                RequeteApi(.get, chemin, parametres: filtres + parametresDefinis([
                    "page": String(numero), "page_size": "100",
                ])),
                PageDeListe<Element>.self
            )
        }
        return Ressource(
            enCache: {
                try? await Self.toutesLesPages { numero in
                    guard let copie = await page(numero).enCache() else { throw PageAbsente() }
                    return copie
                }
            },
            charger: { try await Self.toutesLesPages { try await page($0).charger() } }
        )
    }

    private struct PageAbsente: Error {}

    private struct PageDeListe<Element: Decodable & Sendable>: Decodable, Sendable {
        let items: [Element]
        /// Absent d'un serveur plus ancien, qui rend tout d'un coup.
        let total: Int?
    }

    private static func toutesLesPages<Element: Decodable & Identifiable & Sendable>(
        _ lire: @Sendable (Int) async throws -> Lecture<PageDeListe<Element>>
    ) async throws -> Lecture<[Element]> {
        var page = try await lire(1)
        var pages = [page]
        var lignes = page.valeur.items
        while !page.valeur.items.isEmpty, lignes.count < page.valeur.total ?? 0 {
            page = try await lire(pages.count + 1)
            pages.append(page)
            lignes += page.valeur.items
        }
        // Une ligne ajoutée entre deux pages décale la suite : la dernière lue revient une fois.
        var vues = Set<Element.ID>()
        return Lecture(
            valeur: lignes.filter { vues.insert($0.id).inserted },
            misAJourLe: pages.map(\.misAJourLe).min() ?? page.misAJourLe,
            provientDuCache: pages.contains { $0.provientDuCache }
        )
    }

    public func evaluations(cours: UUID) -> Ressource<[Evaluation]> {
        liste(Evaluation.self, "/api/v1/assessment/evaluations", parametresDefinis(["class_subject_id": cours.texteApi]))
            .avecCopie { await copie.evaluations(cours: cours) }
    }

    /// Évaluations encore modifiables auxquelles il manque des notes, la plus ancienne d'abord. Le serveur
    /// ne rend que celles qui restent à publier : sinon toute l'année défilerait à chaque accueil.
    public func aCompleter() -> Ressource<[Evaluation]> {
        liste(Evaluation.self, "/api/v1/assessment/evaluations", parametresDefinis(["status": EtatEvaluation.ouverte.rawValue]))
            .avecCopie { await copie.evaluations() }
            .map(Self.incompletes)
    }

    /// Ce que la direction rappelle : des notes manquent à ces évaluations passées, même déjà publiées.
    public func rappelees(le jour: JourCalendaire) -> Ressource<[Evaluation]> {
        liste(Evaluation.self, "/api/v1/assessment/evaluations")
            .avecCopie { await copie.evaluations() }
            .map { $0.filter { $0.status != .brouillon && $0.evaluationDate <= jour && ($0.manquantes ?? 0) > 0 } }
    }

    @Sendable static func incompletes(_ evaluations: [Evaluation]) -> [Evaluation] {
        evaluations
            .filter { $0.estModifiable && ($0.manquantes ?? 0) > 0 }
            .sorted { ($0.evaluationDate, $0.title) < ($1.evaluationDate, $1.title) }
    }

    public func grille(evaluation: UUID) -> Ressource<GrilleNotes> {
        lecteur.ressource(RequeteApi(.get, "/api/v1/assessment/evaluations/\(evaluation.texteApi)/marks"), GrilleNotes.self)
            .avecCopie { await copie.grille(evaluation) }
    }
}

public struct ServiceScolarite: Sendable {
    private let lecteur: LecteurApi

    public init(lecteur: LecteurApi) { self.lecteur = lecteur }

    public func classes() -> Ressource<[Classe]> {
        lecteur.ressource(RequeteApi(.get, "/api/v1/academics/classes"), Liste<Classe>.self).map(\.items)
    }

    /// Recherche dans le périmètre du compte. Chaque frappe est une réponse différente : rien
    /// n'en est gardé sur l'appareil.
    public func eleves(recherche: String) -> Ressource<Page<EleveTrouve>> {
        let texte = recherche.trimmingCharacters(in: .whitespacesAndNewlines)
        return lecteur.enLigne(
            RequeteApi(.get, "/api/v1/students", parametres: parametresDefinis([
                "q": texte.isEmpty ? nil : texte, "page_size": "50",
            ])),
            Page<EleveTrouve>.self
        )
    }

    /// Recherche d'un membre du personnel, pour lui rattacher un document. Rien n'en est gardé non plus.
    public func personnel(recherche: String) -> Ressource<Page<EmployeTrouve>> {
        let texte = recherche.trimmingCharacters(in: .whitespacesAndNewlines)
        return lecteur.enLigne(
            RequeteApi(.get, "/api/v1/staff/employees", parametres: parametresDefinis([
                "q": texte.isEmpty ? nil : texte, "page_size": "50",
            ])),
            Page<EmployeTrouve>.self
        )
    }

    /// Où chercher à qui rattacher un document.
    public func sujets(_ entite: EntiteDeDocument, recherche: String) -> Ressource<SujetsTrouves> {
        switch entite {
        case .classe:
            // Les classes d'une école tiennent en une réponse : elles se cherchent ici.
            return classes().map { SujetsTrouves($0, recherche: recherche) }
        case .employe:
            return personnel(recherche: recherche).map(SujetsTrouves.init)
        default:
            return eleves(recherche: recherche).map(SujetsTrouves.init)
        }
    }

    static let cheminDeMonEmploi = "/api/v1/timetable/me"

    public func monEmploiDuTemps() -> Ressource<EmploiDuTemps> {
        lecteur.ressource(RequeteApi(.get, Self.cheminDeMonEmploi), EmploiDuTemps.self)
    }

    public func emploiDuTemps(classe: UUID) -> Ressource<EmploiDuTemps> {
        lecteur.ressource(RequeteApi(.get, "/api/v1/timetable/classes/\(classe.texteApi)"), EmploiDuTemps.self)
    }

    public func emploisConsultables() -> Ressource<EmploisConsultables> {
        lecteur.ressource(RequeteApi(.get, "/api/v1/timetable/overview"), EmploisConsultables.self)
    }

    public func emploiDuTemps(enseignant: UUID) -> Ressource<EmploiDuTemps> {
        lecteur.ressource(RequeteApi(.get, "/api/v1/timetable/teachers/\(enseignant.texteApi)"), EmploiDuTemps.self)
    }

    public func emploiDuTemps(salle: UUID) -> Ressource<EmploiDuTemps> {
        lecteur.ressource(RequeteApi(.get, "/api/v1/timetable/rooms/\(salle.texteApi)/week"), EmploiDuTemps.self)
    }
}
