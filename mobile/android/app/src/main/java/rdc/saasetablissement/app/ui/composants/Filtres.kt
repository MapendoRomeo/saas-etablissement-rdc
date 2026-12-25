package rdc.saasetablissement.app.ui.composants

import androidx.compose.foundation.horizontalScroll
import androidx.compose.foundation.layout.Arrangement
import androidx.compose.foundation.layout.Row
import androidx.compose.foundation.layout.padding
import androidx.compose.foundation.rememberScrollState
import androidx.compose.material3.FilterChip
import androidx.compose.material3.FilterChipDefaults
import androidx.compose.material3.Text
import androidx.compose.runtime.Composable
import androidx.compose.ui.Modifier
import rdc.saasetablissement.app.ui.theme.Capsule
import rdc.saasetablissement.app.ui.theme.Espace
import rdc.saasetablissement.app.ui.theme.Theme

/** Rangée de capsules qui défile : un jour, une période. Le choix fait est à l'encre. */
@Composable
fun <T> Filtres(
    choix: List<Pair<T, String>>,
    choisi: T,
    onChoisir: (T) -> Unit,
    modifier: Modifier = Modifier,
) = Row(
    modifier
        .horizontalScroll(rememberScrollState())
        .padding(horizontal = Espace.l),
    horizontalArrangement = Arrangement.spacedBy(Espace.s),
) {
    choix.forEach { (valeur, libelle) ->
        FilterChip(
            selected = valeur == choisi,
            onClick = { onChoisir(valeur) },
            label = { Text(libelle, maxLines = 1) },
            shape = Capsule,
            border = null,
            colors = FilterChipDefaults.filterChipColors(
                containerColor = Theme.palette.survol,
                labelColor = Theme.palette.texte1,
                selectedContainerColor = Theme.palette.encre,
                selectedLabelColor = Theme.palette.surEncre,
            ),
        )
    }
}
