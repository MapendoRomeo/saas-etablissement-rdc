package rdc.saasetablissement.app.ui.composants

import androidx.compose.foundation.background
import androidx.compose.foundation.layout.Box
import androidx.compose.foundation.layout.Column
import androidx.compose.foundation.layout.ColumnScope
import androidx.compose.foundation.layout.PaddingValues
import androidx.compose.foundation.layout.RowScope
import androidx.compose.foundation.layout.WindowInsets
import androidx.compose.foundation.layout.fillMaxSize
import androidx.compose.foundation.layout.fillMaxWidth
import androidx.compose.foundation.layout.navigationBarsPadding
import androidx.compose.foundation.layout.imePadding
import androidx.compose.foundation.layout.padding
import androidx.compose.foundation.layout.safeDrawing
import androidx.compose.foundation.lazy.LazyColumn
import androidx.compose.foundation.lazy.LazyListScope
import androidx.compose.foundation.shape.RoundedCornerShape
import androidx.compose.material3.ExperimentalMaterial3Api
import androidx.compose.material3.HorizontalDivider
import androidx.compose.material3.Icon
import androidx.compose.material3.IconButton
import androidx.compose.material3.IconButtonDefaults
import androidx.compose.material3.MaterialTheme
import androidx.compose.material3.MediumTopAppBar
import androidx.compose.material3.Scaffold
import androidx.compose.material3.Surface
import androidx.compose.material3.Text
import androidx.compose.material3.TopAppBar
import androidx.compose.material3.TopAppBarDefaults
import androidx.compose.material3.pulltorefresh.PullToRefreshBox
import androidx.compose.material3.rememberTopAppBarState
import androidx.compose.runtime.Composable
import androidx.compose.ui.Modifier
import androidx.compose.ui.draw.clip
import androidx.compose.ui.input.nestedscroll.nestedScroll
import androidx.compose.ui.platform.LocalDensity
import androidx.compose.ui.platform.LocalWindowInfo
import androidx.compose.ui.res.painterResource
import androidx.compose.ui.semantics.LiveRegionMode
import androidx.compose.ui.semantics.heading
import androidx.compose.ui.semantics.liveRegion
import androidx.compose.ui.semantics.semantics
import androidx.compose.ui.text.SpanStyle
import androidx.compose.ui.text.buildAnnotatedString
import androidx.compose.ui.text.style.TextOverflow
import androidx.compose.ui.text.withStyle
import androidx.compose.ui.unit.Dp
import androidx.compose.ui.unit.TextUnit
import androidx.compose.ui.unit.dp
import androidx.compose.ui.unit.sp
import java.time.Instant
import rdc.saasetablissement.app.R
import rdc.saasetablissement.app.data.reseau.enMessage
import rdc.saasetablissement.app.domain.formats.Formats
import rdc.saasetablissement.app.domain.modele.EtatLecture
import rdc.saasetablissement.app.ui.LocalConteneur
import rdc.saasetablissement.app.ui.theme.Espace
import rdc.saasetablissement.app.ui.theme.Theme

/**
 * Structure d'un écran : le titre et les outils sur la couverture du cahier ouvert, le
 * contenu sur une feuille blanche aux coins arrondis. Grand titre à la racine d'un onglet,
 * barre simple avec retour ensuite, action de saisie fixée en bas. [precision] complète le
 * titre en gris : « Ma journée », puis « 2 cours ».
 */
@OptIn(ExperimentalMaterial3Api::class)
@Composable
fun Page(
    titre: String,
    modifier: Modifier = Modifier,
    precision: String? = null,
    contexte: String? = null,
    onRetour: (() -> Unit)? = null,
    actions: @Composable RowScope.() -> Unit = {},
    barreBasse: (@Composable ColumnScope.() -> Unit)? = null,
    contenu: @Composable (PaddingValues) -> Unit,
) {
    val couverture = Theme.couverture
    val gris = Theme.palette.texte2
    val racine = onRetour == null
    val defilement = if (racine) {
        TopAppBarDefaults.exitUntilCollapsedScrollBehavior(rememberTopAppBarState())
    } else {
        TopAppBarDefaults.pinnedScrollBehavior(rememberTopAppBarState())
    }
    val hauteur = hauteurTexte(28.sp, contexte != null, 64.dp)
    val couleurs = TopAppBarDefaults.topAppBarColors(
        containerColor = couverture.fond,
        scrolledContainerColor = couverture.fond,
        titleContentColor = Theme.palette.texte1,
        navigationIconContentColor = couverture.encre,
        actionIconContentColor = couverture.encre,
    )
    val texteTitre: @Composable () -> Unit = {
        Column {
            Text(
                text = buildAnnotatedString {
                    append(titre)
                    if (!precision.isNullOrBlank()) {
                        append(' ')
                        withStyle(SpanStyle(color = gris)) { append(precision) }
                    }
                },
                maxLines = 1,
                overflow = TextOverflow.Ellipsis,
                modifier = Modifier.semantics { heading() },
            )
            if (!contexte.isNullOrBlank()) {
                Text(
                    text = contexte,
                    style = MaterialTheme.typography.bodyMedium,
                    color = Theme.palette.texte2,
                    maxLines = 1,
                    overflow = TextOverflow.Ellipsis,
                )
            }
        }
    }
    Scaffold(
        modifier = modifier.nestedScroll(defilement.nestedScrollConnection),
        containerColor = couverture.fond,
        contentColor = Theme.palette.texte1,
        contentWindowInsets = WindowInsets.safeDrawing,
        topBar = {
            if (onRetour == null) {
                MediumTopAppBar(
                    title = texteTitre,
                    actions = actions,
                    collapsedHeight = hauteur,
                    expandedHeight = hauteur + hauteurTexte(32.sp, contexte != null, 48.dp),
                    colors = couleurs,
                    scrollBehavior = defilement,
                )
            } else {
                TopAppBar(
                    title = texteTitre,
                    navigationIcon = {
                        IconButton(
                            onClick = onRetour,
                            colors = IconButtonDefaults.iconButtonColors(
                                containerColor = Theme.palette.selectionNav,
                                contentColor = couverture.encre,
                            ),
                        ) {
                            Icon(painterResource(R.drawable.ic_retour), contentDescription = "Retour")
                        }
                    },
                    actions = actions,
                    expandedHeight = hauteur,
                    colors = couleurs,
                    scrollBehavior = defilement,
                )
            }
        },
        bottomBar = {
            if (barreBasse != null) {
                Surface(color = MaterialTheme.colorScheme.background) {
                    Column(
                        Modifier
                            .navigationBarsPadding()
                            .imePadding(),
                    ) {
                        HorizontalDivider(color = MaterialTheme.colorScheme.outlineVariant)
                        Column(
                            Modifier
                                .fillMaxWidth()
                                .padding(horizontal = Espace.l, vertical = Espace.m),
                            content = barreBasse,
                        )
                    }
                }
            }
        },
    ) { marges ->
        Feuille(Modifier.padding(marges), poseeSurBarre = barreBasse != null) {
            // Le contenu défile sous ce retrait, jamais dans l'arrondi des coins.
            contenu(PaddingValues(top = Espace.s))
        }
    }
}

/** La feuille : au-dessus d'une barre d'action elle la rejoint, sinon la couverture l'entoure. */
@Composable
private fun Feuille(modifier: Modifier, poseeSurBarre: Boolean, contenu: @Composable () -> Unit) {
    val large = ecranLarge()
    val rayon = if (large) 30.dp else 24.dp
    val bas = if (poseeSurBarre) 0.dp else rayon
    Box(
        modifier
            .padding(end = if (large) Espace.m else 0.dp, bottom = if (large && !poseeSurBarre) Espace.m else 0.dp)
            .fillMaxSize()
            .clip(RoundedCornerShape(topStart = rayon, topEnd = rayon, bottomEnd = bas, bottomStart = bas))
            .background(MaterialTheme.colorScheme.background),
    ) { contenu() }
}

/** Tablette ou téléphone couché : rail de navigation et libellés entiers. */
@Composable
fun ecranLarge(): Boolean = with(LocalDensity.current) {
    LocalWindowInfo.current.containerSize.width.toDp() >= 600.dp
}

/** Hauteur d'une barre dont le titre et le contexte suivent la taille de texte du système. */
@Composable
private fun hauteurTexte(titre: TextUnit, avecContexte: Boolean, minimum: Dp): Dp = with(LocalDensity.current) {
    val contexte = if (avecContexte) 20.sp.toDp() else 0.dp
    (titre.toDp() + contexte + Espace.m).coerceAtLeast(minimum)
}

/**
 * Affiche une lecture : squelette au premier chargement, copie locale datée si
 * le serveur ne répond pas, erreur avec « Réessayer » s'il n'y a rien à montrer.
 */
@OptIn(ExperimentalMaterial3Api::class)
@Composable
fun <T : Any> ListeLecture(
    etat: EtatLecture<T>,
    onActualiser: () -> Unit,
    marges: PaddingValues,
    modifier: Modifier = Modifier,
    estVide: (T) -> Boolean = { false },
    vide: @Composable () -> Unit = {},
    /** Pour un écran sans copie locale : pourquoi il demande une connexion. */
    horsLigne: String? = null,
    /** Lignes montrées dans tous les cas : un choix de dates doit rester possible après un échec. */
    entete: LazyListScope.() -> Unit = {},
    contenu: LazyListScope.(T) -> Unit,
) {
    PullToRefreshBox(
        isRefreshing = etat.enCours && etat.valeur != null,
        onRefresh = onActualiser,
        modifier = modifier
            .padding(marges)
            .fillMaxSize(),
    ) {
        LazyColumn(Modifier.fillMaxSize(), contentPadding = PaddingValues(bottom = Espace.xxl)) {
            val valeur = etat.valeur
            entete()
            when {
                valeur != null -> {
                    if (etat.copieAncienne) item(key = "copie") { MentionCopie(etat.recuA) }
                    if (estVide(valeur)) item(key = "vide") { vide() } else contenu(valeur)
                }
                etat.erreur != null && !etat.enCours -> item(key = "erreur") {
                    val message = etat.erreur.enMessage()
                    EtatErreur(
                        if (message.horsLigne && horsLigne != null) message.copy(texte = horsLigne) else message,
                        onActualiser,
                    )
                }
                else -> item(key = "squelette") { Squelette() }
            }
        }
    }
}

/** Nom de l'établissement ouvert, rappelé à la racine de chaque onglet (UX-02). */
@Composable
fun etablissementOuvert(): String? = LocalConteneur.current.session.profil?.etablissement?.nom

/** Date des données affichées lorsque le serveur est injoignable. */
@Composable
fun MentionCopie(recuA: Instant?, modifier: Modifier = Modifier) {
    val date = recuA?.let { " du ${Formats.dateHeure(it)}" }.orEmpty()
    Text(
        text = "Serveur injoignable. Données enregistrées$date.",
        style = MaterialTheme.typography.bodyMedium,
        color = Theme.palette.texte2,
        modifier = modifier
            .fillMaxWidth()
            .padding(horizontal = Espace.l, vertical = Espace.s)
            .semantics { liveRegion = LiveRegionMode.Polite },
    )
}
