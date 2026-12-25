import Foundation

/// `GET /payroll/me/payslips` : une fiche de la personne connectée. Un salaire se lit en ligne
/// seulement ; il n'est jamais gardé sur l'appareil.
public struct FicheDePaie: Decodable, Equatable, Hashable, Identifiable, Sendable {
    public enum Versement: String, ValeurOuverte, Hashable, Sendable {
        case versee = "paid"
        case attendue = "pending"
        case annulee = "cancelled"
        case inconnu
    }

    public let id: UUID
    public let number: String
    /// « Décembre 2026 »
    public let periodLabel: String
    public let periodStart: JourCalendaire
    public let currency: String
    public let netMinor: Int64
    /// `nil` tant que le versement n'a pas abouti.
    public let paymentDate: JourCalendaire?
    /// Absent d'une API plus ancienne, qui n'émettait de fiche qu'au versement.
    public let paymentStatus: Versement?

    public var net: Montant { Montant(unitesMineures: netMinor, devise: currency) }

    /// Où en est le versement. Un virement refusé par la banque se lit comme une attente : le
    /// serveur n'en dit pas davantage à la personne payée.
    public var etat: String {
        if paymentStatus == .annulee { return "Annulée" }
        guard paymentStatus != .attendue, let paymentDate else { return "En attente de versement" }
        return "Versée le \(paymentDate.court)"
    }

    /// Fiches rangées par année, la plus récente d'abord ; l'ordre reçu est gardé dans l'année.
    public static func parAnnee(_ fiches: [FicheDePaie]) -> [AnneeDePaie] {
        Dictionary(grouping: fiches, by: \.periodStart.annee)
            .sorted { $0.key > $1.key }
            .map { AnneeDePaie(annee: $0.key, fiches: $0.value) }
    }
}

public struct AnneeDePaie: Equatable, Identifiable, Sendable {
    public let annee: Int
    public let fiches: [FicheDePaie]

    public var id: Int { annee }
}
