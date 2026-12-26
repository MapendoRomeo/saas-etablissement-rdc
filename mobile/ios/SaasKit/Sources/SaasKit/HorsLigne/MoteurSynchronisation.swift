import Foundation

/// Résultat d'une saisie dans `POST /sync/push` (contrats-modules § 4.13).
struct ResultatPush: Decodable, Sendable {
    enum Statut: String, ValeurOuverte, Sendable {
        case applied, duplicate, conflict, rejected, inconnu
    }

    let clientMutationId: UUID
    let status: Statut
    let version: Int?
    let code: CodeErreur?
    let server: ValeurServeur?

    private enum CodingKeys: String, CodingKey { case clientMutationId, status, version, code, server }

    init(from decoder: Decoder) throws {
        let conteneur = try decoder.container(keyedBy: CodingKeys.self)
        clientMutationId = try conteneur.decode(UUID.self, forKey: .clientMutationId)
        status = try conteneur.decode(Statut.self, forKey: .status)
        version = try conteneur.decodeIfPresent(Int.self, forKey: .version)
        code = try conteneur.decodeIfPresent(CodeErreur.self, forKey: .code)
        // Une valeur inattendue ne doit pas faire perdre les autres résultats du lot.
        server = (try? conteneur.decodeIfPresent(ValeurServeurRecue.self, forKey: .server))?.valeur
    }
}

private struct ValeurServeurRecue: Decodable {
    let status: String?
    let minutesLate: Int?
    let score: Decimale?
    let isAbsent: Bool?
    let note: String?
    let comment: String?
    let version: Int?
    let updatedBy: Libelle?
    let updatedAt: Date?

    var valeur: ValeurServeur {
        ValeurServeur(
            // Le champ `status` d'une note désigne son cycle de vie, pas une présence.
            status: status.flatMap(StatutPresence.init(rawValue:)),
            minutesLate: minutesLate, score: score, isAbsent: isAbsent, remarque: note ?? comment,
            version: version, auteur: updatedBy?.texte, modifieeLe: updatedAt
        )
    }
}

private struct EnvoiPush: Encodable {
    let mutations: [Mutation]

    struct Mutation: Encodable {
        let clientMutationId: String
        let type: String
        let baseVersion: Int?
        let recordedAt: Date
        let payload: Contenu

        // `base_version` est toujours présent, à `null` quand rien n'existait côté serveur.
        func encode(to encoder: Encoder) throws {
            var conteneur = encoder.container(keyedBy: Cles.self)
            try conteneur.encode(clientMutationId, forKey: .clientMutationId)
            try conteneur.encode(type, forKey: .type)
            try conteneur.encode(baseVersion, forKey: .baseVersion)
            try conteneur.encode(recordedAt, forKey: .recordedAt)
            try conteneur.encode(payload, forKey: .payload)
        }

        private enum Cles: String, CodingKey { case clientMutationId, type, baseVersion, recordedAt, payload }
    }

    enum Contenu: Encodable {
        case presence(SaisiePresence)
        case note(SaisieNote)

        private enum Cles: String, CodingKey {
            case classId, date, sessionType, halfDay, slotId, enrollmentId, status, minutesLate, note, reason
            case evaluationId, score, isAbsent, comment
        }

        func encode(to encoder: Encoder) throws {
            var conteneur = encoder.container(keyedBy: Cles.self)
            switch self {
            case .presence(let saisie):
                try conteneur.encode(saisie.seance.classId.texteApi, forKey: .classId)
                try conteneur.encode(saisie.seance.date, forKey: .date)
                try conteneur.encode(saisie.seance.sessionType, forKey: .sessionType)
                try conteneur.encodeIfPresent(saisie.seance.halfDay, forKey: .halfDay)
                try conteneur.encodeIfPresent(saisie.seance.slotId?.texteApi, forKey: .slotId)
                try conteneur.encode(saisie.enrollmentId.texteApi, forKey: .enrollmentId)
                try conteneur.encode(saisie.status, forKey: .status)
                try conteneur.encodeIfPresent(saisie.minutesLate, forKey: .minutesLate)
                try conteneur.encodeIfPresent(saisie.note, forKey: .note)
                try conteneur.encodeIfPresent(saisie.reason, forKey: .reason)
            case .note(let saisie):
                try conteneur.encode(saisie.evaluationId.texteApi, forKey: .evaluationId)
                try conteneur.encode(saisie.enrollmentId.texteApi, forKey: .enrollmentId)
                // `null` explicite : une note effacée n'est pas une note oubliée.
                try conteneur.encode(saisie.score, forKey: .score)
                try conteneur.encode(saisie.isAbsent, forKey: .isAbsent)
                // Même règle : pour le serveur, un champ absent laisserait l'ancien commentaire.
                try conteneur.encode(saisie.comment, forKey: .comment)
            }
        }
    }

    init(_ saisies: [Saisie]) {
        mutations = saisies.map { saisie in
            let (type, contenu): (String, Contenu)
            switch saisie.contenu {
            case .presence(let presence): (type, contenu) = ("attendance.record", .presence(presence))
            case .note(let note): (type, contenu) = ("mark.record", .note(note))
            }
            return Mutation(
                clientMutationId: saisie.id.texteApi, type: type, baseVersion: saisie.versionDeBase,
                recordedAt: saisie.saisieLe, payload: contenu
            )
        }
    }
}

/// Ce qu'un passage de synchronisation a produit.
public struct BilanSynchronisation: Equatable, Sendable {
    public internal(set) var envoyees = 0
    /// Erreur qui a interrompu le passage ; les saisies concernées restent en file.
    public internal(set) var erreur: ErreurApi?
}

/// Envoie la file, un passage à la fois. Les erreurs passagères laissent tout en attente
/// avec un délai croissant ; un refus définitif n'arrête pas les autres saisies.
public actor MoteurSynchronisation {
    private let client: ClientAuthentifie
    private let file: FileSaisies
    private let horloge: @Sendable () -> Date
    private let alea: @Sendable () -> Double
    private var passage: Task<BilanSynchronisation, Never>?
    private var echecsSuccessifs = 0

    /// Pas de nouvel essai automatique avant cette date ; une demande explicite l'ignore.
    public private(set) var prochainEssai: Date?

    static let tailleMaximale = 100

    public init(
        client: ClientAuthentifie,
        file: FileSaisies,
        horloge: @escaping @Sendable () -> Date = { Date() },
        alea: @escaping @Sendable () -> Double = { Double.random(in: 0...1) }
    ) {
        self.client = client
        self.file = file
        self.horloge = horloge
        self.alea = alea
    }

    /// - Parameter forcer: demande explicite de l'utilisateur, sans attendre le délai de reprise.
    @discardableResult
    public func synchroniser(forcer: Bool = false) async -> BilanSynchronisation {
        if let passage { return await passage.value }
        if !forcer, let prochainEssai, prochainEssai > horloge() { return BilanSynchronisation() }
        let tache = Task { await self.executer() }
        passage = tache
        let bilan = await tache.value
        passage = nil
        return bilan
    }

    private func executer() async -> BilanSynchronisation {
        var bilan = BilanSynchronisation()
        do {
            try await envoyerSaisies(&bilan)
            try await cloturerAppels()
            try await file.noterSynchronisation()
            echecsSuccessifs = 0
            prochainEssai = nil
        } catch {
            let erreur = ErreurApi.depuis(error)
            bilan.erreur = erreur
            if erreur.estPassagere, erreur != .annulee {
                echecsSuccessifs += 1
                let attente = Self.attente(
                    echecs: echecsSuccessifs, conseil: erreur.refus?.reessayerApres, alea: alea()
                )
                prochainEssai = horloge().addingTimeInterval(attente)
            }
        }
        return bilan
    }

    private struct ReponsePush: Decodable { let results: [ResultatPush] }

    private func envoyerSaisies(_ bilan: inout BilanSynchronisation) async throws {
        var taille = Self.tailleMaximale
        while true {
            let lot = try await file.prendreLot(maximum: taille)
            guard !lot.isEmpty else { return }
            let ids = Set(lot.map(\.id))
            do {
                let requete = try RequeteApi.json(.post, "/api/v1/sync/push", EnvoiPush(lot))
                let reponse = try await client.envoyer(requete, reponse: ReponsePush.self)
                let recus = Set(reponse.results.filter { $0.status != .inconnu }.map(\.clientMutationId))
                try await file.appliquer(reponse.results, lot: lot)
                bilan.envoyees += ids.intersection(recus).count
                // Une réponse qui ne règle rien ferait tourner la boucle sans fin.
                guard !ids.isDisjoint(with: recus) else {
                    throw ErreurApi.illisible(statut: 200, reference: nil)
                }
            } catch {
                let erreur = ErreurApi.depuis(error)
                guard let refus = erreur.refus, !erreur.estPassagere, refus.statut != 401 else {
                    try await file.remettreEnAttente(ids, code: erreur.code)
                    throw erreur
                }
                // Le lot entier est refusé : on le réduit pour isoler la saisie fautive sans
                // bloquer les autres.
                if lot.count > 1 {
                    try await file.remettreEnAttente(ids, code: refus.code)
                    taille = max(1, lot.count / 2)
                } else {
                    let rejet = lot.map { ResultatPush(rejet: $0.id, code: refus.code) }
                    try await file.appliquer(rejet, lot: lot)
                }
            }
        }
    }

    private struct OuvertureSeance: Encodable {
        let classId: String
        let date: JourCalendaire
        let sessionType: String
        let halfDay: String?
        let slotId: String?
    }

    private struct SeanceOuverte: Decodable { let id: UUID; let status: EtatSeance }

    /// Les clôtures passent par leur propre route : `sync/push` ne connaît que les saisies.
    private func cloturerAppels() async throws {
        for transmission in await file.transmissionsPretes() {
            do {
                let requete = try Self.ouverture(transmission.seance)
                let seance = try await client.envoyer(requete, reponse: SeanceOuverte.self)
                if seance.status == .ouverte {
                    try await client.envoyer(RequeteApi(.post, "/api/v1/attendance/sessions/\(seance.id.texteApi)/submit"))
                }
                try await file.terminer(transmission: transmission.id)
            } catch {
                let erreur = ErreurApi.depuis(error)
                let definitif = erreur.refus != nil && !erreur.estPassagere && erreur.refus?.statut != 401
                try await file.signalerEchec(transmission: transmission.id, code: erreur.code, definitif: definitif)
                if !definitif { throw erreur }
            }
        }
    }

    static func ouverture(_ seance: SeanceAppel) throws -> RequeteApi {
        try RequeteApi.json(.post, "/api/v1/attendance/sessions", OuvertureSeance(
            classId: seance.classId.texteApi, date: seance.date, sessionType: seance.sessionType,
            halfDay: seance.halfDay, slotId: seance.slotId?.texteApi
        ))
    }

    /// 5 s, 10 s, 20 s… jusqu'à 15 minutes, avec une part aléatoire pour que les appareils
    /// d'un même établissement ne reviennent pas tous au même instant.
    static func attente(echecs: Int, conseil: Int?, alea: Double) -> TimeInterval {
        let plafond: TimeInterval = 900
        let exponentielle = min(plafond, 5 * pow(2, Double(max(0, min(echecs, 20) - 1))))
        let dispersee = exponentielle * (0.5 + 0.5 * max(0, min(1, alea)))
        return max(dispersee, TimeInterval(conseil ?? 0))
    }
}

extension ResultatPush {
    init(rejet id: UUID, code: CodeErreur) {
        clientMutationId = id
        status = .rejected
        version = nil
        self.code = code
        server = nil
    }
}
