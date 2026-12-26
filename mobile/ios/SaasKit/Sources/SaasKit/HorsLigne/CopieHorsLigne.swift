import Foundation

/// Page de `GET /sync/pull` (contrats-modules § 4.13).
struct PagePull: Decodable, Sendable {
    let cursor: String?
    let hasMore: Bool
    let revoked: Bool?
    let classes: [ClasseCopiee]
    let students: [EleveCopie]
    let evaluations: [Evaluation]
    let sessions: [SeanceCopiee]?
    let attendance: [PresenceCopiee]
    let marks: [NoteCopiee]
    let deleted: [Suppression]?

    struct Suppression: Decodable, Sendable {
        let type: String
        let id: UUID
    }
}

struct ClasseCopiee: Codable, Equatable, Sendable {
    struct Cours: Codable, Equatable, Sendable {
        let classSubjectId: UUID
        let subject: ReferenceNommee
    }

    let id: UUID
    let displayName: String
    let status: String?
    let courses: [Cours]?

    var reference: ReferenceClasse { ReferenceClasse(id: id, displayName: displayName) }
}

struct EleveCopie: Codable, Equatable, Sendable {
    let enrollmentId: UUID
    let classId: UUID
    let student: ReferenceEleve
    let gender: String?
    let active: Bool
}

struct SeanceCopiee: Codable, Equatable, Sendable {
    let id: UUID
    let classId: UUID
    let date: JourCalendaire
    let sessionType: String
    let halfDay: String?
    let slotId: UUID?
    let status: EtatSeance

    var seance: SeanceAppel {
        SeanceAppel(classId: classId, date: date, sessionType: sessionType, halfDay: halfDay, slotId: slotId)
    }
}

struct PresenceCopiee: Codable, Equatable, Sendable {
    let classId: UUID
    let date: JourCalendaire
    let sessionType: String
    let halfDay: String?
    let slotId: UUID?
    let enrollmentId: UUID
    let status: StatutPresence
    let minutesLate: Int?
    let note: String?
    let version: Int?

    var seance: SeanceAppel {
        SeanceAppel(classId: classId, date: date, sessionType: sessionType, halfDay: halfDay, slotId: slotId)
    }
}

struct NoteCopiee: Codable, Equatable, Sendable {
    let evaluationId: UUID
    let enrollmentId: UUID
    let score: Decimale?
    let isAbsent: Bool
    let comment: String?
    let status: String?
    let version: Int?
}

/// Copie locale du périmètre de l'enseignant : de quoi faire l'appel et saisir les notes sans
/// réseau, y compris dans une classe jamais ouverte sur cet appareil. Le serveur ne livre que
/// ce qui a changé ; chaque page est enregistrée, donc une coupure ne fait rien recommencer.
public actor CopieHorsLigne {
    private struct Contenu: Codable, Equatable {
        var curseur: String?
        var estComplete = false
        var misAJourLe: Date?
        // Clés textuelles : un dictionnaire à clés UUID s'encoderait en tableau.
        var classes: [String: ClasseCopiee] = [:]
        var eleves: [String: EleveCopie] = [:]
        var evaluations: [String: Evaluation] = [:]
        var seances: [String: SeanceCopiee] = [:]
        var presences: [String: PresenceCopiee] = [:]
        var notes: [String: NoteCopiee] = [:]
    }

    private let client: ClientAuthentifie
    private let stockage: StockageFichiers
    private let horloge: @Sendable () -> Date
    private var contenu: Contenu
    private var tirage: Task<Bool, Error>?

    static let fichier = "copie.json"
    /// Les appels plus anciens se consultent en ligne : les garder tous alourdirait la copie.
    static let joursDAppel = 30

    public init(client: ClientAuthentifie, stockage: StockageFichiers, horloge: @escaping @Sendable () -> Date = { Date() }) {
        self.client = client
        self.stockage = stockage
        self.horloge = horloge
        contenu = (try? stockage.lire(Self.fichier))
            .flatMap { $0 }
            .flatMap { try? CodageJson.decoder(Contenu.self, depuis: $0) } ?? Contenu()
    }

    /// Date de la dernière copie complète ; `nil` tant que le premier tirage n'est pas terminé.
    public var misAJourLe: Date? { contenu.estComplete ? contenu.misAJourLe : nil }

    /// Tire les changements. Renvoie `true` si le serveur a retiré un accès : la copie a été
    /// effacée puis reconstruite, et les autres lectures en cache doivent l'être aussi.
    @discardableResult
    public func actualiser() async throws -> Bool {
        if let tirage { return try await tirage.value }
        let tache = Task { try await self.tirer() }
        tirage = tache
        defer { tirage = nil }
        return try await tache.value
    }

    private func tirer() async throws -> Bool {
        var accesRetire = false
        while true {
            let page: PagePull
            do {
                page = try await client.envoyer(
                    RequeteApi(.get, "/api/v1/sync/pull", parametres: parametresDefinis(["cursor": contenu.curseur])),
                    reponse: PagePull.self
                )
            } catch let erreur as ErreurApi where erreur.code == "SYNC_CURSOR_INVALID" && contenu.curseur != nil {
                // Curseur d'une version antérieure du serveur : on repart d'une copie vide.
                try remplacer(Contenu())
                continue
            }
            if page.revoked == true {
                accesRetire = true
                let avaitUnCurseur = contenu.curseur != nil
                try remplacer(Contenu())
                guard page.hasMore, avaitUnCurseur else { return true }
                continue
            }
            var suivant = contenu
            appliquer(page, a: &suivant)
            try remplacer(suivant)
            guard page.hasMore, page.cursor != nil else { return accesRetire }
        }
    }

    private func appliquer(_ page: PagePull, a contenu: inout Contenu) {
        let limite = JourCalendaire(date: horloge()).ajoutant(jours: -Self.joursDAppel)
        for classe in page.classes { contenu.classes[classe.id.texteApi] = classe }
        for eleve in page.students { contenu.eleves[eleve.enrollmentId.texteApi] = eleve }
        for evaluation in page.evaluations { contenu.evaluations[evaluation.id.texteApi] = evaluation }
        for seance in page.sessions ?? [] where seance.date >= limite { contenu.seances[seance.seance.cle] = seance }
        for presence in page.attendance where presence.date >= limite {
            contenu.presences[Self.cle(presence.seance, presence.enrollmentId)] = presence
        }
        for note in page.marks { contenu.notes[Self.cle(note.evaluationId, note.enrollmentId)] = note }
        for supprimee in page.deleted ?? [] where supprimee.type == "evaluation" {
            let cle = supprimee.id.texteApi
            contenu.evaluations[cle] = nil
            contenu.notes = contenu.notes.filter { $0.value.evaluationId != supprimee.id }
        }
        contenu.seances = contenu.seances.filter { $0.value.date >= limite }
        contenu.presences = contenu.presences.filter { $0.value.date >= limite }
        contenu.curseur = page.cursor
        if !page.hasMore {
            contenu.estComplete = true
            contenu.misAJourLe = horloge()
        }
    }

    private func remplacer(_ nouveau: Contenu) throws {
        if nouveau != contenu { try stockage.ecrire(try CodageJson.encoder(nouveau), nom: Self.fichier) }
        contenu = nouveau
    }

    private static func cle(_ seance: SeanceAppel, _ inscription: UUID) -> String { seance.cle + "/" + inscription.texteApi }
    private static func cle(_ evaluation: UUID, _ inscription: UUID) -> String { evaluation.texteApi + "/" + inscription.texteApi }

    // MARK: Lectures

    private func lecture<Valeur>(_ valeur: Valeur) -> Lecture<Valeur>? {
        guard contenu.estComplete, let date = contenu.misAJourLe else { return nil }
        return Lecture(valeur: valeur, misAJourLe: date, provientDuCache: true)
    }

    private func eleves(classe: UUID) -> [EleveCopie] {
        contenu.eleves.values
            .filter { $0.classId == classe && $0.active }
            .sorted { Self.precede($0.student.displayName, $1.student.displayName) }
    }

    /// Ordre alphabétique sans tenir compte des accents ni de la casse, comme le serveur.
    static func precede(_ gauche: String, _ droite: String) -> Bool {
        let options: String.CompareOptions = [.diacriticInsensitive, .caseInsensitive]
        return gauche.compare(droite, options: options, locale: Locale(identifier: "fr")) == .orderedAscending
    }

    private var classesActives: [ClasseCopiee] {
        contenu.classes.values
            .filter { $0.status != "archived" }
            .sorted { Self.precede($0.displayName, $1.displayName) }
    }

    public func journee(_ jour: JourCalendaire) -> Lecture<JourneeAppels>? {
        let feuilles = Dictionary(grouping: contenu.seances.values.filter { $0.date == jour }, by: \.classId)
        let classes = classesActives.map { classe -> ClasseDuJour in
            let eleves = eleves(classe: classe.id)
            let resumes = (feuilles[classe.id] ?? []).map { resume($0, eleves) }
            return ClasseDuJour(
                classe: classe.reference, studentCount: eleves.count, canRecord: nil,
                session: resumes.first { $0.moment == .journee }, sessions: resumes
            )
        }
        return lecture(JourneeAppels(date: jour, classes: classes))
    }

    private func resume(_ feuille: SeanceCopiee, _ eleves: [EleveCopie]) -> ClasseDuJour.Resume {
        let statuts = eleves.compactMap { contenu.presences[Self.cle(feuille.seance, $0.enrollmentId)]?.status }
        return ClasseDuJour.Resume(
            id: feuille.id, status: feuille.status, sessionType: feuille.sessionType, halfDay: feuille.halfDay,
            slotId: feuille.slotId, slotLabel: nil, startTime: nil, subjectName: nil,
            present: statuts.filter { $0 == .present }.count,
            absent: statuts.filter { $0 == .absent || $0 == .justifie }.count,
            late: statuts.filter { $0 == .retard }.count,
            submittedAt: nil
        )
    }

    /// Cours d'un jour, retrouvés dans l'emploi du temps gardé de l'enseignant.
    func cours(du jour: JourCalendaire, selon emploi: Lecture<EmploiDuTemps>) -> Lecture<JourneeDeCours> {
        let cours = emploi.valeur.cours(duJour: jour.jourDeSemaine).compactMap { cours -> CoursAAppeler? in
            guard let classe = cours.classe, let creneau = cours.slotId else { return nil }
            let eleves = eleves(classe: classe.id)
            let feuille = contenu.seances[SeanceAppel.cours(classe: classe.id, date: jour, creneau: creneau).cle]
            return CoursAAppeler(
                classe: classe, slot: .init(id: creneau, label: nil, startTime: cours.startTime, endTime: cours.endTime),
                subject: cours.subject, room: cours.room, teacher: cours.teacher, mine: true,
                studentCount: eleves.isEmpty ? nil : eleves.count, canRecord: nil, session: feuille.map { resume($0, eleves) }
            )
        }
        return Lecture(
            valeur: JourneeDeCours(date: jour, items: cours, classesWithoutTimetable: nil),
            misAJourLe: emploi.misAJourLe, provientDuCache: true
        )
    }

    public func feuille(_ seance: SeanceAppel) -> FeuilleChargee? {
        guard contenu.classes[seance.classId.texteApi] != nil, let date = misAJourLe else { return nil }
        let lignes = eleves(classe: seance.classId).map { eleve -> FeuilleAppel.Ligne in
            let presence = contenu.presences[Self.cle(seance, eleve.enrollmentId)]
            return FeuilleAppel.Ligne(
                enrollmentId: eleve.enrollmentId, student: eleve.student, status: presence?.status,
                minutesLate: presence?.minutesLate, note: presence?.note, version: presence?.version
            )
        }
        return FeuilleChargee(
            etat: contenu.seances[seance.cle]?.status ?? .ouverte, estModifiable: nil,
            lignes: lignes, misAJourLe: date, provientDuCache: true
        )
    }

    public func cours() -> Lecture<[CoursEnseigne]>? {
        lecture(classesActives.flatMap { classe in
            (classe.courses ?? []).map { cours in
                CoursEnseigne(classSubjectId: cours.classSubjectId, classe: classe.reference, subject: cours.subject, coefficient: nil)
            }
        })
    }

    /// - Parameter cours: `nil` pour tous les cours de l'enseignant.
    public func evaluations(cours: UUID? = nil) -> Lecture<[Evaluation]>? {
        lecture(contenu.evaluations.values
            .filter { cours == nil || $0.classSubjectId == cours }
            .sorted { ($0.evaluationDate, $0.title) > ($1.evaluationDate, $1.title) })
    }

    public func grille(_ id: UUID) -> Lecture<GrilleNotes>? {
        guard let evaluation = contenu.evaluations[id.texteApi] else { return nil }
        let lignes = eleves(classe: evaluation.classe.id).map { eleve -> GrilleNotes.Ligne in
            let note = contenu.notes[Self.cle(id, eleve.enrollmentId)]
            return GrilleNotes.Ligne(
                enrollmentId: eleve.enrollmentId, student: eleve.student, score: note?.score,
                isAbsent: note?.isAbsent ?? false, comment: note?.comment, status: note?.status, version: note?.version
            )
        }
        return lecture(GrilleNotes(evaluation: evaluation, editable: evaluation.estModifiable, lockReason: nil, marks: lignes))
    }
}

extension Ressource {
    /// Repli hors ligne quand cette lecture n'a jamais été faite sur l'appareil.
    func aDefaut(_ repli: @escaping @Sendable () async -> Lecture<Valeur>?) -> Ressource<Valeur> {
        Ressource(
            enCache: {
                if let copie = await enCache() { return copie }
                return await repli()
            },
            charger: {
                do {
                    return try await charger()
                } catch {
                    let erreur = ErreurApi.depuis(error)
                    guard erreur.estReseau, let lecture = await repli() else { throw erreur }
                    return lecture
                }
            }
        )
    }

    /// Complète la lecture en ligne par la copie hors ligne : la plus récente des deux est
    /// montrée d'abord, et sert de repli quand le serveur est injoignable.
    func avecCopie(_ copie: @escaping @Sendable () async -> Lecture<Valeur>?) -> Ressource<Valeur> {
        let locale: @Sendable () async -> Lecture<Valeur>? = {
            let (enCache, tiree) = (await enCache(), await copie())
            guard let enCache, let tiree else { return enCache ?? tiree }
            return tiree.misAJourLe > enCache.misAJourLe ? tiree : enCache
        }
        return Ressource(
            enCache: locale,
            charger: {
                do {
                    let lecture = try await charger()
                    guard lecture.provientDuCache, let plusRecente = await locale() else { return lecture }
                    return plusRecente
                } catch {
                    let erreur = ErreurApi.depuis(error)
                    guard erreur.estReseau, let repli = await locale() else { throw erreur }
                    return repli
                }
            }
        )
    }
}
