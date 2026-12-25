package rdc.saasetablissement.app.ui.synchro

import android.Manifest
import android.content.pm.PackageManager
import android.os.Build
import androidx.activity.compose.rememberLauncherForActivityResult
import androidx.activity.result.contract.ActivityResultContracts
import androidx.compose.foundation.layout.Arrangement
import androidx.compose.foundation.layout.Column
import androidx.compose.foundation.layout.FlowRow
import androidx.compose.foundation.layout.Row
import androidx.compose.foundation.layout.fillMaxSize
import androidx.compose.foundation.layout.fillMaxWidth
import androidx.compose.foundation.layout.padding
import androidx.compose.foundation.lazy.LazyColumn
import androidx.compose.foundation.lazy.items
import androidx.compose.foundation.lazy.itemsIndexed
import androidx.compose.material3.MaterialTheme
import androidx.compose.material3.OutlinedButton
import androidx.compose.material3.Text
import androidx.compose.material3.TextButton
import androidx.compose.runtime.Composable
import androidx.compose.runtime.getValue
import androidx.compose.runtime.mutableStateOf
import androidx.compose.runtime.remember
import androidx.compose.runtime.rememberCoroutineScope
import androidx.compose.runtime.setValue
import androidx.compose.ui.Modifier
import androidx.compose.ui.platform.LocalContext
import androidx.compose.ui.semantics.LiveRegionMode
import androidx.compose.ui.semantics.liveRegion
import androidx.compose.ui.semantics.semantics
import androidx.core.content.ContextCompat
import androidx.lifecycle.compose.collectAsStateWithLifecycle
import java.time.Instant
import java.time.LocalDate
import kotlinx.coroutines.launch
import rdc.saasetablissement.app.R
import rdc.saasetablissement.app.data.reseau.enMessage
import rdc.saasetablissement.app.data.synchro.EtatSynchro
import rdc.saasetablissement.app.domain.formats.Formats
import rdc.saasetablissement.app.domain.modele.ContenuSaisie
import rdc.saasetablissement.app.domain.modele.ProfilSession
import rdc.saasetablissement.app.domain.modele.Saisie
import rdc.saasetablissement.app.domain.modele.StatutSaisie
import rdc.saasetablissement.app.ui.LocalConteneur
import rdc.saasetablissement.app.ui.composants.BoutonPrincipal
import rdc.saasetablissement.app.ui.composants.Definition
import rdc.saasetablissement.app.ui.composants.EtatVide
import rdc.saasetablissement.app.ui.composants.Explication
import rdc.saasetablissement.app.ui.composants.Ligne
import rdc.saasetablissement.app.ui.composants.Page
import rdc.saasetablissement.app.ui.composants.Separateur
import rdc.saasetablissement.app.ui.composants.Statut
import rdc.saasetablissement.app.ui.composants.TitreSection
import rdc.saasetablissement.app.ui.composants.Ton
import rdc.saasetablissement.app.ui.composants.motifRefus
import rdc.saasetablissement.app.ui.composants.titreSaisie
import rdc.saasetablissement.app.ui.theme.Capsule
import rdc.saasetablissement.app.ui.theme.Espace

/** Centre de synchronisation : ce qui attend, ce qui a échoué et les conflits à trancher. */
@Composable
fun EcranSynchronisation(profil: ProfilSession, onRetour: () -> Unit) {
    val conteneur = LocalConteneur.current
    val portee = rememberCoroutineScope()
    val saisies by remember(profil) { conteneur.saisies.observer(profil) }
        .collectAsStateWithLifecycle(emptyList())
    val synchro by conteneur.synchro.etat.collectAsStateWithLifecycle()
    val connecte by conteneur.reseau.connecte.collectAsStateWithLifecycle()

    ContenuSynchronisation(
        saisies = saisies,
        synchro = synchro,
        connecte = connecte,
        maintenant = conteneur.horloge.maintenant(),
        onRetour = onRetour,
        onEnvoyer = { conteneur.demanderSynchro(tout = true) },
        onAbandonner = {
            portee.launch {
                conteneur.saisies.accepterServeur(profil, it)
                conteneur.demanderSynchro(tout = true)
            }
        },
        onRenvoyer = {
            portee.launch {
                conteneur.saisies.renvoyer(profil, it)
                conteneur.demanderSynchro(tout = true)
            }
        },
    )
}

@Composable
private fun ContenuSynchronisation(
    saisies: List<Saisie>,
    synchro: EtatSynchro,
    connecte: Boolean,
    maintenant: Instant,
    onRetour: () -> Unit,
    onEnvoyer: () -> Unit,
    onAbandonner: (Saisie) -> Unit,
    onRenvoyer: (Saisie) -> Unit,
) {
    val conflits = saisies.filter { it.statut == StatutSaisie.Conflit }
    val refusees = saisies.filter { it.statut == StatutSaisie.Refusee }
    val attente = saisies.filter { it.statut == StatutSaisie.EnAttente || it.statut == StatutSaisie.EnCours }
    val derniere = saisies.mapNotNull { it.envoyeeA }.maxOrNull() ?: synchro.derniereReussite

    Page(
        titre = "Synchronisation",
        onRetour = onRetour,
        barreBasse = if (attente.isNotEmpty()) {
            {
                BoutonPrincipal(
                    "Tout synchroniser",
                    onEnvoyer,
                    enCours = synchro.enCours,
                    texteEnCours = "Synchronisation…",
                )
            }
        } else {
            null
        },
    ) { marges ->
        LazyColumn(
            Modifier
                .padding(marges)
                .fillMaxSize(),
        ) {
            item(key = "etat") {
                Definition(
                    libelle = when {
                        !connecte -> "Hors ligne"
                        synchro.enCours -> "Synchronisation en cours"
                        synchro.erreur != null && attente.isNotEmpty() -> "En attente du serveur"
                        attente.isNotEmpty() -> "En ligne, envoi en attente"
                        conflits.isNotEmpty() || refusees.isNotEmpty() -> "Des saisies sont à vérifier"
                        else -> "À jour"
                    },
                    valeur = derniere?.let { "Dernier envoi ${Formats.dateHeureRelative(it, maintenant)}" }
                        ?: "Aucun envoi récent",
                    modifier = Modifier.semantics { liveRegion = LiveRegionMode.Polite },
                )
                synchro.erreur?.takeIf { attente.isNotEmpty() && connecte }?.let {
                    Explication(it.enMessage().texte, Modifier.padding(horizontal = Espace.l))
                }
            }
            if (conflits.isNotEmpty()) {
                item(key = "titre-conflits") { TitreSection("Conflits (${conflits.size})") }
                items(conflits, key = { it.id }) { Conflit(it, onAbandonner, onRenvoyer) }
            }
            if (refusees.isNotEmpty()) {
                item(key = "titre-refus") { TitreSection("Refusées par le serveur (${refusees.size})") }
                items(refusees, key = { it.id }) { Refus(it, onAbandonner, onRenvoyer) }
            }
            if (attente.isNotEmpty()) {
                item(key = "titre-attente") { TitreSection("En attente (${attente.size})") }
                itemsIndexed(regrouper(attente), key = { _, groupe -> groupe.cle }) { index, groupe ->
                    if (index > 0) Separateur()
                    Ligne(
                        titre = groupe.titre,
                        detail = groupe.detail,
                        fin = {
                            if (groupe.enCours) {
                                Statut("Envoi en cours", Ton.Info, icone = R.drawable.ic_synchro)
                            } else {
                                Statut("À envoyer", Ton.Info, icone = R.drawable.ic_nuage_attente)
                            }
                        },
                    )
                }
            }
            item(key = "alertes") { AutorisationAlertes() }
            if (saisies.none { it.statut != StatutSaisie.Envoyee }) {
                item(key = "vide") {
                    EtatVide(
                        "Tout est synchronisé",
                        texte = "Vos appels et vos notes sont enregistrés par l'établissement.",
                        icone = R.drawable.ic_nuage_ok,
                    )
                }
            }
        }
    }
}

/** Propose, là où elle est utile, l'autorisation exigée depuis Android 13. */
@Composable
private fun AutorisationAlertes() {
    if (Build.VERSION.SDK_INT < Build.VERSION_CODES.TIRAMISU) return
    val contexte = LocalContext.current
    var accordee by remember {
        mutableStateOf(
            ContextCompat.checkSelfPermission(contexte, Manifest.permission.POST_NOTIFICATIONS) ==
                PackageManager.PERMISSION_GRANTED,
        )
    }
    val demande = rememberLauncherForActivityResult(ActivityResultContracts.RequestPermission()) { accordee = it }
    if (!accordee) {
        Ligne(
            titre = "Être prévenu d'un refus",
            detail = "Une alerte sans aucun détail s'affiche si une saisie est refusée pendant que " +
                "l'application est fermée.",
            icone = R.drawable.ic_notifications,
            onClick = { demande.launch(Manifest.permission.POST_NOTIFICATIONS) },
        )
    }
}

/** Les deux valeurs sont montrées ; rien n'est tranché sans l'utilisateur. */
@Composable
private fun Conflit(saisie: Saisie, onAbandonner: (Saisie) -> Unit, onRenvoyer: (Saisie) -> Unit) = Column(
    Modifier
        .fillMaxWidth()
        .padding(vertical = Espace.s),
) {
    val serveur = saisie.serveur
    Ligne(titreSaisie(saisie.contenu), detail = origine(saisie.contenu), icone = R.drawable.ic_conflit)
    Column(Modifier.padding(horizontal = Espace.l), verticalArrangement = Arrangement.spacedBy(Espace.s)) {
        Row(horizontalArrangement = Arrangement.spacedBy(Espace.l)) {
            ValeurEnConflit("Votre valeur", valeurLocale(saisie.contenu), Modifier.weight(1f))
            ValeurEnConflit("Serveur", valeurServeur(saisie) ?: "non communiquée", Modifier.weight(1f))
        }
        val auteur = listOfNotNull(serveur?.auteur, serveur?.modifieA?.let(Formats::dateHeure)).joinToString(", ")
        if (auteur.isNotEmpty()) Explication("Valeur du serveur : $auteur")
        FlowRow(horizontalArrangement = Arrangement.spacedBy(Espace.s)) {
            OutlinedButton(onClick = { onAbandonner(saisie) }, shape = Capsule) {
                Text("Garder celle du serveur")
            }
            // Sans version du serveur, un renvoi serait refusé de la même façon.
            if (serveur?.version != null) {
                OutlinedButton(onClick = { onRenvoyer(saisie) }, shape = Capsule) {
                    Text("Envoyer la mienne")
                }
            }
        }
    }
}

@Composable
private fun ValeurEnConflit(libelle: String, valeur: String, modifier: Modifier) =
    Column(modifier.semantics(mergeDescendants = true) {}) {
        Explication(libelle)
        Text(valeur, style = MaterialTheme.typography.titleMedium)
    }

@Composable
private fun Refus(saisie: Saisie, onAbandonner: (Saisie) -> Unit, onRenvoyer: (Saisie) -> Unit) = Column(
    Modifier
        .fillMaxWidth()
        .padding(vertical = Espace.s),
) {
    Ligne(titreSaisie(saisie.contenu), detail = origine(saisie.contenu), icone = R.drawable.ic_erreur)
    Column(Modifier.padding(horizontal = Espace.l)) {
        Text("Votre valeur : ${valeurLocale(saisie.contenu)}", style = MaterialTheme.typography.bodyLarge)
        Explication("Motif : ${motifRefus(saisie)}")
        FlowRow {
            TextButton(onClick = { onRenvoyer(saisie) }) { Text("Réessayer") }
            TextButton(onClick = { onAbandonner(saisie) }) {
                Text("Retirer cette saisie", color = MaterialTheme.colorScheme.error)
            }
        }
    }
}

internal class GroupeSaisies(val cle: String, val titre: String, val detail: String, val enCours: Boolean)

/** Un appel de trente élèves tient sur une ligne, pas sur trente. */
internal fun regrouper(saisies: List<Saisie>): List<GroupeSaisies> = saisies
    .groupBy { it.contenu.groupe }
    .map { (cle, groupe) ->
        val lignes = groupe.filter { it.contenu !is ContenuSaisie.ValidationAppel }
        GroupeSaisies(
            cle = cle,
            titre = when (val contenu = groupe.first().contenu) {
                is ContenuSaisie.Note -> "Notes · ${contenu.evaluation}"
                is ContenuSaisie.Presence -> "Appel · ${contenu.classe}"
                is ContenuSaisie.ValidationAppel -> "Appel · ${contenu.classe}"
            },
            detail = listOfNotNull(
                dateAppel(groupe.first().contenu),
                if (lignes.isEmpty()) "Validation de l'appel" else Formats.compter(lignes.size, "élève"),
            ).joinToString(" · "),
            enCours = groupe.any { it.statut == StatutSaisie.EnCours },
        )
    }

private fun dateAppel(contenu: ContenuSaisie): String? = when (contenu) {
    is ContenuSaisie.Presence -> contenu.appel.date
    is ContenuSaisie.ValidationAppel -> contenu.appel.date
    is ContenuSaisie.Note -> null
}?.let { Formats.lireDate(it) }?.let { date: LocalDate -> Formats.dateCourte(date) }

private fun origine(contenu: ContenuSaisie): String = when (contenu) {
    is ContenuSaisie.Note -> contenu.evaluation
    is ContenuSaisie.Presence -> listOfNotNull(contenu.classe, dateAppel(contenu)).joinToString(" · ")
    is ContenuSaisie.ValidationAppel -> dateAppel(contenu).orEmpty()
}

internal fun valeurLocale(contenu: ContenuSaisie): String = when (contenu) {
    is ContenuSaisie.Note -> when {
        contenu.absent -> "absent"
        contenu.note == null -> "aucune note"
        else -> Formats.nombre(contenu.note)
    }
    is ContenuSaisie.Presence -> contenu.statut.libelle.lowercase()
    is ContenuSaisie.ValidationAppel -> "appel terminé"
}

internal fun valeurServeur(saisie: Saisie): String? {
    val serveur = saisie.serveur ?: return null
    return when (saisie.contenu) {
        is ContenuSaisie.Note -> when {
            serveur.absent -> "absent"
            serveur.note == null -> "aucune note"
            else -> Formats.nombre(serveur.note)
        }
        is ContenuSaisie.Presence -> serveur.statut?.libelle?.lowercase()
        is ContenuSaisie.ValidationAppel -> null
    }
}
