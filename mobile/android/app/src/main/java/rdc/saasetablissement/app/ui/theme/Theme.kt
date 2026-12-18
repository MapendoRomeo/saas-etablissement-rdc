package rdc.saasetablissement.app.ui.theme

import androidx.compose.material3.MaterialTheme
import androidx.compose.material3.lightColorScheme
import androidx.compose.runtime.Composable
import androidx.compose.ui.graphics.Color

// Tokens de couleur du design system (docs/ux/ux-design.md § 9).
// Pas de mode sombre au MVP (UXQ-02).
private val Brand700 = Color(0xFF0F5C6E)
private val Brand600 = Color(0xFF146E83)
private val Brand50 = Color(0xFFE6F2F4)
private val Accent500 = Color(0xFFF2B705)
private val Neutral950 = Color(0xFF16212B)
private val Neutral700 = Color(0xFF3D4A55)
private val Neutral200 = Color(0xFFD8DEE4)
private val Neutral50 = Color(0xFFF7F8FA)
private val Surface = Color(0xFFFFFFFF)
private val Danger600 = Color(0xFFB42318)

private val LightColors = lightColorScheme(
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
