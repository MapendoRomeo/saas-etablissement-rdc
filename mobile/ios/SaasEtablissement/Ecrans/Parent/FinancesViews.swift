import SaasKit
import SwiftUI

/// Onglet « Paiements » : la situation de l'enfant choisi, en consultation seule.
struct PaiementsView: View {
    @EnvironmentObject private var session: SessionDeTravail

    var body: some View {
        AvecEnfant(famille: session.modeleFamille) { enfant in
            FinancesEnfantView(session: session, enfant: enfant.id, selecteur: enfant)
                .id(enfant.id)
        }
        .navigationTitle("Paiements")
    }
}

/// UX-PAR-05. Les montants viennent du serveur ; l'application n'en calcule aucun et ne
/// permet aucun paiement.
struct FinancesEnfantView: View {
    @ObservedObject var session: SessionDeTravail
    var selecteur: Enfant?
    @StateObject private var chargeur: Chargeur<FinancesEnfant>
    @StateObject private var remises: Chargeur<[Remise]>
    @StateObject private var lecteur: LecteurDocument

    init(session: SessionDeTravail, enfant: UUID, selecteur: Enfant? = nil) {
        self.session = session
        self.selecteur = selecteur
        _chargeur = StateObject(wrappedValue: Chargeur(session.famille.finances(enfant: enfant)))
        _remises = StateObject(wrappedValue: Chargeur(session.famille.remises(enfant: enfant)))
        _lecteur = StateObject(wrappedValue: LecteurDocument(service: session.documents))
    }

    var body: some View {
        VueChargee(chargeur: chargeur, aussi: chargerRemises) { finances in
            List {
                if let selecteur {
                    Section { SelecteurEnfant(famille: session.modeleFamille, enfant: selecteur) }
                }
                Section("Situation") {
                    SoldesView(totaux: finances.currencyTotals)
                }
                Section("Factures") {
                    if finances.invoices.isEmpty { Text("Aucune facture.").foregroundStyle(.secondary) }
                    ForEach(finances.invoices) { facture in
                        BoutonDocument(
                            lecteur: lecteur, document: .facture(facture.id),
                            nom: "Facture \(facture.number ?? "")"
                        ) { LigneFacture(facture: facture) }
                        if !facture.echeancesAccordees.isEmpty { EcheancierAccorde(facture: facture) }
                        if !facture.echeancesOrdinaires.isEmpty { EcheancesOrdinaires(facture: facture) }
                    }
                }
                sectionRemises
                Section("Paiements reçus") {
                    if finances.payments.isEmpty { Text("Aucun paiement enregistré.").foregroundStyle(.secondary) }
                    ForEach(finances.payments) { paiement in
                        if let recu = paiement.receiptId {
                            BoutonDocument(
                                lecteur: lecteur, document: .recu(recu),
                                nom: "Reçu \(paiement.receiptNumber ?? "")"
                            ) { LignePaiement(paiement: paiement) }
                        } else {
                            LignePaiement(paiement: paiement)
                        }
                    }
                }
                Section {} footer: {
                    Text("Les paiements se font auprès de l’établissement.")
                }
            }
        }
        .visionneuse(lecteur)
    }

    /// Le serveur les réserve à qui lit les factures.
    private func chargerRemises() async {
        if session.profil?.peut("invoice.read") == true { await remises.charger() }
    }

    /// Absente tant que l'école n'a rien décidé ; une panne se dit, sinon elle passerait pour une
    /// absence de remise.
    @ViewBuilder
    private var sectionRemises: some View {
        if let liste = remises.valeur {
            if !liste.isEmpty {
                Section("Remises") { ForEach(liste) { LigneRemise(remise: $0) } }
            }
        } else if let erreur = remises.erreur {
            Section("Remises") {
                Text("Les remises n’ont pas pu être chargées. \(MessagesErreur.texte(erreur))").foregroundStyle(.secondary)
                Button("Réessayer") { Task { await chargerRemises() } }
            }
        }
    }
}

struct LigneFacture: View {
    let facture: FinancesEnfant.Facture

    var body: some View {
        VStack(alignment: .leading, spacing: 4) {
            IntituleEtValeur {
                Text(facture.number ?? "Facture").font(.headline)
            } valeur: {
                Text(facture.total.texte).monospacedDigit().accessibilityLabel(facture.total.texteAccessible)
            }
            ForEach(facture.deductions) { deduction in
                Text("\(deduction.libelle) : \(deduction.montant.texte)")
                    .font(.subheadline).foregroundStyle(.secondary)
                    .accessibilityLabel("\(deduction.libelle) : \(deduction.montant.texteAccessible)")
            }
            StatutEnLigne(texte: facture.libelleEtat, ton: ton, symbole: facture.overdue == true ? "clock" : "hourglass")
            if facture.balanceMinor > 0, facture.balanceMinor != facture.totalMinor {
                Text("Reste \(facture.solde.texte)").font(.subheadline).foregroundStyle(.secondary)
            }
            if let echeance = facture.echeanceATenir {
                Text(echeance).font(.subheadline).foregroundStyle(.secondary)
            }
        }
        .accessibilityElement(children: .combine)
    }

    private var ton: TonStatut {
        if facture.overdue == true { return .alerte }
        return facture.status == .partielle ? .info : .neutre
    }
}

/// Dates de paiement accordées à cette famille, sous la facture qu'elles concernent (US-13-06).
struct EcheancierAccorde: View {
    let facture: FinancesEnfant.Facture

    var body: some View {
        VStack(alignment: .leading, spacing: 12) {
            VStack(alignment: .leading, spacing: 4) {
                Text(facture.paymentPlan?.titre ?? "Échéancier accordé").font(.subheadline.weight(.semibold))
                if let motif = facture.paymentPlan?.reason, !motif.isEmpty {
                    Text("Motif : \(motif)").font(.subheadline).foregroundStyle(.secondary)
                }
            }
            .accessibilityElement(children: .combine)
            ForEach(facture.echeancesAccordees) { LigneEcheance(facture: facture, echeance: $0) }
        }
        .padding(.vertical, 4)
    }
}

/// Dates prévues pour toutes les familles, repliées : la facture dit déjà la prochaine.
struct EcheancesOrdinaires: View {
    let facture: FinancesEnfant.Facture
    @State private var ouvert = false

    var body: some View {
        DisclosureGroup("Les \(facture.echeancesOrdinaires.count) échéances", isExpanded: $ouvert) {
            ForEach(facture.echeancesOrdinaires) { LigneEcheance(facture: facture, echeance: $0) }
        }
        .font(.subheadline)
    }
}

struct LigneEcheance: View {
    let facture: FinancesEnfant.Facture
    let echeance: FinancesEnfant.Echeance

    var body: some View {
        let montant = facture.montant(echeance)
        IntituleEtValeur {
            VStack(alignment: .leading, spacing: 4) {
                Text(echeance.label)
                StatutEnLigne(texte: facture.etat(echeance), ton: echeance.overdue ? .alerte : .neutre, symbole: "clock")
            }
        } valeur: {
            Text(montant.texte).monospacedDigit().accessibilityLabel(montant.texteAccessible)
        }
        .accessibilityElement(children: .combine)
    }
}

/// La décision et sa date, puis les raisons : celle de la demande et le mot de l'école.
struct LigneRemise: View {
    let remise: Remise

    var body: some View {
        VStack(alignment: .leading, spacing: 4) {
            Text(remise.titre).font(.headline)
            StatutEnLigne(
                texte: remise.decision, ton: remise.status == .accordee ? .succes : .neutre, symbole: "checkmark.circle"
            )
            Text(precisions).font(.subheadline).foregroundStyle(.secondary)
        }
        .accessibilityElement(children: .combine)
    }

    private var precisions: String {
        [
            remise.year.map { "Année \($0.name)" },
            "Motif de la demande : \(remise.reason)",
            remise.decisionNote.map { "Réponse de l’école : \($0)" },
            remise.dejaDeduit.map { "Déjà déduits de vos factures : \($0)" },
        ].compactMap { $0 }.joined(separator: "\n")
    }
}

struct LignePaiement: View {
    let paiement: FinancesEnfant.Paiement

    var body: some View {
        IntituleEtValeur {
            VStack(alignment: .leading, spacing: 4) {
                Text(paiement.receiptNumber ?? paiement.number ?? "Paiement").font(.headline)
                Text([paiement.paidAt.map(FormatDate.court), paiement.method?.texte].compactMap { $0 }.joined(separator: " · "))
                    .font(.subheadline).foregroundStyle(.secondary)
            }
        } valeur: {
            Text(paiement.montant.texte).monospacedDigit().accessibilityLabel(paiement.montant.texteAccessible)
        }
        .accessibilityElement(children: .combine)
    }
}

/// UX-PAR-06
struct DocumentsEnfantView: View {
    @StateObject private var chargeur: Chargeur<[DocumentPartage]>
    @StateObject private var lecteur: LecteurDocument

    init(session: SessionDeTravail, enfant: UUID) {
        _chargeur = StateObject(wrappedValue: Chargeur(session.famille.documents(enfant: enfant)))
        _lecteur = StateObject(wrappedValue: LecteurDocument(service: session.documents))
    }

    var body: some View {
        VueChargee(chargeur: chargeur) { documents in
            if documents.isEmpty {
                EtatVide(phrase: "L’établissement n’a partagé aucun document pour cet élève.", symbole: "folder")
            } else {
                List(documents) { document in
                    BoutonDocument(lecteur: lecteur, document: .document(document.id), nom: document.nom) {
                        VStack(alignment: .leading, spacing: 4) {
                            Text(document.nom)
                            if let date = document.createdAt {
                                Text(FormatDate.court(date)).font(.subheadline).foregroundStyle(.secondary)
                            }
                        }
                    }
                }
                .listStyle(.plain)
            }
        }
        .navigationTitle("Documents")
        .navigationBarTitleDisplayMode(.inline)
        .visionneuse(lecteur)
    }
}
