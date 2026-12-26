import SaasKit
import SwiftUI

/// Saisie des notes d'une évaluation, avec ou sans réseau. Aucune animation.
struct GrilleNotesView: View {
    @ObservedObject var session: SessionDeTravail
    let evaluation: Evaluation
    @StateObject private var modele: ModeleNotes
    @FocusState private var focus: UUID?
    @Environment(\.scenePhase) private var scene
    @Environment(\.ouverturesDeNotification) private var ouvertures

    init(session: SessionDeTravail, evaluation: Evaluation) {
        self.session = session
        self.evaluation = evaluation
        _modele = StateObject(wrappedValue: ModeleNotes(session: session, evaluation: evaluation))
    }

    var body: some View {
        Group {
            if let notes = modele.notes {
                if notes.lignes.isEmpty {
                    EtatVide(phrase: "Aucun élève n’est inscrit dans cette classe.", symbole: "person.3")
                } else {
                    ScrollViewReader { defilement in
                        liste(notes, defilement)
                    }
                }
            } else if let erreur = modele.erreur {
                EtatErreur(erreur: erreur) { Task { await modele.charger() } }
            } else {
                Squelette(lignes: 8)
            }
        }
        .navigationTitle(evaluation.title)
        .navigationBarTitleDisplayMode(.inline)
        .task { await modele.charger() }
        .onChange(of: session.etatFile) { modele.actualiser($0) }
        .onChange(of: scene) { if $0 != .active { modele.conserver() } }
        .onChange(of: ouvertures) { _ in modele.conserver() }
        .onDisappear { modele.conserver() }
        .alert("Enregistrement impossible", isPresented: $modele.echecEnregistrement) {
            Button("Fermer", role: .cancel) {}
        } message: {
            Text("Les notes n’ont pas pu être écrites sur cet appareil. Libérez de l’espace de stockage puis réessayez.")
        }
    }

    private func liste(_ notes: NotesEnCours, _ defilement: ScrollViewProxy) -> some View {
        List {
            Section {
                ForEach(notes.lignes) { ligne in
                    LigneNoteView(
                        ligne: ligne, controle: notes.controle(ligne), maximum: notes.maximum,
                        modifiable: modele.modifiable, saisie: aResoudre(ligne.id), session: session, focus: $focus,
                        texte: Binding(get: { modele.texte(ligne.id) }, set: { modele.definir($0, pour: ligne.id) }),
                        absent: Binding(get: { ligne.estAbsent }, set: { modele.definirAbsent($0, pour: ligne.id) }),
                        commentaire: Binding(get: { ligne.commentaire ?? "" }, set: { modele.definirCommentaire($0, pour: ligne.id) }),
                        recharger: { await modele.charger() }
                    )
                    .id(ligne.id)
                }
            } header: {
                Text("\(evaluation.classe.displayName) · \(evaluation.subject.name) · sur \(FormatNote.texte(notes.maximum))")
                    .font(.footnote)
                    .textCase(nil)
            }
        }
        .listStyle(.plain)
        .transaction { $0.animation = nil }
        .scrollDismissesKeyboard(.interactively)
        .refreshable { await Task { await modele.charger() }.value }
        .safeAreaInset(edge: .top, spacing: 0) { bandeau }
        .safeAreaInset(edge: .bottom, spacing: 0) { barre(notes, defilement) }
        .toolbar {
            ToolbarItemGroup(placement: .keyboard) {
                Button { deplacer(-1, notes) } label: { Image(systemName: "chevron.up") }
                    .accessibilityLabel("Élève précédent")
                Button { deplacer(1, notes) } label: { Image(systemName: "chevron.down") }
                    .accessibilityLabel("Élève suivant")
                Spacer()
                Button("Terminé") { focus = nil }
            }
        }
    }

    private func aResoudre(_ id: UUID) -> Saisie? {
        session.etatFile.aTraiter.last { saisie in
            guard case .note(let note) = saisie.contenu else { return false }
            return note.enrollmentId == id && note.evaluationId == evaluation.id
        }
    }

    private func deplacer(_ pas: Int, _ notes: NotesEnCours) {
        guard let focus, let rang = notes.lignes.firstIndex(where: { $0.id == focus }) else { return }
        let suivant = rang + pas
        self.focus = notes.lignes.indices.contains(suivant) ? notes.lignes[suivant].id : nil
    }

    @ViewBuilder
    private var bandeau: some View {
        if !modele.modifiable, let raison = modele.raisonLectureSeule {
            Bandeau(ton: .info, symbole: "lock", phrase: raison)
        } else if modele.provientDuCache, let date = modele.misAJourLe {
            Bandeau(ton: .alerte, symbole: "wifi.slash", phrase: "Hors ligne. Notes du \(FormatDate.courtAvecHeure(date)).")
        }
    }

    private func barre(_ notes: NotesEnCours, _ defilement: ScrollViewProxy) -> some View {
        VStack(alignment: .leading, spacing: 8) {
            Text("\(notes.nombreSaisies) sur \(notes.lignes.count) · \(Pluriel.texte(notes.nombreManquantes, "manquante"))")
                .font(.subheadline.monospacedDigit())
            if modele.modifiable {
                BoutonPrincipal(titre: "Enregistrer les notes", titreEnCours: "Enregistrement…", enCours: modele.enCours) {
                    if let invalide = notes.premiereInvalide {
                        focus = invalide.id
                        defilement.scrollTo(invalide.id, anchor: .center)
                    }
                    Task { await modele.enregistrer() }
                }
            }
            Text(modele.suivi(notes)).font(.footnote).foregroundStyle(.secondary)
        }
        .frame(maxWidth: .infinity, alignment: .leading)
        .padding(Mesure.marge)
        .background(.bar)
        .partieFixe()
    }
}

@MainActor
final class ModeleNotes: ObservableObject {
    @Published private(set) var notes: NotesEnCours?
    @Published private(set) var erreur: ErreurApi?
    @Published private(set) var misAJourLe: Date?
    @Published private(set) var provientDuCache = false
    @Published private(set) var enCours = false
    @Published var echecEnregistrement = false

    private let session: SessionDeTravail
    private let evaluation: Evaluation
    private var etat: Evaluation
    private var editable = false
    private var raisonDuServeur: String?
    private var chargement = false

    init(session: SessionDeTravail, evaluation: Evaluation) {
        self.session = session
        self.evaluation = evaluation
        etat = evaluation
    }

    var modifiable: Bool { editable && (session.profil?.peut("grade.create") ?? false) }

    var raisonLectureSeule: String? {
        guard notes != nil else { return nil }
        if let raisonDuServeur { return raisonDuServeur }
        if etat.status == .publiee { return "Ces notes sont publiées. Une correction motivée se fait depuis le site web." }
        if !etat.period.estOuverte { return "Cette période est clôturée. Demandez une réouverture à la direction." }
        return "Consultation seule : ces notes ne sont pas modifiables."
    }

    func charger() async {
        guard !chargement, notes?.estModifiee != true else { return }
        chargement = true
        defer { chargement = false }
        let debut = Date()
        do {
            let lecture = try await session.notes.grille(evaluation: evaluation.id).charger()
            if !lecture.provientDuCache {
                let prefixe = NotesEnCours(grille: lecture.valeur, file: EtatFile()).prefixe
                try? await session.file.oublierSynchronisees(prefixe: prefixe, avant: debut)
            }
            let file = await session.file.courant
            guard notes?.estModifiee != true else { return }
            etat = lecture.valeur.evaluation
            editable = lecture.valeur.editable
            raisonDuServeur = lecture.valeur.lockReason
            notes = NotesEnCours(grille: lecture.valeur, file: file)
            misAJourLe = lecture.misAJourLe
            provientDuCache = lecture.provientDuCache
            erreur = nil
        } catch {
            let echec = ErreurApi.depuis(error)
            if echec != .annulee { erreur = echec }
        }
    }

    func actualiser(_ file: EtatFile) { notes?.actualiser(file) }

    func texte(_ id: UUID) -> String { notes?.lignes.first { $0.id == id }?.texte ?? "" }
    func definir(_ texte: String, pour id: UUID) { notes?.definir(texte, pour: id) }
    func definirAbsent(_ absent: Bool, pour id: UUID) { notes?.definirAbsent(absent, pour: id) }
    func definirCommentaire(_ texte: String, pour id: UUID) { notes?.definirCommentaire(texte, pour: id) }

    /// Quitter l'écran ou l'application garde les notes valides : ce sont des brouillons
    /// jusqu'à leur publication.
    func conserver() {
        guard modifiable, notes?.estModifiee == true else { return }
        Task { await enregistrer() }
    }

    /// Les notes valides sont enregistrées ; celles hors barème restent à l'écran, signalées.
    func enregistrer() async {
        guard !enCours, let notes else { return }
        let saisies = notes.aEnregistrer
        guard !saisies.isEmpty else { return }
        enCours = true
        defer { enCours = false }
        do {
            try await session.enregistrer(
                saisies, sujet: "Notes · \(evaluation.classe.displayName) · \(evaluation.subject.name) · \(evaluation.title)"
            )
            self.notes?.actualiser(session.etatFile)
        } catch {
            echecEnregistrement = true
        }
    }

    func suivi(_ notes: NotesEnCours) -> String {
        if notes.nombreInvalides > 0 { return Pluriel.texte(notes.nombreInvalides, "note") + " à corriger avant l’enregistrement" }
        if notes.estModifiee { return "Modifications non enregistrées" }
        let suivis = notes.lignes.map(\.suivi)
        let conflits = suivis.filter { $0 == .conflit }.count
        if conflits > 0 { return Pluriel.texte(conflits, "conflit") + " à résoudre" }
        let enAttente = suivis.filter { $0 == .enAttente }.count
        if enAttente > 0 { return "Enregistré sur l’appareil · " + Pluriel.texte(enAttente, "note") + " à synchroniser" }
        let dates = suivis.compactMap { suivi -> Date? in
            if case .synchronise(let date) = suivi { return date }
            return nil
        }
        return dates.max().map { "Synchronisé \(FormatDate.proche($0))" } ?? "Aucune modification"
    }
}

/// Mot joint à une note (FR-NOT-001). Il s'enregistre avec la grille, comme la note.
private struct CommentaireDeNote: View {
    let eleve: String
    @Binding var commentaire: String
    @Environment(\.dismiss) private var fermer
    @State private var saisi = ""

    var body: some View {
        NavigationStack {
            Form {
                Section {
                    TextField("Commentaire", text: $saisi, axis: .vertical).lineLimit(3...8)
                } footer: {
                    Text("L’équipe le lit dès l’enregistrement ; la famille, une fois la note publiée.")
                }
            }
            .navigationTitle(eleve)
            .navigationBarTitleDisplayMode(.inline)
            .toolbar {
                ToolbarItem(placement: .cancellationAction) { Button("Annuler") { fermer() } }
                ToolbarItem(placement: .confirmationAction) {
                    Button("Terminé") {
                        commentaire = saisi
                        fermer()
                    }
                }
            }
        }
        .presentationDetents([.medium, .large])
        .onAppear { saisi = commentaire }
    }
}

private struct LigneNoteView: View {
    let ligne: NotesEnCours.Ligne
    let controle: NotesEnCours.Controle
    let maximum: Decimal
    let modifiable: Bool
    let saisie: Saisie?
    @ObservedObject var session: SessionDeTravail
    var focus: FocusState<UUID?>.Binding
    @Binding var texte: String
    @Binding var absent: Bool
    @Binding var commentaire: String
    let recharger: () async -> Void

    @Environment(\.dynamicTypeSize) private var taille
    @State private var resolutionOuverte = false
    @State private var commentaireOuvert = false

    var body: some View {
        VStack(alignment: .leading, spacing: 4) {
            let disposition = taille.isAccessibilitySize
                ? AnyLayout(VStackLayout(alignment: .leading, spacing: 8))
                : AnyLayout(HStackLayout(spacing: 8))
            disposition {
                Text(ligne.eleve.displayName)
                    .frame(maxWidth: .infinity, alignment: .leading)
                if modifiable {
                    champ
                    menu
                } else {
                    Text(valeurLue).font(.body.monospacedDigit())
                }
            }
            if case .invalide(let message) = controle {
                Text(message).font(.footnote).foregroundStyle(TonStatut.danger.texte)
            }
            if !commentaire.isEmpty {
                Text(commentaire)
                    .font(.footnote)
                    .foregroundStyle(.secondary)
                    .accessibilityLabel("Commentaire : \(commentaire)")
            }
            if saisie != nil {
                Button { resolutionOuverte = true } label: {
                    StatutEnLigne(
                        texte: ligne.suivi == .conflit ? "Conflit à résoudre" : "Note refusée, voir la raison",
                        ton: .danger, symbole: "exclamationmark.triangle"
                    )
                }
                .frame(minHeight: Mesure.cibleTactile)
            }
        }
        .padding(.vertical, 2)
        .sheet(isPresented: $resolutionOuverte) { resolution }
        .sheet(isPresented: $commentaireOuvert) {
            CommentaireDeNote(eleve: ligne.eleve.displayName, commentaire: $commentaire)
        }
    }

    private var valeurLue: String {
        switch controle {
        case .absent: return "Absent"
        case .valide(let note): return FormatNote.texte(note)
        case .manquante, .invalide: return "—"
        }
    }

    private var estInvalide: Bool {
        if case .invalide = controle { return true }
        return false
    }

    private var champ: some View {
        TextField(absent ? "Absent" : "Note", text: $texte)
            .keyboardType(.decimalPad)
            .multilineTextAlignment(.trailing)
            .font(.body.monospacedDigit())
            .focused(focus, equals: ligne.id)
            .padding(.horizontal, 12)
            .frame(width: 96)
            .frame(minHeight: Mesure.cibleTactile)
            .overlay {
                RoundedRectangle(cornerRadius: 6)
                    .strokeBorder(estInvalide ? TonStatut.danger.texte : Color(uiColor: .systemGray))
                    .allowsHitTesting(false)
            }
            .accessibilityLabel("Note de \(ligne.eleve.displayName), sur \(FormatNote.texte(maximum))")
    }

    private var menu: some View {
        Menu {
            Button(commentaire.isEmpty ? "Ajouter un commentaire" : "Modifier le commentaire") { commentaireOuvert = true }
            Toggle("Absent à l’évaluation", isOn: $absent)
            Button("Effacer la note", role: .destructive) { texte = "" }
                .disabled(texte.isEmpty)
        } label: {
            Image(systemName: "ellipsis")
                .frame(width: Mesure.cibleTactile, height: Mesure.cibleTactile)
                .contentShape(Rectangle())
        }
        .accessibilityLabel("Autres actions pour \(ligne.eleve.displayName)")
    }

    @ViewBuilder
    private var resolution: some View {
        NavigationStack {
            Form {
                if let saisie {
                    Section(saisie.sujet) {
                        ResolutionView(session: session, saisie: saisie) {
                            await recharger()
                            resolutionOuverte = false
                        }
                    }
                } else {
                    Text("Cette note est à jour.")
                }
            }
            .navigationTitle(ligne.eleve.displayName)
            .navigationBarTitleDisplayMode(.inline)
            .toolbar {
                ToolbarItem(placement: .cancellationAction) { Button("Fermer") { resolutionOuverte = false } }
            }
        }
        .presentationDetents([.medium, .large])
    }
}
