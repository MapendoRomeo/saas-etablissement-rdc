package rdc.saasetablissement.app.ui.documents

import android.graphics.BitmapFactory
import android.net.Uri
import androidx.compose.ui.graphics.ImageBitmap
import androidx.compose.ui.graphics.asImageBitmap
import androidx.lifecycle.SavedStateHandle
import androidx.lifecycle.ViewModel
import androidx.lifecycle.viewModelScope
import java.io.IOException
import kotlin.coroutines.CoroutineContext
import kotlinx.coroutines.CoroutineScope
import kotlinx.coroutines.Dispatchers
import kotlinx.coroutines.Job
import kotlinx.coroutines.cancelAndJoin
import kotlinx.coroutines.coroutineScope
import kotlinx.coroutines.delay
import kotlinx.coroutines.flow.Flow
import kotlinx.coroutines.flow.MutableStateFlow
import kotlinx.coroutines.flow.StateFlow
import kotlinx.coroutines.flow.asStateFlow
import kotlinx.coroutines.flow.dropWhile
import kotlinx.coroutines.flow.first
import kotlinx.coroutines.flow.update
import kotlinx.coroutines.launch
import kotlinx.coroutines.withContext
import kotlinx.serialization.Serializable
import rdc.saasetablissement.app.data.appareil.FichierADeposer
import rdc.saasetablissement.app.data.appareil.FichierRefuse
import rdc.saasetablissement.app.data.appareil.GenreFichier
import rdc.saasetablissement.app.data.depots.DepotDocuments
import rdc.saasetablissement.app.data.depots.EnvoiDocument
import rdc.saasetablissement.app.data.depots.NouveauDocument
import rdc.saasetablissement.app.data.reseau.ErreurApi
import rdc.saasetablissement.app.data.reseau.JsonApi
import rdc.saasetablissement.app.data.reseau.MessageErreur
import rdc.saasetablissement.app.data.reseau.enMessage
import rdc.saasetablissement.app.domain.modele.AccesDocument
import rdc.saasetablissement.app.domain.modele.CategorieDocument
import rdc.saasetablissement.app.domain.modele.DocumentDepose
import rdc.saasetablissement.app.domain.modele.EntiteDocument
import rdc.saasetablissement.app.domain.modele.EtatAnalyse
import rdc.saasetablissement.app.domain.modele.ProfilSession
import rdc.saasetablissement.app.domain.modele.ReglagesDocuments
import rdc.saasetablissement.app.domain.modele.SujetDocument

/** Ce que la personne a choisi. Gardé si Android arrête l'application pendant qu'elle cherche un fichier ailleurs. */
@Serializable
data class BrouillonDocument(
    val entite: EntiteDocument,
    val sujet: SujetDocument? = null,
    val categorie: String? = null,
    val acces: AccesDocument = AccesDocument.Equipe,
    /** Nul tant que le nom proposé convient. */
    val nom: String? = null,
)

sealed interface EtapeAjout {
    data object Saisie : EtapeAjout

    /** [part] du fichier réellement partie, de 0 à 1 ; à 1, l'école vérifie ce qu'elle a reçu. */
    data class Envoi(val part: Float) : EtapeAjout

    /** Coupé par le réseau : la reprise ne crée pas de second document. */
    data class Interrompu(val raison: String) : EtapeAjout

    data class Recu(val document: DocumentDepose) : EtapeAjout
}

data class EtatAjout(
    val brouillon: BrouillonDocument,
    val reglages: ReglagesDocuments? = null,
    val erreurReglages: MessageErreur? = null,
    val fichier: FichierADeposer? = null,
    val apercu: ImageBitmap? = null,
    /** Une photo se redresse et s'allège : cela prend un instant. */
    val preparation: Boolean = false,
    val erreur: String? = null,
    val etape: EtapeAjout = EtapeAjout.Saisie,
) {
    val categories: List<CategorieDocument> get() = reglages?.categoriesPour(brouillon.entite).orEmpty()

    val categorie: CategorieDocument? get() = categories.firstOrNull { it.code == brouillon.categorie }

    /** Nom d'origine d'un PDF ; une photo n'en a pas, le type et la personne le remplacent. */
    val nomPropose: String
        get() = (
            fichier?.nom ?: categorie?.let { type ->
                listOfNotNull(type.libelle, brouillon.sujet?.nom?.takeIf { brouillon.entite != EntiteDocument.Etablissement })
                    .joinToString(" - ")
            }.orEmpty()
            ).take(LONGUEUR_NOM)

    val nom: String get() = brouillon.nom ?: nomPropose

    /** Le quitter perdrait un envoi en route, ou coupé. */
    val envoiEnJeu: Boolean get() = etape is EtapeAjout.Envoi || etape is EtapeAjout.Interrompu

    companion object {
        /** Limite du serveur. */
        const val LONGUEUR_NOM = 160
    }
}

/**
 * Un papier à mettre dans un dossier (UX-DOC-02) : ce que la personne choisit, l'envoi, puis l'analyse. Le fichier ne vit
 * qu'en mémoire ; il est oublié dès que l'école l'a reçu, ou que la personne renonce.
 */
class AjoutDocumentViewModel(
    private val documents: DepotDocuments,
    profil: ProfilSession,
    impose: SujetDocument?,
    private val sauvegarde: SavedStateHandle,
    /** Lit le fichier choisi dans une autre application, dans la limite de taille donnée. */
    private val lire: (Uri, Long) -> FichierADeposer,
    /** Retire du serveur un envoi abandonné, une fois l'écran fermé. */
    private val portee: CoroutineScope,
    private val connecte: Flow<Boolean>,
    private val annoncer: () -> Unit,
    private val calcul: CoroutineContext = Dispatchers.Default,
) : ViewModel() {
    val entites: List<EntiteDocument> = profil.entitesDeDepot

    private val _etat = MutableStateFlow(
        EtatAjout(
            sauvegarde.get<String>(BROUILLON)?.let { JsonApi.decodeFromString(BrouillonDocument.serializer(), it) }
                ?: brouillonNeuf(impose?.entite ?: entites.firstOrNull() ?: EntiteDocument.Eleve, impose),
        ),
    )
    val etat: StateFlow<EtatAjout> = _etat.asStateFlow()

    private var envoi: EnvoiDocument? = null
    private var travail: Job? = null

    init {
        chargerReglages()
    }

    fun chargerReglages() {
        _etat.update { it.copy(erreurReglages = null) }
        viewModelScope.launch {
            try {
                val lus = documents.reglages()
                _etat.update { it.copy(reglages = lus) }
            } catch (erreur: ErreurApi) {
                _etat.update { it.copy(erreurReglages = erreur.enMessage()) }
            }
        }
    }

    // --- Ce que contient le document ---

    /** Un rattachement change ce qui en dépend : une classe n'a pas de pièce d'identité. */
    fun choisirEntite(entite: EntiteDocument) {
        if (entite != _etat.value.brouillon.entite) modifier { brouillonNeuf(entite).copy(nom = it.nom) }
    }

    fun choisirSujet(sujet: SujetDocument) = modifier { it.copy(sujet = sujet) }

    fun choisirCategorie(code: String) = modifier { it.copy(categorie = code) }

    fun choisirAcces(acces: AccesDocument) = modifier { it.copy(acces = acces) }

    fun nommer(nom: String) = modifier { it.copy(nom = nom.take(EtatAjout.LONGUEUR_NOM)) }

    private fun modifier(changement: (BrouillonDocument) -> BrouillonDocument) {
        _etat.update { it.copy(brouillon = changement(it.brouillon), erreur = null) }
        sauvegarde[BROUILLON] = JsonApi.encodeToString(BrouillonDocument.serializer(), _etat.value.brouillon)
    }

    // --- Fichier ---

    fun recevoirPhoto(octets: ByteArray) = preparer { FichierADeposer.preparer(octets, nom = null, it) }

    /** Le nom d'une image, « 1000012345 », ne dit rien : le type et la personne le remplacent. */
    fun recevoirImage(adresse: Uri) = preparer { maximum -> lire(adresse, maximum).sansNom() }

    fun recevoirPdf(adresse: Uri) = preparer { maximum -> lire(adresse, maximum) }

    fun retirerFichier() = _etat.update { it.copy(fichier = null, apercu = null, erreur = null) }

    fun signaler(probleme: String) = _etat.update { it.copy(erreur = probleme) }

    private fun preparer(lecture: (Long) -> FichierADeposer) {
        if (_etat.value.preparation) return
        _etat.update { it.copy(preparation = true, erreur = null) }
        viewModelScope.launch {
            try {
                // Après un arrêt d'Android, le fichier choisi peut revenir avant les réglages de l'école.
                val maximum = (_etat.value.reglages ?: ReglagesDocuments()).tailleMaximale
                val (fichier, apercu) = withContext(calcul) { lecture(maximum).let { it to apercuDe(it) } }
                _etat.update { it.copy(fichier = fichier, apercu = apercu) }
            } catch (refus: FichierRefuse) {
                signaler(refus.message)
            } catch (_: IOException) {
                signaler(ILLISIBLE)
            } catch (_: SecurityException) {
                // L'autre application a retiré l'accès qu'elle venait de donner.
                signaler(ILLISIBLE)
            } catch (_: OutOfMemoryError) {
                signaler("Cette image est trop grande pour la mémoire de ce téléphone. Choisissez-en une plus petite.")
            } finally {
                _etat.update { it.copy(preparation = false) }
            }
        }
    }

    private fun apercuDe(fichier: FichierADeposer): ImageBitmap? = fichier.takeIf { it.genre == GenreFichier.Jpeg }?.let {
        BitmapFactory.decodeByteArray(it.octets, 0, it.octets.size, BitmapFactory.Options().apply { inSampleSize = 2 })?.asImageBitmap()
    }

    // --- Envoi ---

    fun envoyer() {
        val courant = _etat.value
        if (courant.etape != EtapeAjout.Saisie || courant.preparation) return
        val fichier = courant.fichier ?: return signaler("Prenez une photo, ou choisissez une image ou un PDF.")
        val sujet = courant.brouillon.sujet ?: return signaler(sujetManquant(courant.brouillon.entite))
        val type = courant.categorie ?: return signaler("Choisissez le type de document.")
        envoi = documents.envoi(
            NouveauDocument(
                sujet = sujet,
                categorie = type.code,
                titre = courant.nom.ifBlank { courant.nomPropose },
                acces = courant.brouillon.acces.takeUnless { type.sensible },
                fichier = fichier,
            ),
        )
        transmettre()
    }

    fun reprendre() {
        if (_etat.value.etape is EtapeAjout.Interrompu) transmettre()
    }

    private fun transmettre() {
        val courant = envoi ?: return
        _etat.update { it.copy(etape = EtapeAjout.Envoi(0f), erreur = null) }
        travail = viewModelScope.launch {
            try {
                val recu = tantQueLeReseauTient { courant.envoyer(::avancer) }
                envoi = null
                _etat.update { it.copy(etape = EtapeAjout.Recu(recu), fichier = null, apercu = null) }
                annoncer()
                suivreAnalyse()
            } catch (erreur: ErreurApi) {
                interrompre(courant, erreur)
            }
        }
    }

    /**
     * Le réseau parti, la connexion ouverte se tait sans rien dire : la barre resterait figée deux minutes, et la personne
     * devant elle. Un envoi parti sans réseau connu n'est pas surveillé : il dit lui-même s'il échoue.
     */
    private suspend fun <T> tantQueLeReseauTient(geste: suspend () -> T): T = coroutineScope {
        val veille = launch {
            connecte.dropWhile { !it }.first { !it }
            throw ErreurApi.Injoignable()
        }
        geste().also { veille.cancel() }
    }

    private fun avancer(part: Float) = _etat.update {
        val etape = it.etape
        if (etape is EtapeAjout.Envoi && part > etape.part) it.copy(etape = EtapeAjout.Envoi(part.coerceAtMost(1f))) else it
    }

    private suspend fun interrompre(courant: EnvoiDocument, erreur: ErreurApi) {
        val code = (erreur as? ErreurApi.Refus)?.code
        val texte = if (code == ADRESSE_PERIMEE) "Le délai d'envoi est dépassé." else erreur.enMessage().texte
        // Le réseau, le service ou une adresse périmée : le même envoi peut aboutir.
        if (erreur.estTemporaire || code == ADRESSE_PERIMEE || code == "UPLOAD_MISSING") {
            _etat.update { it.copy(etape = EtapeAjout.Interrompu(texte)) }
            return
        }
        envoi = null
        // Refusé pour lui-même, le fichier ne passerait pas davantage une seconde fois ; l'école en garde la trace.
        val aChanger = code == "FILE_TYPE_MISMATCH" || code == "FILE_SIZE_MISMATCH"
        _etat.update {
            it.copy(
                etape = EtapeAjout.Saisie,
                erreur = texte,
                fichier = it.fichier.takeUnless { aChanger },
                apercu = it.apercu.takeUnless { aChanger },
            )
        }
        if (!aChanger) courant.abandonner()
    }

    /** L'écran se ferme aussitôt ; ce que l'envoi a laissé sur le serveur se retire derrière lui. */
    override fun onCleared() {
        val abandonne = envoi ?: return
        val enRoute = travail
        portee.launch {
            enRoute?.cancelAndJoin()
            abandonne.abandonner()
        }
    }

    // --- Analyse ---

    /** Relit le document jusqu'au résultat ; l'écran fermé arrête la relecture, pas l'analyse. */
    private suspend fun suivreAnalyse() {
        repeat(RELECTURES) {
            val recu = (_etat.value.etape as? EtapeAjout.Recu)?.document ?: return
            if (recu.etat != EtatAnalyse.EnCours) return
            delay(ATTENTE_MS)
            val relu = try {
                documents.document(recu.id)
            } catch (_: ErreurApi) {
                return@repeat
            }
            adopter(relu)
            if (relu.etat != EtatAnalyse.EnCours) annoncer()
        }
    }

    fun relancerAnalyse() {
        val recu = (_etat.value.etape as? EtapeAjout.Recu)?.document ?: return
        _etat.update { it.copy(erreur = null) }
        travail = viewModelScope.launch {
            try {
                adopter(documents.relancerAnalyse(recu.id))
                suivreAnalyse()
            } catch (erreur: ErreurApi) {
                signaler(erreur.enMessage().texte)
            }
        }
    }

    private fun adopter(relu: DocumentDepose) = _etat.update {
        if ((it.etape as? EtapeAjout.Recu)?.document?.id == relu.id) it.copy(etape = EtapeAjout.Recu(relu)) else it
    }

    // --- Ensuite ---

    /** Refusé : le même document, avec un autre fichier. */
    fun changerDeFichier() {
        travail?.cancel()
        _etat.update { it.copy(etape = EtapeAjout.Saisie, erreur = null) }
    }

    /** Un autre papier pour la même personne : restent à choisir le fichier et son type. */
    fun recommencer() {
        changerDeFichier()
        modifier { brouillonNeuf(it.entite, it.sujet) }
    }

    private companion object {
        const val BROUILLON = "brouillon"
        const val ATTENTE_MS = 3_000L
        const val RELECTURES = 100
        const val ADRESSE_PERIMEE = "DOCUMENT_LINK_REFUSED"
        const val ILLISIBLE = "Ce fichier n'a pas pu être lu. Choisissez-en un autre."
        val ETABLISSEMENT = SujetDocument(EntiteDocument.Etablissement, null, "Tout l'établissement")

        fun brouillonNeuf(entite: EntiteDocument, sujet: SujetDocument? = null) =
            BrouillonDocument(entite, sujet ?: ETABLISSEMENT.takeIf { entite == EntiteDocument.Etablissement })

        fun sujetManquant(entite: EntiteDocument) = when (entite) {
            EntiteDocument.Classe -> "Choisissez la classe concernée."
            EntiteDocument.Employe -> "Choisissez la personne concernée."
            else -> "Choisissez l'élève concerné."
        }
    }
}
