import SaasKit
import SwiftUI
import UIKit

/// Justificatifs d'absence qui attendent une décision (US-10-04). Rien n'en est gardé sur
/// l'appareil : le motif peut toucher à la santé, et décider demande le réseau.
struct JustificatifsView: View {
    @ObservedObject var session: SessionDeTravail
    @StateObject private var chargeur: Chargeur<Page<Justificatif>>
    @State private var ouvert: Justificatif?
    @State private var resultat: String?

    init(session: SessionDeTravail) {
        self.session = session
        _chargeur = StateObject(wrappedValue: Chargeur(session.presences.justificatifsATraiter()))
    }

    var body: some View {
        VueChargee(
            chargeur: chargeur,
            horsLigne: "Les justificatifs ne sont pas gardés sur cet appareil. Connectez-vous à Internet pour les traiter."
        ) { page in
            if page.items.isEmpty {
                EtatVide(phrase: "Aucun justificatif ne vous attend.", symbole: "checkmark.circle")
            } else {
                List {
                    ForEach(page.items) { justificatif in
                        Button { ouvert = justificatif } label: { LigneJustificatif(justificatif: justificatif) }
                            .buttonStyle(.plain)
                            .accessibilityHint("Ouvre la demande pour l’accepter ou la refuser")
                    }
                    if page.aUneSuite {
                        Text("\(page.items.count) demandes affichées sur \(page.total). Les suivantes apparaîtront ensuite.")
                            .font(.subheadline)
                            .foregroundStyle(.secondary)
                    }
                }
                .listStyle(.plain)
            }
        }
        .safeAreaInset(edge: .top, spacing: 0) {
            if let resultat { Bandeau(ton: .succes, symbole: "checkmark.circle", phrase: resultat) }
        }
        .navigationTitle("Justificatifs d’absence")
        .navigationBarTitleDisplayMode(.inline)
        // Relue même sans décision : une autre personne a pu traiter la demande entre-temps.
        .sheet(item: $ouvert, onDismiss: { Task { await chargeur.charger() } }) { justificatif in
            DecisionJustificatifView(session: session, justificatif: justificatif) { texte in
                resultat = texte
                UIAccessibility.post(notification: .announcement, argument: texte)
            }
        }
    }
}

struct LigneJustificatif: View {
    let justificatif: Justificatif

    var body: some View {
        HStack(spacing: 12) {
            Initiales(nom: justificatif.student.displayName)
            VStack(alignment: .leading, spacing: 4) {
                Text(justificatif.student.displayName).font(.headline)
                Text("\(justificatif.classe.displayName) · \(justificatif.dates)")
                    .font(.subheadline)
                    .foregroundStyle(.secondary)
                if justificatif.documentId != nil { StatutEnLigne(texte: "Pièce jointe") }
            }
        }
        .frame(maxWidth: .infinity, minHeight: Mesure.cibleTactile, alignment: .leading)
        .contentShape(Rectangle())
        .accessibilityElement(children: .combine)
    }
}

/// La demande, ce qu'une acceptation changerait, puis la décision.
private struct DecisionJustificatifView: View {
    let session: SessionDeTravail
    let justificatif: Justificatif
    let apres: (String) -> Void

    @Environment(\.dismiss) private var fermer
    @StateObject private var lecteur: LecteurDocument
    @State private var note = ""
    @State private var erreur: String?
    @State private var enCours: DecisionJustificatif?

    /// Limite du serveur.
    private static let longueurDeNote = 500

    init(session: SessionDeTravail, justificatif: Justificatif, apres: @escaping (String) -> Void) {
        self.session = session
        self.justificatif = justificatif
        self.apres = apres
        _lecteur = StateObject(wrappedValue: LecteurDocument(service: session.documents))
    }

    var body: some View {
        NavigationStack {
            Form {
                Section {
                    LabeledContent("Classe", value: justificatif.classe.displayName)
                    LabeledContent("Absence", value: justificatif.dates)
                    if let auteur = justificatif.submittedBy { LabeledContent("Enregistré par", value: auteur.texte) }
                }
                Section("Motif") {
                    Text(justificatif.reason)
                    if let piece = justificatif.documentId { ligneDeLaPiece(piece) }
                }
                Section {
                    TextField("Commentaire", text: $note, axis: .vertical)
                        .lineLimit(2...5)
                        .onChange(of: note) { if $0.count > Self.longueurDeNote { note = String($0.prefix(Self.longueurDeNote)) } }
                } footer: {
                    Text("Obligatoire pour un refus.")
                }
                Section {
                    if let erreur { MessageDErreur(texte: erreur).id(erreur) }
                    BoutonPrincipal(titre: "Accepter", titreEnCours: "Enregistrement…", enCours: enCours == .accepter) {
                        Task { await decider(.accepter) }
                    }
                    Button(enCours == .refuser ? "Refus en cours…" : "Refuser", role: .destructive) {
                        Task { await decider(.refuser) }
                    }
                    .frame(maxWidth: .infinity, minHeight: Mesure.cibleTactile)
                } footer: {
                    Text("Si vous acceptez : \(justificatif.effetAttendu)")
                }
                .disabled(enCours != nil)
            }
            .navigationTitle(justificatif.student.displayName)
            .navigationBarTitleDisplayMode(.inline)
            .toolbar {
                ToolbarItem(placement: .cancellationAction) { Button("Fermer") { fermer() }.disabled(enCours != nil) }
            }
            .visionneuse(lecteur)
        }
        .interactiveDismissDisabled(enCours != nil)
    }

    @ViewBuilder
    private func ligneDeLaPiece(_ piece: UUID) -> some View {
        if session.profil?.peut("document.read") == true, session.profil?.aLeModule("documents") == true {
            BoutonDocument(lecteur: lecteur, document: .document(piece), nom: "Pièce du justificatif") { Text("Voir la pièce jointe") }
        } else {
            Text("Une pièce est jointe. Votre rôle ne permet pas de l’ouvrir.").foregroundStyle(.secondary)
        }
    }

    private func decider(_ decision: DecisionJustificatif) async {
        guard enCours == nil else { return }
        if decision == .refuser, note.trimmingCharacters(in: .whitespacesAndNewlines).isEmpty {
            erreur = "Indiquez en commentaire pourquoi le justificatif est refusé."
            return
        }
        erreur = nil
        enCours = decision
        defer { enCours = nil }
        do {
            let effet = try await session.presences.traiter(justificatif.id, decision, note: note)
            apres(effet.resume(decision))
            fermer()
        } catch {
            erreur = MessagesErreur.texte(error)
        }
    }
}
