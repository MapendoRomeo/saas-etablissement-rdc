import SaasKit
import SwiftUI

/// UX-AUTH-04 : code de l'application d'authentification, ou code de secours à usage unique.
struct VerificationMfaView: View {
    @EnvironmentObject private var application: EtatApplication
    let defi: DefiMfa

    @State private var moyen = Moyen.application
    @State private var saisie = ""
    @State private var erreur: String?
    @State private var enCours = false
    @FocusState private var champActif: Bool

    private enum Moyen: CaseIterable, Hashable { case application, secours }

    var body: some View {
        ColonneDeConnexion(titre: "Vérification en deux étapes") {
            Picker("Moyen de vérification", selection: $moyen) {
                Text("Code à 6 chiffres").tag(Moyen.application)
                Text("Code de secours").tag(Moyen.secours)
            }
            .pickerStyle(.segmented)

            Text(moyen == .application
                ? "Saisissez le code affiché par votre application d’authentification."
                : "Saisissez l’un des codes de secours reçus à l’activation. Chaque code ne sert qu’une fois.")
                .font(.subheadline)
                .foregroundStyle(.secondary)
                .frame(maxWidth: .infinity, alignment: .leading)

            if let erreur { MessageDErreur(texte: erreur).id(erreur) }

            ChampDeSaisie(libelle: moyen == .application ? "Code à 6 chiffres" : "Code de secours") {
                TextField(moyen == .application ? "123456" : "XXXXX-XXXXX", text: $saisie)
                    .font(.body.monospaced())
                    .textContentType(moyen == .application ? .oneTimeCode : nil)
                    .keyboardType(moyen == .application ? .numberPad : .asciiCapable)
                    .textInputAutocapitalization(.characters)
                    .autocorrectionDisabled()
                    .focused($champActif)
                    .onSubmit { Task { await verifier() } }
            }
            BoutonPrincipal(titre: "Vérifier", titreEnCours: "Vérification…", enCours: enCours) {
                Task { await verifier() }
            }
            Button("Revenir à la connexion") { application.revenirALaConnexion() }
                .frame(minHeight: Mesure.cibleTactile)
        }
        .onAppear { champActif = true }
        .onChange(of: moyen) { _ in
            saisie = ""
            erreur = nil
        }
    }

    private func verifier() async {
        guard !enCours, let service = application.authentification else { return }
        let preuve: PreuveMfa
        switch moyen {
        case .application:
            guard let code = PreuveMfa.codeTemporaireNormalise(saisie) else {
                erreur = "Le code comporte 6 chiffres."
                return
            }
            preuve = .codeTemporaire(code)
        case .secours:
            guard !saisie.trimmingCharacters(in: .whitespaces).isEmpty else {
                erreur = "Indiquez un code de secours."
                return
            }
            preuve = .codeDeSecours(saisie)
        }
        enCours = true
        defer { enCours = false }
        do {
            try await application.poursuivre(try await service.verifier(preuve, defi: defi))
        } catch {
            saisie = ""
            if ErreurApi.depuis(error).code == .ticketMfaInvalide {
                application.revenirALaConnexion(avis: MessagesErreur.texte(error))
            } else {
                erreur = MessagesErreur.texte(error)
            }
        }
    }
}
