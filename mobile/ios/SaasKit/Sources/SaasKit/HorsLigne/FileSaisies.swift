import Foundation

/// Photographie de la file, publiée à chaque changement.
public struct EtatFile: Codable, Equatable, Sendable {
    public internal(set) var saisies: [Saisie] = []
    public internal(set) var transmissions: [TransmissionAppel] = []
    public internal(set) var derniereSynchronisation: Date?
    /// Appels validés depuis cet appareil ; absent d'un fichier plus ancien.
    var validees: [SeanceAppel]?

    public init() {}

    public var enAttente: [Saisie] { saisies.filter(\.resteAEnvoyer) }
    public var aTraiter: [Saisie] { saisies.filter(\.demandeUneAction) }
    public var transmissionsRefusees: [TransmissionAppel] { transmissions.filter(\.estRefusee) }
    public var nombreATraiter: Int { aTraiter.count + transmissionsRefusees.count }
    public var estAJour: Bool { enAttente.isEmpty && aTraiter.isEmpty && transmissions.isEmpty }

    /// L'appel est validé, même si la feuille gardée sur l'appareil date d'avant : le corriger demande un motif.
    public func estValidee(_ seance: SeanceAppel) -> Bool { validees?.contains(seance) == true }

    /// Dernière saisie connue pour une clé : c'est elle que l'écran affiche.
    public func derniere(_ cle: String) -> Saisie? { saisies.last { $0.cle == cle } }
}

/// File persistante des saisies hors ligne d'un seul propriétaire. Chaque changement est
/// écrit avant d'être annoncé : fermer l'application ne perd rien.
public actor FileSaisies {
    private let stockage: StockageFichiers
    private let proprietaire: Proprietaire
    private let horloge: @Sendable () -> Date
    private var etat = EtatFile()
    private var abonnes: [UUID: AsyncStream<EtatFile>.Continuation] = [:]

    /// Vrai si un fichier de saisies existait mais n'a pas pu être relu ; il est mis de côté.
    public private(set) var contientUnFichierIllisible = false

    static let fichier = "saisies.json"
    static let fichierIllisible = "saisies-illisibles.json"
    /// Les saisies envoyées restent visibles jusqu'au rechargement de leur écran, deux jours au plus.
    static let conservation: TimeInterval = 2 * 86_400

    public init(
        stockage: StockageFichiers,
        proprietaire: Proprietaire,
        horloge: @escaping @Sendable () -> Date = { Date() }
    ) {
        self.stockage = stockage
        self.proprietaire = proprietaire
        self.horloge = horloge
        do {
            if let donnees = try stockage.lire(Self.fichier) {
                var lu = try CodageJson.decoder(EtatFile.self, depuis: donnees)
                lu.saisies = lu.saisies.filter { $0.proprietaire == proprietaire }
                // Envoi interrompu par la fermeture : son résultat est inconnu, il sera rejoué
                // avec le même identifiant.
                for rang in lu.saisies.indices where lu.saisies[rang].etat == .enCours {
                    lu.saisies[rang].etat = .enAttente
                }
                let limite = horloge().addingTimeInterval(-Self.conservation)
                lu.saisies.removeAll { $0.etat == .synchronisee && ($0.synchroniseeLe ?? limite) <= limite }
                // Plus anciennes que la copie hors ligne : leur feuille ne se relit qu'en ligne.
                let plusAncienne = JourCalendaire(date: horloge()).ajoutant(jours: -CopieHorsLigne.joursDAppel)
                lu.validees?.removeAll { $0.date < plusAncienne }
                etat = lu
            }
        } catch {
            contientUnFichierIllisible = true
            if let brut = try? stockage.lire(Self.fichier) {
                try? stockage.ecrire(brut, nom: Self.fichierIllisible)
                try? stockage.supprimer(Self.fichier)
            }
        }
    }

    public var courant: EtatFile { etat }

    /// Flux de l'état : la valeur courante, puis chaque changement.
    public func changements() -> AsyncStream<EtatFile> {
        let (flux, continuation) = AsyncStream<EtatFile>.makeStream(bufferingPolicy: .bufferingNewest(1))
        let cle = UUID()
        abonnes[cle] = continuation
        continuation.yield(etat)
        continuation.onTermination = { [weak self] _ in
            Task { await self?.desabonner(cle) }
        }
        return flux
    }

    private func desabonner(_ cle: UUID) { abonnes[cle] = nil }

    // MARK: Saisie

    public struct Nouvelle: Sendable {
        public let contenu: ContenuSaisie
        public let versionDeBase: Int?
        public let eleve: String

        public init(contenu: ContenuSaisie, versionDeBase: Int?, eleve: String) {
            self.contenu = contenu
            self.versionDeBase = versionDeBase
            self.eleve = eleve
        }
    }

    /// Ajoute les saisies d'un écran en une seule écriture.
    /// - Parameter transmettre: séance à clôturer une fois ces saisies acceptées.
    public func enregistrer(_ nouvelles: [Nouvelle], sujet: String, transmettre: SeanceAppel? = nil) throws {
        try modifier { etat in
            for nouvelle in nouvelles { self.ajouter(nouvelle, sujet: sujet, a: &etat) }
            if let transmettre {
                etat.transmissions.removeAll { $0.seance == transmettre }
                etat.transmissions.append(TransmissionAppel(seance: transmettre, sujet: sujet, demandeeLe: horloge()))
            }
        }
    }

    private func ajouter(_ nouvelle: Nouvelle, sujet: String, a etat: inout EtatFile) {
        let cle = nouvelle.contenu.cle
        var base = nouvelle.versionDeBase
        for precedente in etat.saisies where precedente.cle == cle {
            switch precedente.etat {
            case .synchronisee, .conflit:
                // L'utilisateur modifie après avoir vu la valeur du serveur : il part d'elle.
                base = precedente.valeurServeur?.version ?? precedente.versionDeBase ?? base
            case .enAttente where precedente.tentatives == 0, .refusee:
                base = precedente.versionDeBase
            case .enAttente, .enCours:
                break
            }
        }
        // Une saisie jamais envoyée, réglée ou refusée est remplacée. Si elle est partie sans
        // réponse connue, elle est rejouée d'abord : le serveur l'a peut-être déjà appliquée.
        etat.saisies.removeAll { ancienne in
            ancienne.cle == cle && !(ancienne.etat == .enCours || (ancienne.etat == .enAttente && ancienne.tentatives > 0))
        }
        etat.saisies.append(Saisie(
            id: UUID(), proprietaire: proprietaire, contenu: nouvelle.contenu,
            eleve: nouvelle.eleve, sujet: sujet, saisieLe: horloge(), versionDeBase: base
        ))
    }

    // MARK: Résolution

    /// Garde la valeur du serveur. Pour un conflit, cette valeur est renvoyée à l'identique :
    /// le serveur la reconnaît et inscrit la décision au journal d'audit. Une saisie refusée
    /// est simplement retirée.
    public func accepterServeur(_ id: Saisie.ID) throws {
        try modifier { etat in
            guard let rang = etat.saisies.firstIndex(where: { $0.id == id && $0.demandeUneAction }) else { return }
            let ancienne = etat.saisies.remove(at: rang)
            guard ancienne.etat == .conflit, let serveur = ancienne.valeurServeur, let version = serveur.version,
                  let contenu = serveur.contenu(comme: ancienne.contenu)
            else { return }
            etat.saisies.append(Saisie(
                id: UUID(), proprietaire: ancienne.proprietaire, contenu: contenu,
                eleve: ancienne.eleve, sujet: ancienne.sujet, saisieLe: horloge(), versionDeBase: version
            ))
        }
    }

    /// Renvoie la valeur locale en s'appuyant sur la version du serveur, que l'utilisateur a
    /// vue. Le serveur vérifie encore les droits et les verrous.
    /// - Parameter motif: exigé si l'appel a été validé entre-temps : c'est alors une correction.
    public func renvoyer(_ id: Saisie.ID, motif: String? = nil) throws {
        try modifier { etat in
            guard let rang = etat.saisies.firstIndex(where: { $0.id == id && $0.demandeUneAction }) else { return }
            let ancienne = etat.saisies.remove(at: rang)
            etat.saisies.append(Saisie(
                id: UUID(), proprietaire: ancienne.proprietaire,
                contenu: motif.map(ancienne.contenu.motivee) ?? ancienne.contenu,
                eleve: ancienne.eleve, sujet: ancienne.sujet, saisieLe: ancienne.saisieLe,
                versionDeBase: ancienne.valeurServeur?.version ?? ancienne.versionDeBase
            ))
        }
    }

    public func reessayer(transmission id: TransmissionAppel.ID) throws {
        try modifier { etat in
            guard let rang = etat.transmissions.firstIndex(where: { $0.id == id }) else { return }
            etat.transmissions[rang].estRefusee = false
            etat.transmissions[rang].codeErreur = nil
        }
    }

    public func abandonner(transmission id: TransmissionAppel.ID) throws {
        try modifier { $0.transmissions.removeAll { $0.id == id } }
    }

    /// L'écran vient de recharger ces valeurs depuis le serveur : les copies envoyées avant
    /// cette lecture ne servent plus.
    public func oublierSynchronisees(prefixe: String, avant lecture: Date) throws {
        try modifier { etat in
            etat.saisies.removeAll { saisie in
                saisie.etat == .synchronisee && saisie.cle.hasPrefix(prefixe)
                    && (saisie.synchroniseeLe ?? .distantPast) <= lecture
            }
        }
    }

    // MARK: Envoi (utilisé par le moteur)

    /// Prochain lot à envoyer, dans l'ordre de saisie, avec au plus une saisie par clé.
    func prendreLot(maximum: Int) throws -> [Saisie] {
        var cles = Set<String>()
        var rangs: [Int] = []
        for (rang, saisie) in etat.saisies.enumerated() where saisie.resteAEnvoyer {
            // Une valeur plus récente attend le résultat de la précédente pour connaître sa version.
            guard cles.insert(saisie.cle).inserted, saisie.etat == .enAttente else { continue }
            rangs.append(rang)
            if rangs.count == maximum { break }
        }
        guard !rangs.isEmpty else { return [] }
        try modifier { etat in
            for rang in rangs {
                etat.saisies[rang].etat = .enCours
                etat.saisies[rang].tentatives += 1
            }
        }
        return rangs.map { etat.saisies[$0] }
    }

    func remettreEnAttente(_ ids: Set<UUID>, code: CodeErreur?) throws {
        try modifier { etat in
            for rang in etat.saisies.indices where ids.contains(etat.saisies[rang].id) && etat.saisies[rang].etat == .enCours {
                etat.saisies[rang].etat = .enAttente
                etat.saisies[rang].codeErreur = code
            }
        }
    }

    func appliquer(_ resultats: [ResultatPush], lot: [Saisie]) throws {
        let parId = Dictionary(resultats.map { ($0.clientMutationId, $0) }, uniquingKeysWith: { premier, _ in premier })
        let maintenant = horloge()
        try modifier { etat in
            for envoyee in lot {
                guard let rang = etat.saisies.firstIndex(where: { $0.id == envoyee.id }) else { continue }
                guard let resultat = parId[envoyee.id], resultat.status != .inconnu else {
                    // Pas de réponse pour cette saisie : elle reste à envoyer.
                    etat.saisies[rang].etat = .enAttente
                    continue
                }
                switch resultat.status {
                case .applied, .duplicate:
                    self.marquerSynchronisee(rang, version: resultat.version, le: maintenant, dans: &etat)
                case .conflict:
                    let valeur = resultat.server
                    if let valeur, valeur.correspond(a: envoyee.contenu) {
                        self.marquerSynchronisee(rang, version: valeur.version ?? resultat.version, le: maintenant, dans: &etat)
                    } else {
                        etat.saisies[rang].etat = .conflit
                        etat.saisies[rang].codeErreur = resultat.code
                        etat.saisies[rang].valeurServeur = valeur
                        if valeur?.version == nil { etat.saisies[rang].valeurServeur?.version = resultat.version }
                    }
                case .rejected, .inconnu:
                    etat.saisies[rang].etat = .refusee
                    etat.saisies[rang].codeErreur = resultat.code
                    etat.saisies[rang].valeurServeur = resultat.server
                }
            }
            // Une valeur plus récente remplace celle qui vient d'être réglée, quel que soit son sort.
            for envoyee in lot {
                guard let suivante = etat.saisies.last(where: { $0.cle == envoyee.cle }), suivante.id != envoyee.id else { continue }
                etat.saisies.removeAll { $0.id == envoyee.id && !$0.resteAEnvoyer }
            }
        }
    }

    private func marquerSynchronisee(_ rang: Int, version: Int?, le date: Date, dans etat: inout EtatFile) {
        let cle = etat.saisies[rang].cle
        let id = etat.saisies[rang].id
        etat.saisies[rang].etat = .synchronisee
        etat.saisies[rang].synchroniseeLe = date
        etat.saisies[rang].versionDeBase = version ?? etat.saisies[rang].versionDeBase
        etat.saisies[rang].codeErreur = nil
        etat.saisies[rang].valeurServeur = nil
        guard let version else { return }
        // La saisie suivante de la même clé s'appuie sur la version que nous venons de créer.
        for suivante in etat.saisies.indices where etat.saisies[suivante].cle == cle
            && etat.saisies[suivante].id != id && etat.saisies[suivante].resteAEnvoyer {
            etat.saisies[suivante].versionDeBase = version
        }
    }

    /// Clôtures dont toutes les saisies ont été acceptées.
    func transmissionsPretes() -> [TransmissionAppel] {
        etat.transmissions.filter { transmission in
            !transmission.estRefusee && !etat.saisies.contains { saisie in
                guard case .presence(let presence) = saisie.contenu else { return false }
                return presence.seance == transmission.seance && saisie.etat != .synchronisee
            }
        }
    }

    /// Le serveur tient l'appel pour validé. Une présence changée pendant cet envoi corrige donc un appel
    /// validé : elle attend son motif au lieu de partir sans.
    func terminer(transmission id: TransmissionAppel.ID) throws {
        try modifier { etat in
            guard let rang = etat.transmissions.firstIndex(where: { $0.id == id }) else { return }
            let seance = etat.transmissions.remove(at: rang).seance
            if !etat.estValidee(seance) { etat.validees = (etat.validees ?? []) + [seance] }
            for rang in etat.saisies.indices where etat.saisies[rang].etat == .enAttente {
                guard case .presence(let presence) = etat.saisies[rang].contenu, presence.seance == seance, presence.reason == nil
                else { continue }
                etat.saisies[rang].etat = .refusee
                etat.saisies[rang].codeErreur = .motifManquant
            }
        }
    }

    func signalerEchec(transmission id: TransmissionAppel.ID, code: CodeErreur?, definitif: Bool) throws {
        try modifier { etat in
            guard let rang = etat.transmissions.firstIndex(where: { $0.id == id }) else { return }
            etat.transmissions[rang].codeErreur = code
            etat.transmissions[rang].estRefusee = definitif
        }
    }

    func noterSynchronisation() throws {
        let maintenant = horloge()
        try modifier { $0.derniereSynchronisation = maintenant }
    }

    /// Efface tout, y compris les saisies non envoyées (déconnexion, changement d'établissement).
    public func vider() throws {
        try stockage.toutSupprimer()
        etat = EtatFile()
        publier()
    }

    private func modifier(_ transformation: (inout EtatFile) throws -> Void) throws {
        var suivant = etat
        try transformation(&suivant)
        guard suivant != etat else { return }
        try stockage.ecrire(try CodageJson.encoder(suivant), nom: Self.fichier)
        etat = suivant
        publier()
    }

    private func publier() {
        for abonne in abonnes.values { abonne.yield(etat) }
    }
}
