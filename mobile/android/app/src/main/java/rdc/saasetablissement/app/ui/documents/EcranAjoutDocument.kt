package rdc.saasetablissement.app.ui.documents

import android.Manifest
import android.content.ActivityNotFoundException
import android.content.Context
import android.content.Intent
import android.content.pm.PackageManager
import android.net.Uri
import android.provider.Settings
import androidx.activity.compose.BackHandler
import androidx.activity.compose.ManagedActivityResultLauncher
import androidx.activity.compose.rememberLauncherForActivityResult
import androidx.activity.result.PickVisualMediaRequest
import androidx.activity.result.contract.ActivityResultContracts
import androidx.compose.foundation.Image
import androidx.compose.foundation.layout.Arrangement
import androidx.compose.foundation.layout.Column
import androidx.compose.foundation.layout.ColumnScope
import androidx.compose.foundation.layout.fillMaxSize
import androidx.compose.foundation.layout.fillMaxWidth
import androidx.compose.foundation.layout.heightIn
import androidx.compose.foundation.layout.padding
import androidx.compose.foundation.rememberScrollState
import androidx.compose.foundation.selection.selectableGroup
import androidx.compose.foundation.verticalScroll
import androidx.compose.material3.MaterialTheme
import androidx.compose.material3.Text
import androidx.compose.material3.TextButton
import androidx.compose.runtime.Composable
import androidx.compose.runtime.DisposableEffect
import androidx.compose.runtime.getValue
import androidx.compose.runtime.mutableStateOf
import androidx.compose.runtime.remember
import androidx.compose.runtime.rememberCoroutineScope
import androidx.compose.runtime.saveable.rememberSaveable
import androidx.compose.runtime.setValue
import androidx.compose.ui.Modifier
import androidx.compose.ui.draw.clip
import androidx.compose.ui.layout.ContentScale
import androidx.compose.ui.platform.LocalContext
import androidx.compose.ui.platform.LocalView
import androidx.compose.ui.semantics.LiveRegionMode
import androidx.compose.ui.semantics.liveRegion
import androidx.compose.ui.semantics.semantics
import androidx.compose.ui.text.input.ImeAction
import androidx.compose.ui.unit.dp
import androidx.core.content.ContextCompat
import androidx.lifecycle.compose.collectAsStateWithLifecycle
import androidx.lifecycle.createSavedStateHandle
import java.io.IOException
import kotlin.math.roundToInt
import kotlinx.coroutines.launch
import rdc.saasetablissement.app.R
import rdc.saasetablissement.app.data.appareil.FichierADeposer
import rdc.saasetablissement.app.data.appareil.GenreFichier
import rdc.saasetablissement.app.domain.formats.Formats
import rdc.saasetablissement.app.domain.modele.AccesDocument
import rdc.saasetablissement.app.domain.modele.DocumentDepose
import rdc.saasetablissement.app.domain.modele.EntiteDocument
import rdc.saasetablissement.app.domain.modele.EtatAnalyse
import rdc.saasetablissement.app.domain.modele.ProfilSession
import rdc.saasetablissement.app.domain.modele.ReglagesDocuments
import rdc.saasetablissement.app.domain.modele.SujetDocument
import rdc.saasetablissement.app.ui.LocalConteneur
import rdc.saasetablissement.app.ui.composants.Avancement
import rdc.saasetablissement.app.ui.composants.Bandeau
import rdc.saasetablissement.app.ui.composants.BoutonPrincipal
import rdc.saasetablissement.app.ui.composants.Champ
import rdc.saasetablissement.app.ui.composants.Confirmation
import rdc.saasetablissement.app.ui.composants.Definition
import rdc.saasetablissement.app.ui.composants.EtatErreur
import rdc.saasetablissement.app.ui.composants.EtatVide
import rdc.saasetablissement.app.ui.composants.Explication
import rdc.saasetablissement.app.ui.composants.Filtres
import rdc.saasetablissement.app.ui.composants.Ligne
import rdc.saasetablissement.app.ui.composants.LigneChoix
import rdc.saasetablissement.app.ui.composants.MessageFormulaire
import rdc.saasetablissement.app.ui.composants.Page
import rdc.saasetablissement.app.ui.composants.RETRAIT_PASTILLE
import rdc.saasetablissement.app.ui.composants.Separateur
import rdc.saasetablissement.app.ui.composants.Squelette
import rdc.saasetablissement.app.ui.composants.TitreSection
import rdc.saasetablissement.app.ui.composants.Ton
import rdc.saasetablissement.app.ui.modele
import rdc.saasetablissement.app.ui.navigation.Route
import rdc.saasetablissement.app.ui.theme.Aplat
import rdc.saasetablissement.app.ui.theme.Espace
import rdc.saasetablissement.app.ui.theme.Theme

/** Photographier un papier, ou choisir un fichier, et le mettre dans un dossier (UX-DOC-02). */
@Composable
fun EcranAjoutDocument(profil: ProfilSession, route: Route.AjoutDocument, onRetour: () -> Unit) {
    val contexte = LocalContext.current.applicationContext
    val impose = route.eleveId?.let { SujetDocument(EntiteDocument.Eleve, it, route.eleve.orEmpty()) }
    val modele = modele("ajout-document") { conteneur ->
        AjoutDocumentViewModel(
            conteneur.documents, profil, impose, createSavedStateHandle(),
            lire = { adresse, maximum -> FichierADeposer.lire(contexte, adresse, maximum) },
            portee = conteneur.portee,
            connecte = conteneur.reseau.connecte,
            annoncer = { conteneur.documentsChanges.tryEmit(Unit) },
        )
    }
    val etat by modele.etat.collectAsStateWithLifecycle()
    var priseDeVue by rememberSaveable { mutableStateOf(false) }
    var choixSujet by rememberSaveable { mutableStateOf(false) }
    var quitter by remember { mutableStateOf(false) }
    val enJeu = etat.envoiEnJeu || etat.fichier != null
    val retour = { if (enJeu) quitter = true else onRetour() }
    BackHandler(enabled = enJeu) { quitter = true }

    // Arrivé pendant que la question était posée : il n'y a plus rien à perdre.
    if (quitter && enJeu) {
        Confirmation(
            titre = if (etat.envoiEnJeu) "L'envoi n'est pas terminé" else "Quitter sans envoyer ?",
            texte = "Le document ne sera pas ajouté. Ce téléphone n'en garde pas de copie.",
            action = if (etat.envoiEnJeu) "Abandonner l'envoi" else "Quitter sans envoyer",
            annuler = "Rester ici",
            onConfirmer = onRetour,
            onAnnuler = { quitter = false },
        )
    }
    when {
        priseDeVue -> PagePriseDeVue(
            onPhoto = {
                priseDeVue = false
                modele.recevoirPhoto(it)
            },
            onPanne = {
                priseDeVue = false
                modele.signaler("L'appareil photo ne répond pas. Réessayez, ou choisissez une image.")
            },
            onRetour = { priseDeVue = false },
        )
        choixSujet -> PageChoixSujet(
            etat.brouillon.entite,
            onChoisir = {
                choixSujet = false
                modele.choisirSujet(it)
            },
            onRetour = { choixSujet = false },
        )
        else -> PageAjout(
            etat, modele, profil, impose,
            onPhotographier = { priseDeVue = true },
            onChoisirSujet = { choixSujet = true },
            onRetour = retour,
            onTerminer = onRetour,
        )
    }
}

@Composable
private fun PageAjout(
    etat: EtatAjout,
    modele: AjoutDocumentViewModel,
    profil: ProfilSession,
    impose: SujetDocument?,
    onPhotographier: () -> Unit,
    onChoisirSujet: () -> Unit,
    onRetour: () -> Unit,
    onTerminer: () -> Unit,
) {
    val reglages = etat.reglages
    val pret = reglages?.stockageOuvert == true
    val barre: (@Composable ColumnScope.() -> Unit)? = when (val etape = etat.etape) {
        EtapeAjout.Saisie -> if (pret) {
            {
                etat.erreur?.let { MessageFormulaire(it, Modifier.padding(bottom = Espace.s)) }
                BoutonPrincipal("Envoyer le document", modele::envoyer, actif = !etat.preparation)
            }
        } else {
            null
        }
        is EtapeAjout.Envoi -> null
        is EtapeAjout.Interrompu -> {
            { BoutonPrincipal("Reprendre l'envoi", modele::reprendre) }
        }
        is EtapeAjout.Recu -> {
            {
                if (etape.document.etat == EtatAnalyse.Refuse || etape.document.etat == EtatAnalyse.Infecte) {
                    BoutonPrincipal("Choisir un autre fichier", modele::changerDeFichier)
                } else {
                    BoutonPrincipal("Terminer", onTerminer)
                    TextButton(onClick = modele::recommencer) { Text("Ajouter un autre document") }
                }
            }
        }
    }
    Page(titre = "Ajouter un document", contexte = impose?.nom, onRetour = onRetour, barreBasse = barre) { marges ->
        Column(
            Modifier
                .padding(marges)
                .fillMaxSize()
                .verticalScroll(rememberScrollState())
                .padding(bottom = Espace.xl),
        ) {
            when (val etape = etat.etape) {
                EtapeAjout.Saisie -> when {
                    reglages == null -> etat.erreurReglages?.let { EtatErreur(it, modele::chargerReglages) } ?: Squelette()
                    !pret -> EtatVide(
                        "L'ajout n'est pas en service",
                        texte = "Votre école n'a pas encore d'espace pour ses documents. Prévenez la personne qui gère l'application.",
                        icone = R.drawable.ic_document,
                    )
                    else -> Formulaire(etat, reglages, modele, profil, impose, onPhotographier, onChoisirSujet)
                }
                is EtapeAjout.Envoi -> EnvoiEnCours(etape.part)
                is EtapeAjout.Interrompu -> {
                    Bandeau(
                        "L'envoi s'est arrêté. ${etape.raison}",
                        Ton.Danger,
                        Modifier.padding(horizontal = Espace.l, vertical = Espace.s),
                    )
                    Explication("La reprise ne crée pas de second document.", Modifier.padding(horizontal = Espace.l))
                }
                is EtapeAjout.Recu -> DocumentRecu(etape.document, etat.erreur, modele::relancerAnalyse)
            }
        }
    }
}

// --- Ce que l'on envoie ---

@Composable
private fun Formulaire(
    etat: EtatAjout,
    reglages: ReglagesDocuments,
    modele: AjoutDocumentViewModel,
    profil: ProfilSession,
    impose: SujetDocument?,
    onPhotographier: () -> Unit,
    onChoisirSujet: () -> Unit,
) {
    val brouillon = etat.brouillon
    if (!reglages.analyseOuverte) {
        Bandeau(
            "L'analyse des documents n'est pas en service : celui-ci sera gardé, mais personne ne pourra l'ouvrir avant elle.",
            Ton.Alerte,
            Modifier.padding(horizontal = Espace.l, vertical = Espace.xs),
        )
    }
    TitreSection("Fichier")
    when {
        etat.preparation -> Explication("Préparation du fichier…", Modifier.padding(Espace.l).semantics { liveRegion = LiveRegionMode.Polite })
        etat.fichier != null -> FichierChoisi(etat, etat.fichier, modele::retirerFichier)
        else -> SourcesDeFichier(reglages, modele, onPhotographier)
    }

    TitreSection("Dossier")
    if (impose != null) {
        Definition(impose.entite.libelle, impose.nom)
    } else {
        if (modele.entites.size > 1) {
            Filtres(modele.entites.map { it to it.libelle }, brouillon.entite, modele::choisirEntite)
        }
        if (brouillon.entite == EntiteDocument.Etablissement) {
            Explication("Le document concerne toute l'école.", Modifier.padding(horizontal = Espace.l, vertical = Espace.s))
        } else {
            Ligne(
                brouillon.sujet?.nom ?: when (brouillon.entite) {
                    EntiteDocument.Classe -> "Choisir la classe"
                    EntiteDocument.Employe -> "Choisir la personne"
                    else -> "Choisir l'élève"
                },
                icone = if (brouillon.entite == EntiteDocument.Classe) R.drawable.ic_classes else R.drawable.ic_eleve,
                aplat = Aplat.Ciel,
                onClick = onChoisirSujet,
            )
        }
    }

    TitreSection("Type de document")
    Column(Modifier.selectableGroup()) {
        etat.categories.forEachIndexed { index, type ->
            if (index > 0) Separateur()
            LigneChoix(type.libelle, type.code == brouillon.categorie) { modele.choisirCategorie(type.code) }
        }
    }

    TitreSection("Nom et accès")
    Champ(
        libelle = "Nom du document",
        valeur = etat.nom,
        onChange = modele::nommer,
        action = ImeAction.Done,
        modifier = Modifier.padding(horizontal = Espace.l),
    )
    if (etat.categorie?.sensible == true) {
        Column(Modifier.padding(horizontal = Espace.l), verticalArrangement = Arrangement.spacedBy(Espace.xs)) {
            MentionReserve()
            Explication("Seules les personnes habilitées par l'école pourront le lire.")
        }
    } else {
        val acces = profil.accesPossibles(brouillon.entite)
        if (acces.size > 1) {
            Explication("Qui peut le lire", Modifier.padding(horizontal = Espace.l))
            Filtres(acces.map { it to it.libelle(brouillon.entite) }, brouillon.acces, modele::choisirAcces)
        }
    }
}

private fun AccesDocument.libelle(entite: EntiteDocument): String = when (this) {
    AccesDocument.Equipe -> "L'équipe"
    AccesDocument.Famille -> if (entite == EntiteDocument.Classe) "L'équipe et les familles de la classe" else "L'équipe et la famille"
    AccesDocument.Reserve -> "Réservé"
}

/** L'accord pour l'appareil photo se demande au moment du geste ; refusé, il reste l'image et le PDF. */
@Composable
private fun SourcesDeFichier(reglages: ReglagesDocuments, modele: AjoutDocumentViewModel, onPhotographier: () -> Unit) {
    val contexte = LocalContext.current
    var refuse by rememberSaveable { mutableStateOf(false) }
    val accord = rememberLauncherForActivityResult(ActivityResultContracts.RequestPermission()) { donne ->
        refuse = !donne
        if (donne) onPhotographier()
    }
    val images = rememberLauncherForActivityResult(ActivityResultContracts.PickVisualMedia()) { it?.let(modele::recevoirImage) }
    val pdf = rememberLauncherForActivityResult(ActivityResultContracts.OpenDocument()) { it?.let(modele::recevoirPdf) }
    if (LocalConteneur.current.appareilPhoto.existe) {
        Ligne(
            "Prendre une photo",
            icone = R.drawable.ic_appareil_photo,
            aplat = Aplat.Brume,
            onClick = {
                if (ContextCompat.checkSelfPermission(contexte, Manifest.permission.CAMERA) == PackageManager.PERMISSION_GRANTED) {
                    onPhotographier()
                } else {
                    accord.launch(Manifest.permission.CAMERA)
                }
            },
        )
        Separateur(RETRAIT_PASTILLE)
    }
    if (refuse) {
        Bandeau(
            "Sans votre accord, l'application n'utilise pas l'appareil photo. Choisissez une image ou un PDF.",
            Ton.Info,
            Modifier.padding(horizontal = Espace.l, vertical = Espace.xs),
            action = "Réglages",
            onAction = { ouvrirLesReglages(contexte) },
        )
    }
    Ligne(
        "Choisir une image",
        icone = R.drawable.ic_image,
        aplat = Aplat.Brume,
        onClick = { images.ouvrir(PickVisualMediaRequest(ActivityResultContracts.PickVisualMedia.ImageOnly), modele) },
    )
    Separateur(RETRAIT_PASTILLE)
    Ligne(
        "Choisir un PDF",
        icone = R.drawable.ic_document,
        aplat = Aplat.Brume,
        onClick = { pdf.ouvrir(arrayOf(GenreFichier.Pdf.mime), modele) },
    )
    Explication(
        "${Formats.taille(reglages.tailleMaximale)} au plus. Le lieu de la prise de vue n'est jamais envoyé.",
        Modifier.padding(horizontal = Espace.l, vertical = Espace.s),
    )
}

private fun <T> ManagedActivityResultLauncher<T, Uri?>.ouvrir(demande: T, modele: AjoutDocumentViewModel) = try {
    launch(demande)
} catch (_: ActivityNotFoundException) {
    modele.signaler("Aucune application de ce téléphone ne permet de choisir un fichier.")
}

private fun ouvrirLesReglages(contexte: Context) = contexte.startActivity(
    Intent(Settings.ACTION_APPLICATION_DETAILS_SETTINGS, Uri.fromParts("package", contexte.packageName, null)),
)

/** Ce qui va partir : la personne vérifie d'un coup d'œil que son papier se lit. */
@Composable
private fun FichierChoisi(etat: EtatAjout, fichier: FichierADeposer, onRetirer: () -> Unit) = Column(
    Modifier.padding(horizontal = Espace.l),
    verticalArrangement = Arrangement.spacedBy(Espace.xs),
) {
    etat.apercu?.let {
        Image(
            it,
            contentDescription = "Image choisie",
            contentScale = ContentScale.Fit,
            modifier = Modifier
                .heightIn(max = 320.dp)
                .clip(MaterialTheme.shapes.small),
        )
    }
    Text(
        listOf(
            fichier.nom ?: if (fichier.genre == GenreFichier.Pdf) "PDF" else "Image",
            Formats.taille(fichier.octets.size.toLong()),
        ).joinToString(" · "),
        style = MaterialTheme.typography.bodyLarge,
    )
    TextButton(onClick = onRetirer) { Text("Changer de fichier") }
}

@Composable
private fun PagePriseDeVue(onPhoto: (ByteArray) -> Unit, onPanne: () -> Unit, onRetour: () -> Unit) {
    val appareil = LocalConteneur.current.appareilPhoto
    val portee = rememberCoroutineScope()
    var prise by remember { mutableStateOf<PriseDeVue?>(null) }
    var enCours by remember { mutableStateOf(false) }
    BackHandler(onBack = onRetour)
    Page(
        titre = "Photographier",
        onRetour = onRetour,
        barreBasse = {
            BoutonPrincipal(
                "Prendre la photo",
                {
                    prise?.let {
                        enCours = true
                        portee.launch {
                            try {
                                onPhoto(it.photographier())
                            } catch (_: IOException) {
                                onPanne()
                            }
                        }
                    }
                },
                enCours = enCours,
                texteEnCours = "Ne bougez plus…",
                actif = prise != null,
            )
        },
    ) { marges ->
        Column(Modifier.padding(marges).fillMaxSize()) {
            Explication(
                "Posez le papier à plat, bien éclairé, et cadrez-le en entier.",
                Modifier.padding(horizontal = Espace.l, vertical = Espace.s),
            )
            appareil.Apercu(
                onPret = { prise = it },
                onPanne = onPanne,
                modifier = Modifier
                    .fillMaxWidth()
                    .weight(1f)
                    .padding(Espace.l),
            )
        }
    }
}

// --- Où en est l'envoi ---

@Composable
private fun EnvoiEnCours(part: Float) {
    // L'écran éteint, Android peut couper l'envoi.
    val vue = LocalView.current
    DisposableEffect(vue) {
        vue.keepScreenOn = true
        onDispose { vue.keepScreenOn = false }
    }
    Column(
        Modifier.padding(horizontal = Espace.l, vertical = Espace.xl),
        verticalArrangement = Arrangement.spacedBy(Espace.m),
    ) {
        Text(
            if (part < 1f) "Envoi… ${(part * 100).roundToInt()} %" else "Vérification…",
            style = MaterialTheme.typography.titleLarge,
        )
        Avancement(part, couleur = Theme.palette.action)
        Explication("Gardez cet écran ouvert jusqu'à la fin de l'envoi.")
    }
}

@Composable
private fun DocumentRecu(document: DocumentDepose, erreur: String?, onRelancer: () -> Unit) {
    Column(Modifier.semantics { liveRegion = LiveRegionMode.Polite }) {
        LigneDocument(document, montrerSujet = true)
        val suite = when (document.etat) {
            EtatAnalyse.EnCours ->
                "L'école a reçu le document et vérifie qu'il est sans danger. Vous pouvez quitter cet écran : l'analyse continue."
            EtatAnalyse.Disponible -> "Le document est dans le dossier. Ce téléphone n'en garde pas de copie."
            else -> null
        }
        suite?.let { Explication(it, Modifier.padding(horizontal = Espace.l, vertical = Espace.s)) }
    }
    erreur?.let { MessageFormulaire(it, Modifier.padding(horizontal = Espace.l, vertical = Espace.s)) }
    if (document.relancable) {
        TextButton(onClick = onRelancer, modifier = Modifier.padding(horizontal = Espace.s)) { Text("Relancer l'analyse") }
    }
}
