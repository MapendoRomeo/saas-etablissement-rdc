import SaasKit
import SwiftUI

/// UX-PAR-02 : notes publiées, par matière.
struct NotesEnfantView: View {
    private let service: ServiceFamille
    private let enfant: UUID
    @StateObject private var chargeur: Chargeur<NotesEnfant>
    @State private var periode: UUID?

    init(service: ServiceFamille, enfant: UUID) {
        self.service = service
        self.enfant = enfant
        _chargeur = StateObject(wrappedValue: Chargeur(service.notes(enfant: enfant, periode: nil)))
    }

    var body: some View {
        VueChargee(chargeur: chargeur) { notes in
            List {
                if notes.subjects.allSatisfy(\.evaluations.isEmpty) {
                    Text("Aucune note publiée pour cette période.").foregroundStyle(.secondary)
                }
                ForEach(notes.subjects.filter { !$0.evaluations.isEmpty }) { matiere in
                    Section {
                        ForEach(matiere.evaluations) { LigneNotePubliee(note: $0) }
                    } header: {
                        VStack(alignment: .leading, spacing: 2) {
                            Text(matiere.subject.name).font(.headline).foregroundStyle(.primary)
                            if let detail = detail(matiere) { Text(detail).font(.footnote) }
                        }
                        .textCase(nil)
                    }
                }
            }
            .listStyle(.plain)
            .toolbar {
                if notes.periods.count > 1 {
                    ToolbarItem(placement: .primaryAction) {
                        Menu {
                            Picker("Période", selection: $periode) {
                                Text("Toutes les périodes").tag(UUID?.none)
                                ForEach(notes.periods) { Text($0.name).tag(UUID?.some($0.id)) }
                            }
                        } label: {
                            Label("Période", systemImage: "line.3.horizontal.decrease.circle")
                        }
                    }
                }
            }
        }
        .navigationTitle("Notes")
        .navigationBarTitleDisplayMode(.inline)
        .onChange(of: periode) { choisie in
            Task { await chargeur.remplacer(par: service.notes(enfant: enfant, periode: choisie)) }
        }
    }

    private func detail(_ matiere: NotesEnfant.Matiere) -> String? {
        let morceaux = [
            matiere.teacher?.texte,
            matiere.coefficient.map { "coefficient \(FormatNote.texte($0.valeur))" },
        ].compactMap { $0 }
        return morceaux.isEmpty ? nil : morceaux.joined(separator: " · ")
    }
}

private struct LigneNotePubliee: View {
    let note: NotesEnfant.Note

    var body: some View {
        HStack(alignment: .firstTextBaseline, spacing: 8) {
            VStack(alignment: .leading, spacing: 4) {
                Text(note.title)
                Text([note.date?.court, note.category?.texte].compactMap { $0 }.joined(separator: " · "))
                    .font(.subheadline).foregroundStyle(.secondary)
                if let commentaire = note.comment, !commentaire.isEmpty {
                    Text(commentaire).font(.subheadline)
                }
            }
            .frame(maxWidth: .infinity, alignment: .leading)
            Text(note.texte).font(.body.monospacedDigit().weight(.semibold))
        }
        .accessibilityElement(children: .combine)
    }
}

struct BulletinsView: View {
    @ObservedObject var session: SessionDeTravail
    @StateObject private var chargeur: Chargeur<[Bulletin]>
    @StateObject private var lecteur: LecteurDocument

    init(session: SessionDeTravail, enfant: UUID) {
        self.session = session
        _chargeur = StateObject(wrappedValue: Chargeur(session.famille.bulletins(enfant: enfant)))
        _lecteur = StateObject(wrappedValue: LecteurDocument(service: session.documents))
    }

    var body: some View {
        VueChargee(chargeur: chargeur) { bulletins in
            if bulletins.isEmpty {
                EtatVide(phrase: "Aucun bulletin n’est encore publié.", symbole: "doc.text")
            } else {
                List(bulletins) { bulletin in
                    BoutonDocument(
                        lecteur: lecteur, document: .bulletin(bulletin.id),
                        nom: "Bulletin \(bulletin.titre)"
                    ) {
                        VStack(alignment: .leading, spacing: 4) {
                            Text(bulletin.titre).font(.headline)
                            if let resultat = bulletin.resultat { Text(resultat).monospacedDigit() }
                            if let decision = bulletin.decision { Text(decision.texte).font(.subheadline) }
                            if let date = bulletin.publishedAt {
                                Text("Publié le \(FormatDate.court(date))").font(.subheadline).foregroundStyle(.secondary)
                            }
                        }
                    }
                }
                .listStyle(.plain)
            }
        }
        .navigationTitle("Bulletins")
        .navigationBarTitleDisplayMode(.inline)
        .visionneuse(lecteur)
    }
}

/// UX-PAR-03
struct PresencesEnfantView: View {
    @StateObject private var chargeur: Chargeur<HistoriquePresences>

    init(service: ServiceFamille, enfant: UUID) {
        _chargeur = StateObject(wrappedValue: Chargeur(service.presences(enfant: enfant, du: nil, au: nil)))
    }

    var body: some View {
        VueChargee(chargeur: chargeur) { historique in
            let evenements = historique.records.filter { $0.status != .present }
            List {
                Section("Résumé") {
                    LabeledContent("Absences non justifiées", value: String(historique.summary.absent))
                    LabeledContent("Absences justifiées", value: String(historique.summary.justified))
                    LabeledContent("Retards", value: String(historique.summary.late))
                    if let taux = historique.summary.rate {
                        LabeledContent("Taux de présence", value: FormatPourcentage.texte(taux.valeur))
                    }
                }
                Section("Détail") {
                    if evenements.isEmpty { Text("Aucune absence ni retard.").foregroundStyle(.secondary) }
                    ForEach(Array(evenements.enumerated()), id: \.offset) { _, evenement in
                        VStack(alignment: .leading, spacing: 4) {
                            Text(evenement.date.titre)
                            StatutEnLigne(
                                texte: texte(evenement), ton: evenement.status.ton,
                                symbole: evenement.status == .justifie ? "checkmark.circle" : "exclamationmark.circle"
                            )
                        }
                        .accessibilityElement(children: .combine)
                    }
                }
            }
        }
        .navigationTitle("Absences et retards")
        .navigationBarTitleDisplayMode(.inline)
    }

    private func texte(_ evenement: HistoriquePresences.Evenement) -> String {
        switch evenement.status {
        case .retard: return evenement.minutesLate.map { "Retard de \($0) min" } ?? "Retard"
        case .justifie: return "Absence justifiée"
        case .absent: return "Absence"
        case .present: return "Présent"
        }
    }
}
