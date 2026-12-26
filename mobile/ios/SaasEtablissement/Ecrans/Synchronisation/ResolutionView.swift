import SaasKit
import SwiftUI

/// UX-OFF-02 : la valeur saisie et celle du serveur côte à côte ; rien n'est choisi d'office.
struct ResolutionView: View {
    @ObservedObject var session: SessionDeTravail
    let saisie: Saisie
    var apres: () async -> Void = {}

    @State private var enCours = false
    @State private var echec = false
    @State private var demanderMotif = false

    var body: some View {
        VStack(alignment: .leading, spacing: 8) {
            Text(explication)
                .font(.subheadline)
                .foregroundStyle(.secondary)
            LabeledContent("Votre valeur", value: saisie.contenu.texte)
            if let serveur = saisie.valeurServeur {
                LabeledContent("Valeur du serveur", value: serveur.texte(comme: saisie.contenu))
                if let mots = saisie.motsDifferents {
                    LabeledContent("Votre commentaire", value: mots.sien)
                    LabeledContent("Commentaire du serveur", value: mots.serveur)
                }
                if let auteur = serveur.auteur { LabeledContent("Modifiée par", value: auteur) }
                if let date = serveur.modifieeLe { LabeledContent("Modifiée", value: FormatDate.proche(date)) }
            }
        }
        Button(saisie.etat == .conflit ? "Garder la valeur du serveur" : "Retirer ma saisie") {
            Task { await agir { try await session.accepterServeur(saisie) } }
        }
        .disabled(enCours)
        Button(saisie.etat == .conflit ? "Envoyer ma valeur" : "Réessayer l’envoi") { Task { await renvoyer() } }
            .disabled(enCours)
            .sheet(isPresented: $demanderMotif) {
                MotifDeCorrection(nombre: 1) { motif in Task { await agir { try await session.renvoyer(saisie, motif: motif) } } }
            }
        if echec {
            MessageDErreur(texte: "Votre choix n’a pas pu être enregistré sur cet appareil. Réessayez.")
        }
    }

    private var explication: String {
        if saisie.etat == .conflit {
            return "Cette valeur a été modifiée sur un autre appareil. La valeur enregistrée sur le serveur est affichée."
        }
        return MessagesSynchronisation.refus(saisie.codeErreur, saisie.contenu.seance)
    }

    private func renvoyer() async {
        guard !enCours else { return }
        enCours = true
        demanderMotif = await session.exigeUnMotif(saisie)
        enCours = false
        if !demanderMotif { await agir { try await session.renvoyer(saisie) } }
    }

    private func agir(_ operation: () async throws -> Void) async {
        guard !enCours else { return }
        enCours = true
        defer { enCours = false }
        do {
            try await operation()
            await apres()
        } catch {
            echec = true
        }
    }
}
