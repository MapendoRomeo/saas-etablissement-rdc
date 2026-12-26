package rdc.saasetablissement.app.ui.composants

import androidx.compose.foundation.layout.Arrangement
import androidx.compose.foundation.layout.Column
import androidx.compose.foundation.rememberScrollState
import androidx.compose.foundation.verticalScroll
import androidx.compose.material3.AlertDialog
import androidx.compose.material3.MaterialTheme
import androidx.compose.material3.Text
import androidx.compose.material3.TextButton
import androidx.compose.runtime.Composable
import androidx.compose.ui.Modifier
import rdc.saasetablissement.app.R
import rdc.saasetablissement.app.data.reseau.ErreurApi
import rdc.saasetablissement.app.data.reseau.enMessage
import rdc.saasetablissement.app.domain.modele.CleAppel
import rdc.saasetablissement.app.domain.modele.ContenuSaisie
import rdc.saasetablissement.app.domain.modele.Saisie
import rdc.saasetablissement.app.domain.modele.StatutSaisie
import rdc.saasetablissement.app.ui.theme.Espace
import rdc.saasetablissement.app.ui.theme.Theme

/** Dialogue réservé à l'irréversible et aux saisies courtes ; le bouton nomme l'effet. */
@Composable
fun Confirmation(
    titre: String,
    texte: String,
    action: String,
    onConfirmer: () -> Unit,
    onAnnuler: () -> Unit,
    annuler: String = "Annuler",
    destructif: Boolean = true,
    contenu: (@Composable () -> Unit)? = null,
) = AlertDialog(
    onDismissRequest = onAnnuler,
    title = { Text(titre, style = MaterialTheme.typography.titleLarge) },
    text = {
        Column(
            Modifier.verticalScroll(rememberScrollState()),
            verticalArrangement = Arrangement.spacedBy(Espace.l),
        ) {
            Text(texte, style = MaterialTheme.typography.bodyMedium)
            contenu?.invoke()
        }
    },
    confirmButton = {
        TextButton(onClick = onConfirmer) {
            Text(action, color = if (destructif) Theme.palette.danger else MaterialTheme.colorScheme.primary)
        }
    },
    dismissButton = { TextButton(onClick = onAnnuler) { Text(annuler) } },
)

/** État d'envoi d'une ligne de saisie : icône et mots, jamais la couleur seule. */
@Composable
fun SuiviSaisie(saisie: Saisie) = when (saisie.statut) {
    StatutSaisie.EnAttente -> Statut("À envoyer", Ton.Info, icone = R.drawable.ic_nuage_attente)
    StatutSaisie.EnCours -> Statut("Envoi en cours", Ton.Info, icone = R.drawable.ic_synchro)
    StatutSaisie.Refusee -> Statut("Refusée : ${motifRefus(saisie)}", Ton.Danger)
    StatutSaisie.Conflit -> Statut("Conflit à résoudre", Ton.Danger, icone = R.drawable.ic_conflit)
    StatutSaisie.Envoyee -> Unit
}

/** Raison d'un refus, à partir du code stable renvoyé pour cette saisie. */
fun motifRefus(saisie: Saisie): String {
    val code = saisie.erreur ?: return "raison inconnue."
    val presence = saisie.contenu as? ContenuSaisie.Presence
    if (presence != null && code == "FORBIDDEN" && presence.appel.typeSeance != CleAppel.COURS) {
        return "cet appel revient à une autre personne ce jour-là, ou votre rôle ne le permet plus."
    }
    if (presence?.appel?.typeSeance == CleAppel.COURS) {
        when (code) {
            "FORBIDDEN" -> return "ce cours ne vous est pas affecté : vous pouvez lire son appel, pas le faire."
            // Le créneau a pu quitter l'horaire de l'école depuis la saisie.
            "NOT_FOUND", "VALIDATION_ERROR" ->
                return "ce cours n'est plus à cette heure dans l'emploi du temps, ou l'élève n'est plus dans la classe."
        }
    }
    return MOTIFS[code] ?: ErreurApi.Refus(statut = 422, code = code).enMessage().texte
        .replaceFirstChar(Char::lowercase)
}

/** « Notes · Mathématiques » : ce que l'utilisateur a saisi, avec ses mots. */
fun titreSaisie(contenu: ContenuSaisie): String = when (contenu) {
    is ContenuSaisie.Presence -> "Présence · ${contenu.eleve}"
    is ContenuSaisie.Note -> "Note · ${contenu.eleve}"
    is ContenuSaisie.ValidationAppel -> "Validation de l'appel · ${contenu.classe}"
}

private val MOTIFS = mapOf(
    "NOT_FOUND" to "l'élève ou l'évaluation n'est plus accessible.",
    "FORBIDDEN" to "votre rôle ne permet plus cette saisie.",
)
