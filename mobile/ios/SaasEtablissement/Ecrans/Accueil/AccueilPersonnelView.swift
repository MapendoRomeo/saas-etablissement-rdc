import SaasKit
import SwiftUI

/// « Ma journée » (direction-artistique § 8.18) : le cours en cours et son appel, les cours du
/// matin et de l'après-midi, puis les appels et les notes qui restent à faire.
struct AccueilPersonnelView: View {
    @EnvironmentObject private var session: SessionDeTravail

    var body: some View {
        JourneeView(session: session, jour: session.aujourdhui)
            // Le lendemain, tout se recharge : ces listes sont celles d'un jour.
            .id(session.aujourdhui)
            .navigationTitle("Ma journée")
            .navigationDestination(for: RouteAppel.self) { AppelView(session: session, route: $0) }
            .navigationDestination(for: Evaluation.self) { GrilleNotesView(session: session, evaluation: $0) }
    }
}

private struct JourneeView: View {
    @ObservedObject var session: SessionDeTravail
    @StateObject private var appels: Chargeur<JourneeAppels>
    @StateObject private var coursAAppeler: Chargeur<JourneeDeCours>
    @StateObject private var emploi: Chargeur<EmploiDuTemps>
    @StateObject private var notes: Chargeur<[Evaluation]>
    @State private var appelDemande: RouteAppel?
    private let jour: JourCalendaire

    init(session: SessionDeTravail, jour: JourCalendaire) {
        self.session = session
        self.jour = jour
        _appels = StateObject(wrappedValue: Chargeur(session.presences.journee(jour)))
        _coursAAppeler = StateObject(wrappedValue: Chargeur(session.presences.cours(jour)))
        _emploi = StateObject(wrappedValue: Chargeur(session.scolarite.monEmploiDuTemps()))
        _notes = StateObject(wrappedValue: Chargeur(session.notes.aCompleter()))
    }

    private func peut(_ permission: String, _ module: String) -> Bool { session.profil?.peut(permission, module: module) == true }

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
            if peut("attendance.read", "attendance") {
                if parCours { coursDuJour } else { appelsDuJour }
            }
            if peut("grade.create", "assessment"), let evaluations = notes.valeur, !evaluations.isEmpty { notesASaisir(evaluations) }
        }
        .task(id: parCours) { await charger() }
        .refreshable { await Task { await charger() }.value }
        .navigationDestination(isPresented: Binding(
            get: { appelDemande != nil }, set: { if !$0 { appelDemande = nil } }
        )) {
            if let appelDemande { AppelView(session: session, route: appelDemande) }
        }
    }

    /// L'école fait l'appel à chaque cours, d'après le dernier choix fait dans « Présences ».
    private var parCours: Bool { session.momentAppel == .cours }

    private func charger() async {
        if peut("attendance.read", "attendance") {
            if parCours { await coursAAppeler.charger() } else { await appels.charger() }
        }
        if peut("timetable.read", "timetable") { await emploi.charger() }
        if peut("grade.create", "assessment") { await notes.charger() }
    }

    // MARK: Cours

    @ViewBuilder
    private func cours(_ semaine: EmploiDuTemps) -> some View {
        let aujourdhui = semaine.cours(duJour: jour.jourDeSemaine)
        if let enCours = semaine.coursEnCours(jour: jour, heure: session.heure) {
            Section("En ce moment") {
                ligne(enCours)
                if let route = appelAFaire(enCours) {
                    BoutonPrincipal(titre: "Faire l’appel") { appelDemande = route }
                }
            }
        }
        if aujourdhui.isEmpty {
            if let prochain = semaine.prochainCours(jour: jour, heure: session.heure) {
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
                ForEach(cours) { ligne($0) }
            }
        }
    }

    /// Ce que le serveur dit de ce cours : l'état de son appel, et s'il est à la charge de ce compte.
    private func connu(_ cours: EmploiDuTemps.Cours) -> CoursAAppeler? {
        coursAAppeler.valeur?.items.first { $0.classe.id == cours.classe?.id && $0.slot.id == cours.slotId }
    }

    /// Un cours mène à son appel, pour qui le fait.
    @ViewBuilder
    private func ligne(_ cours: EmploiDuTemps.Cours) -> some View {
        if peut("attendance.create", "attendance"), let route = connu(cours).map({ RouteAppel($0, jour: jour) }) ?? RouteAppel(cours, jour: jour),
           !route.estSansObjet {
            NavigationLink(value: route) { LigneCours(cours: cours, montrerClasse: true) }
                .listRowSeparator(.hidden)
                .accessibilityHint("Ouvre l’appel de ce cours")
        } else {
            LigneCours(cours: cours, montrerClasse: true)
        }
    }

    /// Appel à faire pendant ce cours, s'il est à la charge de ce compte et pas encore transmis.
    private func appelAFaire(_ cours: EmploiDuTemps.Cours) -> RouteAppel? {
        guard peut("attendance.create", "attendance") else { return nil }
        if parCours {
            guard let connu = connu(cours), connu.estAppelable, connu.session.map({ $0.status == .ouverte }) ?? true,
                  !dejaFait(connu.seance(le: jour))
            else { return nil }
            return RouteAppel(connu, jour: jour)
        }
        guard let seance = SeanceAppel.pendant(cours, session.momentAppel, date: jour), !dejaFait(seance) else { return nil }
        guard let classe = appels.valeur?.classes.first(where: { $0.id == seance.classId }), classe.canRecord != false,
              classe.feuille(seance).map({ $0.status == .ouverte }) ?? true, classe.appelsQuiRecouvrent(seance).isEmpty
        else { return nil }
        return RouteAppel(classe, seance)
    }

    /// Enregistré ou validé depuis cet appareil, alors que la liste affichée peut dater d'avant.
    private func dejaFait(_ seance: SeanceAppel) -> Bool {
        session.appelEnAttente(seance) || session.etatFile.estValidee(seance)
    }

    // MARK: À faire

    private var appelsDuJour: some View {
        Section("Appels du jour") {
            if let journee = appels.valeur {
                ForEach(journee.classes) { LienDAppel(session: session, classe: $0, jour: jour) }
                if journee.classes.isEmpty {
                    Text("Aucune classe ne vous est confiée pour l’appel.").foregroundStyle(.secondary)
                }
            } else {
                attente(appels)
            }
        }
    }

    /// Un surveillant a les cours de toute l'école : ceux du moment ici, tous dans « Présences ».
    private var coursDuJour: some View {
        Section("Appels du jour") {
            if let journee = coursAAppeler.valeur {
                let heure = session.heure
                let enCours = journee.lesSiens.filter { $0.aLieu(a: heure) }
                ForEach((enCours + journee.lesSiens.filter { !$0.aLieu(a: heure) }).prefix(8)) {
                    LienDeCours(session: session, cours: $0, jour: jour)
                }
                if journee.items.isEmpty {
                    Text("Aucun cours à appeler aujourd’hui.").foregroundStyle(.secondary)
                } else if journee.lesSiens.count > 8, session.onglets.contains(.presences) {
                    Button("Voir tous les cours du jour") { session.onglet = .presences }
                }
            } else {
                attente(coursAAppeler)
            }
        }
    }

    @ViewBuilder
    private func attente<Valeur: Sendable>(_ chargeur: Chargeur<Valeur>) -> some View {
        if let erreur = chargeur.erreur {
            MessageDErreur(texte: MessagesErreur.texte(erreur))
            Button("Réessayer") { Task { await chargeur.charger() } }
        } else {
            Text("Chargement…").foregroundStyle(.secondary)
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
