package rdc.saasetablissement.app.ui.theme

import androidx.compose.material3.ColorScheme
import androidx.compose.material3.darkColorScheme
import androidx.compose.material3.lightColorScheme
import androidx.compose.runtime.Immutable
import androidx.compose.ui.graphics.Color

/** Un fond de couleur et l'encre qui s'y écrit. */
@Immutable
data class Teinte(val fond: Color, val encre: Color)

/** Tokens de la direction artistique (docs/ux/direction-artistique.md § 3), aux valeurs du site. */
@Immutable
data class Palette(
    /** La feuille. */
    val fond: Color,
    val structure: Color,
    val eleve: Color,
    val survol: Color,
    val selection: Color,
    val selectionNav: Color,
    val separateur: Color,
    val bordureChamp: Color,
    val texte1: Color,
    val texte2: Color,
    val texte3: Color,
    /** Lien, bouton sans fond, case cochée. */
    val action: Color,
    val surAction: Color,
    /** L'unique bouton plein d'un écran. */
    val bouton: Color,
    val surBouton: Color,
    val surSelection: Color,
    /** Jour ou filtre choisi. */
    val encre: Color,
    val surEncre: Color,
    val succes: Color,
    val succesFond: Color,
    val alerte: Color,
    val alerteFond: Color,
    val danger: Color,
    val dangerFond: Color,
    val boutonDanger: Color,
    val info: Color,
    val infoFond: Color,
    val teintes: Map<Aplat, Teinte>,
) {
    fun teinte(aplat: Aplat): Teinte = teintes.getValue(aplat)
}

internal val PaletteClaire = Palette(
    fond = Color(0xFFFFFFFF),
    structure = Color(0xFFF1F6F6),
    eleve = Color(0xFFFFFFFF),
    survol = Color(0xFFEAF1F1),
    selection = Color(0xFFDCEBEE),
    selectionNav = Color(0xFFFFFFFF),
    separateur = Color(0xFFDDE6E6),
    bordureChamp = Color(0xFF7C8B90),
    texte1 = Color(0xFF10262C),
    texte2 = Color(0xFF44575D),
    texte3 = Color(0xFF586A70),
    action = Color(0xFF0F5C6E),
    surAction = Color(0xFFFFFFFF),
    bouton = Color(0xFF0F5C6E),
    surBouton = Color(0xFFFFFFFF),
    surSelection = Color(0xFF0B4A59),
    encre = Color(0xFF10262C),
    surEncre = Color(0xFFFFFFFF),
    succes = Color(0xFF17693F),
    succesFond = Color(0xFFDCF2E5),
    alerte = Color(0xFF8A4B00),
    alerteFond = Color(0xFFFDECCF),
    danger = Color(0xFFB3261E),
    dangerFond = Color(0xFFFCE4E1),
    boutonDanger = Color(0xFFB3261E),
    info = Color(0xFF1A56B8),
    infoFond = Color(0xFFE0EBFD),
    teintes = mapOf(
        Aplat.Menthe to Teinte(Color(0xFFC9ECDC), Color(0xFF0A4A37)),
        Aplat.Ciel to Teinte(Color(0xFFCFE5F8), Color(0xFF0D426A)),
        Aplat.Lilas to Teinte(Color(0xFFDFD8F8), Color(0xFF402F82)),
        Aplat.Rose to Teinte(Color(0xFFFAD5E1), Color(0xFF7B1C43)),
        Aplat.Beurre to Teinte(Color(0xFFFBE6A2), Color(0xFF594100)),
        Aplat.Peche to Teinte(Color(0xFFFCD8C1), Color(0xFF722F0A)),
        Aplat.Sauge to Teinte(Color(0xFFDCE8BB), Color(0xFF3A4A10)),
        Aplat.Brume to Teinte(Color(0xFFD6E1E5), Color(0xFF263F48)),
        Aplat.Sarcelle to Teinte(Color(0xFFCFE6EA), Color(0xFF0B4A59)),
    ),
)

internal val PaletteSombre = Palette(
    fond = Color(0xFF141C1F),
    structure = Color(0xFF1C262A),
    eleve = Color(0xFF1C262A),
    survol = Color(0xFF243035),
    selection = Color(0xFF17383F),
    selectionNav = Color(0xFF1C262A),
    separateur = Color(0xFF2B383D),
    bordureChamp = Color(0xFF74858B),
    texte1 = Color(0xFFEDF4F5),
    texte2 = Color(0xFFB3C1C6),
    texte3 = Color(0xFF95A5AB),
    action = Color(0xFF74CBDC),
    surAction = Color(0xFF10262C),
    bouton = Color(0xFF1B7D92),
    surBouton = Color(0xFFFFFFFF),
    surSelection = Color(0xFFA9E2EE),
    encre = Color(0xFFEDF4F5),
    surEncre = Color(0xFF10262C),
    succes = Color(0xFF6FD49C),
    succesFond = Color(0xFF153325),
    alerte = Color(0xFFF3B65F),
    alerteFond = Color(0xFF3A2A0E),
    danger = Color(0xFFFF9187),
    dangerFond = Color(0xFF431D1C),
    boutonDanger = Color(0xFFCF453B),
    info = Color(0xFF93BBFF),
    infoFond = Color(0xFF182C4D),
    teintes = mapOf(
        Aplat.Menthe to Teinte(Color(0xFF16382D), Color(0xFFA6E8CD)),
        Aplat.Ciel to Teinte(Color(0xFF153349), Color(0xFFA9D6F8)),
        Aplat.Lilas to Teinte(Color(0xFF2D2653), Color(0xFFD0C6FB)),
        Aplat.Rose to Teinte(Color(0xFF46202F), Color(0xFFFBBACF)),
        Aplat.Beurre to Teinte(Color(0xFF3D3211), Color(0xFFF6DA7C)),
        Aplat.Peche to Teinte(Color(0xFF44291A), Color(0xFFFBC4A2)),
        Aplat.Sauge to Teinte(Color(0xFF2E3717), Color(0xFFD3E39A)),
        Aplat.Brume to Teinte(Color(0xFF253338), Color(0xFFC5D5DB)),
        Aplat.Sarcelle to Teinte(Color(0xFF12323A), Color(0xFFA9E0EC)),
    ),
)

/** Rôles Material 3 dérivés de la palette ; aucune couleur dynamique. */
internal fun Palette.enSchema(sombre: Boolean): ColorScheme {
    val base = if (sombre) darkColorScheme() else lightColorScheme()
    return base.copy(
        primary = action,
        onPrimary = surAction,
        primaryContainer = selection,
        onPrimaryContainer = surSelection,
        secondary = action,
        onSecondary = surAction,
        secondaryContainer = selection,
        onSecondaryContainer = surSelection,
        tertiary = info,
        onTertiary = fond,
        tertiaryContainer = infoFond,
        onTertiaryContainer = info,
        background = fond,
        onBackground = texte1,
        surface = fond,
        onSurface = texte1,
        surfaceVariant = structure,
        onSurfaceVariant = texte2,
        surfaceDim = structure,
        surfaceBright = fond,
        surfaceContainerLowest = fond,
        surfaceContainerLow = eleve,
        surfaceContainer = structure,
        surfaceContainerHigh = eleve,
        surfaceContainerHighest = structure,
        inverseSurface = encre,
        inverseOnSurface = surEncre,
        outline = bordureChamp,
        outlineVariant = separateur,
        error = danger,
        onError = fond,
        errorContainer = dangerFond,
        onErrorContainer = danger,
    )
}
