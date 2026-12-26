import SaasKit
import SwiftUI
import UIKit

/// Changer son mot de passe (FR-AUTH-005) : l'actuel, le nouveau, et un code si le compte a un
/// second facteur. Rien n'est gardé une fois l'écran quitté.
struct MotDePasseView: View {
    @StateObject private var modele: ChangementMotDePasse
    @FocusState private var champ: Champ?

    private enum Champ { case actuel, nouveau, code }

    init(service: ServiceCompte) {
        _modele = StateObject(wrappedValue: ChangementMotDePasse(service: service))
    }

    var body: some View {
        ScrollView {
            VStack(alignment: .leading, spacing: 16) {
                if let resultat = modele.resultat {
                    Label(resultat, systemImage: "checkmark.circle").foregroundStyle(TonStatut.succes.texte)
                } else {
                    formulaire
                }
            }
            .frame(maxWidth: Mesure.colonneConnexion)
            .padding(Mesure.marge)
            .frame(maxWidth: .infinity)
        }
        .scrollDismissesKeyboard(.interactively)
        .navigationTitle("Mot de passe")
        .navigationBarTitleDisplayMode(.inline)
        .onChange(of: modele.codeDemande) { demande in if demande { champ = .code } }
    }

    @ViewBuilder
    private var formulaire: some View {
        Text("Vos autres appareils seront déconnectés. Celui-ci reste ouvert.").foregroundStyle(.secondary)
        if let erreur = modele.erreur { MessageDErreur(texte: erreur).id(erreur) }
        ChampDeSaisie(libelle: "Mot de passe actuel", erreur: modele.erreurActuel) {
            ChampMotDePasse(libelle: "Mot de passe actuel", erreur: modele.erreurActuel, texte: $modele.actuel)
                .focused($champ, equals: .actuel)
                .submitLabel(.next)
                .onSubmit { champ = .nouveau }
        }
        ChampDeSaisie(libelle: "Nouveau mot de passe", erreur: modele.erreurNouveau) {
            ChampMotDePasse(
                libelle: "Nouveau mot de passe", erreur: modele.erreurNouveau, texte: $modele.nouveau, contenu: .newPassword
            )
                .focused($champ, equals: .nouveau)
                .submitLabel(.done)
        }
        Text(PolitiqueMotDePasse.regle).font(.footnote).foregroundStyle(.secondary)
        if modele.codeDemande {
            Text("Votre compte a un second facteur : donnez aussi le code affiché par votre application d’authentification, ou un code de secours.")
                .foregroundStyle(.secondary)
            ChampDeSaisie(libelle: "Code de vérification", erreur: modele.erreurCode) {
                TextField("123456", text: $modele.code)
                    .font(.body.monospaced())
                    .textContentType(.oneTimeCode)
                    .keyboardType(.asciiCapable)
                    .textInputAutocapitalization(.characters)
                    .autocorrectionDisabled()
                    .focused($champ, equals: .code)
            }
        }
        BoutonPrincipal(titre: "Changer mon mot de passe", titreEnCours: "Changement…", enCours: modele.enCours) {
            Task { await modele.changer() }
        }
    }
}

@MainActor
final class ChangementMotDePasse: ObservableObject {
    @Published var actuel = ""
    @Published var nouveau = ""
    @Published var code = ""
    @Published private(set) var erreurActuel: String?
    @Published private(set) var erreurNouveau: String?
    @Published private(set) var erreurCode: String?
    @Published private(set) var erreur: String?
    /// Le serveur exige aussi le second facteur.
    @Published private(set) var codeDemande = false
    @Published private(set) var enCours = false
    @Published private(set) var resultat: String?

    private let service: ServiceCompte
    /// Preuve d'identité obtenue avec un code, qui ne sert qu'une fois : gardée si l'on corrige un mot de passe.
    private var confirmation: String?

    init(service: ServiceCompte) { self.service = service }

    func changer() async {
        guard !enCours, estComplet() else { return }
        enCours = true
        defer { enCours = false }
        do {
            if codeDemande, confirmation == nil {
                let preuve = PreuveMfa.codeTemporaireNormalise(code).map(PreuveMfa.codeTemporaire) ?? .codeDeSecours(code)
                confirmation = try await service.confirmerIdentite(preuve, action: "password.change")
            }
            let fermees = try await service.changerMotDePasse(actuel: actuel, nouveau: nouveau, confirmation: confirmation)
            (actuel, nouveau, code, confirmation) = ("", "", "", nil)
            let suite = fermees == 0
                ? "Aucun autre appareil n’était connecté."
                : Pluriel.texte(fermees, "autre appareil est déconnecté", "autres appareils sont déconnectés") + "."
            resultat = "Votre mot de passe est changé. " + suite
            UIAccessibility.post(notification: .announcement, argument: resultat)
        } catch {
            traiter(error)
        }
    }

    private func estComplet() -> Bool {
        erreur = nil
        erreurActuel = actuel.isEmpty ? "Indiquez votre mot de passe actuel." : nil
        erreurNouveau = PolitiqueMotDePasse.defaut(nouveau)
            ?? (nouveau == actuel ? MessagesErreur.parCode["PASSWORD_UNCHANGED"] : nil)
        let codeAbsent = codeDemande && confirmation == nil && code.trimmingCharacters(in: .whitespaces).isEmpty
        erreurCode = codeAbsent ? "Indiquez le code." : nil
        return erreurActuel == nil && erreurNouveau == nil && erreurCode == nil
    }

    private func traiter(_ echec: Error) {
        let message = MessagesErreur.texte(echec)
        switch ErreurApi.depuis(echec).code {
        case CodeErreur.confirmationExigee?:
            // Premier essai, ou preuve expirée pendant que la personne corrigeait sa saisie.
            erreurCode = confirmation == nil ? nil : "Ce code a expiré. Donnez-en un nouveau."
            (code, confirmation, codeDemande) = ("", nil, true)
        case CodeErreur.identiteNonConfirmee?:
            code = ""
            erreurCode = "Ce code est incorrect ou a déjà servi."
        case CodeErreur.motDePasseActuelRefuse?:
            erreurActuel = message
        default:
            erreur = message
        }
    }
}
