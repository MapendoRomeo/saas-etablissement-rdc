import Foundation

/// Ce à quoi un document se rattache, sous son nom dans l'API (contrats-modules § 4.11).
public enum EntiteDeDocument: String, ValeurOuverte, CaseIterable, Hashable, Sendable {
    case eleve = "student"
    case classe = "class"
    case employe = "employee"
    case etablissement = "school"
    case contrat = "contract"
    case depense = "expense"
    case justificatif = "justification"
    case paiement = "payment"
    case remise = "discount"
    case inconnu

    public var libelle: String {
        switch self {
        case .eleve: return "Élève"
        case .classe: return "Classe"
        case .employe: return "Personnel"
        case .etablissement: return "Établissement"
        case .contrat: return "Contrat"
        case .depense: return "Dépense"
        case .justificatif: return "Justificatif d’absence"
        case .paiement: return "Paiement"
        case .remise: return "Remise"
        case .inconnu: return "Autre"
        }
    }

    /// Celles que la personne choisit elle-même ; une dépense ou un contrat reçoit ses pièces sur le site.
    public static let auChoix: [EntiteDeDocument] = [.eleve, .classe, .employe, .etablissement]

    /// Droits sans lesquels la recherche, ou le dépôt lui-même, serait refusé. L'annuaire du personnel n'ouvre pas ses
    /// dossiers : il faut aussi lire les contrats (`condition_acces`, module-document).
    var droits: [String] {
        switch self {
        case .eleve: return ["student.read"]
        case .classe: return ["academic.class.read"]
        case .employe: return ["employee.read", "contract.read"]
        default: return []
        }
    }

    /// Droit qui ouvre une pièce « Réservée » de cette entité (`permission_sensible`, module-document) : sans lui,
    /// le serveur refuserait le dépôt d'un document que son auteur ne pourrait pas relire.
    var reserve: String {
        switch self {
        case .eleve: return "student.update"
        case .classe: return "academic.class.manage"
        case .employe: return "employee.update"
        default: return "tenant.settings.update"
        }
    }
}

/// Qui lit un document.
public enum AccesAuDocument: String, ValeurOuverte, Hashable, Sendable {
    case equipe = "staff"
    case famille = "family"
    case reserve = "restricted"
    case inconnu
}

/// `GET /documents` : un document déposé, tel que le compte a le droit de le voir.
public struct DocumentDepose: Decodable, Equatable, Identifiable, Sendable {
    /// État de l'analyse, calculé par le serveur.
    public enum Etat: String, ValeurOuverte, Sendable {
        case nonRecu = "awaiting_upload"
        case enAnalyse = "pending"
        case sansAntivirus = "unavailable"
        case analyseEchouee = "failed"
        case disponible = "clean"
        case infecte = "infected"
        case refuse = "rejected"
        case inconnu
    }

    public struct Analyse: Decodable, Equatable, Sendable {
        public let state: Etat
        /// Phrase du serveur : seule à dire pourquoi un fichier est refusé.
        public let message: String?
    }

    public struct Rattachement: Decodable, Equatable, Sendable {
        public let type: EntiteDeDocument
        public let id: UUID?
        public let label: String?
    }

    public let id: UUID
    public let title: String
    public let categoryLabel: String?
    public let originalFilename: String?
    public let sizeBytes: Int?
    public let accessLevel: AccesAuDocument
    /// Identité, santé, contrat, salaires ; absent d'un serveur plus ancien.
    public let sensitive: Bool?
    public let scan: Analyse
    public let owner: Rattachement
    public let createdAt: Date
    public let canDownload: Bool
    public let canRescan: Bool?

    /// Cadenas « Réservé » : une pièce d'identité partagée avec la famille l'est aussi, l'équipe ne la lit pas.
    public var estReserve: Bool { accessLevel == .reserve || sensitive == true }

    /// « Élève : Mukendi Kabeya Jean », « Établissement »
    public var rattachement: String {
        guard let nom = owner.label, !nom.isEmpty else { return owner.type.libelle }
        return owner.type.libelle + espaceInsecable + ": " + nom
    }

    public var libelleEtat: String {
        switch scan.state {
        case .nonRecu: return "Envoi non terminé"
        case .enAnalyse: return "Analyse en cours"
        case .sansAntivirus: return "Analyse en attente"
        case .analyseEchouee: return "Analyse échouée"
        case .disponible: return "Disponible"
        case .infecte: return "Bloqué"
        case .refuse: return "Refusé"
        case .inconnu: return "État inconnu"
        }
    }

    /// Pourquoi il ne s'ouvre pas ; `nil` quand il s'ouvre.
    public var motif: String? {
        scan.state == .disponible ? nil : scan.message?.replacingOccurrences(of: "'", with: "’")
    }
}

/// `GET /documents/settings` : ce que le serveur accepte, et les types ouverts à ce compte.
public struct ReglagesDocuments: Decodable, Equatable, Sendable {
    public struct Categorie: Decodable, Equatable, Hashable, Identifiable, Sendable {
        public let code: String
        public let label: String
        /// Vide : vaut pour toutes les entités.
        public let ownerTypes: [String]
        /// Toujours réservée ; absent d'un serveur plus ancien.
        public let sensitive: Bool?

        public var id: String { code }
    }

    public let maxSizeBytes: Int
    public let categories: [Categorie]
    public let storageAvailable: Bool
    public let scannerAvailable: Bool

    public func categories(pour entite: EntiteDeDocument) -> [Categorie] {
        categories.filter { $0.ownerTypes.isEmpty || $0.ownerTypes.contains(entite.rawValue) }
    }
}

/// Filtres de la liste ; le serveur cherche, l'application ne trie rien.
public struct FiltreDocuments: Equatable, Sendable {
    public var recherche = ""
    /// Code du type de document.
    public var categorie: String?
    public var entite: EntiteDeDocument?
    /// Dossier d'une seule personne, ou d'une seule classe.
    public var sujet: UUID?

    public init(recherche: String = "", categorie: String? = nil, entite: EntiteDeDocument? = nil, sujet: UUID? = nil) {
        self.recherche = recherche
        self.categorie = categorie
        self.entite = entite
        self.sujet = sujet
    }

    /// Une liste vide s'explique alors par ce que la personne a demandé.
    public var estActif: Bool { !recherche.isEmpty || categorie != nil || (entite != nil && sujet == nil) }
}

/// À qui, ou à quoi, un nouveau document se rattache.
public struct SujetDeDocument: Equatable, Hashable, Identifiable, Sendable {
    public let entite: EntiteDeDocument
    /// Absent pour l'établissement entier.
    public let id: UUID?
    public let nom: String

    public init(entite: EntiteDeDocument, id: UUID?, nom: String) {
        self.entite = entite
        self.id = id
        self.nom = nom
    }

    public init(_ eleve: ReferenceEleve) {
        self.init(entite: .eleve, id: eleve.id, nom: eleve.displayName)
    }

    public static let etablissement = SujetDeDocument(entite: .etablissement, id: nil, nom: "Tout l’établissement")
}

/// `GET /staff/employees` : un membre du personnel trouvé par la recherche.
public struct EmployeTrouve: Decodable, Equatable, Identifiable, Sendable {
    public let id: UUID
    public let displayName: String
    public let employeeNumber: String?
}

/// Résultat d'une recherche, prêt à recevoir un document.
public struct SujetsTrouves: Equatable, Sendable {
    public struct Ligne: Equatable, Sendable {
        public let sujet: SujetDeDocument
        /// Ce qui distingue deux homonymes : classe et matricule, numéro de l'employé.
        public let detail: String?
    }

    public let lignes: [Ligne]
    public let total: Int

    @Sendable init(_ page: Page<EleveTrouve>) {
        lignes = page.items.map { Ligne(sujet: SujetDeDocument($0.reference), detail: $0.detail) }
        total = page.total
    }

    @Sendable init(_ page: Page<EmployeTrouve>) {
        lignes = page.items.map { Ligne(sujet: SujetDeDocument(entite: .employe, id: $0.id, nom: $0.displayName), detail: $0.employeeNumber) }
        total = page.total
    }

    init(_ classes: [Classe], recherche: String) {
        lignes = classes
            .filter { recherche.isEmpty || $0.displayName.localizedStandardContains(recherche) }
            .map { classe in
                Ligne(
                    sujet: SujetDeDocument(entite: .classe, id: classe.id, nom: classe.displayName),
                    detail: classe.studentCount.map { Pluriel.texte($0, "élève") }
                )
            }
        total = lignes.count
    }
}

extension ProfilUtilisateur {
    /// Un rôle de l'équipe, fourni ou créé par l'école : un parent et un élève ont aussi `document.read`, pour
    /// ce que l'école partage avec eux.
    public var estDuPersonnel: Bool {
        isOwner || roles.contains { $0.kind != "system" || !["PARENT", "ELEVE"].contains($0.code) }
    }

    /// Le personnel dépose ; le serveur revérifie l'élève, sa classe et le type du document.
    /// - Parameter sujet: dossier déjà ouvert ; `nil` : la personne le choisira.
    public func deposeDesDocuments(pour sujet: SujetDeDocument? = nil) -> Bool {
        guard estDuPersonnel, peut("document.upload", module: "documents") else { return false }
        return sujet.map { sujetsDeDocument.contains($0.entite) } ?? !sujetsDeDocument.isEmpty
    }

    /// Ce à quoi ce compte peut rattacher un document.
    public var sujetsDeDocument: [EntiteDeDocument] {
        // Un rôle limité à certaines classes ne dépose ni pour toute l'école, ni au dossier d'un membre du personnel.
        let limite = limitedPermissions?.contains("document.upload") == true
        return EntiteDeDocument.auChoix.filter { entite in
            entite.droits.allSatisfy(peut) && !(limite && (entite == .etablissement || entite == .employe))
        }
    }

    /// Qui pourra lire un document de cette entité, au choix de qui le dépose.
    public func acces(pour entite: EntiteDeDocument) -> [AccesAuDocument] {
        var acces: [AccesAuDocument] = [.equipe]
        if entite == .eleve || entite == .classe { acces.append(.famille) }
        if peut(entite.reserve) { acces.append(.reserve) }
        return acces
    }
}
