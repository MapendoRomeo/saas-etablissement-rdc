import SaasKit
import SwiftUI

/// « Ma journée » (direction-artistique § 8.18) : le cours en cours et son appel, les cours du
/// matin et de l'après-midi, puis les appels et les notes qui restent à faire.
struct AccueilPersonnelView: View {
    @EnvironmentObject private var session: SessionDeTravail

    var body: some View {
        JourneeView(session: session)
            .navigationTitle("Ma journée")
            .navigationDestination(for: RouteAppel.self) { AppelView(session: session, route: $0) }
            .navigationDestination(for: Evaluation.self) { GrilleNotesView(session: session, evaluation: $0) }
    }
}

private struct JourneeView: View {
    @ObservedObject var session: SessionDeTravail
    @StateObject private var appels: Chargeur<JourneeAppels>
    @StateObject private var emploi: Chargeur<EmploiDuTemps>
    @StateObject private var notes: Chargeur<[Evaluation]>
    @State private var appelDemande: RouteAppel?
    private let jour: JourCalendaire

    init(session: SessionDeTravail) {
        self.session = session
        let jour = JourCalendaire(date: Date())
        self.jour = jour
        _appels = StateObject(wrappedValue: Chargeur(session.presences.journee(jour)))
        _emploi = StateObject(wrappedValue: Chargeur(session.scolarite.monEmploiDuTemps()))
        _notes = StateObject(wrappedValue: Chargeur(session.notes.aCompleter()))
    }

    private func peut(_ permission: String) -> Bool { session.profil?.peut(permission) == true }

    var body: some View {
        List {
            Section {
                VStack(alignment: .leading, spacing: 4) {
                    Text(session.profil?.nomAffiche ?? session.ouverte.email).font(.headline)
                    Text("\(session.ouverte.etablissement.tenantName) · \(jour.titre)")
                        .font(.subheadline)
                        .foregroundStyle(.secondary)
                }
            }
            if session.etatFile.nombreATraiter > 0 {
                Section("À traiter") {
                    NavigationLink {
                        SynchronisationView()
                    } label: {
                        StatutEnLigne(
                            texte: Pluriel.texte(session.etatFile.nombreATraiter, "saisie") + " à vérifier",
                            ton: .danger, symbole: "exclamationmark.triangle"
                        )
                    }
                }
            }
            if let semaine = emploi.valeur, !semaine.entries.isEmpty { cours(semaine) }
            if peut("attendance.read") { appelsDuJour }
            if peut("grade.create"), let evaluations = notes.valeur, !evaluations.isEmpty { notesASaisir(evaluations) }
        }
        .task { await charger() }
        .refreshable { await Task { await charger() }.value }
        .navigationDestination(isPresented: Binding(
            get: { appelDemande != nil }, set: { if !$0 { appelDemande = nil } }
        )) {
            if let appelDemande { AppelView(session: session, route: appelDemande) }
        }
    }

    private func charger() async {
        if peut("attendance.read") { await appels.charger() }
        if peut("timetable.read") { await emploi.charger() }
        if peut("grade.create") { await notes.charger() }
    }

    // MARK: Cours

    @ViewBuilder
    private func cours(_ semaine: EmploiDuTemps) -> some View {
        let aujourdhui = semaine.cours(duJour: jour.jourDeSemaine)
        if let enCours = semaine.coursEnCours(jour: jour, heure: HeureLocale(date: Date())) {
            Section("En ce moment") {
                LigneCours(cours: enCours, montrerClasse: true)
                if let route = appelAFaire(enCours) {
                    BoutonPrincipal(titre: "Faire l’appel") { appelDemande = route }
                }
            }
        }
        if aujourdhui.isEmpty {
            if let prochain = semaine.prochainCours(jour: jour, heure: HeureLocale(date: Date())) {
                Section("Prochain cours") {
                    LigneCours(cours: prochain.cours, montrerClasse: true)
                    Text(prochain.jour.titre).font(.subheadline).foregroundStyle(.secondary)
                }
            }
        } else {
            demiJournee("Matin", aujourdhui.filter(\.estLeMatin))
            demiJournee("Après-midi", aujourdhui.filter { !$0.estLeMatin })
        }
        Section {
            NavigationLink("Emploi du temps de la semaine") {
                EmploiDuTempsView(ressource: session.scolarite.monEmploiDuTemps(), montrerClasse: true)
            }
        }
    }

    @ViewBuilder
    private func demiJournee(_ titre: String, _ cours: [EmploiDuTemps.Cours]) -> some View {
        if !cours.isEmpty {
            Section(titre) {
                ForEach(cours) { LigneCours(cours: $0, montrerClasse: true) }
            }
        }
    }

    /// Appel de la classe du cours, s'il est à la charge de ce compte et pas encore transmis.
    private func appelAFaire(_ cours: EmploiDuTemps.Cours) -> RouteAppel? {
        guard peut("attendance.create"), let classe = appels.valeur?.classes.first(where: { $0.id == cours.classe?.id }),
              classe.canRecord != false, classe.session.map({ $0.status == .ouverte }) ?? true,
              !session.appelEnAttente(classe: classe.id, jour: jour)
        else { return nil }
        return RouteAppel(classe, jour: jour)
    }

    // MARK: À faire

    private var appelsDuJour: some View {
        Section("Appels du jour") {
            if let journee = appels.valeur {
                ForEach(journee.classes) { classe in
                    NavigationLink(value: RouteAppel(classe, jour: jour)) {
                        LigneAppelDuJour(classe: classe, enAttente: session.appelEnAttente(classe: classe.id, jour: jour))
                    }
                }
                if journee.classes.isEmpty {
                    Text("Aucune classe ne vous est confiée pour l’appel.").foregroundStyle(.secondary)
                }
            } else if let erreur = appels.erreur {
                MessageDErreur(texte: MessagesErreur.texte(erreur))
                Button("Réessayer") { Task { await appels.charger() } }
            } else {
                Text("Chargement…").foregroundStyle(.secondary)
            }
        }
    }

    private func notesASaisir(_ evaluations: [Evaluation]) -> some View {
        Section("Notes à saisir") {
            ForEach(evaluations.prefix(5)) { evaluation in
                NavigationLink(value: evaluation) { LigneEvaluation(evaluation: evaluation, montrerCours: true) }
            }
            if evaluations.count > 5, session.onglets.contains(.notes) {
                Button("Voir toutes les notes") { session.onglet = .notes }
            }
        }
    }
}
