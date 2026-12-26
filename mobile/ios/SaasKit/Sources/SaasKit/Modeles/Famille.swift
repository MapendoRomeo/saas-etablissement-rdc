import Foundation

/// `GET /family/children` : un enfant dont le lien est actif et vérifié.
public struct Enfant: Decodable, Equatable, Identifiable, Sendable {
    public struct Alertes: Decodable, Equatable, Sendable {
        public let absences30Jours: Int
        /// Part de ces absences relevée cours par cours.
        public let coursManques30Jours: Int
        public let retards30Jours: Int
        public let bulletinsNonLus: Int
        /// `nil` quand le compte n'a pas à connaître la situation financière (élève).
        public let facturesEnRetard: Int?

        public init(from decoder: Decoder) throws {
            // Lu comme dictionnaire : la conversion automatique de « absences_30d » en nom de
            // propriété diffère selon la version du système.
            let valeurs = try decoder.singleValueContainer().decode([String: Int?].self)
            absences30Jours = (valeurs["absences_30d"] ?? nil) ?? 0
            coursManques30Jours = (valeurs["absent_lessons_30d"] ?? nil) ?? 0
            retards30Jours = (valeurs["late_30d"] ?? nil) ?? 0
            bulletinsNonLus = (valeurs["unread_report_cards"] ?? nil) ?? 0
            facturesEnRetard = valeurs["overdue_invoices"] ?? nil
        }
    }

    /// Absences non justifiées des trente derniers jours.
    public var absences: TotalAbsences? {
        alerts.map { TotalAbsences($0.absences30Jours, dontCours: $0.coursManques30Jours, .nonJustifiees) }
    }

    public struct Solde: Decodable, Equatable, Identifiable, Sendable {
        public let currency: String
        public let balanceMinor: Int64
        public let overdueMinor: Int64

        public var id: String { currency }
        public var montant: Montant { Montant(unitesMineures: balanceMinor, devise: currency) }
        public var enRetard: Montant { Montant(unitesMineures: overdueMinor, devise: currency) }
    }

    public let student: ReferenceEleve
    public let classe: ReferenceClasse?
    public let relationshipType: String?
    public let year: ReferenceNommee?
    public let alerts: Alertes?
    public let latestReportCard: Bulletin?
    /// Un solde par devise, jamais additionnés ; `nil` si les finances ne sont pas accessibles.
    public let balances: [Solde]?

    enum CodingKeys: String, CodingKey {
        case student, relationshipType, year, alerts, latestReportCard, balances
        case classe = "class"
    }

    public var id: UUID { student.id }
    public var financesAccessibles: Bool { balances != nil || alerts?.facturesEnRetard != nil }
}

/// `GET /family/children/{id}/marks` : notes publiées uniquement.
public struct NotesEnfant: Decodable, Equatable, Sendable {
    public let periods: [Periode]
    public let subjects: [Matiere]

    public struct Matiere: Decodable, Equatable, Identifiable, Sendable {
        public let subject: ReferenceNommee
        public let coefficient: Decimale?
        public let teacher: Libelle?
        public let evaluations: [Note]

        public var id: UUID { subject.id }
    }

    public struct Note: Decodable, Equatable, Identifiable, Sendable {
        public let id: UUID
        public let title: String
        public let category: Libelle?
        public let date: JourCalendaire?
        public let score: Decimale?
        public let maxScore: Decimale
        public let isAbsent: Bool?
        public let comment: String?

        public var texte: String {
            if isAbsent == true { return "Absent" }
            guard let score else { return "Non noté" }
            return FormatNote.texte(score.valeur, sur: maxScore.valeur)
        }
    }
}

public struct Bulletin: Decodable, Equatable, Identifiable, Sendable {
    public let id: UUID
    public let number: String?
    public let period: Libelle?
    public let type: String?
    public let percentage: Decimale?
    public let rank: Int?
    public let classSize: Int?
    public let decision: Libelle?
    public let publishedAt: Date?

    public var titre: String {
        if let period { return period.texte }
        return type == "annual" ? "Bulletin annuel" : "Bulletin"
    }

    /// « 70,5 % · 3e sur 28 »
    public var resultat: String? {
        var morceaux: [String] = []
        if let percentage { morceaux.append(FormatPourcentage.texte(percentage.valeur)) }
        if let rank {
            let place = rank == 1 ? "1er" : "\(rank)e"
            morceaux.append(classSize.map { "\(place) sur \($0)" } ?? place)
        }
        return morceaux.isEmpty ? nil : morceaux.joined(separator: " · ")
    }
}

/// `GET /family/children/{id}/finance` : montants calculés par le serveur, en lecture seule.
public struct FinancesEnfant: Decodable, Equatable, Sendable {
    public let currencyTotals: [Total]
    public let invoices: [Facture]
    public let payments: [Paiement]

    public struct Total: Decodable, Equatable, Identifiable, Sendable {
        public let currency: String
        public let invoicedMinor: Int64
        public let paidMinor: Int64
        public let balanceMinor: Int64
        public let overdueMinor: Int64

        public var id: String { currency }
        public var facture: Montant { Montant(unitesMineures: invoicedMinor, devise: currency) }
        public var regle: Montant { Montant(unitesMineures: paidMinor, devise: currency) }
        public var solde: Montant { Montant(unitesMineures: balanceMinor, devise: currency) }
        public var enRetard: Montant { Montant(unitesMineures: overdueMinor, devise: currency) }
    }

    public struct Facture: Decodable, Equatable, Hashable, Identifiable, Sendable {
        public enum Etat: String, ValeurOuverte, Hashable, Sendable {
            case brouillon = "draft"
            case emise = "issued"
            case partielle = "partially_paid"
            case payee = "paid"
            case annulee = "void"
            case inconnu
        }

        public let id: UUID
        public let number: String?
        public let issueDate: JourCalendaire?
        /// Dernière date, quand la facture se règle en plusieurs fois.
        public let dueDate: JourCalendaire?
        public let nextDueDate: JourCalendaire?
        public let currency: String
        /// Remise déjà déduite du total ; absente d'une API plus ancienne.
        public let discountMinor: Int64?
        public let totalMinor: Int64
        /// Avoirs, à déduire du total pour retrouver le reste ; absents d'une API plus ancienne.
        public let creditedMinor: Int64?
        public let paidMinor: Int64
        public let balanceMinor: Int64
        public let status: Etat
        public let overdue: Bool?
        /// Échéances en vigueur : celles accordées à la famille s'il y en a, sinon celles des
        /// frais ; absentes d'une API plus ancienne.
        public let installments: [Echeance]?
        /// Dates accordées à cette seule famille ; `nil` si aucune.
        public let paymentPlan: Echeancier?

        public var total: Montant { Montant(unitesMineures: totalMinor, devise: currency) }
        public var regle: Montant { Montant(unitesMineures: paidMinor, devise: currency) }
        public var solde: Montant { Montant(unitesMineures: balanceMinor, devise: currency) }

        /// Remise que le total comprend déjà, puis avoir qui l'a baissé ; vide quand il n'y en a pas.
        public var deductions: [Deduction] {
            [
                Deduction(libelle: "Remise déjà comprise", montant: Montant(unitesMineures: discountMinor ?? 0, devise: currency)),
                Deduction(libelle: "Avoir déduit", montant: Montant(unitesMineures: creditedMinor ?? 0, devise: currency)),
            ].filter { $0.montant.unitesMineures > 0 }
        }

        /// Des avoirs couvrent tout : personne n'a payé, « Payée » serait faux.
        private var soldeeParAvoir: Bool {
            let avoirs = creditedMinor ?? 0
            return avoirs > 0 && avoirs >= totalMinor
        }

        public var libelleEtat: String {
            if overdue == true { return "En retard" }
            switch status {
            case .brouillon: return "Brouillon"
            case .emise: return "À payer"
            case .partielle: return "Partiellement payée"
            case .payee: return soldeeParAvoir ? "Soldée par avoir" : "Payée"
            case .annulee: return "Annulée"
            case .inconnu: return "État inconnu"
            }
        }

        public struct Deduction: Equatable, Hashable, Identifiable, Sendable {
            public let libelle: String
            public let montant: Montant

            public var id: String { libelle }
        }

        /// Dates de paiement accordées à la famille, tant que la facture reste à régler.
        public var echeancesAccordees: [Echeance] {
            guard paymentPlan != nil, status != .annulee, balanceMinor > 0 else { return [] }
            return installments ?? []
        }

        /// Dates prévues pour toutes les familles, quand la facture se règle en plusieurs fois.
        public var echeancesOrdinaires: [Echeance] {
            guard paymentPlan == nil, status != .annulee, balanceMinor > 0, let installments, installments.count > 1 else { return [] }
            return installments
        }

        /// Sans échéancier accordé, un avoir couvre les échéances comme un paiement, sans que rien
        /// soit payé.
        public func etat(_ echeance: Echeance) -> String {
            guard echeance.resteMinor == 0, paymentPlan == nil, (creditedMinor ?? 0) > 0 else { return echeance.etat }
            return "Soldée"
        }

        /// Prochaine date à tenir ; `nil` quand plus rien n'est dû, ou que l'échéancier accordé
        /// donne déjà ses dates. Une facture annulée garde son montant : son état l'écarte.
        public var echeanceATenir: String? {
            guard balanceMinor > 0, status != .annulee, echeancesAccordees.isEmpty, let date = nextDueDate ?? dueDate
            else { return nil }
            return (date == dueDate ? "Échéance" : "Prochaine échéance") + " le \(date.court)"
        }

        /// Ce qu'il reste à payer de cette échéance ; son montant entier une fois payée.
        public func montant(_ echeance: Echeance) -> Montant {
            Montant(unitesMineures: echeance.resteMinor > 0 ? echeance.resteMinor : echeance.amountMinor, devise: currency)
        }
    }

    public struct Echeance: Decodable, Equatable, Hashable, Identifiable, Sendable {
        /// 0 : somme à régler de nouveau, après l'annulation d'un ancien paiement.
        public let sequence: Int
        public let label: String
        public let dueDate: JourCalendaire?
        public let amountMinor: Int64
        public let paidMinor: Int64
        public let overdue: Bool

        public var id: Int { sequence }
        var resteMinor: Int64 { max(0, amountMinor - paidMinor) }

        /// Un avoir baisse les échéances accordées au lieu de les couvrir : couverte veut donc
        /// dire payée.
        public var etat: String {
            guard resteMinor > 0 else { return "Payée" }
            guard let dueDate else { return "À payer" }
            let terme = overdue ? "En retard depuis le \(dueDate.court)" : "Avant le \(dueDate.court)"
            return paidMinor > 0 ? terme + ", déjà payée en partie" : terme
        }
    }

    public struct Echeancier: Decodable, Equatable, Hashable, Sendable {
        /// Motif de l'accord, écrit pour la famille.
        public let reason: String?
        public let grantedAt: Date?

        public var titre: String {
            grantedAt.map { "Échéancier accordé le \(FormatDate.long($0))" } ?? "Échéancier accordé"
        }
    }

    public struct Paiement: Decodable, Equatable, Hashable, Identifiable, Sendable {
        public let id: UUID
        public let number: String?
        public let paidAt: Date?
        public let amountMinor: Int64
        public let currency: String
        public let method: Libelle?
        public let receiptId: UUID?
        public let receiptNumber: String?

        public var montant: Montant { Montant(unitesMineures: amountMinor, devise: currency) }
    }
}

/// `GET /finance/discounts?student_id=` : remise demandée pour un enfant. Une famille ne reçoit
/// que les décisions ; un parent employé par l'école reçoit aussi les demandes en attente.
public struct Remise: Decodable, Equatable, Identifiable, Sendable {
    public enum Etat: String, ValeurOuverte, Sendable {
        case attendue = "pending"
        case accordee = "approved"
        case refusee = "rejected"
        case inconnu
    }

    public struct Deduit: Decodable, Equatable, Sendable {
        public let currency: String
        public let amountMinor: Int64
    }

    public let id: UUID
    public let year: ReferenceNommee?
    /// `nil` : tous les frais de l'année.
    public let fee: ReferenceNommee?
    public let percentage: Decimale?
    public let amountMinor: Int64?
    public let currency: String?
    /// Montants déjà déduits de factures, un par devise.
    public let applied: [Deduit]?
    public let reason: String
    public let status: Etat
    public let decidedAt: Date?
    /// Mot de la personne qui a décidé, écrit pour la famille.
    public let decisionNote: String?

    public var estDecidee: Bool { status == .accordee || status == .refusee }

    /// « 25 % sur Minerval », « 50,00 USD sur tous les frais »
    public var titre: String {
        let valeur: String
        if let percentage {
            valeur = FormatNote.texte(percentage.valeur) + espaceInsecable + "%"
        } else if let amountMinor, let currency {
            valeur = Montant(unitesMineures: amountMinor, devise: currency).texte
        } else {
            valeur = "Remise"
        }
        return valeur + " sur " + (fee?.name ?? "tous les frais")
    }

    /// « Accordée le 25 décembre 2026 », « Non accordée le 25 décembre 2026 »
    public var decision: String {
        let mot = status == .accordee ? "Accordée" : "Non accordée"
        return decidedAt.map { "\(mot) le \(FormatDate.long($0))" } ?? mot
    }

    /// « 50,00 USD », un montant par devise ; `nil` si aucune facture n'en tient encore compte.
    public var dejaDeduit: String? {
        guard status == .accordee, let applied, !applied.isEmpty else { return nil }
        return applied.map { Montant(unitesMineures: $0.amountMinor, devise: $0.currency).texte }.joined(separator: " et ")
    }
}

public struct DocumentPartage: Decodable, Equatable, Identifiable, Sendable {
    public let id: UUID
    public let title: String?
    public let originalFilename: String?
    public let categoryLabel: String?
    public let canDownload: Bool?
    public let createdAt: Date?

    public var nom: String { title ?? originalFilename ?? "Document" }
}
