import SaasKit
import SwiftUI

/// Appels d'un jour : classe par classe pour la journée ou une demi-journée, ou cours par cours.
struct PresencesView: View {
    @EnvironmentObject private var session: SessionDeTravail
    /// Un autre jour que le jour même, choisi pour compléter un appel ; oublié le lendemain.
    @State private var autreJour: JourCalendaire?

    private var jour: JourCalendaire { autreJour ?? session.aujourdhui }

    var body: some View {
        Group {
            if session.momentAppel == .cours {
                ListeDesCours(session: session, jour: jour)
            } else {
                ListeDesAppels(session: session, jour: jour)
            }
        }
        .id(jour)
        .safeAreaInset(edge: .top, spacing: 0) { entete }
        .navigationTitle("Présences")
        .toolbar {
            ToolbarItem(placement: .primaryAction) {
                DatePicker(
                    "Jour de l’appel",
                    selection: Binding(get: { jour.midi }, set: { choisir(JourCalendaire(date: $0)) }),
                    in: ...Date(),
                    displayedComponents: .date
                )
                .labelsHidden()
            }
        }
        .onChange(of: session.aujourdhui) { _ in autreJour = nil }
        .navigationDestination(for: RouteAppel.self) { AppelView(session: session, route: $0) }
    }

    private func choisir(_ nouveau: JourCalendaire) { autreJour = nouveau == session.aujourdhui ? nil : nouveau }

    private var entete: some View {
        VStack(spacing: 0) {
            VStack(alignment: .leading, spacing: 8) {
                Text(jour.titre).font(.subheadline).foregroundStyle(.secondary)
                Picker("Moment de l’appel", selection: $session.momentAppel) {
                    ForEach(MomentAppel.allCases, id: \.self) { Text($0.libelle).tag($0) }
                }
                .pickerStyle(.segmented)
            }
            .frame(maxWidth: .infinity, alignment: .leading)
            .padding(.horizontal, Mesure.marge)
            .padding(.vertical, 8)
            .background(Color(uiColor: .systemBackground))
            if session.ecrans.contains(.justificatifs) {
                AccesEnTete(titre: "Justificatifs d’absence", symbole: "doc.text") { JustificatifsView(session: session) }
            }
        }
        .partieFixe()
    }
}

struct RouteAppel: Hashable {
    let classe: ReferenceClasse
    let seance: SeanceAppel
    /// « Journée », « Matin », « Mathématiques, 1re heure, 07:30 »
    let titre: String
    /// Feuille existante, pour un compte qui consulte sans pouvoir saisir.
    let feuille: UUID?
    let peutSaisir: Bool
    /// Appels du même jour qui couvrent déjà celui-ci : l'écran les montre avant d'en créer un de plus.
    let recouverts: [ClasseDuJour.Resume]
    /// Cours trouvé parmi les appels déjà faits : seul le serveur sait s'il est à cette personne.
    var droitAVerifier = false

    var jour: JourCalendaire { seance.date }
    /// Rien à faire ni à lire : l'appel d'un collègue, pas encore commencé.
    var estSansObjet: Bool { !peutSaisir && feuille == nil && recouverts.isEmpty }

    init(_ classe: ClasseDuJour, _ seance: SeanceAppel, titre: String? = nil) {
        let existante = classe.feuille(seance)
        self.classe = classe.classe
        self.seance = seance
        self.titre = titre ?? existante?.titre ?? seance.moment.libelle
        feuille = existante?.id
        peutSaisir = classe.canRecord ?? true
        recouverts = classe.appelsQuiRecouvrent(seance)
    }

    init(_ cours: CoursAAppeler, jour: JourCalendaire) {
        classe = cours.classe
        seance = cours.seance(le: jour)
        titre = cours.titre
        feuille = cours.session?.id
        peutSaisir = cours.canRecord ?? true
        recouverts = []
    }

    /// `nil` quand l'emploi du temps ne dit pas le créneau du cours.
    init?(_ cours: EmploiDuTemps.Cours, jour: JourCalendaire) {
        guard let classe = cours.classe, let seance = SeanceAppel.pendant(cours, .cours, date: jour) else { return nil }
        self.classe = classe
        self.seance = seance
        titre = "\(cours.subject.name), \(cours.startTime.texte)"
        feuille = nil
        peutSaisir = true
        recouverts = []
    }

    /// Une feuille déjà faite, à la place de celle qui était demandée.
    init(_ appel: ClasseDuJour.Resume, aLaPlaceDe route: RouteAppel) {
        classe = route.classe
        seance = SeanceAppel(
            classId: route.classe.id, date: route.jour, sessionType: appel.sessionType ?? "daily",
            halfDay: appel.halfDay, slotId: appel.slotId
        )
        titre = appel.titre
        feuille = appel.id
        peutSaisir = route.peutSaisir
        recouverts = []
        droitAVerifier = appel.moment == .cours
    }
}

/// Une ligne par classe accessible, avec l'état de son appel.
private struct ListeDesAppels: View {
    @ObservedObject var session: SessionDeTravail
    let jour: JourCalendaire
    @StateObject private var chargeur: Chargeur<JourneeAppels>

    init(session: SessionDeTravail, jour: JourCalendaire) {
        self.session = session
        self.jour = jour
        _chargeur = StateObject(wrappedValue: Chargeur(session.presences.journee(jour)))
    }

    var body: some View {
        VueChargee(chargeur: chargeur) { journee in
            if journee.classes.isEmpty {
                EtatVide(phrase: "Aucune classe ne vous est confiée pour l’appel.", symbole: "checklist")
            } else {
                List(journee.classes) { LienDAppel(session: session, classe: $0, jour: jour) }
                    .listStyle(.plain)
            }
        }
    }
}

/// Une classe et son appel, au moment que l'école a l'habitude d'appeler.
struct LienDAppel: View {
    @ObservedObject var session: SessionDeTravail
    let classe: ClasseDuJour
    let jour: JourCalendaire

    var body: some View {
        let seance = SeanceAppel.pour(session.momentAppel, classe: classe.id, date: jour) ?? .journaliere(classe: classe.id, date: jour)
        VersLAppel(route: RouteAppel(classe, seance)) {
            VStack(alignment: .leading, spacing: 4) {
                Text(classe.classe.displayName).font(.headline)
                HStack(spacing: 8) {
                    Text(Pluriel.texte(classe.studentCount, "élève"))
                        .font(.subheadline)
                        .foregroundStyle(.secondary)
                    EtatDAppel(
                        feuille: classe.feuille(seance), enAttente: session.appelEnAttente(seance),
                        validee: session.etatFile.estValidee(seance), aFaire: classe.canRecord != false && classe.studentCount > 0,
                        recouverts: classe.appelsQuiRecouvrent(seance)
                    )
                }
            }
            .padding(.vertical, 4)
            .accessibilityElement(children: .combine)
        }
    }
}

/// Une ligne qui mène à son appel, s'il y a quelque chose à y faire ou à y lire.
private struct VersLAppel<Ligne: View>: View {
    let route: RouteAppel
    @ViewBuilder let ligne: Ligne

    var body: some View {
        if route.estSansObjet { ligne } else { NavigationLink(value: route) { ligne } }
    }
}

private struct EtatDAppel: View {
    let feuille: ClasseDuJour.Resume?
    let enAttente: Bool
    /// Envoyé depuis cet appareil, alors que la liste affichée peut dater d'avant.
    let validee: Bool
    /// Cette personne peut le faire ; un collègue, sinon.
    let aFaire: Bool
    var recouverts: [ClasseDuJour.Resume] = []

    var body: some View {
        if enAttente {
            StatutEnLigne(texte: "À synchroniser", ton: .alerte, symbole: "arrow.triangle.2.circlepath")
        } else if let feuille, feuille.status != .ouverte {
            StatutEnLigne(texte: feuille.bilan)
        } else if validee {
            StatutEnLigne(texte: "Appel transmis")
        } else if !recouverts.isEmpty {
            StatutEnLigne(
                texte: ClasseDuJour.dejaAppelee(recouverts), ton: recouverts.allSatisfy(\.estFait) ? .neutre : .alerte, symbole: "clock"
            )
        } else if aFaire {
            StatutEnLigne(texte: feuille == nil ? "Appel à faire" : "Appel commencé", ton: .alerte, symbole: "clock")
        } else {
            StatutEnLigne(texte: feuille == nil ? "Pas encore fait" : "Appel commencé")
        }
    }
}

/// L'appel cours par cours : celui qui a lieu d'abord, puis la journée dans l'ordre des heures.
private struct ListeDesCours: View {
    @ObservedObject var session: SessionDeTravail
    let jour: JourCalendaire
    @StateObject private var chargeur: Chargeur<JourneeDeCours>
    @State private var tous = false

    init(session: SessionDeTravail, jour: JourCalendaire) {
        self.session = session
        self.jour = jour
        _chargeur = StateObject(wrappedValue: Chargeur(session.presences.cours(jour)))
    }

    var body: some View {
        VueChargee(chargeur: chargeur) { journee in
            if journee.items.isEmpty {
                EtatVide(
                    phrase: journee.classesWithoutTimetable?.isEmpty == false
                        ? "Aucun emploi du temps n’est publié pour vos classes : l’appel par cours le suit. Demandez à la direction de le publier."
                        : "Aucun cours n’est prévu ce jour-là pour vos classes.",
                    symbole: "calendar",
                    action: ("Voir l’appel de la journée", { session.momentAppel = .journee })
                )
            } else {
                liste(journee)
            }
        }
    }

    private func liste(_ journee: JourneeDeCours) -> some View {
        let siens = journee.lesSiens
        let affiches = tous ? journee.items : siens
        let enCours = affiches.filter { jour == session.aujourdhui && $0.aLieu(a: session.heure) }
        let autres = affiches.filter { !enCours.contains($0) }
        return List {
            if !enCours.isEmpty {
                Section("En ce moment") { ForEach(enCours) { LienDeCours(session: session, cours: $0, jour: jour) } }
            }
            if !autres.isEmpty {
                Section(enCours.isEmpty ? "Cours du jour" : "Autres cours du jour") {
                    ForEach(autres) { LienDeCours(session: session, cours: $0, jour: jour) }
                }
            }
            if siens.count < journee.items.count {
                Button(tous
                    ? "Voir seulement mes cours"
                    : "Voir " + Pluriel.texte(journee.items.count - siens.count, "autre cours", "autres cours") + " de mes classes"
                ) { tous.toggle() }
            }
            if let classes = journee.classesSansEmploi {
                Text("Sans emploi du temps publié, donc sans cours ici : \(classes).")
                    .font(.footnote)
                    .foregroundStyle(.secondary)
            }
        }
        .listStyle(.plain)
    }
}

/// Matière, classe, heure et salle d'un cours, avec l'état de son appel.
struct LienDeCours: View {
    @ObservedObject var session: SessionDeTravail
    let cours: CoursAAppeler
    let jour: JourCalendaire

    var body: some View {
        let route = RouteAppel(cours, jour: jour)
        VersLAppel(route: route) {
            VStack(alignment: .leading, spacing: 4) {
                Text(cours.matiere).font(.headline)
                Text(cours.detail)
                    .font(.subheadline.monospacedDigit())
                    .foregroundStyle(.secondary)
                EtatDAppel(
                    feuille: cours.session, enAttente: session.appelEnAttente(route.seance),
                    validee: session.etatFile.estValidee(route.seance), aFaire: cours.estAppelable
                )
            }
            .padding(.vertical, 4)
            .accessibilityElement(children: .combine)
        }
    }
}
