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
        lecteur.ressource(RequeteApi(.get, "/api/v1/assessment/courses"), Liste<CoursEnseigne>.self)
            .map(\.items)
            .avecCopie { await copie.cours() }
    }

    public func evaluations(cours: UUID) -> Ressource<[Evaluation]> {
        lecteur.ressource(
            RequeteApi(.get, "/api/v1/assessment/evaluations", parametres: parametresDefinis(["class_subject_id": cours.texteApi, "page_size": "100"])),
            Liste<Evaluation>.self
        ).map(\.items).avecCopie { await copie.evaluations(cours: cours) }
    }

    /// Évaluations encore modifiables auxquelles il manque des notes, la plus ancienne d'abord.
    public func aCompleter() -> Ressource<[Evaluation]> {
        lecteur.ressource(
            RequeteApi(.get, "/api/v1/assessment/evaluations", parametres: parametresDefinis(["page_size": "100"])),
            Liste<Evaluation>.self
        ).map(\.items).avecCopie { await copie.evaluations() }.map(Self.incompletes)
    }

    static func incompletes(_ evaluations: [Evaluation]) -> [Evaluation] {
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

    public func monEmploiDuTemps() -> Ressource<EmploiDuTemps> {
        lecteur.ressource(RequeteApi(.get, "/api/v1/timetable/me"), EmploiDuTemps.self)
    }

    public func emploiDuTemps(classe: UUID) -> Ressource<EmploiDuTemps> {
        lecteur.ressource(RequeteApi(.get, "/api/v1/timetable/classes/\(classe.texteApi)"), EmploiDuTemps.self)
    }
}
