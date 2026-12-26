import Foundation

/// Où en est la saisie affichée sur une ligne.
public enum SuiviLigne: Equatable, Sendable {
    case aucun
    case enAttente
    case synchronise(Date)
    case conflit
    case refuse(CodeErreur?)

    init(_ saisie: Saisie?) {
        guard let saisie else {
            self = .aucun
            return
        }
        switch saisie.etat {
        case .enAttente, .enCours: self = .enAttente
        case .synchronisee: self = .synchronise(saisie.synchroniseeLe ?? saisie.saisieLe)
        case .conflit: self = .conflit
        case .refusee: self = .refuse(saisie.codeErreur)
        }
    }
}

/// Appel en cours de saisie : la feuille du serveur (ou la liste de classe hors ligne),
/// recouverte par les saisies locales, puis par les gestes non encore enregistrés.
public struct AppelEnCours: Equatable, Sendable {
    public struct Valeur: Equatable, Sendable {
        public var statut: StatutPresence?
        public var minutesRetard: Int?
        public var remarque: String?
    }

    public struct Ligne: Equatable, Identifiable, Sendable {
        public let id: UUID
        public let eleve: ReferenceEleve
        public fileprivate(set) var valeur: Valeur
        public fileprivate(set) var suivi: SuiviLigne
        fileprivate var enregistree: Valeur
        fileprivate var versionServeur: Int?

        public var estModifiee: Bool { valeur != enregistree }
    }

    public struct Compteurs: Equatable, Sendable {
        public var presents = 0
        public var absents = 0
        public var retards = 0
        public var justifies = 0
        public var sansStatut = 0

        public var total: Int { presents + absents + retards + justifies + sansStatut }
        public var estComplet: Bool { sansStatut == 0 && total > 0 }
    }

    public let seance: SeanceAppel
    public private(set) var lignes: [Ligne]
    private var avantRemplissage: [UUID: Valeur]?

    public init(seance: SeanceAppel, feuille: [FeuilleAppel.Ligne], file: EtatFile) {
        self.seance = seance
        lignes = feuille.map { ligne in
            let saisie = file.derniere(Self.cle(seance, ligne.enrollmentId))
            var valeur = Valeur(statut: ligne.status, minutesRetard: ligne.minutesLate, remarque: ligne.note)
            if let saisie, case .presence(let presence) = saisie.contenu {
                valeur = Valeur(statut: presence.status, minutesRetard: presence.minutesLate, remarque: presence.note)
            }
            return Ligne(
                id: ligne.enrollmentId, eleve: ligne.student, valeur: valeur, suivi: SuiviLigne(saisie),
                enregistree: valeur, versionServeur: ligne.version
            )
        }
    }

    static func cle(_ seance: SeanceAppel, _ inscription: UUID) -> String {
        ContenuSaisie.presence(SaisiePresence(seance: seance, enrollmentId: inscription, status: .present)).cle
    }

    /// Préfixe commun à toutes les saisies de la séance.
    public var prefixe: String { "presence/" + seance.cle + "/" }

    public var compteurs: Compteurs {
        lignes.reduce(into: Compteurs()) { compteurs, ligne in
            switch ligne.valeur.statut {
            case .present: compteurs.presents += 1
            case .absent: compteurs.absents += 1
            case .retard: compteurs.retards += 1
            case .justifie: compteurs.justifies += 1
            case nil: compteurs.sansStatut += 1
            }
        }
    }

    public var estModifie: Bool { lignes.contains(where: \.estModifiee) }

    public var nombreDeChangements: Int { lignes.filter(\.estModifiee).count }

    public mutating func definir(_ statut: StatutPresence, pour id: UUID) {
        guard let rang = lignes.firstIndex(where: { $0.id == id }) else { return }
        lignes[rang].valeur.statut = statut
        if statut != .retard { lignes[rang].valeur.minutesRetard = nil }
        avantRemplissage = nil
    }

    /// Bornes de l'API : de 1 à 480 minutes ; zéro efface la durée.
    public mutating func definirRetard(minutes: Int?, pour id: UUID) {
        guard let rang = lignes.firstIndex(where: { $0.id == id }), lignes[rang].valeur.statut == .retard else { return }
        lignes[rang].valeur.minutesRetard = minutes.flatMap { $0 <= 0 ? nil : min($0, 480) }
    }

    public mutating func definirRemarque(_ texte: String, pour id: UUID) {
        guard let rang = lignes.firstIndex(where: { $0.id == id }) else { return }
        let nettoye = texte.trimmingCharacters(in: .whitespacesAndNewlines)
        lignes[rang].valeur.remarque = nettoye.isEmpty ? nil : String(nettoye.prefix(500))
    }

    /// Marque présents les élèves encore sans statut ; les absents déjà notés ne changent pas.
    public mutating func marquerLesAutresPresents() {
        guard compteurs.sansStatut > 0 else { return }
        avantRemplissage = Dictionary(uniqueKeysWithValues: lignes.filter { $0.valeur.statut == nil }.map { ($0.id, $0.valeur) })
        for rang in lignes.indices where lignes[rang].valeur.statut == nil {
            lignes[rang].valeur.statut = .present
        }
    }

    public var peutAnnulerRemplissage: Bool { avantRemplissage != nil }

    public mutating func annulerRemplissage() {
        guard let avant = avantRemplissage else { return }
        for rang in lignes.indices {
            if let valeur = avant[lignes[rang].id] { lignes[rang].valeur = valeur }
        }
        avantRemplissage = nil
    }

    /// Bornes de l'API pour le motif d'une correction.
    public static let longueursDeMotif = 3...500

    /// Motif nettoyé ; `nil` s'il est trop court pour expliquer quoi que ce soit.
    public static func motif(_ saisi: String) -> String? {
        let texte = String(saisi.trimmingCharacters(in: .whitespacesAndNewlines).prefix(longueursDeMotif.upperBound))
        return texte.count >= longueursDeMotif.lowerBound ? texte : nil
    }

    /// Revient aux valeurs enregistrées.
    public mutating func abandonnerLesChangements() {
        for rang in lignes.indices { lignes[rang].valeur = lignes[rang].enregistree }
        avantRemplissage = nil
    }

    /// Saisies à mettre en file : uniquement ce qui a changé.
    /// - Parameter motif: exigé pour corriger un appel déjà validé.
    public func aEnregistrer(motif: String? = nil) -> [FileSaisies.Nouvelle] {
        lignes.filter(\.estModifiee).compactMap { ligne in
            guard let statut = ligne.valeur.statut else { return nil }
            return FileSaisies.Nouvelle(
                contenu: .presence(SaisiePresence(
                    seance: seance, enrollmentId: ligne.id, status: statut,
                    minutesLate: ligne.valeur.minutesRetard, note: ligne.valeur.remarque, reason: motif
                )),
                versionDeBase: ligne.versionServeur,
                eleve: ligne.eleve.displayName
            )
        }
    }

    /// Met à jour le suivi d'après la file sans toucher aux gestes en cours.
    public mutating func actualiser(_ file: EtatFile) {
        for rang in lignes.indices {
            let saisie = file.derniere(Self.cle(seance, lignes[rang].id))
            lignes[rang].suivi = SuiviLigne(saisie)
            guard let saisie, case .presence(let presence) = saisie.contenu else { continue }
            let enregistree = Valeur(statut: presence.status, minutesRetard: presence.minutesLate, remarque: presence.note)
            if lignes[rang].valeur == lignes[rang].enregistree { lignes[rang].valeur = enregistree }
            lignes[rang].enregistree = enregistree
        }
    }
}
