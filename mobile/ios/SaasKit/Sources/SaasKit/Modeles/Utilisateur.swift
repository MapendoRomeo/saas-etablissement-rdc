import Foundation

/// `GET /api/v1/me` : identité, droits et contexte scolaire de la session. Sert à n'afficher
/// que les sections utiles ; le serveur revérifie chaque accès.
public struct ProfilUtilisateur: Decodable, Equatable, Sendable {
    public struct Compte: Decodable, Equatable, Sendable {
        public let id: UUID
        public let email: String
    }

    public struct Ecole: Decodable, Equatable, Sendable {
        public let id: UUID
        public let name: String
        public let baseCurrency: String?
        public let timezone: String?

        /// Le pays a deux fuseaux : à Lubumbashi, le cours en ce moment n'est pas celui de Kinshasa.
        public var fuseau: TimeZone { timezone.flatMap(TimeZone.init(identifier:)) ?? FormatDate.fuseau }
    }

    public struct Role: Decodable, Equatable, Hashable, Sendable {
        public let kind: String
        public let code: String
        public let name: String
    }

    public struct Profils: Decodable, Equatable, Sendable {
        public let teacherId: UUID?
        public let studentId: UUID?
        public let guardianId: UUID?
        public let employeeId: UUID?
    }

    public let user: Compte
    public let tenant: Ecole
    public let isOwner: Bool
    public let roles: [Role]
    public let permissions: Set<String>
    /// Parmi elles, celles qui ne valent que pour certaines classes ; absent d'un profil gardé par une version antérieure.
    public let limitedPermissions: Set<String>?
    /// Modules souscrits par l'école ; absent d'un profil gardé par une version antérieure.
    public let modules: Set<String>?
    public let person: ReferencePersonne?
    public let profiles: Profils
    public let currentYear: Annee?
    public let periods: [Periode]

    /// Le propriétaire détient tous les droits de son établissement, jamais ceux de la plateforme.
    public func peut(_ permission: String) -> Bool {
        permissions.contains(permission) || (isOwner && !permission.hasPrefix("saas."))
    }

    /// Une école n'ouvre que les modules de son abonnement.
    public func aLeModule(_ module: String) -> Bool { modules?.contains(module) ?? true }

    /// Un rôle garde ses droits quand l'école n'a pas le module qui les sert : le serveur refuserait alors.
    public func peut(_ permission: String, module: String) -> Bool { peut(permission) && aLeModule(module) }

    public func aLeRole(_ codes: String...) -> Bool {
        roles.contains { $0.kind == "system" && codes.contains($0.code) }
    }

    /// Personne liée au compte, sinon l'adresse e-mail.
    public var nomAffiche: String { person?.displayName ?? user.email }

    public var libelleRoles: String { roles.map(\.name).joined(separator: ", ") }

    /// Périodes de saisie : les périodes sans subdivision, ou les subdivisions elles-mêmes.
    public var periodesDeSaisie: [Periode] {
        let parents = Set(periods.compactMap(\.parentPeriodId))
        return periods.filter { !parents.contains($0.id) }
    }
}

public struct Annee: Decodable, Equatable, Identifiable, Sendable {
    public let id: UUID
    public let name: String
    public let status: String?
}

public struct Periode: Codable, Equatable, Hashable, Identifiable, Sendable {
    public let id: UUID
    public let name: String
    public let status: String?
    public let parentPeriodId: UUID?

    public var estOuverte: Bool { status == "open" }
}

/// Session ouverte sur un appareil (`GET /api/v1/auth/sessions`).
public struct SessionAppareil: Decodable, Equatable, Identifiable, Sendable {
    public let id: UUID
    public let current: Bool
    public let device: String
    public let ipAddress: String?
    public let createdAt: Date?
    public let lastActivityAt: Date?
    public let tenant: Etablissement
}
