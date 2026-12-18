package rdc.saasetablissement.app.ui.theme

import androidx.compose.material3.MaterialTheme
import androidx.compose.material3.lightColorScheme
import androidx.compose.runtime.Composable
import androidx.compose.ui.graphics.Color

// Tokens de couleur du design system (docs/ux/ux-design.md § 9).
// Pas de mode sombre au MVP (UXQ-02).
internal val Brand700 = Color(0xFF0F5C6E)
internal val Brand600 = Color(0xFF146E83)
internal val Brand50 = Color(0xFFE6F2F4)
internal val Accent500 = Color(0xFFF2B705)
internal val Neutral950 = Color(0xFF16212B)
internal val Neutral700 = Color(0xFF3D4A55)
internal val Neutral200 = Color(0xFFD8DEE4)
internal val Neutral50 = Color(0xFFF7F8FA)
internal val Surface = Color(0xFFFFFFFF)
internal val Danger600 = Color(0xFFB42318)

internal val LightColors = lightColorScheme(
    primary = Brand700,
    onPrimary = Color.White,
    primaryContainer = Brand50,
    onPrimaryContainer = Neutral950,
    secondary = Brand600,
    onSecondary = Color.White,
    tertiary = Accent500,
    onTertiary = Neutral950,
    background = Neutral50,
    onBackground = Neutral950,
    surface = Surface,
    onSurface = Neutral950,
    onSurfaceVariant = Neutral700,
    outline = Neutral200,
    outlineVariant = Neutral200,
    error = Danger600,
    onError = Color.White,
)

@Composable
fun SaasEtablissementTheme(content: @Composable () -> Unit) {
    MaterialTheme(
        colorScheme = LightColors,
        content = content,
    )
}
