package rdc.saasetablissement.app.ui.notifications

import androidx.compose.foundation.background
import androidx.compose.foundation.layout.Box
import androidx.compose.foundation.layout.padding
import androidx.compose.foundation.layout.size
import androidx.compose.foundation.lazy.itemsIndexed
import androidx.compose.foundation.shape.CircleShape
import androidx.compose.material3.MaterialTheme
import androidx.compose.material3.Text
import androidx.compose.material3.TextButton
import androidx.compose.runtime.Composable
import androidx.compose.runtime.LaunchedEffect
import androidx.compose.runtime.getValue
import androidx.compose.runtime.mutableStateOf
import androidx.compose.runtime.remember
import androidx.compose.runtime.rememberCoroutineScope
import androidx.compose.runtime.saveable.rememberSaveable
import androidx.compose.runtime.setValue
import androidx.compose.ui.Modifier
import androidx.compose.ui.semantics.contentDescription
import androidx.compose.ui.semantics.semantics
import java.time.Instant
import kotlinx.coroutines.launch
import rdc.saasetablissement.app.R
import rdc.saasetablissement.app.data.reseau.ErreurApi
import rdc.saasetablissement.app.domain.formats.Formats
import rdc.saasetablissement.app.domain.modele.NotificationRecue
import rdc.saasetablissement.app.ui.LocalConteneur
import rdc.saasetablissement.app.ui.composants.EtatVide
import rdc.saasetablissement.app.ui.composants.Explication
import rdc.saasetablissement.app.ui.composants.Filtres
import rdc.saasetablissement.app.ui.composants.Ligne
import rdc.saasetablissement.app.ui.composants.ListeLecture
import rdc.saasetablissement.app.ui.composants.Page
import rdc.saasetablissement.app.ui.composants.RETRAIT_PASTILLE
import rdc.saasetablissement.app.ui.composants.Separateur
import rdc.saasetablissement.app.ui.composants.TitreSection
import rdc.saasetablissement.app.ui.composants.etablissementOuvert
import rdc.saasetablissement.app.ui.composants.lecture
import rdc.saasetablissement.app.ui.navigation.Route
import rdc.saasetablissement.app.ui.navigation.destinationDe
import rdc.saasetablissement.app.ui.navigation.dossierDeSoi
import rdc.saasetablissement.app.ui.theme.Aplat
import rdc.saasetablissement.app.ui.theme.Espace

@Composable
fun EcranNotifications(
    /** L'écran que désigne le lien existe pour ce compte. */
    accessible: (Route) -> Boolean,
    ouvrir: (Route) -> Unit,
    onChange: () -> Unit,
    onRetour: (() -> Unit)? = null,
) {
    val conteneur = LocalConteneur.current
    val portee = rememberCoroutineScope()
    var seulementNonLues by rememberSaveable { mutableStateOf(false) }
    val notifications = lecture("notifications/$seulementNonLues") { it.notifications(seulementNonLues) }
    var luesIci by remember { mutableStateOf(emptySet<String>()) }
    val maintenant = conteneur.horloge.maintenant()
    val soi = conteneur.session.profil?.let(::dossierDeSoi).orEmpty()
    LaunchedEffect(seulementNonLues) { conteneur.notificationsChangees.collect { notifications.actualiser() } }

    fun marquer(ids: List<String>, appel: suspend () -> Unit) {
        portee.launch {
            try {
                appel()
                luesIci = luesIci + ids
                onChange()
            } catch (_: ErreurApi) {
                // La notification reste non lue et pourra être rouverte.
            }
        }
    }

    val nonLues = notifications.etat.valeur?.elements.orEmpty().filter { it.lueA == null && it.id !in luesIci }
    // Dans « Non lues », un message que l'on vient de lire quitte la liste sans attendre le serveur.
    val visibles = if (seulementNonLues) nonLues else notifications.etat.valeur?.elements.orEmpty()
    Page(
        titre = "Notifications",
        contexte = etablissementOuvert(),
        onRetour = onRetour,
        actions = {
            if (nonLues.isNotEmpty()) {
                TextButton(onClick = { marquer(nonLues.map { it.id }) { conteneur.scolarite.marquerToutesLues() } }) {
                    Text("Tout marquer comme lu")
                }
            }
        },
    ) { marges ->
        ListeLecture(
            notifications.etat, notifications.actualiser, marges,
            estVide = { visibles.isEmpty() },
            vide = {
                EtatVide(
                    if (seulementNonLues) "Tout est lu" else "Aucune notification",
                    texte = "Les messages de l'établissement apparaîtront ici.".takeUnless { seulementNonLues },
                    icone = R.drawable.ic_notifications,
                )
            },
            entete = {
                item(key = "filtre") {
                    Filtres(
                        choix = listOf(false to "Toutes", true to "Non lues"),
                        choisi = seulementNonLues,
                        onChoisir = { seulementNonLues = it },
                    )
                }
                // Sous le filtre, toujours là : la proposition, qui arrive après la liste, s'insérerait sinon hors de l'écran.
                item(key = "telephone") { PropositionTelephone() }
            },
        ) { page ->
            visibles.groupBy { jourDe(it, maintenant) }.forEach { (jour, groupe) ->
                item(key = "jour-$jour") { TitreSection(jour) }
                itemsIndexed(groupe, key = { _, notification -> notification.id }) { index, notification ->
                    if (index > 0) Separateur(RETRAIT_PASTILLE)
                    val nonLue = nonLues.any { it.id == notification.id }
                    val destination = destinationDe(notification, soi)?.takeIf { accessible(it.route) }
                    val (icone, aplat) = rubriqueDe(notification.type)
                    Ligne(
                        titre = notification.titre,
                        icone = icone,
                        aplat = aplat,
                        detail = notification.corps,
                        accent = nonLue,
                        fin = if (nonLue) {
                            {
                                Box(
                                    Modifier
                                        .size(Espace.s)
                                        .background(MaterialTheme.colorScheme.primary, CircleShape)
                                        .semantics { contentDescription = "Non lue" },
                                )
                            }
                        } else {
                            null
                        },
                        onClick = if (nonLue || destination != null) {
                            {
                                if (nonLue) {
                                    marquer(listOf(notification.id)) { conteneur.scolarite.marquerLue(notification.id) }
                                }
                                destination?.let {
                                    // L'écran Paiements suit l'enfant choisi : celui de la facture, pas le précédent.
                                    it.eleveId?.let { eleve -> conteneur.enfantChoisi.value = eleve }
                                    ouvrir(it.route)
                                }
                            }
                        } else {
                            null
                        },
                        chevron = destination != null,
                    )
                }
            }
            if (page.total > page.elements.size) {
                item(key = "suite") {
                    Explication(
                        "Les ${page.elements.size} plus récentes sur ${Formats.nombre(page.total.toBigDecimal())}. " +
                            "Les autres se lisent sur le site.",
                        Modifier.padding(Espace.l),
                    )
                }
            }
            if (!conteneur.push.disponible) {
                item(key = "push") {
                    Explication(
                        "Les notifications se consultent ici. Cette version ne les affiche pas encore " +
                            "sur l'écran de verrouillage.",
                        Modifier.padding(Espace.l),
                    )
                }
            }
        }
    }
}

/** Icône et couleur de la rubrique, d'après la famille du type : « reportcard.published ». */
private fun rubriqueDe(type: String): Pair<Int, Aplat> = when (type.substringBefore('.')) {
    "invoice", "payment" -> R.drawable.ic_paiements to Aplat.Beurre
    "attendance" -> R.drawable.ic_presences to Aplat.Menthe
    "timetable" -> R.drawable.ic_calendrier to Aplat.Menthe
    "reportcard" -> R.drawable.ic_bulletin to Aplat.Lilas
    "evaluation", "mark" -> R.drawable.ic_notes to Aplat.Lilas
    "document" -> R.drawable.ic_document to Aplat.Brume
    "payroll" -> R.drawable.ic_document to Aplat.Rose
    else -> R.drawable.ic_notifications to Aplat.Sarcelle
}

private fun jourDe(notification: NotificationRecue, maintenant: Instant): String {
    val jour = Formats.lireInstant(notification.creeA)?.let(Formats::aujourdhui) ?: return "Sans date"
    val aujourdhui = Formats.aujourdhui(maintenant)
    return when (jour) {
        aujourdhui -> "Aujourd'hui"
        aujourdhui.minusDays(1) -> "Hier"
        else -> Formats.dateAvecJour(jour)
    }
}
