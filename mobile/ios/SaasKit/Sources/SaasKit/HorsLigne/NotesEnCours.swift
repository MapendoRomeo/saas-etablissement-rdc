import Foundation

/// Grille de notes en cours de saisie. Une saisie hors barème reste visible telle quelle :
/// elle est signalée, jamais effacée ni envoyée (direction-artistique § 8.6).
public struct NotesEnCours: Equatable, Sendable {
    public struct Ligne: Equatable, Identifiable, Sendable {
        public let id: UUID
        public let eleve: ReferenceEleve
        public fileprivate(set) var texte: String
        public fileprivate(set) var estAbsent: Bool
        /// Lu par le personnel, et par la famille une fois la note publiée.
        public fileprivate(set) var commentaire: String?
        public fileprivate(set) var suivi: SuiviLigne
        fileprivate var enregistre: Valeur
        fileprivate var versionServeur: Int?
    }

    fileprivate struct Valeur: Equatable, Sendable {
        var note: Decimal?
        var estAbsent: Bool
        var commentaire: String?
    }

    public enum Controle: Equatable, Sendable {
        case manquante
        case valide(Decimal)
        case absent
        case invalide(String)
    }

    public let evaluationId: UUID
    public let maximum: Decimal
    public private(set) var lignes: [Ligne]

    public init(grille: GrilleNotes, file: EtatFile) {
        evaluationId = grille.evaluation.id
        maximum = grille.evaluation.maxScore.valeur
        let evaluation = grille.evaluation.id
        lignes = grille.marks.map { ligne in
            let saisie = file.derniere(Self.cle(evaluation, ligne.enrollmentId))
            var valeur = Valeur(note: ligne.score?.valeur, estAbsent: ligne.isAbsent, commentaire: Self.nettoyer(ligne.comment))
            if let saisie, case .note(let note) = saisie.contenu { valeur = Self.valeur(note) }
            return Ligne(
                id: ligne.enrollmentId, eleve: ligne.student,
                texte: valeur.note.map(FormatNote.texte) ?? "", estAbsent: valeur.estAbsent, commentaire: valeur.commentaire,
                suivi: SuiviLigne(saisie), enregistre: valeur, versionServeur: ligne.version
            )
        }
    }

    private static func valeur(_ note: SaisieNote) -> Valeur {
        Valeur(note: note.score?.valeur, estAbsent: note.isAbsent, commentaire: nettoyer(note.comment))
    }

    /// Limite de l'API : 500 caractères. Un commentaire vide n'en est pas un.
    private static func nettoyer(_ commentaire: String?) -> String? {
        let texte = (commentaire ?? "").trimmingCharacters(in: .whitespacesAndNewlines).prefix(500)
        return texte.isEmpty ? nil : String(texte)
    }

    static func cle(_ evaluation: UUID, _ inscription: UUID) -> String {
        ContenuSaisie.note(SaisieNote(evaluationId: evaluation, enrollmentId: inscription, score: nil, isAbsent: false)).cle
    }

    public var prefixe: String { "note/" + evaluationId.texteApi + "/" }

    public mutating func definir(_ texte: String, pour id: UUID) {
        guard let rang = lignes.firstIndex(where: { $0.id == id }) else { return }
        lignes[rang].texte = texte
        if !texte.isEmpty { lignes[rang].estAbsent = false }
    }

    public mutating func definirAbsent(_ absent: Bool, pour id: UUID) {
        guard let rang = lignes.firstIndex(where: { $0.id == id }) else { return }
        lignes[rang].estAbsent = absent
        if absent { lignes[rang].texte = "" }
    }

    public mutating func definirCommentaire(_ commentaire: String, pour id: UUID) {
        guard let rang = lignes.firstIndex(where: { $0.id == id }) else { return }
        lignes[rang].commentaire = Self.nettoyer(commentaire)
    }

    public func controle(_ ligne: Ligne) -> Controle {
        if ligne.estAbsent { return .absent }
        if ligne.texte.trimmingCharacters(in: .whitespaces).isEmpty { return .manquante }
        guard let note = FormatNote.analyser(ligne.texte) else { return .invalide("Saisissez un nombre, par exemple 14,5.") }
        guard note <= maximum else {
            return .invalide("La note doit être comprise entre 0 et \(FormatNote.texte(maximum)).")
        }
        // Le serveur conserve deux décimales : au-delà, il arrondirait sans le dire.
        guard Self.aDeuxDecimalesAuPlus(note) else { return .invalide("Deux décimales au maximum.") }
        return .valide(note)
    }

    static func aDeuxDecimalesAuPlus(_ valeur: Decimal) -> Bool {
        var source = valeur
        var arrondi = Decimal()
        NSDecimalRound(&arrondi, &source, 2, .plain)
        return arrondi == valeur
    }

    public var nombreSaisies: Int {
        lignes.filter { ligne in
            switch controle(ligne) {
            case .valide, .absent: return true
            case .manquante, .invalide: return false
            }
        }.count
    }

    public var nombreManquantes: Int { lignes.filter { controle($0) == .manquante }.count }

    public var nombreInvalides: Int {
        lignes.filter { if case .invalide = controle($0) { return true } else { return false } }.count
    }

    public var premiereInvalide: Ligne? {
        lignes.first { if case .invalide = controle($0) { return true } else { return false } }
    }

    public var estModifiee: Bool { lignes.contains { valeur($0).map { $0 != $1 } ?? true } }

    /// `nil` si la saisie est invalide ; sinon la valeur saisie et la valeur enregistrée.
    private func valeur(_ ligne: Ligne) -> (Valeur, Valeur)? {
        let (note, absent): (Decimal?, Bool)
        switch controle(ligne) {
        case .invalide: return nil
        case .manquante: (note, absent) = (nil, false)
        case .absent: (note, absent) = (nil, true)
        case .valide(let valide): (note, absent) = (valide, false)
        }
        return (Valeur(note: note, estAbsent: absent, commentaire: ligne.commentaire), ligne.enregistre)
    }

    /// Notes à mettre en file : valides et modifiées. Une note effacée est envoyée comme telle.
    public var aEnregistrer: [FileSaisies.Nouvelle] {
        lignes.compactMap { ligne in
            guard let (nouvelle, ancienne) = valeur(ligne), nouvelle != ancienne else { return nil }
            return FileSaisies.Nouvelle(
                contenu: .note(SaisieNote(
                    evaluationId: evaluationId, enrollmentId: ligne.id,
                    score: nouvelle.note.map(Decimale.init), isAbsent: nouvelle.estAbsent, comment: nouvelle.commentaire
                )),
                versionDeBase: ligne.versionServeur,
                eleve: ligne.eleve.displayName
            )
        }
    }

    public mutating func actualiser(_ file: EtatFile) {
        for rang in lignes.indices {
            let saisie = file.derniere(Self.cle(evaluationId, lignes[rang].id))
            lignes[rang].suivi = SuiviLigne(saisie)
            if let saisie, case .note(let note) = saisie.contenu { lignes[rang].enregistre = Self.valeur(note) }
        }
    }
}
