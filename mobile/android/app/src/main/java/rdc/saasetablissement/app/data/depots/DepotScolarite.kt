package rdc.saasetablissement.app.data.depots

import io.ktor.http.HttpMethod
import java.time.DayOfWeek
import java.time.LocalDate
import kotlinx.coroutines.flow.Flow
import kotlinx.coroutines.flow.flow
import kotlinx.coroutines.flow.lastOrNull
import kotlinx.coroutines.flow.map
import kotlinx.serialization.json.buildJsonObject
import kotlinx.serialization.json.put
import rdc.saasetablissement.app.data.local.CopieLocale
import rdc.saasetablissement.app.data.reseau.ApiAuthentifiee
import rdc.saasetablissement.app.data.reseau.ErreurApi
import rdc.saasetablissement.app.data.reseau.FichierRecu
import rdc.saasetablissement.app.data.reseau.RequeteApi
import rdc.saasetablissement.app.data.session.DepotSession
import rdc.saasetablissement.app.data.synchro.CopieHorsLigne
import rdc.saasetablissement.app.domain.formats.Formats
import rdc.saasetablissement.app.domain.modele.BulletinPublie
import rdc.saasetablissement.app.domain.modele.CanalNotification
import rdc.saasetablissement.app.domain.modele.Classe
import rdc.saasetablissement.app.domain.modele.CleAppel
import rdc.saasetablissement.app.domain.modele.CompteNonLues
import rdc.saasetablissement.app.domain.modele.CoursDeClasse
import rdc.saasetablissement.app.domain.modele.DecisionJustificatif
import rdc.saasetablissement.app.domain.modele.DemandeLien
import rdc.saasetablissement.app.domain.modele.DocumentPartage
import rdc.saasetablissement.app.domain.modele.EffetDecision
import rdc.saasetablissement.app.domain.modele.Elements
import rdc.saasetablissement.app.domain.modele.EmploiDuTemps
import rdc.saasetablissement.app.domain.modele.EmployeTrouve
import rdc.saasetablissement.app.domain.modele.Enfant
import rdc.saasetablissement.app.domain.modele.EtatLecture
import rdc.saasetablissement.app.domain.modele.Evaluation
import rdc.saasetablissement.app.domain.modele.FeuilleNotes
import rdc.saasetablissement.app.domain.modele.FeuillePresence
import rdc.saasetablissement.app.domain.modele.FicheDePaie
import rdc.saasetablissement.app.domain.modele.FicheListeEleve
import rdc.saasetablissement.app.domain.modele.FinancesEnfant
import rdc.saasetablissement.app.domain.modele.HistoriquePresences
import rdc.saasetablissement.app.domain.modele.HorairesConsultables
import rdc.saasetablissement.app.domain.modele.Inscrit
import rdc.saasetablissement.app.domain.modele.JourneeCours
import rdc.saasetablissement.app.domain.modele.JourneePresences
import rdc.saasetablissement.app.domain.modele.Justificatif
import rdc.saasetablissement.app.domain.modele.LienDocument
import rdc.saasetablissement.app.domain.modele.LienSigne
import rdc.saasetablissement.app.domain.modele.Moi
import rdc.saasetablissement.app.domain.modele.NotesEnfant
import rdc.saasetablissement.app.domain.modele.NotificationRecue
import rdc.saasetablissement.app.domain.modele.PageElements
import rdc.saasetablissement.app.domain.modele.PreferencesNotifications
import rdc.saasetablissement.app.domain.modele.ProfilSession
import rdc.saasetablissement.app.domain.modele.Remise
import rdc.saasetablissement.app.domain.navigation.Espace
import rdc.saasetablissement.app.domain.navigation.espacesDe
import rdc.saasetablissement.app.domain.saisie.cle
import rdc.saasetablissement.app.domain.saisie.coursDepuisEmploi

/** Lectures des modules métier (docs/architecture/contrats-modules.md § 4). */
class DepotScolarite(
    private val lecteur: Lecteur,
    private val api: ApiAuthentifiee,
    private val session: DepotSession,
    private val copie: CopieHorsLigne,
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
                droitsLimites = moi.droitsLimites.toSet(),
                modules = moi.modules?.toSet(),
                proprietaire = moi.proprietaire,
                enseignantId = moi.profils.enseignantId,
                tuteurId = moi.profils.tuteurId,
                eleveId = moi.profils.eleveId,
                employeId = moi.profils.employeId,
                annee = moi.annee?.nom,
                droitsConnus = true,
            )
        }
        null
    } catch (erreur: ErreurApi) {
        erreur
    }

    // --- Enseignant, surveillant, direction ---

    fun monEmploiDuTemps(): Flow<EtatLecture<EmploiDuTemps>> = lecteur.observer(MON_EMPLOI)

    fun classes(): Flow<EtatLecture<List<Classe>>> = liste(
        lecteur.observer("$RACINE/academics/classes") { recue -> plusRecente(recue, copie.classes()?.enListe()) },
    )

    fun inscrits(classeId: String): Flow<EtatLecture<List<Inscrit>>> = liste(
        lecteur.observer("$RACINE/academics/classes/$classeId/students") { recue ->
            plusRecente(recue, copie.inscrits(classeId)?.enListe())
        },
    )

    fun emploiDuTempsClasse(classeId: String): Flow<EtatLecture<EmploiDuTemps>> =
        lecteur.observer("$RACINE/timetable/classes/$classeId")

    /** Enseignants et salles dont le compte peut consulter la semaine. */
    fun horairesConsultables(): Flow<EtatLecture<HorairesConsultables>> =
        lecteur.observer("$RACINE/timetable/overview")

    fun emploiDuTempsEnseignant(enseignantId: String): Flow<EtatLecture<EmploiDuTemps>> =
        lecteur.observer("$RACINE/timetable/teachers/$enseignantId")

    fun emploiDuTempsSalle(salleId: String): Flow<EtatLecture<EmploiDuTemps>> =
        lecteur.observer("$RACINE/timetable/rooms/$salleId/week")

    fun presencesDuJour(date: LocalDate): Flow<EtatLecture<JourneePresences>> =
        lecteur.observer("$RACINE/attendance/today", mapOf("date" to date.toString())) { recue ->
            plusRecente(recue, copie.journee(date))
        }

    /**
     * Cours de ce jour et leur appel. Sans réponse gardée pour ce jour, ceux de l'enseignant se
     * retrouvent dans son emploi du temps, lui aussi gardé sur l'appareil.
     */
    fun coursDuJour(date: LocalDate): Flow<EtatLecture<JourneeCours>> =
        lecteur.observer<JourneeCours>("$RACINE/attendance/lessons", mapOf("date" to date.toString())) { recue ->
            recue?.let { completer(it, date) } ?: coursDeLEmploi(date)
        }

    /**
     * Une réponse gardée la veille ignore les appels faits depuis, et refusait la saisie d'un jour à
     * venir. Le jour venu, un enseignant fait l'appel de ses cours, pas de ceux d'un collègue : le
     * serveur le refuserait au retour du réseau. Qui surveille l'école les fait tous.
     */
    private suspend fun completer(recue: CopieLocale<JourneeCours>, date: LocalDate): CopieLocale<JourneeCours> {
        val seances = copie.seances(date)
        val profil = session.profil
        val jourVenu = Formats.aujourdhui(recue.recuA) < date && profil?.faitAppel == true
        val tous = profil != null && Espace.Enseignant !in espacesDe(profil)
        return CopieLocale(
            recue.valeur.copy(
                cours = recue.valeur.cours.map {
                    it.copy(
                        saisissable = it.saisissable || (jourVenu && (it.mien || tous)),
                        seance = it.seance ?: seances[it.cle(date.toString())],
                    )
                },
            ),
            recue.recuA,
        )
    }

    private suspend fun coursDeLEmploi(date: LocalDate): CopieLocale<JourneeCours>? {
        // Un emploi du temps vide ne prouve rien : le surveillant n'a pas de cours, l'école en a.
        val emploi = lecteur.copie<EmploiDuTemps>(MON_EMPLOI)?.takeIf { it.valeur.cours.isNotEmpty() } ?: return null
        return CopieLocale(coursDepuisEmploi(emploi.valeur, date, copie.seances(date)), emploi.recuA)
    }

    /** [appel] désigne la même feuille dans la copie de l'appareil. */
    fun feuillePresence(seanceId: String, appel: CleAppel): Flow<EtatLecture<FeuillePresence>> =
        lecteur.observer("$RACINE/attendance/sessions/$seanceId") { recue -> plusRecente(recue, copie.feuille(appel)) }

    /**
     * Assiduité d'un élève ; sans dates, celle de l'année. Le personnel y lit le motif de chaque
     * absence, pour toute l'école : rien n'en reste sur l'appareil.
     */
    fun assiduiteEleve(eleveId: String, debut: LocalDate?, fin: LocalDate?): Flow<EtatLecture<HistoriquePresences>> =
        lecteur.enLigne("$RACINE/attendance/students/$eleveId/history", periode(debut, fin))

    fun evaluations(): Flow<EtatLecture<List<Evaluation>>> = evaluations(emptyMap()) { recue ->
        plusRecente(recue, copie.evaluations()?.let { CopieLocale(PageElements(it.valeur, total = it.valeur.size), it.recuA) })
    }

    fun feuilleNotes(evaluationId: String): Flow<EtatLecture<FeuilleNotes>> =
        lecteur.observer("$RACINE/assessment/evaluations/$evaluationId/marks") { recue ->
            plusRecente(recue, copie.feuilleNotes(evaluationId))
        }

    /** Cours d'une classe, pour qui consulte les notes sans les saisir. */
    fun coursDeClasse(classeId: String): Flow<EtatLecture<List<CoursDeClasse>>> =
        liste(lecteur.observer("$RACINE/assessment/courses", mapOf("class_id" to classeId, "page_size" to "100")))

    fun evaluationsDuCours(coursId: String): Flow<EtatLecture<List<Evaluation>>> =
        evaluations(mapOf("class_subject_id" to coursId))

    /**
     * Toutes les évaluations, cent à la fois : une liste coupée ferait disparaître les plus
     * anciennes sans un mot. Une page qui manque se dit comme toute panne de lecture.
     */
    private fun evaluations(
        filtre: Map<String, String?>,
        repli: suspend (CopieLocale<PageElements<Evaluation>>?) -> CopieLocale<PageElements<Evaluation>>? = { it },
    ): Flow<EtatLecture<List<Evaluation>>> = flow {
        val chemin = "$RACINE/assessment/evaluations"
        fun page(numero: Int) = filtre + mapOf("page_size" to "100", "page" to numero.takeIf { it > 1 }?.toString())
        lecteur.observer(chemin, page(1), repli).collect { premiere ->
            val total = premiere.valeur?.total ?: 0
            val lues = premiere.valeur?.elements.orEmpty().toMutableList()
            var erreur = premiere.erreur
            var numero = 1
            while (lues.isNotEmpty() && lues.size < total) {
                numero++
                val suite = if (premiere.enCours || erreur != null) {
                    lecteur.copie<PageElements<Evaluation>>(chemin, page(numero))?.valeur
                } else {
                    lecteur.observer<PageElements<Evaluation>>(chemin, page(numero)).lastOrNull()?.also { erreur = it.erreur }?.valeur
                }
                if (suite == null || suite.elements.isEmpty()) break
                lues += suite.elements
            }
            emit(
                EtatLecture(
                    // Une évaluation créée entre deux pages décale la suite : la dernière lue revient une fois.
                    premiere.valeur?.let { lues.distinctBy(Evaluation::id) },
                    premiere.recuA, premiere.enCours, erreur,
                ),
            )
        }
    }

    /** Justificatifs en attente d'une décision, dans les classes que le compte traite ; [limite] : 100 au plus. */
    fun justificatifsATraiter(limite: Int = 100): Flow<EtatLecture<PageElements<Justificatif>>> =
        lecteur.enLigne("$RACINE/attendance/justifications", mapOf("status" to "pending", "page_size" to "$limite"))

    suspend fun traiterJustificatif(id: String, accepte: Boolean, note: String?): EffetDecision = api.envoyer(
        "$RACINE/attendance/justifications/$id/review",
        DecisionJustificatif(if (accepte) "accepted" else "rejected", note?.trim()?.takeIf(String::isNotEmpty)),
    )

    fun mesFichesDePaie(): Flow<EtatLecture<List<FicheDePaie>>> =
        liste(lecteur.enLigne("$RACINE/payroll/me/payslips"))

    fun eleves(recherche: String): Flow<EtatLecture<PageElements<FicheListeEleve>>> =
        lecteur.observer(
            "$RACINE/students",
            mapOf("q" to recherche.trim().takeIf(String::isNotEmpty), "page_size" to "100"),
        )

    /** Annuaire du personnel, pour choisir à qui se rattache un document. */
    fun employes(recherche: String): Flow<EtatLecture<PageElements<EmployeTrouve>>> = lecteur.enLigne(
        "$RACINE/staff/employees",
        mapOf("q" to recherche.trim().takeIf(String::isNotEmpty), "page_size" to "100"),
    )

    /**
     * Prépare l'appareil à travailler sans réseau : la journée et les cours du lendemain, puis tout
     * ce qui a changé dans les classes du compte. Rend faux si le serveur n'a pas répondu : à
     * reprendre dès que possible.
     */
    suspend fun preparerHorsLigne(date: LocalDate): Boolean {
        val profil = session.profil ?: return false
        val enseigne = Espace.Enseignant in espacesDe(profil)
        if (!lireLaJournee(profil, date)) return false
        val accesRetire = try {
            copie.actualiser(entiere = enseigne)
        } catch (erreur: ErreurApi) {
            // Un serveur sans cette route, ou un droit manquant : les lectures ordinaires suffisent.
            if (erreur.estTemporaire) return false
            false
        }
        // Tout a été effacé, la journée comprise : elle se relit aussitôt.
        if (accesRetire && !lireLaJournee(profil, date)) return false
        // La première copie d'une année se fait en plusieurs fois : d'ici là, l'essentiel du jour.
        if (enseigne && !copie.estEntiere()) lireLEssentiel(date)
        return true
    }

    /** Rien ne se lit plus si la session se ferme en route : ses lectures finissent alors sans réponse. */
    private suspend fun lireLaJournee(profil: ProfilSession, date: LocalDate): Boolean {
        val classes = classes().lastOrNull() ?: return false
        if (classes.erreur?.estTemporaire == true) return false
        if (profil.litHoraires) monEmploiDuTemps().lastOrNull()
        if (profil.faitAppel) {
            presencesDuJour(date).lastOrNull()
            coursDuJour(date).lastOrNull()
            val suivant = date.plusDays(if (date.dayOfWeek == DayOfWeek.SATURDAY) 2 else 1)
            coursDuJour(suivant).lastOrNull()
        }
        return true
    }

    private suspend fun lireLEssentiel(date: LocalDate) {
        presencesDuJour(date).lastOrNull()?.valeur?.classes.orEmpty().take(LIMITE_CLASSES).forEach { classe ->
            inscrits(classe.classe.id).lastOrNull()
            classe.seance?.let { feuillePresence(it.id, CleAppel(classe.classe.id, date.toString())).lastOrNull() }
        }
        evaluations().lastOrNull()?.valeur.orEmpty()
            .filter(Evaluation::ouverte)
            .sortedByDescending { it.date }
            .take(LIMITE_EVALUATIONS)
            .forEach { feuilleNotes(it.id).lastOrNull() }
    }

    // --- Famille ---

    fun enfants(): Flow<EtatLecture<List<Enfant>>> = liste(lecteur.observer("$RACINE/family/children"))

    fun notesEnfant(enfantId: String, periodeId: String?): Flow<EtatLecture<NotesEnfant>> =
        lecteur.observer("$RACINE/family/children/$enfantId/marks", mapOf("period_id" to periodeId))

    fun bulletinsEnfant(enfantId: String): Flow<EtatLecture<List<BulletinPublie>>> =
        liste(lecteur.observer("$RACINE/family/children/$enfantId/report-cards"))

    fun presencesEnfant(enfantId: String, debut: LocalDate?, fin: LocalDate?): Flow<EtatLecture<HistoriquePresences>> =
        lecteur.observer("$RACINE/family/children/$enfantId/attendance", periode(debut, fin))

    fun emploiDuTempsEnfant(enfantId: String): Flow<EtatLecture<EmploiDuTemps>> =
        lecteur.observer("$RACINE/family/children/$enfantId/timetable")

    fun financesEnfant(enfantId: String): Flow<EtatLecture<FinancesEnfant>> =
        lecteur.observer("$RACINE/family/children/$enfantId/finance")

    /** Remises que l'école a accordées ou refusées à l'enfant, toutes années comprises. */
    fun remisesEnfant(enfantId: String): Flow<EtatLecture<List<Remise>>> =
        liste(lecteur.observer("$RACINE/finance/discounts", mapOf("student_id" to enfantId, "page_size" to "100")))

    /** Documents que l'école partage avec la famille ; le serveur écarte tous les autres, et en rend 25 si on ne dit rien. */
    fun documentsEnfant(enfantId: String): Flow<EtatLecture<PageElements<DocumentPartage>>> = lecteur.observer(
        "$RACINE/documents",
        mapOf("owner_type" to "student", "owner_id" to enfantId, "page_size" to "100"),
    )

    /** Demande une adresse signée, tracée par le serveur, puis lit le fichier sans la session. */
    suspend fun documentPartage(id: String): Pair<LienDocument, FichierRecu> {
        val lien: LienDocument = api.lire("$RACINE/documents/$id/download")
        return lien to api.fichierSigne(lien.url)
    }

    /**
     * PDF rendu par le serveur, lu par un lien signé de quelques minutes. À l'usage du lien, le
     * serveur revérifie la session, le droit et le lien avec l'élève, puis trace la consultation.
     */
    suspend fun pdf(document: DocumentPdf): ByteArray {
        val chemin = "$RACINE/${document.chemin}/pdf"
        val lien = lienSigne(chemin) ?: return api.octets(RequeteApi(HttpMethod.Get, chemin))
        return try {
            api.octetsSignes(lien)
        } catch (erreur: ErreurApi.Refus) {
            if (erreur.code != "DOWNLOAD_LINK_EXPIRED") throw erreur
            // Un réseau lent a pu épuiser la durée du lien : un second, une seule fois.
            api.octetsSignes(lienSigne(chemin) ?: throw erreur)
        }
    }

    /** Nul si le serveur, plus ancien, ne signe pas encore de lien. */
    private suspend fun lienSigne(chemin: String): String? = try {
        val lien: LienSigne = api.envoyer("$RACINE/downloads", DemandeLien(chemin))
        lien.url.takeIf { it.startsWith("$RACINE/downloads/") } ?: throw ErreurApi.ReponseIllisible()
    } catch (erreur: ErreurApi.Refus) {
        if (erreur.statut != 404) throw erreur
        null
    }

    // --- Notifications ---

    fun notifications(nonLues: Boolean = false): Flow<EtatLecture<PageElements<NotificationRecue>>> =
        lecteur.observer("$RACINE/notifications", mapOf("page_size" to "50", "unread" to "true".takeIf { nonLues }))

    suspend fun nombreNonLues(): Int = api.lire<CompteNonLues>("$RACINE/notifications/count").nonLues

    /** Celle que désigne un message du téléphone : le serveur vérifie la session, l'école et le destinataire. */
    suspend fun notification(id: String): NotificationRecue = api.lire("$RACINE/notifications/$id")

    /** [depuisUnMessage] : ouverte depuis un message du téléphone ; l'école compte ces ouvertures. */
    suspend fun marquerLue(id: String, depuisUnMessage: Boolean = false) {
        val source = mapOf("source" to "push".takeIf { depuisUnMessage })
        api.texte(RequeteApi(HttpMethod.Post, "$RACINE/notifications/$id/read", source))
    }

    suspend fun marquerToutesLues() {
        api.texte(RequeteApi(HttpMethod.Post, "$RACINE/notifications/read-all"))
    }

    fun preferencesNotifications(): Flow<EtatLecture<PreferencesNotifications>> =
        lecteur.enLigne(PREFERENCES)

    /** Change un seul réglage et rend l'ensemble, tel que le serveur l'a retenu. */
    suspend fun reglerNotification(
        type: String,
        canal: CanalNotification,
        actif: Boolean,
    ): PreferencesNotifications {
        val reglage = buildJsonObject {
            put("notification_type", type)
            put(canal.code, actif)
        }
        return api.envoyer(PREFERENCES, Elements(listOf(reglage)), HttpMethod.Put)
    }

    private fun <T> liste(flux: Flow<EtatLecture<Elements<T>>>): Flow<EtatLecture<List<T>>> =
        flux.map { EtatLecture(it.valeur?.elements, it.recuA, it.enCours, it.erreur) }

    private fun <T> CopieLocale<List<T>>.enListe() = CopieLocale(Elements(valeur), recuA)

    private fun <T> plusRecente(recue: CopieLocale<T>?, preparee: CopieLocale<T>?): CopieLocale<T>? =
        if (recue == null || (preparee != null && preparee.recuA > recue.recuA)) preparee else recue

    private fun periode(debut: LocalDate?, fin: LocalDate?) =
        mapOf("from" to debut?.toString(), "to" to fin?.toString())

    private companion object {
        const val RACINE = "/api/v1"
        const val MON_EMPLOI = "$RACINE/timetable/me"
        const val PREFERENCES = "$RACINE/notifications/preferences"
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

    data class FichePaie(val id: String) : DocumentPdf {
        override val chemin get() = "payroll/payslips/$id"
    }
}
