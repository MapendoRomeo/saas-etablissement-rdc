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
import androidx.compose.runtime.LaunchedEffect
import androidx.compose.runtime.getValue
import androidx.compose.runtime.mutableStateOf
import androidx.compose.runtime.remember
import androidx.compose.runtime.setValue
import androidx.compose.ui.Modifier
import androidx.compose.ui.layout.onPlaced
import androidx.compose.ui.layout.positionInParent
import androidx.compose.ui.platform.LocalDensity
import kotlin.math.roundToInt
import rdc.saasetablissement.app.ui.theme.Capsule
import rdc.saasetablissement.app.ui.theme.Espace
import rdc.saasetablissement.app.ui.theme.Theme

/**
 * Rangée de capsules qui défile : un jour, une période. Le choix fait est à l'encre, et la rangée
 * s'ouvre dessus : un vendredi, « Aujourd'hui » serait sinon hors de l'écran.
 */
@Composable
fun <T> Filtres(
    choix: List<Pair<T, String>>,
    choisi: T,
    onChoisir: (T) -> Unit,
    modifier: Modifier = Modifier,
) {
    val defilement = rememberScrollState()
    var debutDuChoix by remember { mutableStateOf<Int?>(null) }
    LaunchedEffect(debutDuChoix != null) { debutDuChoix?.let { defilement.scrollTo(it) } }
    val marge = with(LocalDensity.current) { Espace.l.roundToPx() }
    Row(
        modifier
            .horizontalScroll(defilement)
            .padding(horizontal = Espace.l),
        horizontalArrangement = Arrangement.spacedBy(Espace.s),
    ) {
        choix.forEach { (valeur, libelle) ->
            FilterChip(
                selected = valeur == choisi,
                onClick = { onChoisir(valeur) },
                label = { Text(libelle, maxLines = 1) },
                modifier = if (valeur == choisi && debutDuChoix == null) {
                    Modifier.onPlaced { debutDuChoix = it.positionInParent().x.roundToInt() - marge }
                } else {
                    Modifier
                },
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
}
