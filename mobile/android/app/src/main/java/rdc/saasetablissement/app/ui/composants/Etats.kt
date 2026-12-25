package rdc.saasetablissement.app.ui.composants

import androidx.annotation.DrawableRes
import androidx.compose.foundation.background
import androidx.compose.foundation.layout.Arrangement
import androidx.compose.foundation.layout.Box
import androidx.compose.foundation.layout.Column
import androidx.compose.foundation.layout.Row
import androidx.compose.foundation.layout.Spacer
import androidx.compose.foundation.layout.fillMaxSize
import androidx.compose.foundation.layout.fillMaxWidth
import androidx.compose.foundation.layout.height
import androidx.compose.foundation.layout.heightIn
import androidx.compose.foundation.layout.padding
import androidx.compose.foundation.layout.size
import androidx.compose.foundation.layout.widthIn
import androidx.compose.foundation.shape.CircleShape
import androidx.compose.foundation.text.selection.SelectionContainer
import androidx.compose.material3.Icon
import androidx.compose.material3.MaterialTheme
import androidx.compose.material3.Text
import androidx.compose.material3.TextButton
import androidx.compose.runtime.Composable
import androidx.compose.runtime.LaunchedEffect
import androidx.compose.runtime.getValue
import androidx.compose.runtime.mutableStateOf
import androidx.compose.runtime.remember
import androidx.compose.runtime.setValue
import androidx.compose.ui.Alignment
import androidx.compose.ui.Modifier
import androidx.compose.ui.draw.clip
import androidx.compose.ui.graphics.Color
import androidx.compose.ui.res.painterResource
import androidx.compose.ui.semantics.LiveRegionMode
import androidx.compose.ui.semantics.clearAndSetSemantics
import androidx.compose.ui.semantics.contentDescription
import androidx.compose.ui.semantics.heading
import androidx.compose.ui.semantics.liveRegion
import androidx.compose.ui.semantics.semantics
import androidx.compose.ui.text.style.TextAlign
import androidx.compose.ui.unit.dp
import kotlinx.coroutines.delay
import rdc.saasetablissement.app.R
import rdc.saasetablissement.app.data.reseau.MessageErreur
import rdc.saasetablissement.app.ui.theme.Espace
import rdc.saasetablissement.app.ui.theme.Theme

enum class Ton { Neutre, Succes, Alerte, Danger, Info }

val Ton.couleur: Color
    @Composable get() = when (this) {
        Ton.Neutre -> Theme.palette.texte2
        Ton.Succes -> Theme.palette.succes
        Ton.Alerte -> Theme.palette.alerte
        Ton.Danger -> Theme.palette.danger
        Ton.Info -> Theme.palette.info
    }

val Ton.fond: Color
    @Composable get() = when (this) {
        Ton.Neutre -> Theme.palette.structure
        Ton.Succes -> Theme.palette.succesFond
        Ton.Alerte -> Theme.palette.alerteFond
        Ton.Danger -> Theme.palette.dangerFond
        Ton.Info -> Theme.palette.infoFond
    }

@get:DrawableRes
val Ton.icone: Int
    get() = when (this) {
        Ton.Neutre, Ton.Info -> R.drawable.ic_info
        Ton.Succes -> R.drawable.ic_succes
        Ton.Alerte -> R.drawable.ic_alerte
        Ton.Danger -> R.drawable.ic_erreur
    }

/** Bandeau : icône, phrase et une action au plus. */
@Composable
fun Bandeau(
    texte: String,
    ton: Ton,
    modifier: Modifier = Modifier,
    @DrawableRes icone: Int = ton.icone,
    action: String? = null,
    onAction: () -> Unit = {},
) {
    Row(
        modifier = modifier
            .fillMaxWidth()
            .clip(MaterialTheme.shapes.medium)
            .background(ton.fond)
            .heightIn(min = 48.dp)
            .padding(horizontal = Espace.l, vertical = Espace.s)
            .semantics { liveRegion = LiveRegionMode.Polite },
        verticalAlignment = Alignment.CenterVertically,
        horizontalArrangement = Arrangement.spacedBy(Espace.m),
    ) {
        Icon(painterResource(icone), contentDescription = null, tint = ton.couleur, modifier = Modifier.size(20.dp))
        Text(
            text = texte,
            style = MaterialTheme.typography.bodyMedium,
            color = Theme.palette.texte1,
            modifier = Modifier.weight(1f),
        )
        if (action != null) TextButton(onClick = onAction) { Text(action) }
    }
}

/** Message centré dans la zone de contenu : pourquoi il n'y a rien, et quoi faire. */
@Composable
fun EtatVide(
    titre: String,
    modifier: Modifier = Modifier,
    texte: String? = null,
    @DrawableRes icone: Int = R.drawable.ic_vide,
    action: String? = null,
    onAction: () -> Unit = {},
) = MessageCentre(titre, texte, icone, null, action, onAction, modifier)

@Composable
fun EtatErreur(
    erreur: MessageErreur,
    onReessayer: (() -> Unit)?,
    modifier: Modifier = Modifier,
) = MessageCentre(
    titre = erreur.titre,
    texte = erreur.texte,
    icone = if (erreur.horsLigne) R.drawable.ic_hors_ligne else R.drawable.ic_erreur,
    reference = erreur.reference,
    action = onReessayer?.let { "Réessayer" },
    onAction = { onReessayer?.invoke() },
    modifier = modifier,
)

@Composable
private fun MessageCentre(
    titre: String,
    texte: String?,
    @DrawableRes icone: Int,
    reference: String?,
    action: String?,
    onAction: () -> Unit,
    modifier: Modifier,
) {
    Box(
        modifier = modifier
            .fillMaxWidth()
            .padding(horizontal = Espace.xl, vertical = Espace.xxxl)
            .semantics { liveRegion = LiveRegionMode.Polite },
        contentAlignment = Alignment.Center,
    ) {
        Column(
            modifier = Modifier.widthIn(max = 360.dp),
            horizontalAlignment = Alignment.CenterHorizontally,
        ) {
            Box(
                Modifier
                    .size(72.dp)
                    .background(Theme.couverture.fond, CircleShape),
                contentAlignment = Alignment.Center,
            ) {
                Icon(
                    painterResource(icone),
                    contentDescription = null,
                    tint = Theme.couverture.encre,
                    modifier = Modifier.size(28.dp),
                )
            }
            Spacer(Modifier.height(Espace.l))
            Text(
                text = titre,
                style = MaterialTheme.typography.titleLarge,
                textAlign = TextAlign.Center,
                modifier = Modifier.semantics { heading() },
            )
            if (texte != null) {
                Spacer(Modifier.height(Espace.xs))
                Text(
                    text = texte,
                    style = MaterialTheme.typography.bodyMedium,
                    color = Theme.palette.texte2,
                    textAlign = TextAlign.Center,
                )
            }
            if (reference != null) {
                Spacer(Modifier.height(Espace.s))
                SelectionContainer {
                    Text(
                        text = "Référence : $reference",
                        style = MaterialTheme.typography.bodySmall,
                        color = Theme.palette.texte3,
                        textAlign = TextAlign.Center,
                    )
                }
            }
            if (action != null) {
                Spacer(Modifier.height(Espace.s))
                TextButton(onClick = onAction) { Text(action) }
            }
        }
    }
}

/** Squelette fixe, montré seulement si l'attente dépasse 300 ms (direction artistique § 6). */
@Composable
fun Squelette(modifier: Modifier = Modifier, lignes: Int = 6) {
    var visible by remember { mutableStateOf(false) }
    LaunchedEffect(Unit) {
        delay(DELAI_SQUELETTE_MS)
        visible = true
    }
    Column(
        modifier = modifier
            .fillMaxWidth()
            .clearAndSetSemantics { contentDescription = "Chargement en cours" },
    ) {
        if (visible) {
            repeat(lignes) { index ->
                Column(
                    Modifier.padding(horizontal = Espace.l, vertical = Espace.m),
                    verticalArrangement = Arrangement.spacedBy(Espace.s),
                ) {
                    Barre(if (index % 2 == 0) 0.62f else 0.48f, 16)
                    Barre(if (index % 2 == 0) 0.36f else 0.44f, 12)
                }
            }
        }
    }
}

@Composable
private fun Barre(largeur: Float, hauteur: Int) = Box(
    Modifier
        .fillMaxWidth(largeur)
        .height(hauteur.dp)
        .background(Theme.palette.structure, MaterialTheme.shapes.extraSmall),
)

@Composable
fun EcranOuverture() = Box(
    Modifier
        .fillMaxSize()
        .background(Theme.couverture.fond),
)

private const val DELAI_SQUELETTE_MS = 300L
