import PhotosUI
import SaasKit
import SwiftUI
import UIKit
import UniformTypeIdentifiers

/// UX-DOC-02 : photographier un papier, ou choisir un fichier, et le mettre dans un dossier. L'envoi se suit jusqu'au
/// résultat de l'analyse.
struct DepotDocumentView: View {
    @StateObject private var modele: ModeleDepot
    private let session: SessionDeTravail
    private let apres: () async -> Void
    @Environment(\.dismiss) private var fermer
    @State private var confirmerAbandon = false
    @State private var quitte = false

    /// - Parameters:
    ///   - sujet: dossier imposé, depuis la fiche d'un élève ; `nil` : la personne le choisit.
    ///   - apres: une fois l'écran refermé et tout rangé sur le serveur.
    init(
        session: SessionDeTravail, sujet: SujetDeDocument? = nil, appareilPhoto: AccesAppareilPhoto = AppareilPhotoDuTelephone(),
        apres: @escaping () async -> Void = {}
    ) {
        self.session = session
        self.apres = apres
        _modele = StateObject(wrappedValue: ModeleDepot(
            service: session.documents, profil: session.profil, sujet: sujet, appareilPhoto: appareilPhoto
        ))
    }

    var body: some View {
        NavigationStack {
            contenu
                .navigationTitle("Ajouter un document")
                .navigationBarTitleDisplayMode(.inline)
                .toolbar {
                    ToolbarItem(placement: .cancellationAction) {
                        Button(estRecu ? "Fermer" : "Annuler") {
                            if modele.estEnCours { confirmerAbandon = true } else { quitter() }
                        }
                    }
                }
        }
        .task { await modele.chargerLesReglages() }
        .task(id: analyseEnCours) { await modele.suivreLAnalyse() }
        // Un glissement du doigt ne doit pas perdre une photo ni couper un envoi.
        .interactiveDismissDisabled(modele.estEnCours || modele.fichier != nil)
        .confirmationDialog("L’envoi n’est pas terminé", isPresented: $confirmerAbandon, titleVisibility: .visible) {
            Button("Abandonner l’envoi", role: .destructive) { quitter() }
            Button("Rester ici", role: .cancel) {}
        } message: {
            Text("Si vous quittez maintenant, le document ne sera pas ajouté. L’application ne garde pas la photo.")
        }
        .onChange(of: modele.estEnCours) { enCours in
            session.envoiEnCours = enCours
            // Arrivé pendant que la question était posée : il n'y a plus rien à abandonner.
            if !enCours { confirmerAbandon = false }
        }
        .onDisappear {
            session.envoiEnCours = false
            // Refermé d'un glissement, ou avec la session : un document a pu être ajouté avant celui-ci.
            if !quitte { ranger(abandon: modele.estEnCours) }
        }
    }

    private func quitter() {
        quitte = true
        fermer()
        ranger(abandon: !estRecu)
    }

    /// Tâche indépendante de l'écran, qui se referme : la liste se relit une fois l'envoi retiré du serveur.
    private func ranger(abandon: Bool) {
        Task {
            if abandon { await modele.abandonner() }
            await apres()
        }
    }

    private var estRecu: Bool {
        if case .recu = modele.etape { return true }
        return false
    }

    private var analyseEnCours: Bool {
        if case .recu(let document) = modele.etape { return document.scan.state == .enAnalyse }
        return false
    }

    @ViewBuilder
    private var contenu: some View {
        if let reglages = modele.reglages {
            if !reglages.storageAvailable {
                EtatVide(
                    phrase: "L’ajout de documents n’est pas en service pour votre école. Prévenez la personne qui gère l’application.",
                    symbole: "folder"
                )
            } else if modele.etape == .saisie {
                FormulaireDeDepot(session: session, modele: modele, reglages: reglages)
            } else {
                SuiviDuDepot(modele: modele, terminer: quitter)
            }
        } else if let erreur = modele.erreurDesReglages {
            EtatErreur(erreur: erreur) { Task { await modele.chargerLesReglages() } }
        } else {
            Squelette()
        }
    }
}

// MARK: Ce que l'on envoie

private struct FormulaireDeDepot: View {
    let session: SessionDeTravail
    @ObservedObject var modele: ModeleDepot
    let reglages: ReglagesDocuments
    @Environment(\.openURL) private var ouvrir
    @State private var choixDuSujet = false
    @State private var appareilPhoto = false
    @State private var choixDImage = false
    @State private var choixDeFichier = false
    @State private var image: PhotosPickerItem?

    var body: some View {
        Form {
            if !reglages.scannerAvailable {
                Section {
                    Text("L’analyse des documents n’est pas en service : ce document sera gardé, mais personne ne pourra l’ouvrir avant.")
                        .font(.subheadline)
                }
            }
            sectionFichier
            sectionSujet
            sectionType
            Section {
                if let erreur = modele.erreur { MessageDErreur(texte: erreur).id(erreur) }
                BoutonPrincipal(titre: "Envoyer le document") { Task { await modele.envoyer() } }
                    .disabled(modele.preparation)
            }
        }
        .navigationDestination(isPresented: $choixDuSujet) {
            ChoixDuSujet(service: session.scolarite, entite: modele.entite) {
                modele.sujet = $0
                choixDuSujet = false
            }
        }
        .fullScreenCover(isPresented: $appareilPhoto) {
            PriseDeVue { photo in
                appareilPhoto = false
                if let photo { Task { await modele.recevoir(photo: photo) } }
            }
            .ignoresSafeArea()
        }
        .photosPicker(isPresented: $choixDImage, selection: $image, matching: .images, preferredItemEncoding: .compatible)
        .onChange(of: image) { choisie in
            guard let choisie else { return }
            image = nil
            Task { await modele.recevoir(image: { try? await choisie.loadTransferable(type: Data.self) }) }
        }
        .fileImporter(isPresented: $choixDeFichier, allowedContentTypes: [.pdf, .image]) { resultat in
            switch resultat {
            case .success(let url): Task { await modele.recevoir(fichier: url) }
            case .failure: modele.signaler("Ce fichier n’a pas pu être ouvert. Choisissez-en un autre.")
            }
        }
    }

    // MARK: Fichier

    private var sectionFichier: some View {
        Section {
            if let fichier = modele.fichier {
                FichierChoisi(fichier: fichier, apercu: modele.apercu)
                Button("Changer de fichier") { modele.retirerLeFichier() }
            } else if modele.preparation {
                HStack(spacing: 8) {
                    ProgressView()
                    Text("Préparation…")
                }
            } else {
                if modele.aUnAppareilPhoto {
                    Button {
                        Task { appareilPhoto = await modele.demanderLAppareilPhoto() }
                    } label: { Label("Prendre une photo", systemImage: "camera") }
                }
                if modele.appareilPhotoRefuse { appareilPhotoRefuse }
                Button { choixDImage = true } label: { Label("Choisir une image", systemImage: "photo") }
                Button { choixDeFichier = true } label: { Label("Choisir un fichier", systemImage: "doc") }
            }
        } header: {
            Text("Fichier")
        } footer: {
            Text("PDF ou image, \(FormatTaille.texte(reglages.maxSizeBytes)) au plus. Le lieu de la prise de vue n’est jamais envoyé.")
        }
    }

    private var appareilPhotoRefuse: some View {
        VStack(alignment: .leading, spacing: 8) {
            Text("L’application n’a pas le droit d’utiliser l’appareil photo. Choisissez une image ou un fichier, ou donnez cet accord dans les Réglages.")
                .font(.subheadline)
            Button("Ouvrir les Réglages") {
                if let url = URL(string: UIApplication.openSettingsURLString) { ouvrir(url) }
            }
        }
    }

    // MARK: Dossier

    private var sectionSujet: some View {
        Section("Dossier") {
            if modele.sujetImpose, let sujet = modele.sujet {
                LabeledContent(sujet.entite.libelle, value: sujet.nom)
            } else {
                if modele.entites.count > 1 {
                    Picker("Concerne", selection: $modele.entite) {
                        ForEach(modele.entites, id: \.self) { Text($0.libelle).tag($0) }
                    }
                }
                if modele.entite != .etablissement {
                    Button { choixDuSujet = true } label: {
                        LabeledContent(modele.entite.libelle) {
                            Text(modele.sujet?.nom ?? "Choisir").foregroundStyle(modele.sujet == nil ? Color.accentColor : Color.primary)
                        }
                    }
                    .foregroundStyle(.primary)
                    .accessibilityHint("Ouvre la recherche")
                }
            }
        }
    }

    // MARK: Type, nom et accès

    private var sectionType: some View {
        Section {
            Picker("Type", selection: $modele.categorie) {
                Text("Choisir").tag(String?.none)
                ForEach(modele.categories) { Text($0.label).tag(String?.some($0.code)) }
            }
            TextField(modele.nomPropose.isEmpty ? "Nom du document" : modele.nomPropose, text: $modele.nom, axis: .vertical)
                .lineLimit(1...3)
                .accessibilityLabel("Nom du document")
            if modele.estToujoursReserve {
                Label("Réservé", systemImage: "lock.fill")
            } else if modele.choixDAcces.count > 1 {
                Picker("Qui peut le lire", selection: $modele.acces) {
                    ForEach(modele.choixDAcces, id: \.self) { Text($0.libelle(modele.entite)).tag($0) }
                }
            }
        } header: {
            Text("Document")
        } footer: {
            if modele.estToujoursReserve { Text("Seules les personnes habilitées par l’école pourront le lire.") }
        }
    }
}

/// Ce qui va partir : la personne vérifie d'un coup d'œil que son papier est lisible.
struct FichierChoisi: View {
    let fichier: FichierADeposer
    let apercu: UIImage?

    var body: some View {
        VStack(alignment: .leading, spacing: 8) {
            if let apercu {
                Image(uiImage: apercu)
                    .resizable()
                    .scaledToFit()
                    .frame(maxWidth: .infinity, maxHeight: 280)
                    .accessibilityLabel("Photo choisie")
            }
            Label {
                Text([fichier.nom ?? "Photo", FormatTaille.texte(fichier.donnees.count)].joined(separator: " · "))
            } icon: {
                Image(systemName: fichier.genre == .pdf ? "doc" : "photo").accessibilityHidden(true)
            }
            .font(.subheadline)
        }
    }
}

extension AccesAuDocument {
    func libelle(_ entite: EntiteDeDocument) -> String {
        switch self {
        case .famille: return entite == .classe ? "L’équipe et les familles de la classe" : "L’équipe et la famille"
        case .reserve: return "Réservé"
        case .equipe, .inconnu: return "L’équipe"
        }
    }
}

/// À qui, ou à quelle classe, se rattache le document : une recherche, puis un toucher.
private struct ChoixDuSujet: View {
    let service: ServiceScolarite
    let entite: EntiteDeDocument
    let choisir: (SujetDeDocument) -> Void
    @StateObject private var chargeur: Chargeur<SujetsTrouves>
    @State private var saisie = ""
    @State private var demandee = ""

    init(service: ServiceScolarite, entite: EntiteDeDocument, choisir: @escaping (SujetDeDocument) -> Void) {
        self.service = service
        self.entite = entite
        self.choisir = choisir
        _chargeur = StateObject(wrappedValue: Chargeur(service.sujets(entite, recherche: "")))
    }

    var body: some View {
        VueChargee(chargeur: chargeur, horsLigne: "La recherche demande une connexion Internet.") { trouves in
            if trouves.lignes.isEmpty {
                EtatVide(phrase: demandee.isEmpty ? "Il n’y a encore personne à choisir ici." : "Aucun nom ne correspond à « \(demandee) ».")
            } else {
                List {
                    ForEach(trouves.lignes, id: \.sujet) { ligne in
                        Button { choisir(ligne.sujet) } label: { LigneSujet(ligne: ligne) }.buttonStyle(.plain)
                    }
                    if trouves.total > trouves.lignes.count {
                        Text("\(trouves.lignes.count) noms affichés sur \(trouves.total). Précisez la recherche.")
                            .font(.subheadline)
                            .foregroundStyle(.secondary)
                    }
                }
                .listStyle(.plain)
            }
        }
        .searchable(text: $saisie, prompt: entite == .classe ? "Nom de la classe" : "Nom ou numéro")
        .autocorrectionDisabled()
        .task(id: saisie) { await chercher() }
        .navigationTitle(entite.libelle)
        .navigationBarTitleDisplayMode(.inline)
    }

    /// Une frappe annule la précédente : la demande part quand la saisie s'arrête.
    private func chercher() async {
        let voulue = saisie.trimmingCharacters(in: .whitespaces)
        guard voulue != demandee else { return }
        try? await Task.sleep(nanoseconds: 350_000_000)
        guard !Task.isCancelled else { return }
        demandee = voulue
        await chargeur.remplacer(par: service.sujets(entite, recherche: voulue))
    }
}

struct LigneSujet: View {
    let ligne: SujetsTrouves.Ligne

    var body: some View {
        HStack(spacing: 12) {
            Initiales(nom: ligne.sujet.nom)
            VStack(alignment: .leading, spacing: 4) {
                Text(ligne.sujet.nom)
                if let detail = ligne.detail { Text(detail).font(.subheadline.monospacedDigit()).foregroundStyle(.secondary) }
            }
        }
        .frame(maxWidth: .infinity, minHeight: Mesure.cibleTactile, alignment: .leading)
        .contentShape(Rectangle())
        .accessibilityElement(children: .combine)
    }
}

// MARK: Où en est l'envoi

private struct SuiviDuDepot: View {
    @ObservedObject var modele: ModeleDepot
    let terminer: () -> Void

    var body: some View {
        List {
            switch modele.etape {
            case .saisie:
                EmptyView()
            case .envoi(let part):
                Section { AvancementDeLEnvoi(part: part) } footer: {
                    Text("Gardez cet écran ouvert jusqu’à la fin de l’envoi.")
                }
            case .interrompu(let erreur):
                Section {
                    MessageDErreur(texte: "L’envoi s’est arrêté. " + MessagesErreur.texte(erreur))
                    BoutonPrincipal(titre: "Reprendre l’envoi") { Task { await modele.reprendre() } }
                } footer: {
                    Text("La reprise ne crée pas de second document.")
                }
            case .recu(let document):
                recu(document)
            }
        }
        .onChange(of: annonce) { if let phrase = $0 { UIAccessibility.post(notification: .announcement, argument: phrase) } }
    }

    @ViewBuilder
    private func recu(_ document: DocumentDepose) -> some View {
        Section {
            LigneDocument(document: document)
            if document.scan.state == .enAnalyse {
                HStack(spacing: 8) {
                    ProgressView()
                    Text("L’école a reçu le document et vérifie qu’il est sans danger. Vous pouvez fermer cet écran.").font(.subheadline)
                }
            }
            if let erreur = modele.erreur { MessageDErreur(texte: erreur).id(erreur) }
            if document.canRescan == true {
                Button("Relancer l’analyse") { Task { await modele.relancerLAnalyse() } }
            }
        }
        Section {
            switch document.scan.state {
            case .refuse, .infecte:
                BoutonPrincipal(titre: "Choisir un autre fichier") { modele.recommencer() }
            default:
                BoutonPrincipal(titre: "Terminer", action: terminer)
                Button("Ajouter un autre document") { modele.recommencer() }
                    .frame(maxWidth: .infinity, minHeight: Mesure.cibleTactile)
            }
        }
    }

    /// Dit par VoiceOver quand l'état change de lui-même.
    private var annonce: String? {
        switch modele.etape {
        case .saisie, .envoi, .interrompu: return nil
        case .recu(let document): return [document.libelleEtat, document.motif].compactMap { $0 }.joined(separator: ". ")
        }
    }
}

/// Part du fichier réellement partie ; à la fin, le serveur vérifie ce qu'il a reçu.
struct AvancementDeLEnvoi: View {
    let part: Double

    var body: some View {
        VStack(alignment: .leading, spacing: 8) {
            Text(texte).font(.headline.monospacedDigit())
            ProgressView(value: part).accessibilityHidden(true)
        }
        .padding(.vertical, 4)
        .accessibilityElement(children: .combine)
    }

    private var texte: String {
        part < 1 ? "Envoi… \(Int((part * 100).rounded(.down)))\u{00A0}%" : "Vérification…"
    }
}
