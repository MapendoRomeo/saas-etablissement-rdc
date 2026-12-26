package rdc.saasetablissement.app.ui.composants

import androidx.activity.compose.BackHandler
import androidx.compose.foundation.layout.Arrangement
import androidx.compose.foundation.layout.Column
import androidx.compose.foundation.layout.ColumnScope
import androidx.compose.foundation.layout.fillMaxSize
import androidx.compose.foundation.layout.padding
import androidx.compose.foundation.rememberScrollState
import androidx.compose.foundation.verticalScroll
import androidx.compose.runtime.Composable
import androidx.compose.runtime.getValue
import androidx.compose.runtime.mutableStateOf
import androidx.compose.runtime.saveable.rememberSaveable
import androidx.compose.runtime.setValue
import androidx.compose.ui.Modifier
import rdc.saasetablissement.app.domain.saisie.MotifCorrection
import rdc.saasetablissement.app.ui.theme.Espace

/**
 * Écrire une phrase, sur toute la page plutôt que dans un dialogue : le clavier n'y cache ni le
 * champ ni le bouton, et le texte agrandi garde sa place. [controle] rend la raison d'un refus,
 * [rappel] montre au-dessus du champ ce dont on parle.
 */
@Composable
fun PageTexte(
    titre: String,
    contexte: String?,
    explication: String,
    libelle: String,
    action: (String) -> String,
    onValider: (String) -> Unit,
    onRetour: () -> Unit,
    depart: String = "",
    maximum: Int = 500,
    controle: (String) -> String? = { null },
    rappel: @Composable ColumnScope.() -> Unit = {},
) {
    var texte by rememberSaveable { mutableStateOf(depart) }
    var erreur by rememberSaveable { mutableStateOf<String?>(null) }
    // Le geste de retour ferme cette étape, pas la saisie qu'elle complète.
    BackHandler(onBack = onRetour)
    Page(
        titre = titre,
        contexte = contexte,
        onRetour = onRetour,
        barreBasse = {
            BoutonPrincipal(
                action(texte),
                {
                    erreur = controle(texte)
                    if (erreur == null) onValider(texte.trim())
                },
            )
        },
    ) { marges ->
        Column(
            Modifier
                .padding(marges)
                .fillMaxSize()
                .verticalScroll(rememberScrollState())
                .padding(Espace.l),
            verticalArrangement = Arrangement.spacedBy(Espace.l),
        ) {
            rappel()
            Explication(explication)
            Champ(
                libelle = libelle,
                valeur = texte,
                onChange = {
                    texte = it.take(maximum)
                    erreur = null
                },
                erreur = erreur,
                lignes = 3,
            )
        }
    }
}

/** Raison d'une correction, que l'école garde : rien ne part sans elle (BR-ATT-04). */
@Composable
fun PageMotif(
    titre: String,
    contexte: String?,
    explication: String,
    action: String,
    onValider: (String) -> Unit,
    onRetour: () -> Unit,
    rappel: @Composable ColumnScope.() -> Unit,
) = PageTexte(
    titre = titre,
    contexte = contexte,
    explication = explication,
    libelle = "Motif",
    action = { action },
    onValider = onValider,
    onRetour = onRetour,
    maximum = MotifCorrection.MAXIMUM,
    controle = MotifCorrection::defaut,
    rappel = rappel,
)
