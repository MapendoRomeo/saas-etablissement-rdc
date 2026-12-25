package rdc.saasetablissement.app.outils

import androidx.compose.ui.semantics.SemanticsActions
import androidx.compose.ui.test.SemanticsMatcher
import androidx.compose.ui.test.junit4.ComposeTestRule
import androidx.compose.ui.text.TextLayoutResult

/**
 * Mots que l'écran affiché coupe en deux d'une ligne à l'autre, « Septem|bre » : le signe
 * d'une colonne trop étroite pour son texte, surtout quand la police est agrandie.
 */
fun ComposeTestRule.motsCoupes(): List<String> {
    val mesures = mutableListOf<TextLayoutResult>()
    onAllNodes(SemanticsMatcher.keyIsDefined(SemanticsActions.GetTextLayoutResult), useUnmergedTree = true)
        .fetchSemanticsNodes()
        .forEach { noeud -> runOnUiThread { noeud.config[SemanticsActions.GetTextLayoutResult].action?.invoke(mesures) } }
    return mesures.flatMap { mesure ->
        val texte = mesure.layoutInput.text.text
        (0 until mesure.lineCount - 1)
            .map { ligne -> mesure.getLineEnd(ligne) }
            .filter { fin -> fin in 1 until texte.length && texte[fin - 1].isLetterOrDigit() && texte[fin].isLetterOrDigit() }
            .map { fin ->
                texte.substring(0, fin).takeLastWhile(Char::isLetterOrDigit) + "|" +
                    texte.substring(fin).takeWhile(Char::isLetterOrDigit)
            }
    }
}
