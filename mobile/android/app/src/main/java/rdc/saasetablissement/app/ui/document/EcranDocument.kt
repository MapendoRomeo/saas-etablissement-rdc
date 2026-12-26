package rdc.saasetablissement.app.ui.document

import android.content.ActivityNotFoundException
import android.content.Context
import android.content.Intent
import android.graphics.BitmapFactory
import android.graphics.pdf.PdfRenderer
import android.net.Uri
import android.os.ParcelFileDescriptor
import androidx.compose.foundation.Image
import androidx.compose.foundation.gestures.rememberTransformableState
import androidx.compose.foundation.gestures.transformable
import androidx.compose.foundation.background
import androidx.compose.foundation.horizontalScroll
import androidx.compose.foundation.layout.Arrangement
import androidx.compose.foundation.layout.Box
import androidx.compose.foundation.layout.BoxWithConstraints
import androidx.compose.foundation.layout.Column
import androidx.compose.foundation.layout.aspectRatio
import androidx.compose.foundation.layout.fillMaxSize
import androidx.compose.foundation.layout.fillMaxWidth
import androidx.compose.foundation.layout.padding
import androidx.compose.foundation.layout.width
import androidx.compose.foundation.lazy.LazyColumn
import androidx.compose.foundation.lazy.items
import androidx.compose.foundation.rememberScrollState
import androidx.compose.foundation.verticalScroll
import androidx.compose.material3.Icon
import androidx.compose.material3.IconButton
import androidx.compose.runtime.Composable
import androidx.compose.runtime.getValue
import androidx.compose.runtime.mutableFloatStateOf
import androidx.compose.runtime.mutableStateOf
import androidx.compose.runtime.produceState
import androidx.compose.runtime.remember
import androidx.compose.runtime.setValue
import androidx.compose.ui.Modifier
import androidx.compose.ui.graphics.Color
import androidx.compose.ui.graphics.ImageBitmap
import androidx.compose.ui.graphics.asImageBitmap
import androidx.compose.ui.platform.LocalContext
import androidx.compose.ui.layout.ContentScale
import androidx.compose.ui.platform.LocalWindowInfo
import androidx.compose.ui.res.painterResource
import androidx.compose.ui.unit.Dp
import androidx.core.content.FileProvider
import androidx.core.graphics.createBitmap
import androidx.lifecycle.ViewModel
import androidx.lifecycle.compose.collectAsStateWithLifecycle
import androidx.lifecycle.viewModelScope
import java.io.File
import java.io.IOException
import java.util.UUID
import kotlinx.coroutines.Dispatchers
import kotlinx.coroutines.flow.MutableStateFlow
import kotlinx.coroutines.flow.StateFlow
import kotlinx.coroutines.flow.asStateFlow
import kotlinx.coroutines.isActive
import kotlinx.coroutines.launch
import kotlinx.coroutines.sync.Mutex
import kotlinx.coroutines.sync.withLock
import kotlinx.coroutines.withContext
import rdc.saasetablissement.app.R
import rdc.saasetablissement.app.data.depots.DepotScolarite
import rdc.saasetablissement.app.data.depots.DocumentPdf
import rdc.saasetablissement.app.data.reseau.ErreurApi
import rdc.saasetablissement.app.data.reseau.MessageErreur
import rdc.saasetablissement.app.data.reseau.enMessage
import rdc.saasetablissement.app.ui.composants.Bandeau
import rdc.saasetablissement.app.ui.composants.BoutonPrincipal
import rdc.saasetablissement.app.ui.composants.EtatErreur
import rdc.saasetablissement.app.ui.composants.EtatVide
import rdc.saasetablissement.app.ui.composants.Page
import rdc.saasetablissement.app.ui.composants.Squelette
import rdc.saasetablissement.app.ui.composants.Ton
import rdc.saasetablissement.app.ui.modele
import rdc.saasetablissement.app.ui.navigation.TypeDocument
import rdc.saasetablissement.app.ui.theme.Espace
import rdc.saasetablissement.app.ui.theme.Theme

sealed interface EtatDocument {
    data object Chargement : EtatDocument
    data class Pret(val fichier: FichierLocal, val contenu: ContenuDocument) : EtatDocument
    data class Echec(val erreur: MessageErreur) : EtatDocument
}

/** Copie de travail d'un document, supprimée avec son écran. */
data class FichierLocal(val fichier: File, val typeMime: String)

sealed interface ContenuDocument {
    data class Pdf(val pages: PagesPdf) : ContenuDocument
    data class Photo(val image: ImageBitmap) : ContenuDocument

    /** Type que l'application n'affiche pas : une autre peut l'ouvrir. */
    data object Autre : ContenuDocument
}

/** Document à ouvrir : un PDF rendu par le serveur, ou un fichier déposé par l'école. */
sealed interface SourceDocument {
    data class Officiel(val document: DocumentPdf) : SourceDocument
    data class Partage(val id: String, val titre: String) : SourceDocument
}

/** Rendu des pages à la demande ; `PdfRenderer` n'accepte qu'une page ouverte à la fois. */
class PagesPdf(val fichier: File) : AutoCloseable {
    private val moteur = PdfRenderer(ParcelFileDescriptor.open(fichier, ParcelFileDescriptor.MODE_READ_ONLY))
    private val verrou = Mutex()

    val nombre: Int = moteur.pageCount

    suspend fun rendre(index: Int, largeur: Int): ImageBitmap = withContext(Dispatchers.IO) {
        verrou.withLock {
            moteur.openPage(index).use { page ->
                val image = createBitmap(largeur, (largeur.toLong() * page.height / page.width).toInt())
                // Un document imprimé reste blanc, y compris en mode sombre.
                image.eraseColor(android.graphics.Color.WHITE)
                page.render(image, null, null, PdfRenderer.Page.RENDER_MODE_FOR_DISPLAY)
                image.asImageBitmap()
            }
        }
    }

    override fun close() = moteur.close()
}

class DocumentViewModel(
    private val source: SourceDocument,
    private val scolarite: DepotScolarite,
    private val dossier: File,
) : ViewModel() {
    private val _etat = MutableStateFlow<EtatDocument>(EtatDocument.Chargement)
    val etat: StateFlow<EtatDocument> = _etat.asStateFlow()

    /** Dossier propre à cet écran : le supprimer n'atteint aucun autre document ouvert. */
    private val copie = File(dossier, UUID.randomUUID().toString())

    init {
        charger()
    }

    fun charger() {
        _etat.value = EtatDocument.Chargement
        viewModelScope.launch {
            _etat.value = try {
                ouvrir()
            } catch (erreur: ErreurApi) {
                EtatDocument.Echec(erreur.enMessage())
            } catch (_: IOException) {
                effacer()
                EtatDocument.Echec(
                    MessageErreur("Document illisible", "Le fichier reçu n'a pas pu être ouvert. Réessayez."),
                )
            }
        }
    }

    private suspend fun ouvrir(): EtatDocument = when (source) {
        is SourceDocument.Officiel -> {
            val octets = scolarite.pdf(source.document)
            preparer(octets, nomDeFichier(source.document.chemin, PDF), PDF)
        }
        is SourceDocument.Partage -> {
            val (lien, recu) = scolarite.documentPartage(source.id)
            val type = typeDe(recu.octets, lien.typeMime ?: recu.type)
            preparer(recu.octets, nomDeFichier(lien.nomFichier ?: source.titre, type), type)
        }
    }

    private suspend fun preparer(octets: ByteArray, nom: String, type: String): EtatDocument =
        withContext(Dispatchers.IO) {
            if (octets.isEmpty()) throw IOException("Fichier vide")
            try {
                copie.mkdirs()
                val fichier = File(copie, nom)
                fichier.writeBytes(octets)
                val contenu = when {
                    type == PDF -> lirePdf(fichier)
                    type.startsWith("image/") -> ContenuDocument.Photo(lireImage(fichier))
                    else -> ContenuDocument.Autre
                }
                EtatDocument.Pret(FichierLocal(fichier, type), contenu)
            } finally {
                // Écran fermé pendant l'écriture : `onCleared` est passé avant que le fichier n'existe.
                if (!isActive) effacer()
            }
        }

    /** Un PDF protégé par un mot de passe s'ouvre ailleurs : cette visionneuse ne sait pas le demander. */
    private fun lirePdf(fichier: File): ContenuDocument = try {
        ContenuDocument.Pdf(PagesPdf(fichier))
    } catch (_: SecurityException) {
        ContenuDocument.Autre
    }

    private fun effacer() {
        copie.deleteRecursively()
    }

    /** Le fichier ne survit pas à l'écran : rien ne reste sur l'appareil. */
    override fun onCleared() {
        val contenu = (_etat.value as? EtatDocument.Pret)?.contenu
        if (contenu is ContenuDocument.Pdf) contenu.pages.close()
        effacer()
    }
}

/** Le contenu prime sur le type annoncé, que le stockage peut ne pas connaître. */
internal fun typeDe(octets: ByteArray, annonce: String?): String {
    fun commencePar(vararg signature: Int) =
        octets.size >= signature.size && signature.indices.all { octets[it] == signature[it].toByte() }
    return when {
        commencePar(0x25, 0x50, 0x44, 0x46) -> PDF
        commencePar(0xFF, 0xD8, 0xFF) -> "image/jpeg"
        commencePar(0x89, 0x50, 0x4E, 0x47) -> "image/png"
        else -> annonce?.substringBefore(';')?.trim()?.lowercase()
            // Annoncé comme affichable alors que son contenu dit le contraire : laissé à une autre application.
            ?.takeUnless { it == PDF || it.startsWith("image/") || '/' !in it }
            ?: "application/octet-stream"
    }
}

/** Nom sans chemin ni caractère piégé, quel que soit celui reçu : une autre application le verra. */
internal fun nomDeFichier(recu: String, type: String): String {
    val propre = recu.map { if (it.isLetterOrDigit() || it in " -_.") it else '-' }
        .joinToString("")
        .trim(' ', '.', '-', '_')
        .takeLast(LONGUEUR_NOM)
        .ifEmpty { "document" }
    val extension = when (type) {
        PDF -> ".pdf"
        "image/jpeg" -> ".jpg"
        "image/png" -> ".png"
        else -> return propre
    }
    val dejaBonne = propre.endsWith(extension, ignoreCase = true) ||
        (extension == ".jpg" && propre.endsWith(".jpeg", ignoreCase = true))
    return if (dejaBonne) propre else propre + extension
}

/** Image réduite à [COTE_MAX_PX] : une photo de téléphone dépasse la mémoire des petits appareils. */
private fun lireImage(fichier: File): ImageBitmap {
    val mesure = BitmapFactory.Options().apply { inJustDecodeBounds = true }
    BitmapFactory.decodeFile(fichier.path, mesure)
    val cote = maxOf(mesure.outWidth, mesure.outHeight)
    if (cote <= 0) throw IOException("Image illisible")
    var reduction = 1
    while (cote / reduction > COTE_MAX_PX) reduction *= 2
    val image = BitmapFactory.decodeFile(fichier.path, BitmapFactory.Options().apply { inSampleSize = reduction })
        ?: throw IOException("Image illisible")
    return image.asImageBitmap()
}

@Composable
fun EcranDocument(type: TypeDocument, id: String, titre: String, onRetour: () -> Unit) {
    val contexte = LocalContext.current
    val modele = modele("document") { conteneur ->
        DocumentViewModel(
            source = when (type) {
                TypeDocument.Bulletin -> SourceDocument.Officiel(DocumentPdf.Bulletin(id))
                TypeDocument.Recu -> SourceDocument.Officiel(DocumentPdf.Recu(id))
                TypeDocument.Facture -> SourceDocument.Officiel(DocumentPdf.Facture(id))
                TypeDocument.FichePaie -> SourceDocument.Officiel(DocumentPdf.FichePaie(id))
                TypeDocument.Partage -> SourceDocument.Partage(id, titre)
            },
            scolarite = conteneur.scolarite,
            dossier = conteneur.dossierDocuments,
        )
    }
    val etat by modele.etat.collectAsStateWithLifecycle()
    var sansApplication by remember { mutableStateOf(false) }
    Page(
        titre = titre,
        onRetour = onRetour,
        actions = {
            val pret = etat as? EtatDocument.Pret
            val pdf = pret?.contenu as? ContenuDocument.Pdf
            val imprimante = remember(contexte) { imprimante(contexte) }
            if (pdf != null && imprimante != null) {
                IconButton(
                    onClick = {
                        imprimante.print(titre, ImpressionPdf(pdf.pages.fichier, pdf.pages.nombre), null)
                    },
                ) {
                    Icon(painterResource(R.drawable.ic_imprimer), contentDescription = "Imprimer")
                }
            }
            if (pret != null) {
                IconButton(onClick = { sansApplication = !partager(contexte, pret.fichier) }) {
                    Icon(painterResource(R.drawable.ic_partager), contentDescription = "Partager ou enregistrer")
                }
            }
        },
    ) { marges ->
        Box(
            Modifier
                .padding(marges)
                .fillMaxSize(),
        ) {
            when (val courant = etat) {
                EtatDocument.Chargement -> Squelette()
                is EtatDocument.Echec -> EtatErreur(courant.erreur, modele::charger)
                is EtatDocument.Pret -> when (val contenu = courant.contenu) {
                    is ContenuDocument.Pdf -> VisionneusePdf(contenu.pages, titre)
                    is ContenuDocument.Photo -> VisionneuseImage(contenu.image, titre)
                    ContenuDocument.Autre -> AutreApplication {
                        sansApplication = !ouvrirAilleurs(contexte, courant.fichier)
                    }
                }
            }
            if (sansApplication) {
                Bandeau(
                    "Aucune application ne peut recevoir ce document.",
                    Ton.Alerte,
                    Modifier.padding(horizontal = Espace.l),
                )
            }
        }
    }
}

/** Ce type ne s'affiche pas ici ; le fichier part vers l'application choisie, avec un droit de lecture seul. */
@Composable
private fun AutreApplication(onOuvrir: () -> Unit) = Column(
    Modifier
        .verticalScroll(rememberScrollState())
        .padding(horizontal = Espace.l),
) {
    EtatVide(
        "Ce fichier s'ouvre ailleurs",
        texte = "L'application ne sait pas afficher ce fichier. Ouvrez-le avec une autre application du téléphone.",
        icone = R.drawable.ic_document,
    )
    BoutonPrincipal("Choisir une application", onOuvrir)
}

/** Pincer pour agrandir ; les défilements prennent alors le relais. */
@Composable
private fun Agrandissable(contenu: @Composable (largeur: Dp) -> Unit) = BoxWithConstraints(
    Modifier
        .fillMaxSize()
        .background(Theme.palette.structure),
) {
    var echelle by remember { mutableFloatStateOf(1f) }
    val pincement = rememberTransformableState { zoom, _, _ -> echelle = (echelle * zoom).coerceIn(1f, 4f) }
    val largeur = maxWidth * echelle
    Box(
        Modifier
            .transformable(pincement)
            .horizontalScroll(rememberScrollState()),
    ) { contenu(largeur) }
}

@Composable
private fun VisionneuseImage(image: ImageBitmap, titre: String) = Agrandissable { largeur ->
    Image(
        image,
        contentDescription = titre,
        contentScale = ContentScale.FillWidth,
        modifier = Modifier
            .verticalScroll(rememberScrollState())
            .width(largeur)
            .aspectRatio(image.width.toFloat() / image.height),
    )
}

@Composable
private fun VisionneusePdf(pages: PagesPdf, titre: String) = Agrandissable { largeur ->
    val largeurEcran = LocalWindowInfo.current.containerSize.width
    val pixels = (largeurEcran * NETTETE).coerceAtMost(LARGEUR_MAX_PX)
    LazyColumn(
        Modifier.width(largeur),
        verticalArrangement = Arrangement.spacedBy(Espace.s),
    ) {
        items(pages.nombre) { index ->
            val image by produceState<ImageBitmap?>(null, index) { value = pages.rendre(index, pixels) }
            val courante = image
            if (courante == null) {
                Box(
                    Modifier
                        .fillMaxWidth()
                        .aspectRatio(FORMAT_A4)
                        .background(Color.White),
                )
            } else {
                Image(
                    courante,
                    contentDescription = "$titre, page ${index + 1} sur ${pages.nombre}",
                    modifier = Modifier.fillMaxWidth(),
                    contentScale = ContentScale.FillWidth,
                )
            }
        }
    }
}

private fun adresseDe(contexte: Context, fichier: File): Uri =
    FileProvider.getUriForFile(contexte, "${contexte.packageName}.documents", fichier)

/** L'application du type d'abord ; à défaut, la liste de partage du système. */
private fun ouvrirAilleurs(contexte: Context, document: FichierLocal): Boolean {
    val ouverture = Intent(Intent.ACTION_VIEW)
        .setDataAndType(adresseDe(contexte, document.fichier), document.typeMime)
        .addFlags(Intent.FLAG_GRANT_READ_URI_PERMISSION)
    return try {
        contexte.startActivity(ouverture)
        true
    } catch (_: ActivityNotFoundException) {
        partager(contexte, document)
    }
}

private fun partager(contexte: Context, document: FichierLocal): Boolean {
    val adresse = adresseDe(contexte, document.fichier)
    val envoi = Intent(Intent.ACTION_SEND)
        .setType(document.typeMime)
        .putExtra(Intent.EXTRA_STREAM, adresse)
        .addFlags(Intent.FLAG_GRANT_READ_URI_PERMISSION)
    return try {
        contexte.startActivity(Intent.createChooser(envoi, null))
        true
    } catch (_: ActivityNotFoundException) {
        false
    }
}

private const val FORMAT_A4 = 210f / 297f

/** Rendu à deux fois la largeur affichée, plafonné pour les appareils à peu de mémoire. */
private const val NETTETE = 2
private const val LARGEUR_MAX_PX = 1800
private const val COTE_MAX_PX = 2400
private const val LONGUEUR_NOM = 80
private const val PDF = "application/pdf"
