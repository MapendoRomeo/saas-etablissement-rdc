package rdc.saasetablissement.app.data.depots

import io.ktor.http.HttpMethod
import java.util.UUID
import rdc.saasetablissement.app.data.appareil.FichierADeposer
import rdc.saasetablissement.app.data.reseau.ApiAuthentifiee
import rdc.saasetablissement.app.data.reseau.ErreurApi
import rdc.saasetablissement.app.data.reseau.RequeteApi
import rdc.saasetablissement.app.data.reseau.decoder
import rdc.saasetablissement.app.domain.Horloge
import rdc.saasetablissement.app.domain.modele.AccesDocument
import rdc.saasetablissement.app.domain.modele.AdresseEnvoi
import rdc.saasetablissement.app.domain.modele.DemandeDepot
import rdc.saasetablissement.app.domain.modele.DepotOuvert
import rdc.saasetablissement.app.domain.modele.DocumentDepose
import rdc.saasetablissement.app.domain.modele.EtatAnalyse
import rdc.saasetablissement.app.domain.modele.FiltreDocuments
import rdc.saasetablissement.app.domain.modele.PageElements
import rdc.saasetablissement.app.domain.modele.ReglagesDocuments
import rdc.saasetablissement.app.domain.modele.SujetDocument

/**
 * Documents de l'école pour le personnel (contrats-modules.md § 4.11). Tout se lit en ligne : un titre dit déjà
 * la santé ou la situation d'un élève, il ne reste donc pas sur l'appareil.
 */
class DepotDocuments(private val api: ApiAuthentifiee, private val horloge: Horloge) {
    /** Du plus récent au plus ancien ; [numero] commence à 1. */
    suspend fun page(filtre: FiltreDocuments, numero: Int): PageElements<DocumentDepose> = api.lire(
        RACINE,
        mapOf(
            "q" to filtre.recherche.trim().takeIf(String::isNotEmpty),
            "category" to filtre.categorie,
            "owner_type" to filtre.entite?.code,
            "owner_id" to filtre.sujetId,
            "page" to "$numero",
            "page_size" to "$PAR_PAGE",
        ),
    )

    suspend fun reglages(): ReglagesDocuments = api.lire("$RACINE/settings")

    suspend fun document(id: String): DocumentDepose = api.lire("$RACINE/$id")

    /** Relance une analyse que le serveur a abandonnée. */
    suspend fun relancerAnalyse(id: String): DocumentDepose = poster("$RACINE/$id/scan")

    fun envoi(depot: NouveauDocument) = EnvoiDocument(depot, this, horloge)

    /** Le serveur ne lit pas encore cette clé pour un document : [EnvoiDocument] évite le doublon par l'identifiant reçu. */
    internal suspend fun reserver(depot: NouveauDocument): DepotOuvert = api.envoyer(
        RACINE,
        DemandeDepot(
            entite = depot.sujet.entite.code,
            sujetId = depot.sujet.id,
            categorie = depot.categorie,
            titre = depot.titre,
            nomFichier = depot.nomFichier,
            typeMime = depot.fichier.genre.mime,
            taille = depot.fichier.octets.size.toLong(),
            acces = depot.acces?.code,
        ),
        cleIdempotence = UUID.randomUUID().toString(),
    )

    internal suspend fun transmettre(depot: NouveauDocument, adresse: AdresseEnvoi, progression: (Float) -> Unit) =
        api.deposerSigne(adresse, depot.fichier.octets, depot.fichier.genre.mime, progression)

    /** Fait vérifier ce qui est réellement arrivé. Rejouée, la demande rend le document tel qu'il est. */
    internal suspend fun confirmer(id: String): DocumentDepose = poster("$RACINE/$id/complete")

    internal suspend fun retirer(id: String) {
        try {
            api.texte(RequeteApi(HttpMethod.Delete, "$RACINE/$id"))
        } catch (erreur: ErreurApi.Refus) {
            if (erreur.statut != 404) throw erreur
        }
    }

    /** Places réservées pour ce même document et jamais remplies ; le serveur ne les montre qu'à leur auteur. */
    internal suspend fun inacheves(depot: NouveauDocument): List<DocumentDepose> = api.lire<PageElements<DocumentDepose>>(
        RACINE,
        mapOf(
            "owner_type" to depot.sujet.entite.code,
            "owner_id" to depot.sujet.id,
            "category" to depot.categorie,
            "status" to "pending",
            "page_size" to "100",
        ),
    ).elements.filter {
        it.etat == EtatAnalyse.NonRecu && it.titre == depot.titre && it.taille == depot.fichier.octets.size.toLong()
    }

    private suspend fun poster(chemin: String): DocumentDepose =
        decoder(DocumentDepose.serializer(), api.texte(RequeteApi(HttpMethod.Post, chemin)))

    companion object {
        const val PAR_PAGE = 25
        private const val RACINE = "/api/v1/documents"
    }
}

/** Un document prêt à partir : le fichier, et ce que la personne en a dit. */
class NouveauDocument(
    val sujet: SujetDocument,
    val categorie: String,
    titre: String,
    /** Nul : type toujours réservé, le serveur l'impose. */
    val acces: AccesDocument?,
    val fichier: FichierADeposer,
) {
    /** Comme le serveur l'écrira : le titre rendu se compare alors à celui-ci. */
    val titre: String = titre.trim().replace(ESPACES, " ")

    /** Nom de téléchargement ; le serveur le couperait à une barre oblique. */
    val nomFichier: String get() = titre.replace(BARRES, "-").take(LONGUEUR_NOM) + ".${fichier.genre.extension}"

    private companion object {
        val ESPACES = Regex("\\s+")
        val BARRES = Regex("[/\\\\]")
        const val LONGUEUR_NOM = 120
    }
}

/**
 * Envoi d'un document, du premier geste jusqu'à ce que l'école l'ait reçu et vérifié. Coupé par le réseau, il reprend
 * là où il en était : le serveur reconnaît le document à son identifiant, la reprise n'en crée pas un second.
 */
class EnvoiDocument internal constructor(
    private val depot: NouveauDocument,
    private val documents: DepotDocuments,
    private val horloge: Horloge,
) {
    /** Place ouverte par le serveur, qui attend le fichier à une adresse signée. */
    private class Place(val id: String, val adresse: AdresseEnvoi, var expireA: Long) {
        /** Le fichier est peut-être arrivé alors que la réponse s'est perdue. */
        var tentee = false
    }

    private var place: Place? = null

    /** Une demande est restée sans réponse : le serveur a pu ouvrir une place dont l'application ignore l'identifiant. */
    private var demandeSansReponse = false

    /** Envoie le document, ou reprend l'envoi que le réseau a coupé ; [progression] suit ce qui est réellement parti. */
    suspend fun envoyer(progression: (Float) -> Unit): DocumentDepose {
        place?.takeIf { it.tentee }?.let { attente -> confirmerSIlEstArrive(attente.id)?.let { return it } }
        val attente = ouvrir()
        attente.tentee = true
        try {
            documents.transmettre(depot, attente.adresse, progression)
        } catch (erreur: ErreurApi.Refus) {
            // Le stockage ne reconnaît plus cette adresse : la reprise en demandera une autre.
            attente.expireA = 0
            throw erreur
        }
        return documents.confirmer(attente.id)
    }

    /**
     * Retire du serveur ce qu'un envoi abandonné y a laissé. Sans réseau, il l'oublie de lui-même après un jour, et
     * personne d'autre que l'auteur ne le voit d'ici là.
     */
    suspend fun abandonner() {
        val attente = place
        try {
            if (attente != null) documents.retirer(attente.id) else if (demandeSansReponse) oublierLesDemandesPerdues()
            place = null
        } catch (_: ErreurApi) {
            // Rien à dire à la personne : elle a renoncé, et l'école ne voit pas cet envoi.
        }
    }

    private suspend fun confirmerSIlEstArrive(id: String): DocumentDepose? = try {
        documents.confirmer(id)
    } catch (erreur: ErreurApi.Refus) {
        when {
            erreur.code == "UPLOAD_MISSING" -> null
            // Oublié par le serveur entre-temps : l'envoi repart du début.
            erreur.statut == 404 -> null.also { place = null }
            else -> throw erreur
        }
    }

    private suspend fun ouvrir(): Place {
        place?.let {
            if (it.expireA > horloge.ecoule()) return it
            // L'adresse signée ne sert plus, et la place qui l'attendait ferait un second document.
            documents.retirer(it.id)
            place = null
        }
        if (demandeSansReponse) oublierLesDemandesPerdues()
        demandeSansReponse = true
        val ouvert = try {
            documents.reserver(depot)
        } catch (erreur: ErreurApi.Refus) {
            // Refus clair : rien n'a été ouvert.
            demandeSansReponse = false
            throw erreur
        }
        demandeSansReponse = false
        val duree = (ouvert.envoi.validite - MARGE_S) * 1000
        return Place(ouvert.document.id, ouvert.envoi, expireA = horloge.ecoule() + duree).also { place = it }
    }

    private suspend fun oublierLesDemandesPerdues() {
        documents.inacheves(depot).forEach { documents.retirer(it.id) }
        demandeSansReponse = false
    }

    private companion object {
        /** L'adresse vaut quinze minutes ; un envoi commencé avant la fin va à son terme. */
        const val MARGE_S = 30
    }
}
