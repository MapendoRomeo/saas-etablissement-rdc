package rdc.saasetablissement.app.ui.theme

import androidx.compose.animation.animateColorAsState
import androidx.compose.animation.core.tween
import androidx.compose.foundation.isSystemInDarkTheme
import androidx.compose.foundation.shape.RoundedCornerShape
import androidx.compose.material3.MaterialTheme
import androidx.compose.material3.Shapes
import androidx.compose.material3.Typography
import androidx.compose.runtime.Composable
import androidx.compose.runtime.CompositionLocalProvider
import androidx.compose.runtime.ReadOnlyComposable
import androidx.compose.runtime.compositionLocalOf
import androidx.compose.runtime.getValue
import androidx.compose.runtime.staticCompositionLocalOf
import androidx.compose.ui.text.TextStyle
import androidx.compose.ui.text.font.FontWeight
import androidx.compose.ui.unit.dp
import androidx.compose.ui.unit.em
import androidx.compose.ui.unit.sp

private val LocalPalette = staticCompositionLocalOf { PaletteClaire }
private val LocalCouverture = compositionLocalOf { PaletteClaire.teinte(Aplat.Sarcelle) }

/** Échelle d'espacement : aucune autre valeur (direction artistique § 5). */
object Espace {
    val xs = 4.dp
    val s = 8.dp
    val m = 12.dp
    val l = 16.dp
    val xl = 24.dp
    val xxl = 32.dp
    val xxxl = 48.dp
}

/** Rayons (§ 5) : 12 pour un champ, 18 pour un menu, 24 pour une tuile, 30 pour un dialogue. */
private val Formes = Shapes(
    extraSmall = RoundedCornerShape(12.dp),
    small = RoundedCornerShape(12.dp),
    medium = RoundedCornerShape(18.dp),
    large = RoundedCornerShape(24.dp),
    extraLarge = RoundedCornerShape(30.dp),
)

/** Boutons, filtres et statuts. */
val Capsule = RoundedCornerShape(percent = 50)

/** Tailles et graisses du § 4, dans la police du système. */
private val Typographie = Typography().let { base ->
    base.copy(
        // Grand chiffre.
        displaySmall = base.displaySmall.copy(
            fontSize = 34.sp, lineHeight = 40.sp, fontWeight = FontWeight.SemiBold, letterSpacing = (-0.03).em,
        ),
        // Titre de page, puis titre d'un sujet.
        headlineSmall = base.headlineSmall.copy(
            fontSize = 27.sp, lineHeight = 32.sp, fontWeight = FontWeight.SemiBold, letterSpacing = (-0.02).em,
        ),
        // Section, dialogue.
        titleLarge = base.titleLarge.copy(
            fontSize = 21.sp, lineHeight = 27.sp, fontWeight = FontWeight.SemiBold, letterSpacing = (-0.015).em,
        ),
        // Ligne importante, aplat.
        titleMedium = base.titleMedium.copy(
            fontSize = 17.sp, lineHeight = 23.sp, fontWeight = FontWeight.SemiBold, letterSpacing = 0.sp,
        ),
        bodyLarge = base.bodyLarge.copy(letterSpacing = 0.sp),
        bodyMedium = base.bodyMedium.copy(letterSpacing = 0.sp),
        bodySmall = base.bodySmall.copy(fontSize = 13.sp, lineHeight = 18.sp, letterSpacing = 0.sp),
        labelLarge = base.labelLarge.copy(fontWeight = FontWeight.SemiBold, letterSpacing = 0.sp),
    )
}

object Theme {
    val palette: Palette
        @Composable @ReadOnlyComposable
        get() = LocalPalette.current

    /** Couverture du cahier ouvert : tout ce qui entoure la feuille. */
    val couverture: Teinte
        @Composable @ReadOnlyComposable
        get() = LocalCouverture.current
}

/** Clair ou sombre selon le système, sans réglage dans l'application. */
@Composable
fun SaasEtablissementTheme(
    sombre: Boolean = isSystemInDarkTheme(),
    content: @Composable () -> Unit,
) {
    val palette = if (sombre) PaletteSombre else PaletteClaire
    CompositionLocalProvider(
        LocalPalette provides palette,
        LocalCouverture provides palette.teinte(Aplat.Sarcelle),
    ) {
        MaterialTheme(
            colorScheme = palette.enSchema(sombre),
            shapes = Formes,
            typography = Typographie,
            content = content,
        )
    }
}

/** Un domaine, un cahier : [contenu] est entouré de la couverture [cahier]. */
@Composable
fun Couverture(cahier: Aplat, contenu: @Composable () -> Unit) {
    val teinte = Theme.palette.teinte(cahier)
    val fond by animateColorAsState(teinte.fond, tween(DUREE_COUVERTURE_MS), label = "couverture")
    CompositionLocalProvider(LocalCouverture provides Teinte(fond, teinte.encre), content = contenu)
}

/** Chiffres de même largeur, pour comparer notes et montants d'une ligne à l'autre. */
fun TextStyle.chiffresAlignes(): TextStyle = copy(fontFeatureSettings = "tnum")

private const val DUREE_COUVERTURE_MS = 260
