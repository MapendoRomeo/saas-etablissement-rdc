package rdc.saasetablissement.app.data.depots

import io.ktor.http.HttpMethod
import java.time.LocalDate
import kotlinx.coroutines.flow.Flow
import kotlinx.coroutines.flow.last
import kotlinx.coroutines.flow.map
import rdc.saasetablissement.app.data.reseau.ApiAuthentifiee
import rdc.saasetablissement.app.data.reseau.ErreurApi
import rdc.saasetablissement.app.data.reseau.FichierRecu
import rdc.saasetablissement.app.data.reseau.RequeteApi
import rdc.saasetablissement.app.data.session.DepotSession
import rdc.saasetablissement.app.domain.modele.BulletinPublie
import rdc.saasetablissement.app.domain.modele.Classe
import rdc.saasetablissement.app.domain.modele.CompteNonLues
import rdc.saasetablissement.app.domain.modele.DocumentPartage
import rdc.saasetablissement.app.domain.modele.Elements
import rdc.saasetablissement.app.domain.modele.EmploiDuTemps
import rdc.saasetablissement.app.domain.modele.Enfant
import rdc.saasetablissement.app.domain.modele.EtatLecture
import rdc.saasetablissement.app.domain.modele.Evaluation
import rdc.saasetablissement.app.domain.modele.FeuilleNotes
import rdc.saasetablissement.app.domain.modele.FeuillePresence
import rdc.saasetablissement.app.domain.modele.FicheListeEleve
import rdc.saasetablissement.app.domain.modele.FinancesEnfant
import rdc.saasetablissement.app.domain.modele.HistoriquePresences
import rdc.saasetablissement.app.domain.modele.Inscrit
import rdc.saasetablissement.app.domain.modele.JourneePresences
import rdc.saasetablissement.app.domain.modele.LienDocument
import rdc.saasetablissement.app.domain.modele.Moi
import rdc.saasetablissement.app.domain.modele.NotesEnfant
import rdc.saasetablissement.app.domain.modele.NotificationRecue
import rdc.saasetablissement.app.domain.modele.PageElements

/** Lectures des modules métier (docs/architecture/contrats-modules.md § 4). */
class DepotScolarite(
    private val lecteur: Lecteur,
    private val api: ApiAuthentifiee,
    private val session: DepotSession,
) {
    /** Relit l'identité et les droits ; l'échec laisse ceux déjà connus. */
    suspend fun actualiserDroits(): ErreurApi? = try {
        val moi: Moi = api.lire("$RACINE/me")
        session.mettreAJourProfil { profil ->
            if (profil.etablissement.id != moi.etablissement.id) return@mettreAJourProfil profil
            profil.copy(
                etablissement = profil.etablissement.copy(nom = moi.etablissement.nom),
                nomAffiche = moi.personne?.nom?.takeIf(String::isNotBlank),
                roles = moi.roles.map { it.code },
                nomsRoles = moi.roles.map { it.nom ?: it.code },
                permissions = moi.permissions.toSet(),
                modules = moi.modules?.toSet(),
                proprietaire = moi.proprietaire,
                enseignantId = moi.profils.enseignantId,
                tuteurId = moi.profils.tuteurId,
                eleveId = moi.profils.eleveId,
                annee = moi.annee?.nom,
                droitsConnus = true,
            )
        }
        null
    } catch (erreur: ErreurApi) {
        erreur
    }

    // --- Enseignant, surveillant, direction ---

    fun monEmploiDuTemps(): Flow<EtatLecture<EmploiDuTemps>> = lecteur.observer("$RACINE/timetable/me")

    fun classes(): Flow<EtatLecture<List<Classe>>> =
        liste(lecteur.observer("$RACINE/academics/classes"))

    fun inscrits(classeId: String): Flow<EtatLecture<List<Inscrit>>> =
        liste(lecteur.observer("$RACINE/academics/classes/$classeId/students"))

    fun emploiDuTempsClasse(classeId: String): Flow<EtatLecture<EmploiDuTemps>> =
        lecteur.observer("$RACINE/timetable/classes/$classeId")

    fun presencesDuJour(date: LocalDate): Flow<EtatLecture<JourneePresences>> =
        lecteur.observer("$RACINE/attendance/today", mapOf("date" to date.toString()))

    fun feuillePresence(seanceId: String): Flow<EtatLecture<FeuillePresence>> =
        lecteur.observer("$RACINE/attendance/sessions/$seanceId")

    fun evaluations(): Flow<EtatLecture<List<Evaluation>>> =
        liste(lecteur.observer("$RACINE/assessment/evaluations", mapOf("page_size" to "100")))

    fun feuilleNotes(evaluationId: String): Flow<EtatLecture<FeuilleNotes>> =
        lecteur.observer("$RACINE/assessment/evaluations/$evaluationId/marks")

    fun eleves(recherche: String): Flow<EtatLecture<PageElements<FicheListeEleve>>> =
        lecteur.observer(
            "$RACINE/students",
            mapOf("q" to recherche.trim().takeIf(String::isNotEmpty), "page_size" to "100"),
        )

    /**
     * Télécharge d'avance ce qu'un enseignant utilise sans réseau : sa journée,
     * les listes de ses classes et ses évaluations encore ouvertes.
     */
    suspend fun preparerHorsLigne(date: LocalDate) {
        monEmploiDuTemps().last()
        val journee = presencesDuJour(date).last()
        if (journee.erreur != null) return
        journee.valeur?.classes.orEmpty().take(LIMITE_CLASSES).forEach { classe ->
            inscrits(classe.classe.id).last()
            classe.seance?.let { feuillePresence(it.id).last() }
        }
        evaluations().last().valeur.orEmpty()
            .filter { it.status == "open" && it.periode.status != "closed" && it.periode.status != "locked" }
            .sortedByDescending { it.date }
            .take(LIMITE_EVALUATIONS)
            .forEach { feuilleNotes(it.id).last() }
    }

    // --- Famille ---

    fun enfants(): Flow<EtatLecture<List<Enfant>>> = liste(lecteur.observer("$RACINE/family/children"))

    fun notesEnfant(enfantId: String, periodeId: String?): Flow<EtatLecture<NotesEnfant>> =
        lecteur.observer("$RACINE/family/children/$enfantId/marks", mapOf("period_id" to periodeId))

    fun bulletinsEnfant(enfantId: String): Flow<EtatLecture<List<BulletinPublie>>> =
        liste(lecteur.observer("$RACINE/family/children/$enfantId/report-cards"))

    fun presencesEnfant(enfantId: String): Flow<EtatLecture<HistoriquePresences>> =
        lecteur.observer("$RACINE/family/children/$enfantId/attendance")

    fun emploiDuTempsEnfant(enfantId: String): Flow<EtatLecture<EmploiDuTemps>> =
        lecteur.observer("$RACINE/family/children/$enfantId/timetable")

    fun financesEnfant(enfantId: String): Flow<EtatLecture<FinancesEnfant>> =
        lecteur.observer("$RACINE/family/children/$enfantId/finance")

    /** Documents que l'école partage avec la famille ; le serveur écarte tous les autres. */
    fun documentsEnfant(enfantId: String): Flow<EtatLecture<List<DocumentPartage>>> =
        liste(lecteur.observer("$RACINE/documents", mapOf("owner_type" to "student", "owner_id" to enfantId)))

    /** Demande une adresse signée, tracée par le serveur, puis lit le fichier sans la session. */
    suspend fun documentPartage(id: String): Pair<LienDocument, FichierRecu> {
        val lien: LienDocument = api.lire("$RACINE/documents/$id/download")
        return lien to api.fichierSigne(lien.url)
    }

    /** Document rendu par le serveur, qui vérifie le lien et trace la consultation. */
    suspend fun pdf(document: DocumentPdf): ByteArray =
        api.octets(RequeteApi(HttpMethod.Get, "$RACINE/${document.chemin}/pdf"))

    // --- Notifications ---

    fun notifications(): Flow<EtatLecture<PageElements<NotificationRecue>>> =
        lecteur.observer("$RACINE/notifications", mapOf("page_size" to "50"))

    suspend fun nombreNonLues(): Int = api.lire<CompteNonLues>("$RACINE/notifications/count").nonLues

    suspend fun marquerLue(id: String) {
        api.texte(RequeteApi(HttpMethod.Post, "$RACINE/notifications/$id/read"))
    }

    suspend fun marquerToutesLues() {
        api.texte(RequeteApi(HttpMethod.Post, "$RACINE/notifications/read-all"))
    }

    private fun <T> liste(flux: Flow<EtatLecture<Elements<T>>>): Flow<EtatLecture<List<T>>> =
        flux.map { EtatLecture(it.valeur?.elements, it.recuA, it.enCours, it.erreur) }

    private companion object {
        const val RACINE = "/api/v1"
        const val LIMITE_CLASSES = 15
        const val LIMITE_EVALUATIONS = 30
    }
}

/** Document PDF officiel, téléchargé à la demande et jamais conservé dans la base locale. */
sealed interface DocumentPdf {
    val chemin: String

    data class Bulletin(val id: String) : DocumentPdf {
        override val chemin get() = "report-cards/$id"
    }

    data class Recu(val id: String) : DocumentPdf {
        override val chemin get() = "finance/receipts/$id"
    }

    data class Facture(val id: String) : DocumentPdf {
        override val chemin get() = "finance/invoices/$id"
    }
}
