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
    @StateObject private var lecteur: LecteurDocument

    init(session: SessionDeTravail, enfant: UUID, selecteur: Enfant? = nil) {
        self.session = session
        self.selecteur = selecteur
        _chargeur = StateObject(wrappedValue: Chargeur(session.famille.finances(enfant: enfant)))
        _lecteur = StateObject(wrappedValue: LecteurDocument(service: session.documents))
    }

    var body: some View {
        VueChargee(chargeur: chargeur) { finances in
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
                    }
                }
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
}

private struct LigneFacture: View {
    let facture: FinancesEnfant.Facture

    var body: some View {
        VStack(alignment: .leading, spacing: 4) {
            HStack(alignment: .firstTextBaseline) {
                Text(facture.number ?? "Facture").font(.headline)
                Spacer(minLength: 8)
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
            if let echeance = facture.dueDate, facture.balanceMinor > 0 {
                Text("Échéance le \(echeance.court)").font(.subheadline).foregroundStyle(.secondary)
            }
        }
        .accessibilityElement(children: .combine)
    }

    private var ton: TonStatut {
        if facture.overdue == true { return .alerte }
        return facture.status == .partielle ? .info : .neutre
    }
}

private struct LignePaiement: View {
    let paiement: FinancesEnfant.Paiement

    var body: some View {
        HStack(alignment: .firstTextBaseline) {
            VStack(alignment: .leading, spacing: 4) {
                Text(paiement.receiptNumber ?? paiement.number ?? "Paiement").font(.headline)
                Text([paiement.paidAt.map(FormatDate.court), paiement.method?.texte].compactMap { $0 }.joined(separator: " · "))
                    .font(.subheadline).foregroundStyle(.secondary)
            }
            Spacer(minLength: 8)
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
