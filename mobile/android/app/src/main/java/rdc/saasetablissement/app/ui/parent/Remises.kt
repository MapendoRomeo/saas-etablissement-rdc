package rdc.saasetablissement.app.ui.parent

import androidx.compose.foundation.background
import androidx.compose.foundation.layout.Arrangement
import androidx.compose.foundation.layout.Column
import androidx.compose.foundation.layout.Row
import androidx.compose.foundation.layout.fillMaxWidth
import androidx.compose.foundation.layout.padding
import androidx.compose.foundation.lazy.LazyListScope
import androidx.compose.foundation.lazy.itemsIndexed
import androidx.compose.material3.MaterialTheme
import androidx.compose.material3.Text
import androidx.compose.runtime.Composable
import androidx.compose.ui.Alignment
import androidx.compose.ui.Modifier
import androidx.compose.ui.semantics.heading
import androidx.compose.ui.semantics.semantics
import rdc.saasetablissement.app.domain.formats.Formats
import rdc.saasetablissement.app.domain.modele.Echeance
import rdc.saasetablissement.app.domain.modele.Echeancier
import rdc.saasetablissement.app.domain.modele.EtatLecture
import rdc.saasetablissement.app.domain.modele.Facture
import rdc.saasetablissement.app.domain.modele.Remise
import rdc.saasetablissement.app.ui.composants.Explication
import rdc.saasetablissement.app.ui.composants.Ligne
import rdc.saasetablissement.app.ui.composants.Separateur
import rdc.saasetablissement.app.ui.composants.TitreSection
import rdc.saasetablissement.app.ui.composants.Ton
import rdc.saasetablissement.app.ui.composants.Valeur
import rdc.saasetablissement.app.ui.composants.couleur
import rdc.saasetablissement.app.ui.theme.Espace
import rdc.saasetablissement.app.ui.theme.Theme

/** Ce que l'école a décidé sur les frais de l'enfant (US-13-06), absent s'il n'y a rien à lire. */
internal fun LazyListScope.lignesRemises(remises: EtatLecture<List<Remise>>) {
    // Un parent qui travaille à l'école reçoit aussi les demandes en attente : elles n'ont rien à faire ici.
    val liste = remises.valeur.orEmpty().filter { it.status != "pending" }
    // Une panne se dit : la section absente laisserait croire qu'aucune remise n'existe.
    val panne = remises.enEchecSansCopie && remises.erreur?.estTemporaire == true
    if (liste.isEmpty() && !panne) return
    item(key = "titre-remises") { TitreSection("Remises") }
    if (panne) {
        item(key = "remises-indisponibles") {
            Explication(
                "Les remises n'ont pas pu être chargées. Actualisez l'écran pour réessayer.",
                Modifier.padding(horizontal = Espace.l),
            )
        }
    }
    itemsIndexed(liste, key = { _, remise -> "remise-${remise.id}" }) { index, remise ->
        if (index > 0) Separateur()
        Ligne(titre = titreRemise(remise), detail = detailRemise(remise))
    }
}

/** « 25 % sur Minerval », « 50,00 USD sur tous les frais ». */
internal fun titreRemise(remise: Remise): String {
    val valeur = when {
        remise.pourcentage != null -> "${Formats.nombre(remise.pourcentage)}\u00A0%"
        remise.montant != null && remise.devise != null -> Formats.montant(remise.montant, remise.devise)
        else -> "Remise"
    }
    return "$valeur sur ${remise.frais?.nom ?: "tous les frais"}"
}

/** La décision et sa date, puis les raisons : celle de la demande et le mot de l'école. */
internal fun detailRemise(remise: Remise): String {
    val decision = if (remise.accordee) "Accordée" else "Refusée"
    val date = Formats.lireInstant(remise.decideeA)?.let { " le ${Formats.dateLongue(Formats.aujourdhui(it))}" }
    return listOfNotNull(
        listOfNotNull(decision + date.orEmpty(), remise.annee?.nom).joinToString(" · "),
        remise.motif.takeIf(String::isNotBlank)?.let { "Motif de la demande : $it" },
        remise.reponse?.takeIf(String::isNotBlank)?.let { "Réponse de l'école : $it" },
    ).joinToString("\n")
}

internal fun detailEcheancier(echeancier: Echeancier): String = listOfNotNull(
    Formats.lireInstant(echeancier.accordeA)?.let { "Le ${Formats.dateLongue(Formats.aujourdhui(it))}" },
    echeancier.motif?.takeIf(String::isNotBlank)?.let { "Motif : $it" },
).joinToString("\n")

/** Dates de paiement accordées à la famille, sous la facture qu'elles concernent tant qu'elle reste à régler. */
@Composable
internal fun EcheancierAccorde(facture: Facture) {
    val echeancier = facture.echeancier ?: return
    if (facture.status == "void" || facture.solde <= 0) return
    Column(
        Modifier
            .fillMaxWidth()
            .padding(start = Espace.l, end = Espace.l, bottom = Espace.m)
            .background(Theme.palette.structure, MaterialTheme.shapes.medium)
            .padding(horizontal = Espace.l, vertical = Espace.m),
        verticalArrangement = Arrangement.spacedBy(Espace.m),
    ) {
        Column {
            Text(
                "Échéancier accordé",
                style = MaterialTheme.typography.titleMedium,
                modifier = Modifier.semantics { heading() },
            )
            Explication(detailEcheancier(echeancier))
        }
        facture.echeances.forEach { LigneEcheance(it, facture.devise) }
    }
}

@Composable
private fun LigneEcheance(echeance: Echeance, devise: String) = Row(
    Modifier
        .fillMaxWidth()
        .semantics(mergeDescendants = true) {},
    verticalAlignment = Alignment.CenterVertically,
    horizontalArrangement = Arrangement.spacedBy(Espace.m),
) {
    Column(Modifier.weight(1f)) {
        Text(echeance.libelle, style = MaterialTheme.typography.bodyLarge)
        Text(
            etatEcheance(echeance),
            style = MaterialTheme.typography.bodyMedium,
            color = (if (echeance.enRetard) Ton.Danger else Ton.Neutre).couleur,
        )
    }
    Valeur(Formats.montant(echeance.reste.takeIf { it > 0 } ?: echeance.montant, devise))
}

/** Un avoir baisse les échéances accordées au lieu de les couvrir : couverte veut donc dire payée. */
internal fun etatEcheance(echeance: Echeance): String {
    if (echeance.reste == 0L) return "Payée"
    val date = Formats.lireDate(echeance.date)?.let(Formats::dateCourte) ?: return "À payer"
    val terme = if (echeance.enRetard) "En retard depuis le $date" else "Avant le $date"
    return if (echeance.couvert > 0) "$terme, déjà payée en partie" else terme
}
