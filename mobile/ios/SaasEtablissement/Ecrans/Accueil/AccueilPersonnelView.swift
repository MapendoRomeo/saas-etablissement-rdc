import SaasKit
import SwiftUI

/// « Ma journée » : ce qui est à traiter, le prochain cours, les appels du jour.
struct AccueilPersonnelView: View {
    @EnvironmentObject private var session: SessionDeTravail

    var body: some View {
        JourneeView(session: session)
            .navigationTitle("Ma journée")
            .navigationDestination(for: RouteAppel.self) { AppelView(session: session, route: $0) }
    }
}

private struct JourneeView: View {
    @ObservedObject var session: SessionDeTravail
    @StateObject private var appels: Chargeur<JourneeAppels>
    @StateObject private var emploi: Chargeur<EmploiDuTemps>
    private let jour: JourCalendaire

    init(session: SessionDeTravail) {
        self.session = session
        let jour = JourCalendaire(date: Date())
        self.jour = jour
        _appels = StateObject(wrappedValue: Chargeur(session.presences.journee(jour)))
        _emploi = StateObject(wrappedValue: Chargeur(session.scolarite.monEmploiDuTemps()))
    }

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
            if session.profil?.peut("timetable.read") == true { prochainCours }
            if session.profil?.peut("attendance.read") == true { appelsDuJour }
        }
        .task { await charger() }
        .refreshable { await Task { await charger() }.value }
    }

    private func charger() async {
        if session.profil?.peut("attendance.read") == true { await appels.charger() }
        if session.profil?.peut("timetable.read") == true { await emploi.charger() }
    }

    @ViewBuilder
    private var prochainCours: some View {
        if let semaine = emploi.valeur, !semaine.entries.isEmpty {
            Section("Prochain cours") {
                if let prochain = semaine.prochainCours(jour: jour, heure: HeureLocale(date: Date())) {
                    LigneCours(cours: prochain.cours, montrerClasse: true)
                    if prochain.jour != jour {
                        Text(prochain.jour.titre).font(.subheadline).foregroundStyle(.secondary)
                    }
                }
                NavigationLink("Emploi du temps") {
                    EmploiDuTempsView(ressource: session.scolarite.monEmploiDuTemps(), montrerClasse: true)
                }
            }
        }
    }

    private var appelsDuJour: some View {
        Section("Appels du jour") {
            if let journee = appels.valeur {
                ForEach(journee.classes) { classe in
                    NavigationLink(value: RouteAppel(classe: classe.classe, jour: jour, feuille: classe.session?.id)) {
                        LigneAppelDuJour(classe: classe, enAttente: false)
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
}
