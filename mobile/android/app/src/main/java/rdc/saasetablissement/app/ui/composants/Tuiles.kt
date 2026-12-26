package rdc.saasetablissement.app.ui.composants

import androidx.annotation.DrawableRes
import androidx.compose.foundation.Canvas
import androidx.compose.foundation.background
import androidx.compose.foundation.clickable
import androidx.compose.foundation.layout.Arrangement
import androidx.compose.foundation.layout.Box
import androidx.compose.foundation.layout.Column
import androidx.compose.foundation.layout.ColumnScope
import androidx.compose.foundation.layout.Row
import androidx.compose.foundation.layout.fillMaxWidth
import androidx.compose.foundation.layout.height
import androidx.compose.foundation.layout.padding
import androidx.compose.foundation.layout.size
import androidx.compose.foundation.shape.CircleShape
import androidx.compose.material3.Icon
import androidx.compose.material3.LocalContentColor
import androidx.compose.material3.MaterialTheme
import androidx.compose.material3.Text
import androidx.compose.runtime.Composable
import androidx.compose.runtime.CompositionLocalProvider
import androidx.compose.ui.Alignment
import androidx.compose.ui.Modifier
import androidx.compose.ui.draw.clip
import androidx.compose.ui.geometry.CornerRadius
import androidx.compose.ui.geometry.Offset
import androidx.compose.ui.geometry.RoundRect
import androidx.compose.ui.geometry.Size
import androidx.compose.ui.graphics.Color
import androidx.compose.ui.graphics.Path
import androidx.compose.ui.graphics.drawscope.clipPath
import androidx.compose.ui.platform.LocalDensity
import androidx.compose.ui.res.painterResource
import androidx.compose.ui.semantics.Role
import androidx.compose.ui.semantics.clearAndSetSemantics
import androidx.compose.ui.semantics.contentDescription
import androidx.compose.ui.semantics.semantics
import androidx.compose.ui.text.SpanStyle
import androidx.compose.ui.text.TextStyle
import androidx.compose.ui.text.buildAnnotatedString
import androidx.compose.ui.text.font.FontWeight
import androidx.compose.ui.text.style.TextAlign
import androidx.compose.ui.text.withStyle
import androidx.compose.ui.unit.Dp
import androidx.compose.ui.unit.dp
import androidx.compose.ui.unit.em
import androidx.compose.ui.unit.sp
import java.math.BigDecimal
import java.util.Locale
import rdc.saasetablissement.app.R
import rdc.saasetablissement.app.domain.formats.Formats
import rdc.saasetablissement.app.ui.theme.Aplat
import rdc.saasetablissement.app.ui.theme.Capsule
import rdc.saasetablissement.app.ui.theme.Espace
import rdc.saasetablissement.app.ui.theme.Theme
import rdc.saasetablissement.app.ui.theme.aplatDe
import rdc.saasetablissement.app.ui.theme.chiffresAlignes

/**
 * Pastille d'une personne : deux lettres sur sa couleur, la même partout. Elle aide à
 * retrouver une ligne ; le nom est toujours écrit à côté, le lecteur d'écran l'ignore donc.
 */
@Composable
fun Initiales(nom: String, modifier: Modifier = Modifier, taille: Dp = 40.dp, surSonAplat: Boolean = false) {
    val teinte = Theme.palette.teinte(aplatDe(nom))
    // Sans unité d'échelle : agrandir le texte du système ne fait pas déborder deux lettres décoratives.
    val corps = with(LocalDensity.current) { (taille * 0.36f).toSp() }
    Box(
        modifier
            .size(taille)
            .background(if (surSonAplat) teinte.encre else teinte.fond, CircleShape)
            .clearAndSetSemantics { },
        contentAlignment = Alignment.Center,
    ) {
        Text(
            text = initialesDe(nom),
            style = TextStyle(
                color = if (surSonAplat) teinte.fond else teinte.encre,
                fontSize = corps,
                lineHeight = corps,
                fontWeight = FontWeight.SemiBold,
                textAlign = TextAlign.Center,
            ),
            maxLines = 1,
            softWrap = false,
        )
    }
}

/** Première lettre du premier et du dernier mot. */
internal fun initialesDe(nom: String): String {
    val mots = nom.trim().split(ESPACES).filter(String::isNotEmpty)
    return listOfNotNull(mots.firstOrNull(), mots.lastOrNull().takeIf { mots.size > 1 })
        .joinToString("") { mot -> mot.substring(0, mot.offsetByCodePoints(0, 1)) }
        .uppercase(Locale.FRANCE)
}

/** Icône d'une rubrique sur sa couleur, en tête de ligne. */
@Composable
fun Pastille(@DrawableRes icone: Int, aplat: Aplat, modifier: Modifier = Modifier) {
    val teinte = Theme.palette.teinte(aplat)
    Box(
        modifier
            .size(40.dp)
            .background(teinte.fond, MaterialTheme.shapes.small),
        contentAlignment = Alignment.Center,
    ) {
        Icon(painterResource(icone), contentDescription = null, tint = teinte.encre, modifier = Modifier.size(20.dp))
    }
}

/** Part faite, entre 0 et 1 ; rien à faire compte pour zéro. */
internal fun partFaite(fait: Number, total: Number): Float =
    if (total.toDouble() <= 0) 0f else (fait.toDouble() / total.toDouble()).toFloat().coerceIn(0f, 1f)

/**
 * Ce qui est fait est plein, ce qui reste est hachuré : la barre se lit en noir et blanc.
 * [libelle] l'annonce au lecteur d'écran ; il est inutile si le compte est écrit à côté.
 */
@Composable
fun Avancement(
    part: Float,
    modifier: Modifier = Modifier,
    libelle: String? = null,
    couleur: Color = LocalContentColor.current,
    hauteur: Dp = 10.dp,
) = Canvas(
    modifier
        .fillMaxWidth()
        .height(hauteur)
        .then(
            if (libelle == null) {
                Modifier.clearAndSetSemantics { }
            } else {
                Modifier.semantics { contentDescription = libelle }
            },
        ),
) {
    val arrondi = CornerRadius(size.height / 2)
    val intervalle = 2.dp.toPx()
    val plein = when {
        part <= 0f -> 0f
        part >= 1f -> size.width
        // Une part minime se voit encore, une part presque entière laisse voir le reste.
        else -> (size.width * part).coerceIn(size.height, (size.width - size.height - intervalle).coerceAtLeast(size.height))
    }
    if (plein > 0f) drawRoundRect(couleur, size = Size(plein, size.height), cornerRadius = arrondi)
    if (plein < size.width) {
        val debut = if (plein > 0f) plein + intervalle else 0f
        val reste = Path().apply { addRoundRect(RoundRect(debut, 0f, size.width, size.height, arrondi)) }
        clipPath(reste) {
            drawRect(couleur, alpha = 0.10f)
            var x = debut - size.height
            while (x < size.width) {
                drawLine(
                    color = couleur,
                    start = Offset(x, size.height),
                    end = Offset(x + size.height, 0f),
                    strokeWidth = 1.5.dp.toPx(),
                    alpha = 0.5f,
                )
                x += 6.dp.toPx()
            }
        }
    }
}

/** Le nombre d'abord, l'unité ensuite, deux fois plus petite. [valeur] est déjà formatée, unité comprise. */
@Composable
fun GrandChiffre(
    valeur: String,
    modifier: Modifier = Modifier,
    style: TextStyle = MaterialTheme.typography.displaySmall,
    couleur: Color = LocalContentColor.current,
) {
    val (nombre, unite) = decouperChiffre(valeur)
    Text(
        text = buildAnnotatedString {
            append(nombre)
            if (unite.isNotEmpty()) {
                append(INSECABLE)
                withStyle(SpanStyle(fontSize = 0.55.em, fontWeight = FontWeight.Medium, letterSpacing = 0.sp)) {
                    append(unite)
                }
            }
        },
        style = style.chiffresAlignes(),
        color = couleur,
        modifier = modifier,
    )
}

/** Note d'un élève à droite de sa ligne, ou la raison de son absence : [sinon] quand rien n'est saisi. */
@Composable
fun NoteObtenue(note: BigDecimal?, maximum: BigDecimal, absent: Boolean, sinon: String) = when {
    absent -> Statut("Absent", Ton.Alerte)
    note != null -> GrandChiffre(
        Formats.note(note, maximum),
        style = MaterialTheme.typography.titleLarge,
        couleur = Theme.palette.texte1,
    )
    else -> Statut(sinon, Ton.Neutre)
}

/** Sépare « 33 815,43 USD » en nombre et unité ; laisse intact tout autre texte. */
internal fun decouperChiffre(texte: String): Pair<String, String> {
    val trouve = CHIFFRE.matchEntire(texte) ?: return texte to ""
    return trouve.groupValues[1] to trouve.groupValues[2]
}

/**
 * Aplat de couleur qui porte un sujet : son titre, un grand chiffre, et une flèche s'il
 * mène plus loin. Quatre au plus par écran ; jamais une tuile dans une autre.
 */
@Composable
fun Tuile(
    titre: String,
    aplat: Aplat,
    modifier: Modifier = Modifier,
    @DrawableRes icone: Int? = null,
    valeur: String? = null,
    detail: String? = null,
    onClick: (() -> Unit)? = null,
    contenu: (@Composable ColumnScope.() -> Unit)? = null,
) = SurAplat(aplat, modifier, onClick) {
    Row(
        verticalAlignment = Alignment.CenterVertically,
        horizontalArrangement = Arrangement.spacedBy(Espace.s),
    ) {
        if (icone != null) Icon(painterResource(icone), contentDescription = null, modifier = Modifier.size(18.dp))
        Text(titre, style = MaterialTheme.typography.labelLarge, modifier = Modifier.weight(1f))
        if (onClick != null) Fleche()
    }
    if (valeur != null) GrandChiffre(valeur)
    if (detail != null) Text(detail, style = MaterialTheme.typography.bodyMedium)
    contenu?.invoke(this)
}

/** Grand fond arrondi ; tout ce qui s'y écrit prend l'encre de l'aplat. */
@Composable
fun SurAplat(
    aplat: Aplat,
    modifier: Modifier = Modifier,
    onClick: (() -> Unit)? = null,
    contenu: @Composable ColumnScope.() -> Unit,
) {
    val teinte = Theme.palette.teinte(aplat)
    CompositionLocalProvider(LocalContentColor provides teinte.encre) {
        Column(
            modifier
                .fillMaxWidth()
                .clip(MaterialTheme.shapes.large)
                .background(teinte.fond)
                .then(
                    if (onClick != null) {
                        Modifier.clickable(role = Role.Button, onClick = onClick)
                    } else {
                        Modifier
                    },
                )
                .padding(Espace.l),
            verticalArrangement = Arrangement.spacedBy(Espace.s),
            content = contenu,
        )
    }
}

/** Mène à un autre écran ; décorative, toute la tuile est tactile. */
@Composable
fun Fleche(modifier: Modifier = Modifier) = Box(
    modifier
        .size(32.dp)
        .background(Theme.palette.fond, CircleShape),
    contentAlignment = Alignment.Center,
) {
    Icon(
        painterResource(R.drawable.ic_ouvrir),
        contentDescription = null,
        tint = Theme.palette.texte1,
        modifier = Modifier.size(18.dp),
    )
}

/** État posé sur un aplat : sa capsule blanche le sépare de la couleur du sujet, qui n'en est pas un. */
@Composable
fun StatutCapsule(texte: String, ton: Ton, modifier: Modifier = Modifier, @DrawableRes icone: Int = ton.icone) =
    Statut(
        texte = texte,
        ton = ton,
        icone = icone,
        modifier = modifier
            .background(Theme.palette.fond, Capsule)
            .padding(horizontal = Espace.m, vertical = Espace.xs),
    )

private const val INSECABLE = '\u00A0'
private val ESPACES = Regex("[\\s\\u00a0]+")
private val CHIFFRE = Regex("([−-]?[\\d\\s\\u00a0\\u202f.,]*\\d)[\\s\\u00a0\\u202f]*(.*)")
