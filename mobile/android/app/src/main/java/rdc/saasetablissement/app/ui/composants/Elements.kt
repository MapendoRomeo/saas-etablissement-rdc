package rdc.saasetablissement.app.ui.composants

import androidx.annotation.DrawableRes
import androidx.compose.foundation.background
import androidx.compose.foundation.clickable
import androidx.compose.foundation.layout.Arrangement
import androidx.compose.foundation.layout.Column
import androidx.compose.foundation.layout.ColumnScope
import androidx.compose.foundation.layout.Row
import androidx.compose.foundation.layout.Spacer
import androidx.compose.foundation.layout.defaultMinSize
import androidx.compose.foundation.layout.fillMaxWidth
import androidx.compose.foundation.layout.heightIn
import androidx.compose.foundation.layout.padding
import androidx.compose.foundation.layout.size
import androidx.compose.foundation.layout.width
import androidx.compose.foundation.layout.widthIn
import androidx.compose.material3.Button
import androidx.compose.material3.ButtonDefaults
import androidx.compose.material3.CircularProgressIndicator
import androidx.compose.material3.HorizontalDivider
import androidx.compose.material3.Icon
import androidx.compose.material3.LocalContentColor
import androidx.compose.material3.MaterialTheme
import androidx.compose.material3.Text
import androidx.compose.runtime.Composable
import androidx.compose.ui.Alignment
import androidx.compose.ui.Modifier
import androidx.compose.ui.draw.clip
import androidx.compose.ui.platform.LocalDensity
import androidx.compose.ui.res.painterResource
import androidx.compose.ui.semantics.Role
import androidx.compose.ui.semantics.heading
import androidx.compose.ui.semantics.semantics
import androidx.compose.ui.semantics.stateDescription
import androidx.compose.ui.text.font.FontWeight
import androidx.compose.ui.text.style.TextAlign
import androidx.compose.ui.unit.Dp
import androidx.compose.ui.unit.dp
import rdc.saasetablissement.app.R
import rdc.saasetablissement.app.ui.theme.Aplat
import rdc.saasetablissement.app.ui.theme.Capsule
import rdc.saasetablissement.app.ui.theme.Espace
import rdc.saasetablissement.app.ui.theme.Theme
import rdc.saasetablissement.app.ui.theme.chiffresAlignes

/** L'unique bouton plein d'un écran, en capsule ; l'indicateur de progression s'affiche dedans. */
@Composable
fun BoutonPrincipal(
    texte: String,
    onClick: () -> Unit,
    modifier: Modifier = Modifier,
    enCours: Boolean = false,
    texteEnCours: String = texte,
    actif: Boolean = true,
) {
    Button(
        onClick = { if (!enCours) onClick() },
        enabled = actif,
        shape = Capsule,
        colors = ButtonDefaults.buttonColors(
            containerColor = Theme.palette.bouton,
            contentColor = Theme.palette.surBouton,
        ),
        modifier = modifier
            // Pleine largeur au pouce sur un téléphone, jamais étiré sur une tablette.
            .widthIn(max = 400.dp)
            .fillMaxWidth()
            .defaultMinSize(minHeight = 52.dp)
            .semantics { if (enCours) stateDescription = "En cours" },
    ) {
        if (enCours) {
            CircularProgressIndicator(
                modifier = Modifier.size(18.dp),
                color = LocalContentColor.current,
                strokeWidth = 2.dp,
            )
            Spacer(Modifier.width(Espace.s))
        }
        Text(if (enCours) texteEnCours else texte, textAlign = TextAlign.Center)
    }
}

@Composable
fun TitreSection(texte: String, modifier: Modifier = Modifier) = Text(
    text = texte,
    style = MaterialTheme.typography.titleLarge,
    modifier = modifier
        .fillMaxWidth()
        .padding(start = Espace.l, end = Espace.l, top = Espace.xxl, bottom = Espace.s)
        .semantics { heading() },
)

/** Séparateur aligné sur le début du texte des lignes ; [RETRAIT_PASTILLE] après une pastille. */
@Composable
fun Separateur(retrait: Dp = Espace.l) = HorizontalDivider(
    modifier = Modifier.padding(start = retrait),
    color = MaterialTheme.colorScheme.outlineVariant,
)

/** Marge, pastille de 40 dp et intervalle : début du texte d'une ligne qui en porte une. */
val RETRAIT_PASTILLE = 68.dp

/**
 * Ligne de liste : titre, détail, valeur ou statut à droite, chevron si elle ouvre un écran.
 * En tête, une icône, posée sur la couleur de sa rubrique si [aplat] est donné, ou [debut].
 * [valeur], un montant, et [statut], un état ou une note, se lisent à droite ; sous le texte quand
 * celui-ci est agrandi, qu'ils écraseraient. [fin], une commande, reste à droite.
 */
@Composable
fun Ligne(
    titre: String,
    modifier: Modifier = Modifier,
    detail: String? = null,
    @DrawableRes icone: Int? = null,
    aplat: Aplat? = null,
    debut: (@Composable () -> Unit)? = null,
    valeur: String? = null,
    statut: (@Composable () -> Unit)? = null,
    fin: (@Composable () -> Unit)? = null,
    onClick: (() -> Unit)? = null,
    chevron: Boolean = onClick != null,
    accent: Boolean = false,
    danger: Boolean = false,
    tonDetail: Ton = Ton.Neutre,
) {
    val grandTexte = LocalDensity.current.fontScale >= 1.3f
    Row(
        modifier = modifier
            .fillMaxWidth()
            .then(if (onClick != null) Modifier.clickable(role = Role.Button, onClick = onClick) else Modifier)
            .heightIn(min = 56.dp)
            .padding(horizontal = Espace.l, vertical = Espace.s)
            .semantics(mergeDescendants = true) {},
        verticalAlignment = Alignment.CenterVertically,
        horizontalArrangement = Arrangement.spacedBy(Espace.m),
    ) {
        if (debut != null) debut()
        if (icone != null && aplat != null) {
            Pastille(icone, aplat)
        } else if (icone != null) {
            Icon(
                painterResource(icone),
                contentDescription = null,
                tint = if (danger) Theme.palette.danger else Theme.palette.texte2,
            )
        }
        Column(Modifier.weight(1f)) {
            Text(
                text = titre,
                style = MaterialTheme.typography.bodyLarge,
                fontWeight = if (accent) FontWeight.SemiBold else null,
                color = if (danger) Theme.palette.danger else Theme.palette.texte1,
            )
            if (!detail.isNullOrBlank()) {
                Text(detail, style = MaterialTheme.typography.bodyMedium, color = tonDetail.couleur)
            }
            if (grandTexte) {
                valeur?.let { Valeur(it) }
                statut?.invoke()
            }
        }
        if (!grandTexte) {
            valeur?.let { Valeur(it) }
            statut?.invoke()
        }
        if (fin != null) fin()
        if (chevron) {
            Icon(
                painterResource(R.drawable.ic_suivant),
                contentDescription = null,
                tint = Theme.palette.texte3,
                modifier = Modifier.size(20.dp),
            )
        }
    }
}

/** Valeur chiffrée alignée à droite d'une ligne. */
@Composable
fun Valeur(texte: String, modifier: Modifier = Modifier, ton: Ton? = null) = Text(
    text = texte,
    style = MaterialTheme.typography.bodyLarge.chiffresAlignes(),
    color = ton?.couleur ?: Theme.palette.texte1,
    textAlign = TextAlign.End,
    modifier = modifier,
)

/** Statut en ligne : icône colorée et mot en texte principal ; un état normal n'a pas d'icône. */
@Composable
fun Statut(texte: String, ton: Ton, modifier: Modifier = Modifier, @DrawableRes icone: Int = ton.icone) {
    Row(
        modifier = modifier,
        verticalAlignment = Alignment.CenterVertically,
        horizontalArrangement = Arrangement.spacedBy(Espace.xs),
    ) {
        if (ton != Ton.Neutre) {
            Icon(painterResource(icone), contentDescription = null, tint = ton.couleur, modifier = Modifier.size(16.dp))
        }
        Text(
            text = texte,
            style = MaterialTheme.typography.bodyMedium,
            color = if (ton == Ton.Neutre) Theme.palette.texte2 else Theme.palette.texte1,
        )
    }
}

/** Paire libellé / valeur d'une fiche en lecture. */
@Composable
fun Definition(libelle: String, valeur: String, modifier: Modifier = Modifier) = Column(
    modifier = modifier
        .fillMaxWidth()
        .padding(horizontal = Espace.l, vertical = Espace.s)
        .semantics(mergeDescendants = true) {},
) {
    Text(libelle, style = MaterialTheme.typography.bodyMedium, color = Theme.palette.texte2)
    Text(valeur, style = MaterialTheme.typography.bodyLarge)
}

/** Groupe de réglages : fond neutre, sans bordure ni ombre. */
@Composable
fun Groupe(modifier: Modifier = Modifier, contenu: @Composable ColumnScope.() -> Unit) = Column(
    modifier = modifier
        .fillMaxWidth()
        .padding(horizontal = Espace.l)
        .clip(MaterialTheme.shapes.large)
        .background(MaterialTheme.colorScheme.surfaceContainer),
    content = contenu,
)
