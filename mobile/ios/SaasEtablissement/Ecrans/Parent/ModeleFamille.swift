import SaasKit
import SwiftUI

/// Enfants du compte et enfant affiché, communs à l'accueil, aux paiements et aux dossiers.
@MainActor
final class ModeleFamille: ObservableObject {
    @Published private(set) var enfants: [Enfant]?
    @Published private(set) var erreur: ErreurApi?
    @Published private(set) var misAJourLe: Date?
    @Published private(set) var provientDuCache = false
    @Published private(set) var choisi: UUID?

    private let service: ServiceFamille
    private let preferences: Preferences
    private var lecture: Task<Void, Never>?

    init(service: ServiceFamille, preferences: Preferences) {
        self.service = service
        self.preferences = preferences
        choisi = preferences.enfantChoisi
    }

    var enfant: Enfant? {
        enfants?.first { $0.id == choisi } ?? enfants?.first
    }

    func enfant(_ id: UUID) -> Enfant? { enfants?.first { $0.id == id } }

    func choisir(_ enfant: Enfant) {
        choisi = enfant.id
        preferences.enfantChoisi = enfant.id
    }

    /// Tâche indépendante, comme dans `Chargeur`. Qui la demande en cours de route attend sa réponse : une
    /// notification juge d'après elle si l'enfant est encore rattaché au compte.
    func charger() async {
        let tache = lecture ?? Task {
            await lire()
            lecture = nil
        }
        lecture = tache
        await tache.value
    }

    private func lire() async {
        let ressource = service.enfants()
        if enfants == nil, let copie = await ressource.enCache() { appliquer(copie) }
        do {
            appliquer(try await ressource.charger())
            erreur = nil
        } catch {
            let echec = ErreurApi.depuis(error)
            if echec != .annulee { erreur = echec }
        }
    }

    private func appliquer(_ lecture: Lecture<[Enfant]>) {
        enfants = lecture.valeur
        misAJourLe = lecture.misAJourLe
        provientDuCache = lecture.provientDuCache
    }
}

/// Contenu d'un écran familial une fois les enfants connus : attente, erreur, aucun lien.
struct AvecEnfant<Contenu: View>: View {
    @ObservedObject var famille: ModeleFamille
    @ViewBuilder let contenu: (Enfant) -> Contenu

    var body: some View {
        Group {
            if let enfant = famille.enfant {
                contenu(enfant)
            } else if famille.enfants != nil {
                EtatVide(
                    phrase: "Aucun enfant n’est encore rattaché à votre compte. L’école doit valider ce lien.",
                    symbole: "person.2",
                    action: ("Actualiser", { Task { await famille.charger() } })
                )
            } else if let erreur = famille.erreur {
                EtatErreur(erreur: erreur) { Task { await famille.charger() } }
            } else {
                Squelette()
            }
        }
        .task { await famille.charger() }
    }
}

/// Choix de l'enfant en tête d'écran ; absent s'il n'y en a qu'un.
struct SelecteurEnfant: View {
    @ObservedObject var famille: ModeleFamille
    let enfant: Enfant

    var body: some View {
        if let enfants = famille.enfants, enfants.count > 1 {
            Menu {
                Picker("Enfant", selection: Binding(
                    get: { enfant.id },
                    set: { id in if let choisi = famille.enfant(id) { famille.choisir(choisi) } }
                )) {
                    ForEach(enfants) { Text($0.student.displayName).tag($0.id) }
                }
            } label: {
                HStack(spacing: 8) {
                    identite
                    Image(systemName: "chevron.up.chevron.down").font(.footnote).accessibilityHidden(true)
                }
                .frame(minHeight: Mesure.cibleTactile)
            }
            .accessibilityLabel("Enfant affiché : \(enfant.student.displayName)")
            .accessibilityHint("Changer d’enfant")
        } else {
            identite.accessibilityElement(children: .combine)
        }
    }

    private var identite: some View {
        VStack(alignment: .leading, spacing: 2) {
            Text(enfant.student.displayName).font(.headline).foregroundStyle(.primary)
            if let classe = enfant.classe {
                Text(classe.displayName).font(.subheadline).foregroundStyle(.secondary)
            }
        }
        .frame(maxWidth: .infinity, alignment: .leading)
    }
}

/// Écrans du dossier d'un enfant. La route ne porte que l'identifiant : les données se
/// rechargent, et le serveur revérifie le lien.
enum RubriqueEnfant: Hashable, CaseIterable {
    case notes, bulletins, presences, emploiDuTemps, finances, documents

    /// `nil` : le dossier lui-même.
    init?(_ rubrique: DestinationNotification.Rubrique) {
        switch rubrique {
        case .bulletins: self = .bulletins
        case .notes: self = .notes
        case .presences: self = .presences
        case .finances: self = .finances
        case .emploiDuTemps: self = .emploiDuTemps
        case .documents: self = .documents
        case .dossier: return nil
        }
    }

    /// Module d'abonnement qui remplit la rubrique.
    var module: String {
        switch self {
        case .notes, .bulletins: return "assessment"
        case .presences: return "attendance"
        case .emploiDuTemps: return "timetable"
        case .finances: return "finance"
        case .documents: return "documents"
        }
    }

    /// Un élève n'a pas accès aux finances, et une école n'a que les modules de son abonnement :
    /// une rubrique qui resterait vide n'apparaît pas.
    static func accessibles(_ enfant: Enfant?, _ profil: ProfilUtilisateur?) -> [RubriqueEnfant] {
        allCases.filter { rubrique in
            guard profil?.aLeModule(rubrique.module) ?? true else { return false }
            return rubrique != .finances || enfant?.financesAccessibles != false
        }
    }

    var libelle: String {
        switch self {
        case .notes: return "Notes"
        case .bulletins: return "Bulletins"
        case .presences: return "Absences et retards"
        case .emploiDuTemps: return "Emploi du temps"
        case .finances: return "Factures et reçus"
        case .documents: return "Documents"
        }
    }

    var symbole: String {
        switch self {
        case .notes: return "square.and.pencil"
        case .bulletins: return "doc.text"
        case .presences: return "calendar.badge.exclamationmark"
        case .emploiDuTemps: return "calendar"
        case .finances: return "creditcard"
        case .documents: return "folder"
        }
    }
}

struct RouteEnfant: Hashable {
    let enfant: UUID
    /// `nil` : le dossier lui-même.
    var rubrique: RubriqueEnfant?
}

struct DestinationEnfant: View {
    @ObservedObject var session: SessionDeTravail
    let route: RouteEnfant

    var body: some View {
        switch route.rubrique {
        case nil:
            DossierEnfantView(session: session, famille: session.modeleFamille, id: route.enfant)
        case .notes:
            NotesEnfantView(service: session.famille, enfant: route.enfant)
        case .bulletins:
            BulletinsView(session: session, enfant: route.enfant)
        case .presences:
            PresencesEnfantView(service: session.famille, enfant: route.enfant)
        case .emploiDuTemps:
            EmploiDuTempsView(ressource: session.famille.emploiDuTemps(enfant: route.enfant), montrerClasse: false)
        case .finances:
            FinancesEnfantView(session: session, enfant: route.enfant)
                .navigationTitle(RubriqueEnfant.finances.libelle)
                .navigationBarTitleDisplayMode(.inline)
        case .documents:
            DocumentsEnfantView(session: session, enfant: route.enfant)
        }
    }
}
