import SaasKit
import SwiftUI
import UIKit

/// UX-AUTH-01. Colonne unique, sans cadre ; les erreurs ne disent jamais si l'adresse existe.
struct ConnexionView: View {
    @EnvironmentObject private var application: EtatApplication

    @State private var email = ""
    @State private var motDePasse = ""
    @State private var erreurEmail: String?
    @State private var erreurMotDePasse: String?
    @State private var erreur: String?
    @State private var enCours = false
    @State private var oubli = false
    @FocusState private var champ: Champ?

    private enum Champ { case email, motDePasse }

    var body: some View {
        ColonneDeConnexion(titre: "Se connecter") {
            if let avis = application.avis {
                Text(avis)
                    .font(.subheadline)
                    .foregroundStyle(.secondary)
                    .frame(maxWidth: .infinity, alignment: .leading)
            }
            if let erreur { MessageDErreur(texte: erreur).id(erreur) }

            ChampDeSaisie(libelle: "Adresse e-mail", erreur: erreurEmail) {
                TextField("nom@exemple.cd", text: $email)
                    .textContentType(.username)
                    .keyboardType(.emailAddress)
                    .textInputAutocapitalization(.never)
                    .autocorrectionDisabled()
                    .submitLabel(.next)
                    .focused($champ, equals: .email)
                    .onSubmit { champ = .motDePasse }
            }
            ChampDeSaisie(libelle: "Mot de passe", erreur: erreurMotDePasse) {
                ChampMotDePasse(libelle: "Mot de passe", erreur: erreurMotDePasse, texte: $motDePasse)
                    .focused($champ, equals: .motDePasse)
                    .submitLabel(.go)
                    .onSubmit { Task { await connecter() } }
            }

            BoutonPrincipal(titre: "Se connecter", titreEnCours: "Connexion…", enCours: enCours) {
                Task { await connecter() }
            }
            Button("Mot de passe oublié ?") { oubli = true }
                .frame(minHeight: Mesure.cibleTactile)

            Text("Accès parent : demandez votre invitation à l’école.")
                .font(.footnote)
                .foregroundStyle(.secondary)
                .multilineTextAlignment(.center)
        }
        .onAppear { if email.isEmpty { email = application.preferences.dernierEmail ?? "" } }
        .sheet(isPresented: $oubli) { MotDePasseOublieView(email: email) }
    }

    private func connecter() async {
        guard !enCours, let service = application.authentification else { return }
        erreur = nil
        erreurEmail = ServiceAuthentification.estAdressePlausible(email) ? nil : "Indiquez une adresse e-mail valide."
        erreurMotDePasse = motDePasse.isEmpty ? "Indiquez votre mot de passe." : nil
        if erreurEmail != nil { champ = .email; return }
        if erreurMotDePasse != nil { champ = .motDePasse; return }

        enCours = true
        defer { enCours = false }
        do {
            let etape = try await service.connecter(email: email, motDePasse: motDePasse)
            motDePasse = ""
            try await application.poursuivre(etape)
        } catch {
            erreur = MessagesErreur.texte(error)
        }
    }
}

/// Mise en page commune des écrans sans session : 360 points, centrée, défilante.
struct ColonneDeConnexion<Contenu: View>: View {
    let titre: String
    @ViewBuilder let contenu: Contenu

    var body: some View {
        ScrollView {
            VStack(spacing: 16) {
                Marque().padding(.bottom, 8)
                Text(titre)
                    .font(.title2.weight(.semibold))
                    .multilineTextAlignment(.center)
                    .accessibilityAddTraits(.isHeader)
                contenu
            }
            .frame(maxWidth: Mesure.colonneConnexion)
            .padding(Mesure.marge)
            .padding(.vertical, 32)
            .frame(maxWidth: .infinity)
        }
        .scrollDismissesKeyboard(.interactively)
    }
}

/// Libellé toujours visible, champ, puis l'erreur et sa correction.
struct ChampDeSaisie<Champ: View>: View {
    let libelle: String
    var erreur: String?
    @ViewBuilder let champ: Champ

    var body: some View {
        VStack(alignment: .leading, spacing: 6) {
            Text(libelle)
                .font(.subheadline)
                .foregroundStyle(.secondary)
                .accessibilityHidden(true)
            champ
                .padding(.horizontal, 12)
                .frame(minHeight: 48)
                .overlay {
                    RoundedRectangle(cornerRadius: 8)
                        .strokeBorder(erreur == nil ? Couleurs.contourDeChamp : TonStatut.danger.texte)
                        .allowsHitTesting(false)
                }
                .accessibilityLabel(libelle)
                .accessibilityHint(erreur ?? "")
            if let erreur {
                Text(erreur)
                    .font(.footnote)
                    .foregroundStyle(TonStatut.danger.texte)
            }
        }
    }
}

struct ChampMotDePasse: View {
    /// Portés par le champ seul : posés sur l'ensemble, ils remplaceraient aussi le nom du bouton.
    let libelle: String
    var erreur: String?
    @Binding var texte: String
    /// `.newPassword` : le téléphone propose un mot de passe sûr au lieu de remplir l'ancien.
    var contenu = UITextContentType.password
    @State private var visible = false

    var body: some View {
        HStack(spacing: 8) {
            Group {
                if visible {
                    TextField("", text: $texte)
                } else {
                    SecureField("", text: $texte)
                }
            }
            .textContentType(contenu)
            .textInputAutocapitalization(.never)
            .autocorrectionDisabled()
            .accessibilityLabel(libelle)
            .accessibilityHint(erreur ?? "")
            Button(visible ? "Masquer" : "Afficher") { visible.toggle() }
                .font(.subheadline)
                .frame(minHeight: Mesure.cibleTactile)
                .accessibilityLabel(visible ? "Masquer le mot de passe" : "Afficher le mot de passe")
        }
        .accessibilityElement(children: .contain)
    }
}
