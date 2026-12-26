import SaasKit
import SwiftUI

/// « Plus » pour le personnel, « Profil » pour les familles : compte, synchronisation,
/// établissement, sécurité et déconnexion.
struct PlusView: View {
    @EnvironmentObject private var application: EtatApplication
    @EnvironmentObject private var session: SessionDeTravail
    @State private var confirmerDeconnexion = false
    @State private var deconnexion = false

    var body: some View {
        List {
            Section {
                VStack(alignment: .leading, spacing: 4) {
                    Text(session.profil?.nomAffiche ?? session.ouverte.email).font(.headline)
                    Text(session.ouverte.email).font(.subheadline).foregroundStyle(.secondary)
                    if let roles = session.profil?.libelleRoles, !roles.isEmpty {
                        Text(roles).font(.subheadline).foregroundStyle(.secondary)
                    }
                }
            }

            Section {
                if session.ouverte.etablissements.count > 1 {
                    NavigationLink { EtablissementsView(session: session) } label: { etablissement }
                } else {
                    etablissement
                }
                if let annee = session.profil?.currentYear { LabeledContent("Année scolaire", value: annee.name) }
                if espaces.count > 1 {
                    Picker("Espace", selection: Binding(get: { session.espace }, set: { session.choisir($0) })) {
                        ForEach(espaces, id: \.self) { Text($0.libelle).tag($0) }
                    }
                }
            }

            if saisitHorsLigne || justificatifsIci || !session.ecrans.isDisjoint(with: [.documents, .fichesDePaie]) {
                Section {
                    if session.ecrans.contains(.documents) {
                        NavigationLink { DocumentsView(session: session) } label: { Label("Documents", systemImage: "folder") }
                    }
                    if saisitHorsLigne {
                        NavigationLink { SynchronisationView() } label: {
                            Label("Synchronisation", systemImage: "arrow.triangle.2.circlepath")
                        }
                        .badge(session.etatFile.nombreATraiter)
                    }
                    if justificatifsIci {
                        NavigationLink { JustificatifsView(session: session) } label: {
                            Label("Justificatifs d’absence", systemImage: "doc.text")
                        }
                    }
                    if session.ecrans.contains(.fichesDePaie) {
                        NavigationLink { FichesDePaieView(session: session) } label: {
                            Label("Mes fiches de paie", systemImage: "banknote")
                        }
                    }
                }
            }

            Section {
                if !session.onglets.contains(.notifications) {
                    NavigationLink { NotificationsView() } label: { Label("Notifications", systemImage: "bell") }
                        .badge(session.nonLues)
                }
                NavigationLink { PreferencesNotificationsView(service: session.notifications) } label: {
                    Label("Choisir ce que je reçois", systemImage: "bell.badge")
                }
            }

            Section {
                NavigationLink { MotDePasseView(service: session.compte) } label: {
                    Label("Changer mon mot de passe", systemImage: "key")
                }
                NavigationLink { AppareilsView(service: session.compte) } label: {
                    Label("Appareils connectés", systemImage: "iphone")
                }
                VerrouillageBiometrique(preferences: application.preferences)
            } header: {
                Text("Sécurité")
            }

            Section {
                Button("Se déconnecter", role: .destructive) { confirmerDeconnexion = true }
                    .disabled(deconnexion)
            } footer: {
                Text("Version \(Version.complete)")
            }
        }
        .navigationTitle(session.onglets.contains(.profil) ? "Profil" : "Plus")
        .confirmationDialog("Se déconnecter de cet appareil ?", isPresented: $confirmerDeconnexion, titleVisibility: .visible) {
            Button("Se déconnecter", role: .destructive) {
                deconnexion = true
                Task { await application.deconnecter() }
            }
            Button("Annuler", role: .cancel) {}
        } message: {
            Text(avertissement)
        }
    }

    private var espaces: [Espace] { session.profil.map(NavigationParRole.espaces) ?? [] }

    private var saisitHorsLigne: Bool {
        guard let profil = session.profil else { return false }
        return profil.peut("attendance.create") || profil.peut("grade.create") || !session.etatFile.estAJour
    }

    /// Un rôle propre à l'école peut traiter les justificatifs sans avoir d'onglet Présences.
    private var justificatifsIci: Bool {
        session.ecrans.contains(.justificatifs) && !session.onglets.contains(.presences)
    }

    private var etablissement: some View {
        LabeledContent("Établissement", value: session.ouverte.etablissement.tenantName)
    }

    private var avertissement: String {
        let perdues = session.saisiesNonEnvoyees
        guard perdues > 0 else { return "Les données enregistrées sur cet appareil seront effacées." }
        return Pluriel.texte(perdues, "saisie n’a pas été envoyée et sera perdue", "saisies n’ont pas été envoyées et seront perdues")
            + ". Synchronisez avant de vous déconnecter pour les conserver."
    }
}

private struct VerrouillageBiometrique: View {
    let preferences: Preferences
    @State private var actif = false
    private let moyen = Biometrie.nom

    var body: some View {
        if let moyen {
            Toggle(isOn: Binding(get: { actif }, set: { voulu in Task { await changer(voulu) } })) {
                Label("Déverrouiller avec \(moyen)", systemImage: Biometrie.symbole)
            }
            .onAppear { actif = preferences.verrouillageLocal }
        }
    }

    /// L'activation comme la désactivation demandent la preuve : un téléphone prêté déverrouillé
    /// ne doit pas permettre de retirer la protection.
    private func changer(_ voulu: Bool) async {
        guard await Biometrie.confirmer(raison: "Modifier la protection de l’application") else { return }
        preferences.verrouillageLocal = voulu
        actif = voulu
    }
}

/// Bascule d'établissement : les données locales du précédent sont effacées.
struct EtablissementsView: View {
    @EnvironmentObject private var application: EtatApplication
    @EnvironmentObject private var reseau: SurveillantReseau
    @ObservedObject var session: SessionDeTravail

    @State private var enCours: Etablissement?
    @State private var aConfirmer: Etablissement?
    @State private var erreur: String?

    var body: some View {
        List {
            if let erreur { Section { MessageDErreur(texte: erreur).id(erreur) } }
            Section {
                ForEach(session.ouverte.etablissements) { etablissement in
                    if etablissement.tenantId == session.ouverte.etablissement.tenantId {
                        HStack {
                            Text(etablissement.tenantName)
                            Spacer(minLength: 8)
                            Image(systemName: "checkmark").foregroundStyle(Color.accentColor).accessibilityHidden(true)
                        }
                        .accessibilityElement(children: .combine)
                        .accessibilityValue("Établissement actuel")
                    } else {
                        Button { demander(etablissement) } label: {
                            LigneEtablissement(etablissement: etablissement, enCours: enCours == etablissement)
                        }
                        .disabled(enCours != nil || !reseau.estEnLigne)
                    }
                }
            } footer: {
                Text(reseau.estEnLigne
                    ? "Changer d’établissement efface de cet appareil les données de l’établissement actuel."
                    : "Une connexion est nécessaire pour changer d’établissement.")
            }
        }
        .navigationTitle("Établissement")
        .navigationBarTitleDisplayMode(.inline)
        .confirmationDialog(
            "Des saisies ne sont pas envoyées",
            isPresented: Binding(get: { aConfirmer != nil }, set: { if !$0 { aConfirmer = nil } }),
            titleVisibility: .visible, presenting: aConfirmer
        ) { etablissement in
            Button("Changer et perdre ces saisies", role: .destructive) { Task { await basculer(etablissement) } }
            Button("Annuler", role: .cancel) {}
        } message: { _ in
            Text("Synchronisez-les avant de changer d’établissement pour les conserver.")
        }
    }

    private func demander(_ etablissement: Etablissement) {
        if session.etatFile.estAJour { Task { await basculer(etablissement) } } else { aConfirmer = etablissement }
    }

    private func basculer(_ etablissement: Etablissement) async {
        guard enCours == nil else { return }
        enCours = etablissement
        defer { enCours = nil }
        do {
            try await application.basculer(vers: etablissement)
        } catch {
            erreur = MessagesErreur.texte(error)
        }
    }
}

/// UX-AUTH-08 : sessions ouvertes et fermeture à distance.
struct AppareilsView: View {
    private let service: ServiceCompte
    @StateObject private var chargeur: Chargeur<[SessionAppareil]>
    @State private var enCours = false
    @State private var erreur: String?
    @State private var confirmerAutres = false

    init(service: ServiceCompte) {
        self.service = service
        _chargeur = StateObject(wrappedValue: Chargeur(service.sessions()))
    }

    var body: some View {
        VueChargee(chargeur: chargeur) { sessions in
            List {
                if let erreur { Section { MessageDErreur(texte: erreur).id(erreur) } }
                Section {
                    ForEach(sessions) { session in
                        LigneAppareil(session: session)
                            .swipeActions(edge: .trailing) {
                                if !session.current {
                                    Button("Fermer", role: .destructive) { Task { await fermer(session) } }
                                }
                            }
                            .contextMenu {
                                if !session.current {
                                    Button("Fermer cette session", role: .destructive) { Task { await fermer(session) } }
                                }
                            }
                    }
                }
                if sessions.contains(where: { !$0.current }) {
                    Section {
                        Button("Fermer toutes les autres sessions", role: .destructive) { confirmerAutres = true }
                            .disabled(enCours)
                    } footer: {
                        Text("Ces appareils devront se reconnecter.")
                    }
                }
            }
        }
        .navigationTitle("Appareils connectés")
        .navigationBarTitleDisplayMode(.inline)
        .confirmationDialog("Fermer toutes les autres sessions ?", isPresented: $confirmerAutres, titleVisibility: .visible) {
            Button("Fermer les autres sessions", role: .destructive) { Task { await agir { _ = try await service.revoquerLesAutres() } } }
            Button("Annuler", role: .cancel) {}
        }
    }

    private func fermer(_ session: SessionAppareil) async {
        await agir { try await service.revoquer(session: session.id) }
    }

    private func agir(_ operation: () async throws -> Void) async {
        guard !enCours else { return }
        enCours = true
        defer { enCours = false }
        do {
            try await operation()
            erreur = nil
            await chargeur.charger()
        } catch {
            self.erreur = MessagesErreur.texte(error)
        }
    }
}

private struct LigneAppareil: View {
    let session: SessionAppareil

    var body: some View {
        VStack(alignment: .leading, spacing: 4) {
            Text(session.device).font(.headline)
            if session.current { StatutEnLigne(texte: "Cet appareil", ton: .succes, symbole: "checkmark.circle") }
            Text(session.tenant.tenantName).font(.subheadline).foregroundStyle(.secondary)
            if let activite = session.lastActivityAt {
                Text("Dernière activité \(FormatDate.proche(activite))").font(.subheadline).foregroundStyle(.secondary)
            }
            if let adresse = session.ipAddress {
                Text("Adresse IP \(adresse)").font(.subheadline.monospacedDigit()).foregroundStyle(.secondary)
            }
        }
        .accessibilityElement(children: .combine)
    }
}
