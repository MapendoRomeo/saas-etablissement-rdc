package rdc.saasetablissement.app.domain.modele

import kotlinx.serialization.SerialName
import kotlinx.serialization.Serializable

// Documents de l'école pour le personnel (contrats-modules.md § 4.11). Rien n'en est gardé sur l'appareil.

/** Ce à quoi un document se rattache, sous son nom dans l'API. */
enum class EntiteDocument(val code: String, val libelle: String) {
    Eleve("student", "Élève"),
    Classe("class", "Classe"),
    Employe("employee", "Personnel"),
    Etablissement("school", "Établissement"),
    Contrat("contract", "Contrat"),
    Depense("expense", "Dépense"),
    Justificatif("justification", "Justificatif d'absence"),
    Paiement("payment", "Paiement"),
    Remise("discount", "Remise"),
}

/** Qui lit un document. */
enum class AccesDocument(val code: String) { Equipe("staff"), Famille("family"), Reserve("restricted") }

/** Où en est le contrôle d'un fichier, calculé par le serveur. */
enum class EtatAnalyse(val code: String, val libelle: String) {
    NonRecu("awaiting_upload", "Envoi non terminé"),
    EnCours("pending", "Analyse en cours"),
    SansAntivirus("unavailable", "Analyse en attente"),
    Echouee("failed", "Analyse échouée"),
    Disponible("clean", "Disponible"),
    Infecte("infected", "Bloqué"),
    Refuse("rejected", "Refusé"),
}

@Serializable
data class DocumentDepose(
    val id: String,
    @SerialName("title") val titre: String = "",
    @SerialName("category_label") val categorie: String? = null,
    @SerialName("original_filename") val nomFichier: String? = null,
    @SerialName("mime_type") val typeMime: String? = null,
    @SerialName("size_bytes") val taille: Long = 0,
    @SerialName("access_level") val acces: String = "",
    /** Identité, santé, contrat, salaires. */
    @SerialName("sensitive") val sensible: Boolean = false,
    @SerialName("scan") val analyse: Analyse = Analyse(),
    @SerialName("owner") val rattachement: Rattachement = Rattachement(),
    @SerialName("created_at") val creeA: String? = null,
    @SerialName("can_download") val telechargeable: Boolean = false,
    @SerialName("can_rescan") val relancable: Boolean = false,
) {
    val nom: String get() = titre.ifBlank { nomFichier?.takeIf(String::isNotBlank) ?: "Document" }

    /** Cadenas « Réservé » : une pièce d'identité partagée avec la famille l'est aussi, l'équipe ne la lit pas. */
    val reserve: Boolean get() = sensible || acces == AccesDocument.Reserve.code

    /** Nul si le serveur, plus récent, a un état de plus. */
    val etat: EtatAnalyse? get() = EtatAnalyse.entries.firstOrNull { it.code == analyse.etat }

    /** Pourquoi il ne s'ouvre pas : seul le serveur sait dire ce qui n'allait pas dans le fichier. */
    val motif: String? get() = analyse.message.takeIf { etat != EtatAnalyse.Disponible && it.isNotBlank() }
}

@Serializable
data class Analyse(@SerialName("state") val etat: String = "", val message: String = "")

@Serializable
data class Rattachement(val type: String = "", val id: String? = null, @SerialName("label") val nom: String? = null) {
    /** « Élève : ILUNGA MUTOMBO Marie », « Établissement ». */
    val libelle: String
        get() = listOfNotNull(
            EntiteDocument.entries.firstOrNull { it.code == type }?.libelle ?: "Autre",
            nom?.takeIf(String::isNotBlank),
        ).joinToString(" : ")
}

/** `GET /documents/settings` : ce que l'école accepte, et les types ouverts à ce compte. */
@Serializable
data class ReglagesDocuments(
    @SerialName("max_size_bytes") val tailleMaximale: Long = 20L * 1024 * 1024,
    val categories: List<CategorieDocument> = emptyList(),
    @SerialName("storage_available") val stockageOuvert: Boolean = true,
    @SerialName("scanner_available") val analyseOuverte: Boolean = true,
) {
    fun categoriesPour(entite: EntiteDocument): List<CategorieDocument> =
        categories.filter { it.entites.isEmpty() || entite.code in it.entites }
}

@Serializable
data class CategorieDocument(
    val code: String,
    @SerialName("label") val libelle: String,
    /** Vide : vaut pour toutes les entités. */
    @SerialName("owner_types") val entites: List<String> = emptyList(),
    /** Toujours réservée : le serveur l'impose, il n'y a rien à choisir. */
    @SerialName("sensitive") val sensible: Boolean = false,
)

/** Ce que montre la liste ; le serveur cherche et filtre. */
data class FiltreDocuments(
    val recherche: String = "",
    val categorie: String? = null,
    val entite: EntiteDocument? = null,
    /** Dossier d'une seule personne, ouvert depuis sa fiche. */
    val sujetId: String? = null,
)

/** À qui, ou à quoi, se rattache un nouveau document ; [id] nul pour l'établissement entier. */
@Serializable
data class SujetDocument(val entite: EntiteDocument, val id: String?, val nom: String)

@Serializable
data class EmployeTrouve(
    val id: String,
    @SerialName("display_name") val nom: String,
    @SerialName("employee_number") val numero: String? = null,
)

/** `POST /documents` : réserve la place du fichier. */
@Serializable
data class DemandeDepot(
    @SerialName("owner_type") val entite: String,
    @SerialName("owner_id") val sujetId: String?,
    @SerialName("category") val categorie: String,
    @SerialName("title") val titre: String,
    @SerialName("original_filename") val nomFichier: String,
    @SerialName("mime_type") val typeMime: String,
    @SerialName("size_bytes") val taille: Long,
    @SerialName("access_level") val acces: String?,
)

@Serializable
data class DepotOuvert(@SerialName("document") val document: DocumentDepose, @SerialName("upload") val envoi: AdresseEnvoi)

/** Adresse signée où envoyer le fichier : elle porte sa propre autorisation. */
@Serializable
data class AdresseEnvoi(
    val url: String,
    @SerialName("headers") val entetes: Map<String, String> = emptyMap(),
    @SerialName("expires_in") val validite: Long = 0,
)
