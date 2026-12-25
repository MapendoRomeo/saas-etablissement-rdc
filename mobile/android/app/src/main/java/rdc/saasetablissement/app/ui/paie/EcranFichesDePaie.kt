package rdc.saasetablissement.app.ui.paie

import androidx.compose.foundation.lazy.itemsIndexed
import androidx.compose.runtime.Composable
import rdc.saasetablissement.app.R
import rdc.saasetablissement.app.domain.formats.Formats
import rdc.saasetablissement.app.domain.modele.FicheDePaie
import rdc.saasetablissement.app.ui.composants.EtatVide
import rdc.saasetablissement.app.ui.composants.Ligne
import rdc.saasetablissement.app.ui.composants.ListeLecture
import rdc.saasetablissement.app.ui.composants.Page
import rdc.saasetablissement.app.ui.composants.RETRAIT_PASTILLE
import rdc.saasetablissement.app.ui.composants.Separateur
import rdc.saasetablissement.app.ui.composants.TitreSection
import rdc.saasetablissement.app.ui.composants.lecture
import rdc.saasetablissement.app.ui.navigation.Route
import rdc.saasetablissement.app.ui.navigation.TypeDocument
import rdc.saasetablissement.app.ui.theme.Aplat

/** Fiches de la personne connectée, un mois par ligne, le plus récent d'abord (UX-PAY-03). */
@Composable
fun EcranFichesDePaie(onRetour: () -> Unit, ouvrir: (Route) -> Unit) {
    val fiches = lecture("fiches-de-paie") { it.mesFichesDePaie() }
    Page(titre = "Mes fiches de paie", contexte = "Montants nets", onRetour = onRetour) { marges ->
        ListeLecture(
            fiches.etat, fiches.actualiser, marges,
            estVide = { it.isEmpty() },
            vide = {
                EtatVide(
                    "Aucune fiche de paie",
                    texte = "Une fiche apparaît ici dès que l'école a versé votre salaire.",
                    icone = R.drawable.ic_paiements,
                )
            },
            horsLigne = "Vos fiches de paie ne sont pas gardées sur ce téléphone. Connectez-vous à Internet pour les lire.",
        ) { liste ->
            liste.groupBy(::annee).forEach { (annee, groupe) ->
                if (annee != null) item(key = "annee-$annee") { TitreSection(annee) }
                itemsIndexed(groupe, key = { _, fiche -> fiche.id }) { index, fiche ->
                    if (index > 0) Separateur(RETRAIT_PASTILLE)
                    Ligne(
                        titre = fiche.periode,
                        detail = detailFiche(fiche),
                        icone = R.drawable.ic_document,
                        aplat = Aplat.Rose,
                        valeur = Formats.montant(fiche.net, fiche.devise),
                        onClick = {
                            ouvrir(Route.Document(TypeDocument.FichePaie, fiche.id, "Fiche de paie, ${fiche.periode.lowercase()}"))
                        },
                    )
                }
            }
        }
    }
}

private fun annee(fiche: FicheDePaie): String? = fiche.debut?.take(4)?.takeIf { it.length == 4 }

/** Où en est le versement, puis le numéro de la fiche. */
internal fun detailFiche(fiche: FicheDePaie): String {
    val date = Formats.lireDate(fiche.verseeLe)?.let(Formats::dateCourte)
    val etat = when {
        fiche.annulee -> "Annulée"
        date != null -> "Versée le $date"
        else -> "En attente de versement"
    }
    return listOfNotNull(etat, fiche.numero).joinToString("\n")
}
