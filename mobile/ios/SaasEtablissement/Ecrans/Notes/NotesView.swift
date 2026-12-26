import SaasKit
import SwiftUI

/// Cours affectés à l'enseignant, regroupés par classe.
struct NotesView: View {
    @EnvironmentObject private var session: SessionDeTravail

    var body: some View {
        ListeDesCours(service: session.notes)
            .navigationTitle("Notes")
            .navigationDestination(for: CoursEnseigne.self) { EvaluationsView(service: session.notes, cours: $0) }
            .navigationDestination(for: Evaluation.self) { GrilleNotesView(session: session, evaluation: $0) }
    }
}

private struct ListeDesCours: View {
    @StateObject private var chargeur: Chargeur<[CoursEnseigne]>

    init(service: ServiceNotes) {
        _chargeur = StateObject(wrappedValue: Chargeur(service.cours()))
    }

    var body: some View {
        VueChargee(chargeur: chargeur) { cours in
            if cours.isEmpty {
                EtatVide(phrase: "Aucun cours ne vous est affecté pour cette année.", symbole: "book")
            } else {
                List {
                    ForEach(classes(cours)) { classe in
                        Section(classe.displayName) {
                            ForEach(cours.filter { $0.classe == classe }) { un in
                                NavigationLink(value: un) { Text(un.subject.name) }
                            }
                        }
                    }
                }
                .listStyle(.plain)
            }
        }
    }

    private func classes(_ cours: [CoursEnseigne]) -> [ReferenceClasse] {
        cours.map(\.classe).reduce(into: []) { liste, classe in
            if !liste.contains(classe) { liste.append(classe) }
        }
    }
}

private struct EvaluationsView: View {
    let cours: CoursEnseigne
    @StateObject private var chargeur: Chargeur<[Evaluation]>

    init(service: ServiceNotes, cours: CoursEnseigne) {
        self.cours = cours
        _chargeur = StateObject(wrappedValue: Chargeur(service.evaluations(cours: cours.id)))
    }

    var body: some View {
        VueChargee(chargeur: chargeur) { evaluations in
            if evaluations.isEmpty {
                EtatVide(phrase: "Aucune évaluation n’a encore été créée pour ce cours. Créez-la depuis le site web.", symbole: "square.and.pencil")
            } else {
                List {
                    ForEach(periodes(evaluations), id: \.self) { periode in
                        Section(periode) {
                            ForEach(evaluations.filter { $0.period.name == periode }) { evaluation in
                                NavigationLink(value: evaluation) { LigneEvaluation(evaluation: evaluation) }
                            }
                        }
                    }
                }
                .listStyle(.plain)
            }
        }
        .navigationTitle(cours.subject.name)
        .navigationBarTitleDisplayMode(.inline)
    }

    private func periodes(_ evaluations: [Evaluation]) -> [String] {
        evaluations.map(\.period.name).reduce(into: []) { liste, nom in
            if !liste.contains(nom) { liste.append(nom) }
        }
    }
}

/// Ouverte par le rappel de la direction : les évaluations de l'enseignant auxquelles il manque des notes.
struct NotesACompleterView: View {
    @ObservedObject var session: SessionDeTravail
    @StateObject private var chargeur: Chargeur<[Evaluation]>

    init(session: SessionDeTravail) {
        self.session = session
        _chargeur = StateObject(wrappedValue: Chargeur(session.notes.rappelees(le: JourCalendaire(date: Date()))))
    }

    var body: some View {
        VueChargee(chargeur: chargeur) { evaluations in
            if evaluations.isEmpty {
                EtatVide(phrase: "Il ne manque plus aucune note.", symbole: "checkmark.circle")
            } else {
                List(evaluations) { evaluation in
                    NavigationLink {
                        GrilleNotesView(session: session, evaluation: evaluation)
                    } label: {
                        LigneEvaluation(evaluation: evaluation, montrerCours: true)
                    }
                }
                .listStyle(.plain)
            }
        }
        .navigationTitle("Notes à compléter")
        .navigationBarTitleDisplayMode(.inline)
    }
}

struct LigneEvaluation: View {
    let evaluation: Evaluation
    /// Classe et matière, quand la liste mêle plusieurs cours.
    var montrerCours = false

    var body: some View {
        VStack(alignment: .leading, spacing: 4) {
            Text(evaluation.title).font(.headline)
            if montrerCours { Text("\(evaluation.classe.displayName) · \(evaluation.subject.name)").font(.subheadline) }
            Text("\(evaluation.evaluationDate.court) · sur \(FormatNote.texte(evaluation.maxScore.valeur))")
                .font(.subheadline)
                .foregroundStyle(.secondary)
            statut
        }
        .padding(.vertical, 4)
        .accessibilityElement(children: .combine)
    }

    @ViewBuilder
    private var statut: some View {
        if evaluation.status == .publiee {
            StatutEnLigne(texte: "Publiée")
        } else if !evaluation.period.estOuverte {
            StatutEnLigne(texte: "Période fermée", ton: .info, symbole: "lock")
        } else if let manquantes = evaluation.manquantes, manquantes > 0 {
            StatutEnLigne(texte: Pluriel.texte(manquantes, "note manquante", "notes manquantes"), ton: .alerte, symbole: "pencil")
        } else {
            StatutEnLigne(texte: evaluation.status.libelle)
        }
    }
}
