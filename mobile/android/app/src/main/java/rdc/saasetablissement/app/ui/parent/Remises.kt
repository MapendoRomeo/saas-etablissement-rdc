package rdc.saasetablissement.app.ui.parent

import androidx.compose.foundation.background
import androidx.compose.foundation.layout.Column
import androidx.compose.foundation.layout.fillMaxWidth
import androidx.compose.foundation.layout.padding
import androidx.compose.foundation.lazy.LazyListScope
import androidx.compose.foundation.lazy.itemsIndexed
import androidx.compose.material3.MaterialTheme
import androidx.compose.material3.Text
import androidx.compose.runtime.Composable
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
import rdc.saasetablissement.app.ui.theme.Espace
import rdc.saasetablissement.app.ui.theme.Theme

/** Ce que l'école a décidé sur les frais de l'enfant (US-13-06), absent s'il n'y a rien à lire. */
internal fun LazyListScope.lignesRemises(remises: EtatLecture<List<Remise>>, anneeOuverte: String?) {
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
        Ligne(titre = titreRemise(remise), detail = detailRemise(remise, anneeOuverte))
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

/** La décision et sa date, les raisons de la demande et de l'école, puis ce qu'elle a déjà changé. */
internal fun detailRemise(remise: Remise, anneeOuverte: String? = null): String {
    val decision = if (remise.accordee) "Accordée" else "Refusée"
    val date = Formats.lireInstant(remise.decideeA)?.let { " le ${Formats.dateLongue(Formats.aujourdhui(it))}" }
    return listOfNotNull(
        listOfNotNull(decision + date.orEmpty(), remise.annee?.nom).joinToString(" · "),
        remise.motif.takeIf(String::isNotBlank)?.let { "Motif de la demande : $it" },
        remise.reponse?.takeIf(String::isNotBlank)?.let { "Réponse de l'école : $it" },
        effetRemise(remise, anneeOuverte),
    ).joinToString("\n")
}

/** Ce que les factures ont déjà eu en moins : une somme par devise, jamais additionnées. */
private fun effetRemise(remise: Remise, anneeOuverte: String?): String? = when {
    !remise.accordee -> "Pour en parler, adressez-vous à l'école."
    remise.deduit.isNotEmpty() -> "Déjà déduit de vos factures : " +
        remise.deduit.joinToString(" et ") { Formats.montant(it.montant, it.devise) }
    // Une remise ne vaut que pour son année : plus rien à en attendre ensuite.
    remise.annee != null && remise.annee.nom == anneeOuverte -> "Elle sera déduite de la prochaine facture."
    else -> null
}

internal fun detailEcheancier(echeancier: Echeancier): String = listOfNotNull(
    Formats.lireInstant(echeancier.accordeA)?.let { "Le ${Formats.dateLongue(Formats.aujourdhui(it))}" },
    echeancier.motif?.takeIf(String::isNotBlank)?.let { "Motif : $it" },
).joinToString("\n")

/**
 * Dates de paiement sous la facture qu'elles concernent, tant qu'elle reste à régler : celles
 * accordées à la famille, sinon celles des frais dès qu'il y en a plusieurs. Une seule date est
 * déjà écrite sur la facture.
 */
@Composable
internal fun Echeances(facture: Facture) {
    val echeancier = facture.echeancier
    if (facture.status == "void" || facture.solde <= 0) return
    if (echeancier == null && facture.echeances.size < 2) return
    Column(
        Modifier
            .fillMaxWidth()
            .padding(start = Espace.l, end = Espace.l, bottom = Espace.m)
            .background(Theme.palette.structure, MaterialTheme.shapes.medium)
            .padding(vertical = Espace.m),
    ) {
        Text(
            if (echeancier == null) "Échéances" else "Échéancier accordé",
            style = MaterialTheme.typography.titleMedium,
            modifier = Modifier
                .padding(horizontal = Espace.l)
                .semantics { heading() },
        )
        echeancier?.let { Explication(detailEcheancier(it), Modifier.padding(horizontal = Espace.l)) }
        facture.echeances.forEach { echeance ->
            Ligne(
                titre = echeance.libelle,
                detail = etatEcheance(echeance, parAvoir = echeancier == null && facture.avoir > 0),
                tonDetail = if (echeance.enRetard) Ton.Danger else Ton.Neutre,
                valeur = Formats.montant(echeance.reste.takeIf { it > 0 } ?: echeance.montant, facture.devise),
            )
        }
    }
}

/**
 * Un avoir baisse les échéances accordées au lieu de les couvrir : couverte y veut dire payée.
 * Il couvre au contraire celles des frais : [parAvoir], rien ne prouve qu'un paiement l'ait fait.
 */
internal fun etatEcheance(echeance: Echeance, parAvoir: Boolean = false): String {
    if (echeance.reste == 0L) return if (parAvoir) "Soldée" else "Payée"
    val date = Formats.lireDate(echeance.date)?.let(Formats::dateCourte) ?: return "À payer"
    val terme = if (echeance.enRetard) "En retard depuis le $date" else "Avant le $date"
    return when {
        echeance.couvert == 0L -> terme
        parAvoir -> "$terme, déjà soldée en partie"
        else -> "$terme, déjà payée en partie"
    }
}
