import SaasKit
import SwiftUI

/// UX-ATT, ux-design § 8.3 : l'appel d'une classe, avec ou sans réseau. Aucune animation.
struct AppelView: View {
    @ObservedObject var session: SessionDeTravail
    let route: RouteAppel
    @StateObject private var modele: ModeleAppel
    @State private var ligneOuverte: LigneChoisie?
    @Environment(\.scenePhase) private var scene

    init(session: SessionDeTravail, route: RouteAppel) {
        self.session = session
        self.route = route
        _modele = StateObject(wrappedValue: ModeleAppel(session: session, route: route))
    }

    var body: some View {
        Group {
            if let appel = modele.appel {
                if appel.lignes.isEmpty {
                    EtatVide(phrase: "Aucun élève n’est inscrit dans cette classe.", symbole: "person.3")
                } else {
                    liste(appel)
                }
            } else if let erreur = modele.erreur {
                EtatErreur(erreur: erreur) { Task { await modele.charger() } }
            } else {
                Squelette(lignes: 8)
            }
        }
        .navigationTitle(route.classe.displayName)
        .navigationBarTitleDisplayMode(.inline)
        .task { await modele.charger() }
        .onChange(of: session.etatFile) { modele.actualiser($0) }
        .onChange(of: scene) { if $0 != .active { modele.conserver() } }
        .onDisappear { modele.conserver() }
        .sheet(item: $ligneOuverte) { choisie in
            DetailLigneAppel(modele: modele, session: session, id: choisie.id)
        }
        .alert("Enregistrement impossible", isPresented: $modele.echecEnregistrement) {
            Button("Fermer", role: .cancel) {}
        } message: {
            Text("L’appel n’a pas pu être écrit sur cet appareil. Libérez de l’espace de stockage puis réessayez.")
        }
        .confirmationDialog(
            "\(Pluriel.texte(modele.appel?.compteurs.sansStatut ?? 0, "élève")) sans statut",
            isPresented: $modele.confirmerIncomplet, titleVisibility: .visible
        ) {
            Button("Enregistrer l’appel incomplet") { Task { await modele.enregistrer(incomplet: true) } }
            Button("Continuer l’appel", role: .cancel) {}
        } message: {
            Text("L’appel ne sera transmis à l’établissement qu’une fois tous les élèves notés.")
        }
    }

    private func liste(_ appel: AppelEnCours) -> some View {
        List {
            Section {
                ForEach(appel.lignes) { ligne in
                    LigneEleve(ligne: ligne, modifiable: modele.modifiable) { statut in
                        modele.definir(statut, pour: ligne.id)
                    } ouvrir: {
                        ligneOuverte = LigneChoisie(id: ligne.id)
                    }
                }
            } header: {
                VStack(alignment: .leading, spacing: 4) {
                    Text(route.jour.titre)
                    if modele.modifiable { Text("P présent · A absent · R retard · J justifié") }
                }
                .font(.footnote)
                .textCase(nil)
            }
        }
        .listStyle(.plain)
        .transaction { $0.animation = nil }
        .refreshable { await Task { await modele.charger() }.value }
        .safeAreaInset(edge: .top, spacing: 0) { bandeau }
        .safeAreaInset(edge: .bottom, spacing: 0) { barre(appel) }
    }

    @ViewBuilder
    private var bandeau: some View {
        if modele.etat == .verrouillee {
            Bandeau(ton: .info, symbole: "lock", phrase: "Cet appel est verrouillé. Demandez une correction à la direction.")
        } else if !modele.modifiable {
            Bandeau(ton: .info, symbole: "eye", phrase: modele.etat == .transmise
                ? "Cet appel est transmis. Demandez une correction à la direction."
                : "Consultation seule : votre rôle ne permet pas de faire cet appel.")
        } else if modele.provientDuCache, let date = modele.misAJourLe {
            Bandeau(ton: .alerte, symbole: "wifi.slash", phrase: "Hors ligne. Liste du \(FormatDate.courtAvecHeure(date)).")
        }
    }

    private func barre(_ appel: AppelEnCours) -> some View {
        let compteurs = appel.compteurs
        return VStack(alignment: .leading, spacing: 8) {
            ViewThatFits(in: .horizontal) {
                HStack(spacing: 12) { compteursTexte(compteurs) }
                VStack(alignment: .leading, spacing: 2) { compteursTexte(compteurs) }
            }
            .font(.subheadline.monospacedDigit())
            if modele.modifiable {
                HStack(spacing: 12) {
                    if appel.peutAnnulerRemplissage {
                        Button("Annuler") { modele.annulerRemplissage() }
                            .buttonStyle(.bordered).controlSize(.large)
                    } else if compteurs.sansStatut > 0 {
                        Button(compteurs.sansStatut == compteurs.total ? "Tout présent" : "Les autres présents") {
                            modele.marquerLesAutresPresents()
                        }
                        .buttonStyle(.bordered).controlSize(.large)
                    }
                    BoutonPrincipal(titre: "Enregistrer l’appel", titreEnCours: "Enregistrement…", enCours: modele.enCours) {
                        Task { await modele.enregistrer() }
                    }
                }
            }
            Text(modele.suivi(appel)).font(.footnote).foregroundStyle(.secondary)
        }
        .padding(Mesure.marge)
        .background(.bar)
    }

    @ViewBuilder
    private func compteursTexte(_ compteurs: AppelEnCours.Compteurs) -> some View {
        Text("Présents \(compteurs.presents)")
        Text("Absents \(compteurs.absents + compteurs.justifies)")
        Text("Retards \(compteurs.retards)")
        if compteurs.sansStatut > 0 {
            Text("À noter \(compteurs.sansStatut)").foregroundStyle(TonStatut.alerte.texte)
        }
    }
}

/// Élève dont la feuille de détail est ouverte.
private struct LigneChoisie: Identifiable {
    let id: UUID
}

@MainActor
final class ModeleAppel: ObservableObject {
    @Published private(set) var appel: AppelEnCours?
    @Published private(set) var etat: EtatSeance = .ouverte
    @Published private(set) var erreur: ErreurApi?
    @Published private(set) var misAJourLe: Date?
    @Published private(set) var provientDuCache = false
    /// Droit annoncé par le serveur pour cette feuille ; inconnu hors ligne.
    @Published private(set) var autoriseParLeServeur: Bool?
    @Published private(set) var enCours = false
    @Published var confirmerIncomplet = false
    @Published var echecEnregistrement = false

    let peutSaisir: Bool
    private let session: SessionDeTravail
    private let route: RouteAppel
    private let seance: SeanceAppel
    private var chargement = false

    init(session: SessionDeTravail, route: RouteAppel) {
        self.session = session
        self.route = route
        seance = .journaliere(classe: route.classe.id, date: route.jour)
        peutSaisir = route.peutSaisir && (session.profil?.peut("attendance.create") ?? false)
    }

    var modifiable: Bool { peutSaisir && etat != .verrouillee && autoriseParLeServeur != false }

    func charger() async {
        guard !chargement, appel?.estModifie != true else { return }
        chargement = true
        defer { chargement = false }
        let debut = Date()
        do {
            let feuille = try await lire()
            if !feuille.provientDuCache {
                let prefixe = AppelEnCours(seance: seance, feuille: [], file: EtatFile()).prefixe
                try? await session.file.oublierSynchronisees(prefixe: prefixe, avant: debut)
            }
            let file = await session.file.courant
            guard appel?.estModifie != true else { return }
            appel = AppelEnCours(seance: seance, feuille: feuille.lignes, file: file)
            etat = feuille.etat
            misAJourLe = feuille.misAJourLe
            provientDuCache = feuille.provientDuCache
            autoriseParLeServeur = feuille.estModifiable
            erreur = nil
        } catch {
            let echec = ErreurApi.depuis(error)
            if echec != .annulee { erreur = echec }
        }
    }

    private func lire() async throws -> FeuilleChargee {
        if peutSaisir { return try await session.presences.ouvrir(seance) }
        guard let id = route.feuille else {
            return FeuilleChargee(etat: .ouverte, estModifiable: false, lignes: [], misAJourLe: Date(), provientDuCache: false)
        }
        let lecture = try await session.presences.consulter(id).charger()
        return FeuilleChargee(
            etat: lecture.valeur.status, estModifiable: false, lignes: lecture.valeur.records,
            misAJourLe: lecture.misAJourLe, provientDuCache: lecture.provientDuCache
        )
    }

    func actualiser(_ file: EtatFile) { appel?.actualiser(file) }

    func definir(_ statut: StatutPresence, pour id: UUID) { appel?.definir(statut, pour: id) }
    func definirRetard(_ minutes: Int?, pour id: UUID) { appel?.definirRetard(minutes: minutes, pour: id) }
    func definirRemarque(_ texte: String, pour id: UUID) { appel?.definirRemarque(texte, pour: id) }
    func marquerLesAutresPresents() { appel?.marquerLesAutresPresents() }
    func annulerRemplissage() { appel?.annulerRemplissage() }

    /// Quitter l'écran ou l'application garde les statuts déjà posés, sans clôturer l'appel.
    func conserver() {
        guard modifiable, !enCours, let appel, appel.estModifie else { return }
        Task { await ecrire(appel, clore: false) }
    }

    /// Écrit sur l'appareil, puis envoie dès que possible. L'appel n'est clôturé que complet.
    func enregistrer(incomplet: Bool = false) async {
        guard !enCours, let appel else { return }
        let complet = appel.compteurs.estComplet
        if !complet, !incomplet {
            confirmerIncomplet = true
            return
        }
        await ecrire(appel, clore: complet && etat == .ouverte)
    }

    private func ecrire(_ appel: AppelEnCours, clore: Bool) async {
        enCours = true
        defer { enCours = false }
        do {
            try await session.enregistrer(
                appel.aEnregistrer,
                sujet: "Présences · \(route.classe.displayName) · \(route.jour.court)",
                transmettre: clore ? seance : nil
            )
            self.appel?.actualiser(session.etatFile)
        } catch {
            echecEnregistrement = true
        }
    }

    func suivi(_ appel: AppelEnCours) -> String {
        if appel.estModifie { return "Modifications non enregistrées" }
        let suivis = appel.lignes.map(\.suivi)
        let conflits = suivis.filter { $0 == .conflit }.count
        if conflits > 0 { return Pluriel.texte(conflits, "conflit") + " à résoudre : touchez l’élève concerné" }
        let enAttente = suivis.filter { $0 == .enAttente }.count
        if enAttente > 0 { return "Enregistré sur l’appareil · " + Pluriel.texte(enAttente, "saisie") + " à synchroniser" }
        if session.etatFile.transmissions.contains(where: { $0.seance == seance }) {
            return "Enregistré sur l’appareil · transmission en attente"
        }
        switch etat {
        case .transmise: return "Appel transmis"
        case .verrouillee: return "Appel verrouillé"
        default: break
        }
        let dates = suivis.compactMap { suivi -> Date? in
            if case .synchronise(let date) = suivi { return date }
            return nil
        }
        return dates.max().map { "Synchronisé \(FormatDate.proche($0))" } ?? "Appel non enregistré"
    }
}

/// Un élève et son statut. Aux grandes tailles de texte, le sélecteur passe sous le nom.
private struct LigneEleve: View {
    let ligne: AppelEnCours.Ligne
    let modifiable: Bool
    let choisir: (StatutPresence) -> Void
    let ouvrir: () -> Void

    @Environment(\.dynamicTypeSize) private var taille
    @Environment(\.horizontalSizeClass) private var largeur

    var body: some View {
        let disposition = taille.isAccessibilitySize
            ? AnyLayout(VStackLayout(alignment: .leading, spacing: 8))
            : AnyLayout(HStackLayout(spacing: 8))
        disposition {
            Button(action: ouvrir) {
                VStack(alignment: .leading, spacing: 2) {
                    Text(ligne.eleve.displayName)
                        .font(.body)
                        .foregroundStyle(.primary)
                        .multilineTextAlignment(.leading)
                    detail
                }
                .frame(maxWidth: .infinity, minHeight: Mesure.cibleTactile, alignment: .leading)
                .contentShape(Rectangle())
            }
            .buttonStyle(.plain)
            .accessibilityHint("Ouvre le détail : durée du retard, remarque, synchronisation")
            SelecteurDeStatut(
                eleve: ligne.eleve.displayName, choisi: ligne.valeur.statut,
                complet: largeur == .regular, choisir: choisir
            )
            .disabled(!modifiable)
        }
        .padding(.vertical, 2)
    }

    @ViewBuilder
    private var detail: some View {
        switch ligne.suivi {
        case .conflit:
            StatutEnLigne(texte: "Conflit à résoudre", ton: .danger, symbole: "exclamationmark.triangle")
        case .refuse:
            StatutEnLigne(texte: "Saisie refusée", ton: .danger, symbole: "xmark.octagon")
        default:
            if let precision {
                Text(precision).font(.footnote).foregroundStyle(.secondary)
            }
        }
    }

    private var precision: String? {
        let retard = ligne.valeur.minutesRetard.map { "\($0) min de retard" }
        let morceaux = [retard, ligne.valeur.remarque].compactMap { $0 }
        return morceaux.isEmpty ? nil : morceaux.joined(separator: " · ")
    }
}

/// « P · A · R · J » sur téléphone, mots entiers sur tablette ; libellé complet pour VoiceOver.
struct SelecteurDeStatut: View {
    let eleve: String
    let choisi: StatutPresence?
    let complet: Bool
    let choisir: (StatutPresence) -> Void

    var body: some View {
        HStack(spacing: 4) {
            ForEach(StatutPresence.allCases, id: \.self) { statut in
                let actif = statut == choisi
                Button { choisir(statut) } label: {
                    Text(complet ? statut.libelle : statut.lettre)
                        .font(.body.weight(actif ? .semibold : .regular))
                        .foregroundStyle(actif ? statut.ton.texte : Color.primary)
                        .padding(.horizontal, complet ? 8 : 0)
                        .frame(minWidth: complet ? 80 : Mesure.cibleTactile, minHeight: Mesure.cibleTactile)
                        .background(
                            actif ? statut.ton.fond : Color(uiColor: .tertiarySystemFill),
                            in: RoundedRectangle(cornerRadius: 8)
                        )
                        .overlay {
                            if actif { RoundedRectangle(cornerRadius: 8).strokeBorder(statut.ton.texte) }
                        }
                }
                .buttonStyle(.plain)
                .accessibilityLabel("\(statut.libelle), \(eleve)")
                .accessibilityAddTraits(actif ? [.isSelected] : [])
            }
        }
        .fixedSize(horizontal: true, vertical: false)
    }
}

extension StatutPresence {
    var ton: TonStatut {
        switch self {
        case .present: return .succes
        case .absent: return .danger
        case .retard: return .alerte
        case .justifie: return .info
        }
    }
}

/// Détail d'une ligne : durée du retard, remarque et, s'il y a lieu, conflit à trancher.
private struct DetailLigneAppel: View {
    @ObservedObject var modele: ModeleAppel
    @ObservedObject var session: SessionDeTravail
    let id: UUID
    @Environment(\.dismiss) private var fermer
    @State private var remarque = ""

    private var ligne: AppelEnCours.Ligne? { modele.appel?.lignes.first { $0.id == id } }

    private var saisie: Saisie? {
        session.etatFile.aTraiter.last { saisie in
            guard case .presence(let presence) = saisie.contenu else { return false }
            return presence.enrollmentId == id && presence.seance == modele.appel?.seance
        }
    }

    var body: some View {
        NavigationStack {
            Form {
                if let saisie {
                    Section("À résoudre") {
                        ResolutionView(session: session, saisie: saisie) {
                            await modele.charger()
                            fermer()
                        }
                    }
                }
                if let ligne {
                    Section {
                        Picker("Statut", selection: Binding(
                            get: { ligne.valeur.statut },
                            set: { if let statut = $0 { modele.definir(statut, pour: id) } }
                        )) {
                            if ligne.valeur.statut == nil { Text("Aucun").tag(StatutPresence?.none) }
                            ForEach(StatutPresence.allCases, id: \.self) { Text($0.libelle).tag(StatutPresence?.some($0)) }
                        }
                        if ligne.valeur.statut == .retard {
                            Stepper(
                                value: Binding(
                                    get: { ligne.valeur.minutesRetard ?? 0 },
                                    set: { modele.definirRetard($0, pour: id) }
                                ),
                                in: 0...480, step: 5
                            ) {
                                LabeledContent("Durée", value: ligne.valeur.minutesRetard.map { "\($0) min" } ?? "Non précisée")
                            }
                        }
                    }
                    Section("Remarque (facultatif)") {
                        TextField("Remarque", text: $remarque, axis: .vertical)
                            .lineLimit(2...4)
                            .onChange(of: remarque) { modele.definirRemarque($0, pour: id) }
                    }
                }
            }
            .disabled(!modele.modifiable)
            .navigationTitle(ligne?.eleve.displayName ?? "Élève")
            .navigationBarTitleDisplayMode(.inline)
            .toolbar {
                ToolbarItem(placement: .confirmationAction) { Button("Terminé") { fermer() } }
            }
        }
        .presentationDetents([.medium, .large])
        .onAppear { remarque = ligne?.valeur.remarque ?? "" }
    }
}
