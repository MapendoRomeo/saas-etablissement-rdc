import SaasKit
import SwiftUI

/// UX-AUTH-05. La réponse est la même que le compte existe ou non ; le nouveau mot de passe se
/// choisit sur le web, depuis le lien reçu.
struct MotDePasseOublieView: View {
    @EnvironmentObject private var application: EtatApplication
    @Environment(\.dismiss) private var fermer

    @State var email: String
    @State private var erreur: String?
    @State private var enCours = false
    @State private var envoye = false

    var body: some View {
        NavigationStack {
            Form {
                if envoye {
                    Section {
                        Text("Si un compte correspond à cette adresse, un e-mail de réinitialisation a été envoyé. Le lien est valable une heure.")
                    }
                } else {
                    Section {
                        TextField("Adresse e-mail", text: $email)
                            .textContentType(.username)
                            .keyboardType(.emailAddress)
                            .textInputAutocapitalization(.never)
                            .autocorrectionDisabled()
                            .submitLabel(.send)
                            .onSubmit { Task { await envoyer() } }
                    } header: {
                        Text("Adresse e-mail")
                    } footer: {
                        Text("Vous recevrez un lien pour choisir un nouveau mot de passe.")
                    }
                    if let erreur { Section { MessageDErreur(texte: erreur) } }
                }
            }
            .navigationTitle("Mot de passe oublié")
            .navigationBarTitleDisplayMode(.inline)
            .toolbar {
                ToolbarItem(placement: .cancellationAction) {
                    Button(envoye ? "Fermer" : "Annuler") { fermer() }
                }
                if !envoye {
                    ToolbarItem(placement: .confirmationAction) {
                        Button("Envoyer") { Task { await envoyer() } }.disabled(enCours)
                    }
                }
            }
        }
        .presentationDetents([.medium, .large])
    }

    private func envoyer() async {
        guard !enCours, let service = application.authentification else { return }
        guard ServiceAuthentification.estAdressePlausible(email) else {
            erreur = "Indiquez une adresse e-mail valide."
            return
        }
        enCours = true
        defer { enCours = false }
        do {
            try await service.demanderReinitialisation(email: email)
            erreur = nil
            envoye = true
        } catch {
            self.erreur = MessagesErreur.texte(error)
        }
    }
}
