package rdc.saasetablissement.app.ui.verrou

import androidx.activity.compose.LocalActivity
import androidx.biometric.BiometricManager
import androidx.biometric.BiometricManager.Authenticators.BIOMETRIC_WEAK
import androidx.biometric.BiometricManager.Authenticators.DEVICE_CREDENTIAL
import androidx.biometric.BiometricPrompt
import androidx.compose.foundation.layout.Arrangement
import androidx.compose.foundation.layout.Column
import androidx.compose.foundation.layout.fillMaxSize
import androidx.compose.foundation.layout.padding
import androidx.compose.foundation.layout.safeDrawingPadding
import androidx.compose.foundation.layout.widthIn
import androidx.compose.material3.Icon
import androidx.compose.material3.MaterialTheme
import androidx.compose.material3.Text
import androidx.compose.material3.TextButton
import androidx.compose.runtime.Composable
import androidx.compose.runtime.LaunchedEffect
import androidx.compose.runtime.getValue
import androidx.compose.runtime.mutableStateOf
import androidx.compose.runtime.remember
import androidx.compose.runtime.setValue
import androidx.compose.ui.Alignment
import androidx.compose.ui.Modifier
import androidx.compose.ui.res.painterResource
import androidx.compose.ui.semantics.heading
import androidx.compose.ui.semantics.semantics
import androidx.compose.ui.text.style.TextAlign
import androidx.compose.ui.unit.dp
import androidx.core.content.ContextCompat
import androidx.fragment.app.FragmentActivity
import rdc.saasetablissement.app.R
import rdc.saasetablissement.app.ui.composants.BoutonPrincipal
import rdc.saasetablissement.app.ui.composants.Explication
import rdc.saasetablissement.app.ui.theme.Espace

/** Biométrie, avec le code du téléphone en repli ; combinaison admise dès l'API 26. */
private const val MOYENS = BIOMETRIC_WEAK or DEVICE_CREDENTIAL

fun verrouDisponible(activite: FragmentActivity): Boolean =
    BiometricManager.from(activite).canAuthenticate(MOYENS) == BiometricManager.BIOMETRIC_SUCCESS

fun demanderIdentite(
    activite: FragmentActivity,
    titre: String,
    onReussite: () -> Unit,
    onEchec: (String) -> Unit = {},
) {
    val invite = BiometricPrompt(
        activite,
        ContextCompat.getMainExecutor(activite),
        object : BiometricPrompt.AuthenticationCallback() {
            override fun onAuthenticationSucceeded(resultat: BiometricPrompt.AuthenticationResult) =
                onReussite()

            override fun onAuthenticationError(code: Int, message: CharSequence) {
                val annule = code == BiometricPrompt.ERROR_USER_CANCELED ||
                    code == BiometricPrompt.ERROR_CANCELED ||
                    code == BiometricPrompt.ERROR_NEGATIVE_BUTTON
                if (!annule) onEchec(message.toString())
            }
        },
    )
    invite.authenticate(
        BiometricPrompt.PromptInfo.Builder()
            .setTitle(titre)
            .setAllowedAuthenticators(MOYENS)
            .build(),
    )
}

@Composable
fun EcranVerrouille(
    etablissement: String,
    onDeverrouille: () -> Unit,
    onDeconnecter: () -> Unit,
) {
    val activite = LocalActivity.current as? FragmentActivity
    var erreur by remember { mutableStateOf<String?>(null) }
    val demander = {
        erreur = null
        activite?.let { demanderIdentite(it, "Déverrouiller l'application", onDeverrouille) { message -> erreur = message } }
        Unit
    }
    LaunchedEffect(Unit) { demander() }
    Column(
        Modifier
            .fillMaxSize()
            .safeDrawingPadding()
            .padding(Espace.xl),
        horizontalAlignment = Alignment.CenterHorizontally,
        verticalArrangement = Arrangement.spacedBy(Espace.m, Alignment.CenterVertically),
    ) {
        Icon(painterResource(R.drawable.ic_cadenas), contentDescription = null)
        Text(
            "Application verrouillée",
            style = MaterialTheme.typography.headlineSmall,
            textAlign = TextAlign.Center,
            modifier = Modifier.semantics { heading() },
        )
        Explication(erreur ?: "Confirmez votre identité pour revenir à $etablissement.")
        BoutonPrincipal("Déverrouiller", demander, Modifier.widthIn(max = 360.dp))
        TextButton(onClick = onDeconnecter) { Text("Se déconnecter") }
    }
}
