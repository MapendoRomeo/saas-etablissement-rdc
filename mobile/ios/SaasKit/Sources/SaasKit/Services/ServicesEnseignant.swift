import Foundation

/// Feuille d'appel prête à afficher, avec son origine.
public struct FeuilleChargee: Equatable, Sendable {
    public let etat: EtatSeance
    public let lignes: [FeuilleAppel.Ligne]
    public let misAJourLe: Date
    public let provientDuCache: Bool
}

/// Appels : lecture en ligne avec repli local. L'écriture passe toujours par `FileSaisies`,
/// avec ou sans réseau, pour n'avoir qu'un seul chemin à fiabiliser.
public struct ServicePresences: Sendable {
    private let client: ClientAuthentifie
    private let lecteur: LecteurApi
    private let cache: CacheLecture
    private let horloge: @Sendable () -> Date

    public init(client: ClientAuthentifie, lecteur: LecteurApi, cache: CacheLecture, horloge: @escaping @Sendable () -> Date = { Date() }) {
        self.client = client
        self.lecteur = lecteur
        self.cache = cache
        self.horloge = horloge
    }

    public func journee(_ date: JourCalendaire) -> Ressource<JourneeAppels> {
        lecteur.ressource(
            RequeteApi(.get, "/api/v1/attendance/today", parametres: parametresDefinis(["date": date.iso])),
            JourneeAppels.self
        )
    }

    public func eleves(classe: UUID) -> Ressource<[EleveInscrit]> {
        lecteur.ressource(
            RequeteApi(.get, "/api/v1/academics/classes/\(classe.texteApi)/students"), Liste<EleveInscrit>.self
        ).map(\.items)
    }

    /// Ouvre la feuille d'une séance (le serveur la crée au besoin). Sans réseau : dernière
    /// copie connue, sinon la liste de classe mise en cache, sans aucun statut.
    public func ouvrir(_ seance: SeanceAppel) async throws -> FeuilleChargee {
        let cle = "feuille/" + seance.cle
        do {
            let donnees = try await client.donnees(try MoteurSynchronisation.ouverture(seance))
            let feuille = try Self.lire(donnees)
            let maintenant = horloge()
            try? await cache.enregistrer(donnees, cle: cle, le: maintenant)
            return FeuilleChargee(etat: feuille.status, lignes: feuille.records, misAJourLe: maintenant, provientDuCache: false)
        } catch {
            let erreur = ErreurApi.depuis(error)
            guard erreur.estReseau else { throw erreur }
            if let copie = await cache.lire(cle: cle), let feuille = try? Self.lire(copie.donnees) {
                return FeuilleChargee(etat: feuille.status, lignes: feuille.records, misAJourLe: copie.misAJourLe, provientDuCache: true)
            }
            guard let liste = await eleves(classe: seance.classId).enCache() else { throw erreur }
            let lignes = liste.valeur.map { eleve in
                FeuilleAppel.Ligne(
                    enrollmentId: eleve.enrollmentId, student: eleve.student,
                    status: nil, minutesLate: nil, note: nil, version: nil
                )
            }
            return FeuilleChargee(etat: .ouverte, lignes: lignes, misAJourLe: liste.misAJourLe, provientDuCache: true)
        }
    }

    /// Consultation d'une feuille existante, sans la créer.
    public func consulter(_ seance: UUID) -> Ressource<FeuilleAppel> {
        lecteur.ressource(RequeteApi(.get, "/api/v1/attendance/sessions/\(seance.texteApi)"), FeuilleAppel.self)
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

    public init(lecteur: LecteurApi) { self.lecteur = lecteur }

    /// Seuls les cours affectés à l'enseignant sont renvoyés par le serveur.
    public func cours() -> Ressource<[CoursEnseigne]> {
        lecteur.ressource(RequeteApi(.get, "/api/v1/assessment/courses"), Liste<CoursEnseigne>.self).map(\.items)
    }

    public func evaluations(cours: UUID) -> Ressource<[Evaluation]> {
        lecteur.ressource(
            RequeteApi(.get, "/api/v1/assessment/evaluations", parametres: parametresDefinis(["class_subject_id": cours.texteApi])),
            Liste<Evaluation>.self
        ).map(\.items)
    }

    public func grille(evaluation: UUID) -> Ressource<GrilleNotes> {
        lecteur.ressource(RequeteApi(.get, "/api/v1/assessment/evaluations/\(evaluation.texteApi)/marks"), GrilleNotes.self)
    }
}

public struct ServiceScolarite: Sendable {
    private let lecteur: LecteurApi

    public init(lecteur: LecteurApi) { self.lecteur = lecteur }

    public func classes() -> Ressource<[Classe]> {
        lecteur.ressource(RequeteApi(.get, "/api/v1/academics/classes"), Liste<Classe>.self).map(\.items)
    }

    public func monEmploiDuTemps() -> Ressource<EmploiDuTemps> {
        lecteur.ressource(RequeteApi(.get, "/api/v1/timetable/me"), EmploiDuTemps.self)
    }

    public func emploiDuTemps(classe: UUID) -> Ressource<EmploiDuTemps> {
        lecteur.ressource(RequeteApi(.get, "/api/v1/timetable/classes/\(classe.texteApi)"), EmploiDuTemps.self)
    }
}

/// Télécharge à l'avance ce qu'il faut pour faire l'appel et saisir les notes sans réseau.
public struct PreparationHorsLigne: Sendable {
    private let presences: ServicePresences
    private let notes: ServiceNotes
    private let scolarite: ServiceScolarite

    public init(presences: ServicePresences, notes: ServiceNotes, scolarite: ServiceScolarite) {
        self.presences = presences
        self.notes = notes
        self.scolarite = scolarite
    }

    /// Renvoie `false` si une partie n'a pas pu être téléchargée. Les appels se suivent un par
    /// un : sur un réseau faible, les paralléliser les ferait échouer ensemble.
    public func executer(jour: JourCalendaire, profil: ProfilUtilisateur) async -> Bool {
        var complet = true
        if profil.peut("timetable.read") {
            complet = await reussit { _ = try await scolarite.monEmploiDuTemps().charger() } && complet
        }
        if profil.peut("attendance.create"), let journee = try? await presences.journee(jour).charger() {
            for classe in journee.valeur.classes {
                guard !Task.isCancelled else { return false }
                complet = await reussit { _ = try await presences.eleves(classe: classe.id).charger() } && complet
            }
        }
        if profil.peut("grade.create"), let cours = try? await notes.cours().charger() {
            for un in cours.valeur {
                guard !Task.isCancelled else { return false }
                guard let evaluations = try? await notes.evaluations(cours: un.id).charger() else {
                    complet = false
                    continue
                }
                for evaluation in evaluations.valeur where evaluation.status == .ouverte && evaluation.period.estOuverte {
                    guard !Task.isCancelled else { return false }
                    complet = await reussit { _ = try await notes.grille(evaluation: evaluation.id).charger() } && complet
                }
            }
        }
        return complet
    }

    private func reussit(_ operation: () async throws -> Void) async -> Bool {
        do {
            try await operation()
            return true
        } catch {
            return false
        }
    }
}
