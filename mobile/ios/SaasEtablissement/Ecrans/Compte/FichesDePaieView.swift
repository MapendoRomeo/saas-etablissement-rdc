import SaasKit
import SwiftUI

/// UX-PAY-03 : les fiches de la personne connectée, un mois par ligne. Un salaire n'est pas gardé
/// sur l'appareil ; comme tout écran, celui-ci est masqué dans le sélecteur d'applications.
struct FichesDePaieView: View {
    @StateObject private var chargeur: Chargeur<[FicheDePaie]>
    @StateObject private var lecteur: LecteurDocument

    init(session: SessionDeTravail) {
        _chargeur = StateObject(wrappedValue: Chargeur(session.compte.fichesDePaie()))
        _lecteur = StateObject(wrappedValue: LecteurDocument(service: session.documents))
    }

    var body: some View {
        VueChargee(
            chargeur: chargeur,
            horsLigne: "Vos fiches de paie ne sont pas gardées sur cet appareil. Connectez-vous à Internet pour les lire."
        ) { fiches in
            if fiches.isEmpty {
                EtatVide(
                    phrase: "Vous n’avez pas encore de fiche de paie. Elle apparaît ici quand l’école verse la paie du mois.",
                    symbole: "banknote"
                )
            } else {
                List {
                    ForEach(FicheDePaie.parAnnee(fiches)) { groupe in
                        Section(String(groupe.annee)) {
                            ForEach(groupe.fiches) { fiche in
                                BoutonDocument(
                                    lecteur: lecteur, document: .fichePaie(fiche.id),
                                    nom: "Fiche de paie \(fiche.periodLabel)"
                                ) { LigneFicheDePaie(fiche: fiche) }
                            }
                        }
                    }
                }
            }
        }
        .navigationTitle("Mes fiches de paie")
        .navigationBarTitleDisplayMode(.inline)
        .visionneuse(lecteur)
    }
}

struct LigneFicheDePaie: View {
    let fiche: FicheDePaie

    var body: some View {
        VStack(alignment: .leading, spacing: 4) {
            Text(fiche.periodLabel).font(.headline)
            Text("Net \(fiche.net.texte)")
                .monospacedDigit()
                .accessibilityLabel("Net à payer : \(fiche.net.texteAccessible)")
            Text([fiche.etat, fiche.number].joined(separator: " · "))
                .font(.subheadline).foregroundStyle(.secondary)
        }
        .accessibilityElement(children: .combine)
    }
}
