package rdc.saasetablissement.app.ui.composants

import androidx.compose.foundation.layout.Box
import androidx.compose.foundation.layout.size
import androidx.compose.foundation.selection.selectable
import androidx.compose.material3.DropdownMenu
import androidx.compose.material3.DropdownMenuItem
import androidx.compose.material3.FilterChip
import androidx.compose.material3.FilterChipDefaults
import androidx.compose.material3.Icon
import androidx.compose.material3.RadioButton
import androidx.compose.material3.Text
import androidx.compose.runtime.Composable
import androidx.compose.runtime.getValue
import androidx.compose.runtime.mutableStateOf
import androidx.compose.runtime.remember
import androidx.compose.runtime.setValue
import androidx.compose.ui.Modifier
import androidx.compose.ui.res.painterResource
import androidx.compose.ui.semantics.Role
import androidx.compose.ui.semantics.selected
import androidx.compose.ui.semantics.semantics
import androidx.compose.ui.text.style.TextOverflow
import androidx.compose.ui.unit.dp
import rdc.saasetablissement.app.R
import rdc.saasetablissement.app.ui.theme.Capsule
import rdc.saasetablissement.app.ui.theme.Theme

/** Une réponse parmi quelques-unes, toutes visibles. */
@Composable
fun LigneChoix(libelle: String, choisi: Boolean, onChoisir: () -> Unit) = Ligne(
    titre = libelle,
    fin = { RadioButton(selected = choisi, onClick = null) },
    modifier = Modifier.selectable(selected = choisi, role = Role.RadioButton, onClick = onChoisir),
)

/**
 * Capsule qui ouvre une liste, quand il y a trop de réponses pour les montrer toutes. Le choix fait s'y lit, à
 * l'encre ; [tout] l'annule.
 */
@Composable
fun <T : Any> MenuFiltre(libelle: String, tout: String, choix: List<Pair<T, String>>, choisi: T?, onChoisir: (T?) -> Unit) {
    var ouvert by remember { mutableStateOf(false) }
    Box {
        FilterChip(
            selected = choisi != null,
            onClick = { ouvert = true },
            label = {
                Text(
                    choix.firstOrNull { it.first == choisi }?.second ?: libelle,
                    maxLines = 1,
                    overflow = TextOverflow.Ellipsis,
                )
            },
            trailingIcon = { Icon(painterResource(R.drawable.ic_deplier), contentDescription = null, modifier = Modifier.size(18.dp)) },
            shape = Capsule,
            border = null,
            colors = FilterChipDefaults.filterChipColors(
                containerColor = Theme.palette.survol,
                labelColor = Theme.palette.texte1,
                iconColor = Theme.palette.texte1,
                selectedContainerColor = Theme.palette.encre,
                selectedLabelColor = Theme.palette.surEncre,
                selectedTrailingIconColor = Theme.palette.surEncre,
            ),
        )
        DropdownMenu(expanded = ouvert, onDismissRequest = { ouvert = false }) {
            (listOf(null to tout) + choix).forEach { (valeur, nom) ->
                DropdownMenuItem(
                    text = { Text(nom) },
                    onClick = {
                        ouvert = false
                        onChoisir(valeur)
                    },
                    trailingIcon = if (valeur == choisi) {
                        { Icon(painterResource(R.drawable.ic_succes), contentDescription = null, modifier = Modifier.size(18.dp)) }
                    } else {
                        null
                    },
                    modifier = Modifier.semantics { selected = valeur == choisi },
                )
            }
        }
    }
}
