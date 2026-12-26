import SaasKit
import SwiftUI

/// UX-DOC-01 : les documents que le compte peut lire, ou ceux d'un seul élève. En ligne seulement : rien n'en reste
/// sur l'appareil.
struct DocumentsView: View {
    @ObservedObject private var session: SessionDeTravail
    /// `nil` : tous les documents que le compte peut lire.
    private let sujet: SujetDeDocument?
    @StateObject private var modele: ModeleDocuments
    @StateObject private var lecteur: LecteurDocument
    @State private var saisie = ""
    @State private var depot = false

    init(session: SessionDeTravail, sujet: SujetDeDocument? = nil) {
        self.session = session
        self.sujet = sujet
        _modele = StateObject(wrappedValue: ModeleDocuments(service: session.documents, sujet: sujet))
        _lecteur = StateObject(wrappedValue: LecteurDocument(service: session.documents))
    }

    var body: some View {
        Group {
            if let documents = modele.documents {
                if documents.isEmpty { rienALire } else { liste(documents) }
            } else if modele.erreur == .horsLigne {
                EtatVide(
                    phrase: "Les documents ne sont pas gardés sur cet appareil. Connectez-vous à Internet pour les lire.",
                    symbole: "wifi.slash", action: ("Réessayer", { Task { await modele.charger() } })
                )
            } else if let erreur = modele.erreur {
                EtatErreur(erreur: erreur) { Task { await modele.charger() } }
            } else {
                Squelette()
            }
        }
        .safeAreaInset(edge: .top, spacing: 0) { bandeau }
        .searchable(text: $saisie, prompt: sujet == nil ? "Titre, fichier ou personne" : "Titre ou fichier")
        .autocorrectionDisabled()
        .task(id: saisie) { await chercher() }
        .task { await modele.charger() }
        .task(id: modele.analyseEnCours) { await modele.suivreLesAnalyses() }
        .toolbar {
            ToolbarItem(placement: .primaryAction) { filtres }
            if peutDeposer {
                ToolbarItem(placement: .primaryAction) {
                    Button { depot = true } label: { Label("Ajouter un document", systemImage: "plus") }
                }
            }
        }
        .sheet(isPresented: $depot) { DepotDocumentView(session: session, sujet: sujet) { await modele.charger() } }
        .visionneuse(lecteur)
        .navigationTitle("Documents")
        .navigationBarTitleDisplayMode(.inline)
    }

    /// Sans stockage, le serveur refuserait tout dépôt : le bandeau le dit, le bouton disparaît.
    private var peutDeposer: Bool {
        session.profil?.deposeDesDocuments(pour: sujet) == true && modele.reglages?.storageAvailable != false
    }

    /// Le dossier d'un élève ne reçoit pas le règlement de l'école : ce type n'y trouverait jamais rien.
    private var types: [ReglagesDocuments.Categorie] {
        guard let reglages = modele.reglages else { return [] }
        return sujet.map { reglages.categories(pour: $0.entite) } ?? reglages.categories
    }

    private func liste(_ documents: [DocumentDepose]) -> some View {
        List {
            Section {
                ForEach(documents) { document in
                    if document.canDownload {
                        BoutonDocument(lecteur: lecteur, document: .document(document.id), nom: document.title) {
                            LigneDocument(document: document, montrerSujet: sujet == nil)
                        }
                    } else {
                        LigneDocument(document: document, montrerSujet: sujet == nil)
                    }
                }
                if modele.aUneSuite {
                    Button(modele.enCours ? "Chargement…" : "Afficher la suite") { Task { await modele.suite() } }
                        .disabled(modele.enCours)
                }
            } header: {
                Text(modele.aUneSuite
                    ? "\(documents.count) sur \(Pluriel.texte(modele.total, "document"))"
                    : Pluriel.texte(modele.total, "document"))
                    .textCase(nil)
            } footer: {
                if documents.contains(where: \.estReserve) {
                    Text("L’ouverture d’un document réservé est inscrite à votre nom au journal de l’école.")
                }
            }
        }
        .listStyle(.plain)
        .refreshable { await Task { await modele.charger() }.value }
    }

    @ViewBuilder
    private var rienALire: some View {
        if modele.filtre.estActif {
            EtatVide(phrase: "Aucun document ne correspond.", symbole: "magnifyingglass", action: ("Tout afficher", toutAfficher))
        } else if sujet != nil {
            EtatVide(phrase: "Aucun document dans ce dossier.", symbole: "folder")
        } else {
            EtatVide(phrase: "Aucun document ne vous est accessible pour l’instant.", symbole: "folder")
        }
    }

    @ViewBuilder
    private var bandeau: some View {
        if let erreur = modele.erreur, modele.documents != nil {
            Bandeau(ton: .alerte, symbole: "exclamationmark.triangle", phrase: MessagesErreur.texte(erreur))
        } else if modele.reglages?.storageAvailable == false {
            Bandeau(ton: .alerte, symbole: "folder", phrase: "Les documents ne peuvent ni s’ouvrir ni s’ajouter : leur stockage n’est pas en service.")
        } else if let resume = modele.resumeDuFiltre {
            Bandeau(ton: .info, symbole: "line.3.horizontal.decrease.circle", phrase: resume, action: ("Effacer", { modele.effacerLeFiltre() }))
        }
    }

    private var filtres: some View {
        Menu {
            Menu("Type de document") {
                Picker("Type de document", selection: $modele.filtre.categorie) {
                    Text("Tous les types").tag(String?.none)
                    ForEach(types) { Text($0.label).tag(String?.some($0.code)) }
                }
            }
            if sujet == nil {
                Menu("Rattaché à") {
                    Picker("Rattaché à", selection: $modele.filtre.entite) {
                        Text("Tout").tag(EntiteDeDocument?.none)
                        ForEach(EntiteDeDocument.allCases.filter { $0 != .inconnu }, id: \.self) {
                            Text($0.libelle).tag(EntiteDeDocument?.some($0))
                        }
                    }
                }
            }
        } label: {
            Label("Filtrer", systemImage: "line.3.horizontal.decrease.circle")
        }
    }

    /// Une frappe annule la précédente : la demande part quand la saisie s'arrête.
    private func chercher() async {
        let voulue = saisie.trimmingCharacters(in: .whitespaces)
        guard voulue != modele.filtre.recherche else { return }
        try? await Task.sleep(nanoseconds: 350_000_000)
        guard !Task.isCancelled else { return }
        modele.filtre.recherche = voulue
    }

    private func toutAfficher() {
        saisie = ""
        modele.filtre.recherche = ""
        modele.effacerLeFiltre()
    }
}

struct LigneDocument: View {
    let document: DocumentDepose
    var montrerSujet = true

    var body: some View {
        VStack(alignment: .leading, spacing: 4) {
            Text(document.title).font(.headline)
            if montrerSujet { Text(document.rattachement).font(.subheadline) }
            Text(detail).font(.subheadline).foregroundStyle(.secondary)
            if document.estReserve {
                Label("Réservé", systemImage: "lock.fill").font(.subheadline.weight(.semibold)).foregroundStyle(.secondary)
            }
            EtatDuDocument(document: document)
        }
        .frame(maxWidth: .infinity, alignment: .leading)
        .accessibilityElement(children: .combine)
    }

    private var detail: String {
        [document.categoryLabel, FormatDate.court(document.createdAt), document.sizeBytes.map(FormatTaille.texte)]
            .compactMap { $0 }
            .joined(separator: " · ")
    }
}

/// Où en est l'analyse, et pourquoi un document ne s'ouvre pas.
struct EtatDuDocument: View {
    let document: DocumentDepose

    var body: some View {
        VStack(alignment: .leading, spacing: 2) {
            StatutEnLigne(texte: document.libelleEtat, ton: ton, symbole: symbole)
            if let motif = document.motif { Text(motif).font(.subheadline).foregroundStyle(.secondary) }
        }
    }

    private var ton: TonStatut {
        switch document.scan.state {
        case .disponible, .inconnu: return .neutre
        case .enAnalyse: return .info
        case .nonRecu, .sansAntivirus, .analyseEchouee: return .alerte
        case .infecte, .refuse: return .danger
        }
    }

    private var symbole: String {
        switch document.scan.state {
        case .infecte, .refuse: return "xmark.octagon"
        case .analyseEchouee: return "exclamationmark.triangle"
        default: return "clock"
        }
    }
}

@MainActor
final class ModeleDocuments: ObservableObject {
    @Published private(set) var documents: [DocumentDepose]?
    @Published private(set) var total = 0
    @Published private(set) var reglages: ReglagesDocuments?
    @Published private(set) var erreur: ErreurApi?
    @Published private(set) var enCours = false
    @Published private(set) var aUneSuite = false
    /// Changer de filtre vide l'écran ; la réponse de l'ancien, en retard, est ignorée.
    @Published var filtre: FiltreDocuments {
        didSet {
            guard filtre != oldValue else { return }
            rang += 1
            (documents, erreur, enCours, aUneSuite, page) = (nil, nil, false, false, 1)
            Task { await charger() }
        }
    }

    private let service: ServiceDocuments
    private let attente: UInt64
    private var page = 1
    private var rang = 0

    static let relectures = 60

    /// - Parameter attente: temps entre deux relectures d'une analyse en cours.
    init(service: ServiceDocuments, sujet: SujetDeDocument? = nil, attente: UInt64 = 5_000_000_000) {
        self.service = service
        self.attente = attente
        filtre = FiltreDocuments(entite: sujet?.entite, sujet: sujet?.id)
    }

    /// Tâche indépendante, comme dans `Chargeur`.
    func charger() async {
        await Task {
            // Sans eux, la liste se lit quand même : seul le filtre par type reste vide.
            async let types: Void = lireLesReglages()
            await lire()
            await types
        }.value
    }

    private func lireLesReglages() async {
        if reglages == nil, let lus = try? await service.reglages() { reglages = lus }
    }

    private func lire() async {
        guard !enCours else { return }
        enCours = true
        let demande = rang
        defer { if demande == rang { enCours = false } }
        do {
            let lue = try await service.page(1, filtre)
            guard demande == rang else { return }
            (documents, total, page, aUneSuite, erreur) = (lue.items, lue.total, 1, lue.aUneSuite, nil)
        } catch {
            if demande == rang { echouer(ErreurApi.depuis(error)) }
        }
    }

    private func echouer(_ echec: ErreurApi) {
        guard echec != .annulee else { return }
        // Droit perdu : ce qui était affiché ne doit plus l'être.
        if echec.refus?.statut == 403 { documents = nil }
        erreur = echec
    }

    func suite() async {
        guard !enCours, aUneSuite else { return }
        enCours = true
        let demande = rang
        defer { if demande == rang { enCours = false } }
        do {
            let suivante = try await service.page(page + 1, filtre)
            guard demande == rang else { return }
            page += 1
            // Un document ajouté entre deux pages décale la suivante : pas de doublon.
            let connus = Set(documents?.map(\.id) ?? [])
            documents?.append(contentsOf: suivante.items.filter { !connus.contains($0.id) })
            (total, aUneSuite, erreur) = (suivante.total, suivante.aUneSuite, nil)
        } catch {
            if demande == rang { echouer(ErreurApi.depuis(error)) }
        }
    }

    // MARK: Filtres

    /// Ce que montre la liste filtrée ; un dossier ouvert depuis une fiche n'est pas un filtre.
    var resumeDuFiltre: String? {
        let type = filtre.categorie.map { code in reglages?.categories.first { $0.code == code }?.label ?? code }
        let entite = filtre.sujet == nil ? filtre.entite?.libelle : nil
        let morceaux = [type, entite].compactMap { $0 }
        return morceaux.isEmpty ? nil : morceaux.joined(separator: " · ")
    }

    func effacerLeFiltre() {
        filtre = FiltreDocuments(recherche: filtre.recherche, entite: filtre.sujet == nil ? nil : filtre.entite, sujet: filtre.sujet)
    }

    // MARK: Analyses

    var analyseEnCours: Bool { documents?.contains { $0.scan.state == .enAnalyse } == true }

    /// Relit les documents en cours d'analyse jusqu'à leur résultat ; l'écran refermé l'arrête. Une analyse dure quelques
    /// secondes : après cinq minutes, le service est arrêté, et insister userait le forfait pour rien.
    func suivreLesAnalyses() async {
        for _ in 0..<Self.relectures {
            guard analyseEnCours else { return }
            try? await Task.sleep(nanoseconds: attente)
            guard !Task.isCancelled else { return }
            for attendu in documents?.filter({ $0.scan.state == .enAnalyse }) ?? [] {
                guard let relu = try? await service.document(attendu.id),
                      let place = documents?.firstIndex(where: { $0.id == relu.id }) else { continue }
                documents?[place] = relu
            }
        }
    }
}
