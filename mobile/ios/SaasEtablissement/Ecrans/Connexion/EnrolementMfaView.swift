import CoreImage
import CoreImage.CIFilterBuiltins
import SaasKit
import SwiftUI
import UIKit

/// UX-AUTH-03 : configuration obligatoire du second facteur pour les rôles sensibles.
struct EnrolementMfaView: View {
    @EnvironmentObject private var application: EtatApplication
    @Environment(\.openURL) private var ouvrirLien
    let defi: DefiMfa

    @State private var enrolement: EnrolementMfa?
    @State private var code = ""
    @State private var erreur: String?
    @State private var enCours = false

    var body: some View {
        ColonneDeConnexion(titre: "Protéger votre compte") {
            Text("Votre rôle exige une vérification en deux étapes. Ajoutez ce compte à une application d’authentification, puis saisissez le code qu’elle affiche.")
                .font(.subheadline)
                .foregroundStyle(.secondary)
                .frame(maxWidth: .infinity, alignment: .leading)

            if let erreur { MessageDErreur(texte: erreur).id(erreur) }

            if let enrolement {
                if let url = URL(string: enrolement.otpauthUri) {
                    Button("Ouvrir dans une application") { ouvrirLien(url) }
                        .buttonStyle(.bordered)
                        .frame(minHeight: Mesure.cibleTactile)
                }
                if let image = CodeQR.image(enrolement.otpauthUri) {
                    Image(uiImage: image)
                        .interpolation(.none)
                        .resizable()
                        .scaledToFit()
                        .frame(maxWidth: 200)
                        .padding(8)
                        // Un code QR reste sombre sur clair, y compris en mode sombre.
                        .background(Color.white)
                        .accessibilityLabel("Code QR à scanner depuis un autre appareil")
                }
                VStack(alignment: .leading, spacing: 4) {
                    Text("Clé à saisir à la main").font(.subheadline).foregroundStyle(.secondary)
                    Text(enrolement.cleLisible)
                        .font(.body.monospaced())
                        .textSelection(.enabled)
                    Button("Copier la clé") { UIPasteboard.general.string = enrolement.manualKey }
                        .frame(minHeight: Mesure.cibleTactile)
                }
                .frame(maxWidth: .infinity, alignment: .leading)

                ChampDeSaisie(libelle: "Code à 6 chiffres") {
                    TextField("123456", text: $code)
                        .font(.body.monospaced())
                        .textContentType(.oneTimeCode)
                        .keyboardType(.numberPad)
                }
                BoutonPrincipal(titre: "Activer la vérification", titreEnCours: "Activation…", enCours: enCours) {
                    Task { await confirmer() }
                }
            } else if erreur == nil {
                ProgressView("Préparation…")
            } else {
                Button("Réessayer") { Task { await commencer() } }.buttonStyle(.bordered)
            }
            Button("Revenir à la connexion") { application.revenirALaConnexion() }
                .frame(minHeight: Mesure.cibleTactile)
        }
        .task { await commencer() }
    }

    private func commencer() async {
        guard enrolement == nil, let service = application.authentification else { return }
        erreur = nil
        do {
            enrolement = try await service.commencerEnrolement(defi)
        } catch {
            traiter(error)
        }
    }

    private func confirmer() async {
        guard !enCours, let service = application.authentification else { return }
        guard let normalise = PreuveMfa.codeTemporaireNormalise(code) else {
            erreur = "Le code comporte 6 chiffres."
            return
        }
        enCours = true
        defer { enCours = false }
        do {
            application.montrerCodesDeSecours(try await service.confirmerEnrolement(defi, code: normalise))
        } catch {
            code = ""
            traiter(error)
        }
    }

    private func traiter(_ error: Error) {
        if ErreurApi.depuis(error).code == .ticketEnrolementInvalide {
            application.revenirALaConnexion(avis: MessagesErreur.texte(error))
        } else {
            erreur = MessagesErreur.texte(error)
        }
    }
}

enum CodeQR {
    static func image(_ texte: String) -> UIImage? {
        let filtre = CIFilter.qrCodeGenerator()
        filtre.message = Data(texte.utf8)
        filtre.correctionLevel = "M"
        guard let sortie = filtre.outputImage?.transformed(by: CGAffineTransform(scaleX: 8, y: 8)),
              let image = CIContext().createCGImage(sortie, from: sortie.extent)
        else { return nil }
        return UIImage(cgImage: image)
    }
}

/// Les codes ne sont montrés qu'une fois : l'utilisateur confirme les avoir conservés.
struct CodesDeSecoursView: View {
    @EnvironmentObject private var application: EtatApplication
    let codes: [String]
    let suite: EtapeConnexion

    @State private var conserves = false
    @State private var erreur: String?
    @State private var enCours = false

    var body: some View {
        ColonneDeConnexion(titre: "Vos codes de secours") {
            Text("Conservez ces codes en lieu sûr. Chacun permet une connexion si vous n’avez plus accès à votre application d’authentification. Ils ne seront plus affichés.")
                .font(.subheadline)
                .foregroundStyle(.secondary)
                .frame(maxWidth: .infinity, alignment: .leading)
            VStack(alignment: .leading, spacing: 8) {
                ForEach(codes, id: \.self) { code in
                    Text(code).font(.body.monospaced())
                }
            }
            .frame(maxWidth: .infinity, alignment: .leading)
            .textSelection(.enabled)
            ShareLink(item: codes.joined(separator: "\n")) {
                Label("Enregistrer ou partager", systemImage: "square.and.arrow.up")
            }
            .frame(minHeight: Mesure.cibleTactile)
            Toggle("J’ai conservé ces codes", isOn: $conserves)
            if let erreur { MessageDErreur(texte: erreur).id(erreur) }
            BoutonPrincipal(titre: "Continuer", enCours: enCours) { Task { await continuer() } }
        }
    }

    private func continuer() async {
        guard conserves else {
            erreur = "Conservez d’abord vos codes, puis cochez la case."
            return
        }
        enCours = true
        defer { enCours = false }
        do {
            try await application.poursuivre(suite)
        } catch {
            erreur = MessagesErreur.texte(error)
        }
    }
}
