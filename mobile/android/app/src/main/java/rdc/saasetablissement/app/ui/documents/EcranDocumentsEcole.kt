package rdc.saasetablissement.app.ui.documents

import androidx.compose.foundation.clickable
import androidx.compose.foundation.horizontalScroll
import androidx.compose.foundation.layout.Arrangement
import androidx.compose.foundation.layout.Column
import androidx.compose.foundation.layout.PaddingValues
import androidx.compose.foundation.layout.Row
import androidx.compose.foundation.layout.fillMaxWidth
import androidx.compose.foundation.layout.heightIn
import androidx.compose.foundation.layout.padding
import androidx.compose.foundation.layout.size
import androidx.compose.foundation.lazy.itemsIndexed
import androidx.compose.foundation.rememberScrollState
import androidx.compose.material3.Icon
import androidx.compose.material3.MaterialTheme
import androidx.compose.material3.Text
import androidx.compose.material3.TextButton
import androidx.compose.runtime.Composable
import androidx.compose.runtime.LaunchedEffect
import androidx.compose.runtime.getValue
import androidx.compose.runtime.mutableStateOf
import androidx.compose.runtime.saveable.rememberSaveable
import androidx.compose.runtime.setValue
import androidx.compose.ui.Alignment
import androidx.compose.ui.Modifier
import androidx.compose.ui.res.painterResource
import androidx.compose.ui.semantics.Role
import androidx.compose.ui.semantics.semantics
import androidx.compose.ui.text.input.ImeAction
import androidx.compose.ui.unit.dp
import androidx.lifecycle.compose.LifecycleStartEffect
import androidx.lifecycle.compose.collectAsStateWithLifecycle
import kotlinx.coroutines.delay
import rdc.saasetablissement.app.R
import rdc.saasetablissement.app.domain.formats.Formats
import rdc.saasetablissement.app.domain.modele.DocumentDepose
import rdc.saasetablissement.app.domain.modele.EntiteDocument
import rdc.saasetablissement.app.domain.modele.EtatAnalyse
import rdc.saasetablissement.app.domain.modele.FiltreDocuments
import rdc.saasetablissement.app.domain.modele.ProfilSession
import rdc.saasetablissement.app.ui.composants.Bandeau
import rdc.saasetablissement.app.ui.composants.BoutonPrincipal
import rdc.saasetablissement.app.ui.composants.Champ
import rdc.saasetablissement.app.ui.composants.EtatVide
import rdc.saasetablissement.app.ui.composants.Explication
import rdc.saasetablissement.app.ui.composants.ListeLecture
import rdc.saasetablissement.app.ui.composants.MenuFiltre
import rdc.saasetablissement.app.ui.composants.Page
import rdc.saasetablissement.app.ui.composants.Pastille
import rdc.saasetablissement.app.ui.composants.RETRAIT_PASTILLE
import rdc.saasetablissement.app.ui.composants.Separateur
import rdc.saasetablissement.app.ui.composants.Statut
import rdc.saasetablissement.app.ui.composants.Ton
import rdc.saasetablissement.app.ui.composants.etablissementOuvert
import rdc.saasetablissement.app.ui.modele
import rdc.saasetablissement.app.ui.navigation.Route
import rdc.saasetablissement.app.ui.navigation.TypeDocument
import rdc.saasetablissement.app.ui.parent.formatFichier
import rdc.saasetablissement.app.ui.theme.Aplat
import rdc.saasetablissement.app.ui.theme.Espace
import rdc.saasetablissement.app.ui.theme.Theme

/** Les documents que le compte peut lire, ou ceux d'un seul élève (UX-DOC-01). En ligne seulement : rien n'en reste ici. */
@Composable
fun EcranDocumentsEcole(profil: ProfilSession, route: Route.DocumentsEcole, onRetour: () -> Unit, ouvrir: (Route) -> Unit) {
    val duneFiche = route.eleveId != null
    val modele = modele("documents") {
        val depart = FiltreDocuments(entite = EntiteDocument.Eleve.takeIf { duneFiche }, sujetId = route.eleveId)
        DocumentsViewModel(it.documents, it.horloge, it.documentsChanges, depart)
    }
    val etat by modele.etat.collectAsStateWithLifecycle()
    LifecycleStartEffect(modele) {
        modele.revenir()
        onStopOrDispose { modele.quitter() }
    }
    var saisie by rememberSaveable { mutableStateOf("") }
    LaunchedEffect(saisie) {
        if (saisie.trim() == etat.filtre.recherche) return@LaunchedEffect
        delay(DELAI_RECHERCHE_MS)
        modele.filtrer(modele.etat.value.filtre.copy(recherche = saisie.trim()))
    }
    val effacer = {
        saisie = ""
        modele.filtrer(etat.filtre.copy(recherche = "", categorie = null, entite = etat.filtre.entite.takeIf { duneFiche }))
    }
    // Sans stockage, le serveur refuserait l'envoi : l'écran le dit, et n'offre pas de bouton pour rien.
    val ferme = etat.reglages?.stockageOuvert == false
    Page(
        titre = "Documents",
        precision = etat.total.takeIf { it > 0 }?.let { Formats.nombre(it.toBigDecimal()) },
        contexte = route.eleve ?: etablissementOuvert(),
        onRetour = onRetour,
        barreBasse = if (profil.depose(EntiteDocument.Eleve.takeIf { duneFiche }) && !ferme) {
            { BoutonPrincipal("Ajouter un document", { ouvrir(Route.AjoutDocument(route.eleveId, route.eleve)) }) }
        } else {
            null
        },
    ) { marges ->
        Column(Modifier.padding(marges)) {
            Champ(
                libelle = if (duneFiche) "Rechercher un document" else "Rechercher un document ou une personne",
                valeur = saisie,
                onChange = { saisie = it },
                action = ImeAction.Search,
                modifier = Modifier.padding(horizontal = Espace.l),
            )
            Filtres(etat, duneFiche, modele::filtrer)
            if (ferme) {
                Bandeau(
                    "Les documents ne peuvent ni s'ouvrir ni s'ajouter : leur stockage n'est pas en service.",
                    Ton.Alerte,
                    Modifier.padding(horizontal = Espace.l, vertical = Espace.xs),
                )
            }
            etat.echec?.let { Bandeau(it.texte, Ton.Alerte, Modifier.padding(horizontal = Espace.l, vertical = Espace.xs)) }
            ListeLecture(
                etat.liste, modele::charger, PaddingValues(),
                estVide = { it.isEmpty() },
                vide = {
                    val filtree = etat.filtre.recherche.isNotEmpty() || etat.filtre.categorie != null ||
                        (etat.filtre.entite != null && !duneFiche)
                    EtatVide(
                        when {
                            filtree -> "Aucun document ne correspond"
                            duneFiche -> "Aucun document dans ce dossier"
                            else -> "Aucun document pour l'instant"
                        },
                        texte = "Vous voyez ici ceux que votre rôle permet de lire.".takeUnless { filtree },
                        icone = R.drawable.ic_document,
                        action = "Tout afficher".takeIf { filtree },
                        onAction = effacer,
                    )
                },
                horsLigne = "Les documents ne sont pas gardés sur ce téléphone. Connectez-vous à Internet pour les lire.",
            ) { documents ->
                itemsIndexed(documents, key = { _, document -> document.id }) { index, document ->
                    if (index > 0) Separateur(RETRAIT_PASTILLE)
                    LigneDocument(
                        document,
                        montrerSujet = !duneFiche,
                        onOuvrir = { ouvrir(Route.Document(TypeDocument.Partage, document.id, document.nom)) }
                            .takeIf { document.telechargeable },
                    )
                }
                if (documents.isNotEmpty() && etat.aUneSuite) {
                    item(key = "suite") {
                        Column(Modifier.padding(Espace.l)) {
                            Explication("${documents.size} documents affichés sur ${Formats.nombre(etat.total.toBigDecimal())}.")
                            TextButton(onClick = modele::chargerLaSuite, enabled = !etat.suiteEnCours) {
                                Text(if (etat.suiteEnCours) "Chargement…" else "Afficher la suite")
                            }
                        }
                    }
                }
            }
        }
    }
}

@Composable
private fun Filtres(etat: EtatDocuments, duneFiche: Boolean, onFiltrer: (FiltreDocuments) -> Unit) = Row(
    Modifier
        .horizontalScroll(rememberScrollState())
        .padding(horizontal = Espace.l),
    horizontalArrangement = Arrangement.spacedBy(Espace.s),
) {
    val filtre = etat.filtre
    MenuFiltre(
        libelle = "Type de document",
        tout = "Tous les types",
        choix = etat.reglages?.run { if (duneFiche) categoriesPour(EntiteDocument.Eleve) else categories }.orEmpty().map { it.code to it.libelle },
        choisi = filtre.categorie,
        onChoisir = { onFiltrer(filtre.copy(categorie = it)) },
    )
    if (!duneFiche) {
        MenuFiltre(
            libelle = "Rattaché à",
            tout = "Tout",
            choix = EntiteDocument.entries.map { it to it.libelle },
            choisi = filtre.entite,
            onChoisir = { onFiltrer(filtre.copy(entite = it)) },
        )
    }
}

/** Un document : de qui il est, son type, sa date, puis ce qui empêche de l'ouvrir. */
@Composable
internal fun LigneDocument(document: DocumentDepose, montrerSujet: Boolean, onOuvrir: (() -> Unit)? = null) = Row(
    Modifier
        .fillMaxWidth()
        .then(if (onOuvrir != null) Modifier.clickable(role = Role.Button, onClick = onOuvrir) else Modifier)
        .heightIn(min = 64.dp)
        .padding(horizontal = Espace.l, vertical = Espace.m)
        .semantics(mergeDescendants = true) {},
    verticalAlignment = Alignment.CenterVertically,
    horizontalArrangement = Arrangement.spacedBy(Espace.m),
) {
    Pastille(if (document.typeMime.orEmpty().startsWith("image/")) R.drawable.ic_image else R.drawable.ic_document, Aplat.Brume)
    Column(Modifier.weight(1f), verticalArrangement = Arrangement.spacedBy(Espace.xs)) {
        Text(document.nom, style = MaterialTheme.typography.bodyLarge)
        if (montrerSujet) Explication(document.rattachement.libelle)
        Explication(
            listOfNotNull(
                document.categorie?.takeIf(String::isNotBlank),
                formatFichier(document.typeMime),
                Formats.lireInstant(document.creeA)?.let { Formats.dateCourte(Formats.aujourdhui(it)) },
                document.etat?.libelle?.takeIf { document.etat == EtatAnalyse.Disponible },
            ).joinToString(" · "),
        )
        if (document.reserve) MentionReserve()
        if (document.etat != EtatAnalyse.Disponible) EtatDuDocument(document)
    }
    if (onOuvrir != null) {
        Icon(
            painterResource(R.drawable.ic_suivant),
            contentDescription = null,
            tint = Theme.palette.texte3,
            modifier = Modifier.size(20.dp),
        )
    }
}

/** Seules les personnes habilitées par l'école lisent ce document (FR-DOC-004). */
@Composable
internal fun MentionReserve() = Row(
    verticalAlignment = Alignment.CenterVertically,
    horizontalArrangement = Arrangement.spacedBy(Espace.xs),
) {
    Icon(
        painterResource(R.drawable.ic_cadenas),
        contentDescription = null,
        tint = Theme.palette.texte2,
        modifier = Modifier.size(16.dp),
    )
    Text("Réservé", style = MaterialTheme.typography.labelLarge, color = Theme.palette.texte2)
}

/** Où en est le contrôle du fichier, et pourquoi il ne s'ouvre pas. */
@Composable
internal fun EtatDuDocument(document: DocumentDepose) {
    val etat = document.etat
    Statut(
        etat?.libelle ?: "État inconnu",
        when (etat) {
            EtatAnalyse.Disponible -> Ton.Succes
            EtatAnalyse.EnCours, null -> Ton.Info
            EtatAnalyse.Infecte, EtatAnalyse.Refuse -> Ton.Danger
            else -> Ton.Alerte
        },
    )
    document.motif?.let { Explication(it) }
}

private const val DELAI_RECHERCHE_MS = 350L
