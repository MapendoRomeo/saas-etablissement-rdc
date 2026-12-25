package rdc.saasetablissement.app.ui.composants

import androidx.compose.foundation.layout.Column
import androidx.compose.foundation.layout.fillMaxWidth
import androidx.compose.foundation.layout.padding
import androidx.compose.foundation.text.KeyboardActions
import androidx.compose.foundation.text.KeyboardOptions
import androidx.compose.material3.MaterialTheme
import androidx.compose.material3.OutlinedTextField
import androidx.compose.material3.Text
import androidx.compose.material3.TextButton
import androidx.compose.runtime.Composable
import androidx.compose.runtime.getValue
import androidx.compose.runtime.mutableStateOf
import androidx.compose.runtime.remember
import androidx.compose.runtime.setValue
import androidx.compose.ui.Modifier
import androidx.compose.ui.autofill.ContentType
import androidx.compose.ui.semantics.contentDescription
import androidx.compose.ui.semantics.contentType
import androidx.compose.ui.semantics.semantics
import androidx.compose.ui.text.input.ImeAction
import androidx.compose.ui.text.input.KeyboardCapitalization
import androidx.compose.ui.text.input.KeyboardType
import androidx.compose.ui.text.input.PasswordVisualTransformation
import androidx.compose.ui.text.input.VisualTransformation
import rdc.saasetablissement.app.ui.theme.Theme

/** Champ avec libellé au-dessus, toujours visible, et erreur dessous (direction artistique § 7). */
@Composable
fun Champ(
    libelle: String,
    valeur: String,
    onChange: (String) -> Unit,
    modifier: Modifier = Modifier,
    aide: String? = null,
    erreur: String? = null,
    clavier: KeyboardType = KeyboardType.Text,
    action: ImeAction = ImeAction.Next,
    onAction: () -> Unit = {},
    remplissage: ContentType? = null,
    actif: Boolean = true,
    secret: Boolean = false,
    /** Au-delà d'une, le champ accueille un texte rédigé et grandit avec lui. */
    lignes: Int = 1,
) {
    var visible by remember { mutableStateOf(false) }
    Column(modifier.fillMaxWidth()) {
        Text(libelle, style = MaterialTheme.typography.labelLarge)
        OutlinedTextField(
            value = valeur,
            onValueChange = onChange,
            enabled = actif,
            isError = erreur != null,
            singleLine = lignes == 1,
            minLines = lignes,
            shape = MaterialTheme.shapes.small,
            supportingText = (erreur ?: aide)?.let { { Text(it) } },
            visualTransformation = if (secret && !visible) {
                PasswordVisualTransformation()
            } else {
                VisualTransformation.None
            },
            trailingIcon = if (secret) {
                {
                    TextButton(onClick = { visible = !visible }) {
                        Text(if (visible) "Masquer" else "Afficher")
                    }
                }
            } else {
                null
            },
            keyboardOptions = KeyboardOptions(
                capitalization = if (lignes > 1) KeyboardCapitalization.Sentences else KeyboardCapitalization.None,
                autoCorrectEnabled = lignes > 1,
                keyboardType = if (secret) KeyboardType.Password else clavier,
                imeAction = if (lignes > 1) ImeAction.Default else action,
            ),
            keyboardActions = KeyboardActions(onDone = { onAction() }, onGo = { onAction() }),
            modifier = Modifier
                .fillMaxWidth()
                .padding(top = LIBELLE_CHAMP)
                .semantics {
                    contentDescription = libelle
                    if (remplissage != null) contentType = remplissage
                },
        )
    }
}

/** Erreur d'un formulaire, dans la page et annoncée par le lecteur d'écran. */
@Composable
fun MessageFormulaire(texte: String, modifier: Modifier = Modifier) =
    Bandeau(texte = texte, ton = Ton.Danger, modifier = modifier)

/** Texte secondaire d'un formulaire. */
@Composable
fun Explication(texte: String, modifier: Modifier = Modifier) = Text(
    text = texte,
    style = MaterialTheme.typography.bodyMedium,
    color = Theme.palette.texte2,
    modifier = modifier,
)

private val LIBELLE_CHAMP = androidx.compose.ui.unit.Dp(6f)
