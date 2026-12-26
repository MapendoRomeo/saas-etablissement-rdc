package rdc.saasetablissement.app.ui.notifications

import android.Manifest
import android.content.ActivityNotFoundException
import android.content.Context
import android.content.Intent
import android.net.Uri
import android.provider.Settings
import androidx.activity.compose.rememberLauncherForActivityResult
import androidx.activity.result.contract.ActivityResultContracts
import androidx.compose.foundation.layout.Arrangement
import androidx.compose.foundation.layout.Column
import androidx.compose.foundation.layout.padding
import androidx.compose.material3.OutlinedButton
import androidx.compose.material3.Text
import androidx.compose.material3.TextButton
import androidx.compose.runtime.Composable
import androidx.compose.runtime.getValue
import androidx.compose.runtime.mutableStateOf
import androidx.compose.runtime.remember
import androidx.compose.runtime.setValue
import androidx.compose.ui.Modifier
import androidx.compose.ui.platform.LocalContext
import androidx.lifecycle.compose.LifecycleStartEffect
import androidx.lifecycle.compose.collectAsStateWithLifecycle
import rdc.saasetablissement.app.domain.modele.CanalNotification
import rdc.saasetablissement.app.ui.LocalConteneur
import rdc.saasetablissement.app.ui.composants.BoutonPrincipal
import rdc.saasetablissement.app.ui.composants.Explication
import rdc.saasetablissement.app.ui.composants.lecture
import rdc.saasetablissement.app.ui.theme.Capsule
import rdc.saasetablissement.app.ui.theme.Espace

/**
 * En tête des notifications, là où la personne voit à quoi sert son accord, jamais au lancement.
 * Rien n'est proposé tant que l'école ne sait pas écrire à un téléphone Android.
 */
@Composable
fun PropositionTelephone() {
    val conteneur = LocalConteneur.current
    var aProposer by remember { mutableStateOf(conteneur.push.disponible && conteneur.autorisation.aProposer) }
    if (!aProposer) return
    val preferences = lecture("telephone") { it.preferencesNotifications() }.etat.valeur
    if (preferences == null || CanalNotification.Telephone !in preferences.enService) return
    EtatTelephone(
        onPlusTard = {
            conteneur.autorisation.remettre()
            aProposer = false
        },
    )
}

/** Ce qui manque à ce téléphone pour prévenir quand l'application est fermée ; rien quand tout est en place. */
@Composable
fun EtatTelephone(onPlusTard: (() -> Unit)? = null) {
    val conteneur = LocalConteneur.current
    val contexte = LocalContext.current
    val autorisation = conteneur.autorisation
    val echec by conteneur.telephone.echec.collectAsStateWithLifecycle()
    var accordee by remember { mutableStateOf(autorisation.accordee) }
    var aDemander by remember { mutableStateOf(autorisation.aDemander) }
    val relire = {
        accordee = autorisation.accordee
        aDemander = autorisation.aDemander
    }
    LifecycleStartEffect(autorisation) {
        relire()
        onStopOrDispose { }
    }
    // L'inscription du téléphone suit au retour de l'écran (MainActivity.onResume).
    val demande = rememberLauncherForActivityResult(ActivityResultContracts.RequestPermission()) {
        autorisation.repondre()
        relire()
    }
    when {
        accordee && echec -> Explication(
            "Ce téléphone n'a pas encore pu être inscrit : il ne reçoit rien pour l'instant. L'application " +
                "réessaie à chaque ouverture.",
            Modifier.padding(horizontal = Espace.l, vertical = Espace.s),
        )
        accordee -> Unit
        aDemander -> Demarche(
            "Ce téléphone peut vous prévenir dès qu'un message de l'école arrive, même application fermée. Il " +
                "n'affiche qu'un titre, comme « Nouveau bulletin » : ni nom, ni note, ni montant.",
        ) {
            BoutonPrincipal("Activer les notifications", { demande.launch(Manifest.permission.POST_NOTIFICATIONS) })
            if (onPlusTard != null) TextButton(onClick = onPlusTard) { Text("Plus tard") }
        }
        else -> Demarche(
            "Ce téléphone n'affiche pas les notifications. Tout reste lisible dans l'application. Pour être " +
                "prévenu, autorisez-les dans les réglages du téléphone.",
        ) {
            OutlinedButton(onClick = { ouvrirReglages(contexte) }, shape = Capsule) { Text("Ouvrir les réglages") }
        }
    }
}

@Composable
private fun Demarche(texte: String, actions: @Composable () -> Unit) = Column(
    Modifier.padding(horizontal = Espace.l, vertical = Espace.s),
    verticalArrangement = Arrangement.spacedBy(Espace.s),
) {
    Explication(texte)
    actions()
}

internal fun ouvrirReglages(contexte: Context) = try {
    contexte.startActivity(
        Intent(Settings.ACTION_APP_NOTIFICATION_SETTINGS).putExtra(Settings.EXTRA_APP_PACKAGE, contexte.packageName),
    )
} catch (_: ActivityNotFoundException) {
    // Certains constructeurs n'ont pas cette page ; la fiche de l'application y mène aussi.
    contexte.startActivity(
        Intent(Settings.ACTION_APPLICATION_DETAILS_SETTINGS, Uri.fromParts("package", contexte.packageName, null)),
    )
}
