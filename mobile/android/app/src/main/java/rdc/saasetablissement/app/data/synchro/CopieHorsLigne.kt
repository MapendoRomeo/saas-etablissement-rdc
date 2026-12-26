package rdc.saasetablissement.app.data.synchro

import java.text.Collator
import java.time.Duration
import java.time.Instant
import java.time.LocalDate
import java.util.Locale
import kotlin.coroutines.CoroutineContext
import kotlinx.coroutines.Dispatchers
import kotlinx.coroutines.sync.Mutex
import kotlinx.coroutines.sync.withLock
import kotlinx.coroutines.withContext
import kotlinx.serialization.KSerializer
import kotlinx.serialization.builtins.MapSerializer
import kotlinx.serialization.builtins.serializer
import kotlinx.serialization.serializer
import rdc.saasetablissement.app.data.local.CacheLocal
import rdc.saasetablissement.app.data.local.CopieLocale
import rdc.saasetablissement.app.data.reseau.ApiAuthentifiee
import rdc.saasetablissement.app.data.reseau.ErreurApi
import rdc.saasetablissement.app.data.reseau.JsonApi
import rdc.saasetablissement.app.domain.Horloge
import rdc.saasetablissement.app.domain.formats.Formats
import rdc.saasetablissement.app.domain.modele.Classe
import rdc.saasetablissement.app.domain.modele.ClasseDuJour
import rdc.saasetablissement.app.domain.modele.CleAppel
import rdc.saasetablissement.app.domain.modele.Evaluation
import rdc.saasetablissement.app.domain.modele.FeuilleNotes
import rdc.saasetablissement.app.domain.modele.FeuillePresence
import rdc.saasetablissement.app.domain.modele.Inscrit
import rdc.saasetablissement.app.domain.modele.JourneePresences
import rdc.saasetablissement.app.domain.modele.LigneNote
import rdc.saasetablissement.app.domain.modele.LignePresence
import rdc.saasetablissement.app.domain.modele.ProfilSession
import rdc.saasetablissement.app.domain.modele.RefClasse
import rdc.saasetablissement.app.domain.modele.ResumeSeance
import rdc.saasetablissement.app.domain.modele.StatutPresence

/**
 * Ce que l'appareil prépare pour travailler sans réseau, tiré de `GET /sync/pull` : les classes,
 * leurs élèves, les appels et les notes, y compris d'une classe jamais ouverte ici (FR-OFF-001).
 * Le serveur ne livre que ce qui a changé depuis le curseur, gardé avec la copie : une coupure ne
 * fait rien recommencer, et changer d'école ou de compte l'efface avec le reste.
 *
 * Rangée par classe, par feuille et par évaluation : SQLite ne relit pas une ligne de plus de 2 Mo.
 */
class CopieHorsLigne(
    private val api: ApiAuthentifiee,
    private val cache: CacheLocal,
    private val profil: () -> ProfilSession?,
    private val horloge: Horloge,
    private val io: CoroutineContext = Dispatchers.IO,
) {
    private val verrou = Mutex()

    /**
     * Tire ce qui a changé, par petites pages. [entiere] : l'historique des appels et les notes
     * aussi ; sinon on s'arrête aux listes, car celles d'une école entière pèseraient trop.
     *
     * Rend vrai si le serveur a retiré un accès : tout ce qui avait été consulté est alors effacé
     * de l'appareil, et l'appelant relit ce dont il a besoin.
     */
    suspend fun actualiser(entiere: Boolean): Boolean = verrou.withLock {
        withContext(io) { tirer(entiere) }
    }

    /** Appels et notes compris : la copie suffit à tout faire sans réseau. */
    suspend fun estEntiere(): Boolean = lireEtat()?.entiereA != null

    private suspend fun tirer(entiere: Boolean): Boolean {
        var retire = false
        for (tour in 1..PAGES_PAR_PASSAGE) {
            val session = profil() ?: return retire
            val etat = lireEtat() ?: EtatCopie()
            val demandeeA = horloge.maintenant()
            // Les listes connues, la suite n'est que l'historique de l'école : on n'en prend qu'un peu.
            val taille = if (!entiere && etat.seancesA != null) PETITE_PAGE else PAGE
            val page: PageTiree = try {
                api.lire(CHEMIN, mapOf("cursor" to etat.curseur, "page_size" to "$taille"))
            } catch (erreur: ErreurApi.Refus) {
                if (erreur.code != "SYNC_CURSOR_INVALID" || etat.curseur == null) throw erreur
                // Curseur d'une autre version du serveur : on repart d'une copie vide.
                cache.effacer(session, RACINE)
                continue
            }
            // La session a pu se fermer pendant l'appel : ne rien réécrire après la purge.
            if (!session.memeContexte(profil())) return retire
            if (page.retiree) {
                cache.toutEffacer()
                retire = true
                if (!page.suite || etat.curseur == null) return true
                continue
            }
            ranger(session, page)
            ecrire(session, ETAT, serializer(), etat.apres(page, demandeeA))
            val listesLues = page.presences.isNotEmpty() || page.notes.isNotEmpty()
            if (!page.suite || (listesLues && !entiere)) return retire
        }
        return retire
    }

    /** Le serveur vide un flux avant de passer au suivant : une ligne du suivant dit que le précédent est complet. */
    private fun EtatCopie.apres(page: PageTiree, demandeeA: Instant): EtatCopie {
        val fin = !page.suite
        val apresSeances = fin || page.presences.isNotEmpty() || page.notes.isNotEmpty()
        val apresEleves = apresSeances || page.evaluations.isNotEmpty() || page.seances.isNotEmpty()
        val auMoins = demandeeA.minus(RETARD_SERVEUR).toEpochMilli()
        return EtatCopie(
            curseur = page.curseur,
            elevesA = if (apresEleves) auMoins else elevesA,
            seancesA = if (apresSeances) auMoins else seancesA,
            entiereA = if (fin) auMoins else entiereA,
        )
    }

    private suspend fun ranger(session: ProfilSession, page: PageTiree) {
        val limite = Formats.aujourdhui(horloge.maintenant()).minusDays(JOURS_D_APPEL).toString()
        if (page.classes.isNotEmpty()) {
            modifier(session, CLASSES, ClasseTiree.serializer()) { it + page.classes.associateBy(ClasseTiree::id) }
        }
        if (page.eleves.isNotEmpty()) rangerEleves(session, page.eleves)
        page.evaluations.groupBy { it.classe.id }.forEach { (classe, evaluations) ->
            modifier(session, "$EVALUATIONS$classe", Evaluation.serializer()) { it + evaluations.associateBy(Evaluation::id) }
        }
        page.supprimes.filter { it.type == "evaluation" }.map { it.id }.takeIf { it.isNotEmpty() }?.let { ids ->
            classes(session).keys.forEach { classe ->
                modifier(session, "$EVALUATIONS$classe", Evaluation.serializer()) { it - ids.toSet() }
            }
            ids.forEach { cache.effacer(session, "$NOTES$it") }
        }
        page.seances.filter { it.date >= limite }.groupBy { it.date }.forEach { (date, seances) ->
            modifier(session, "$SEANCES$date", SeanceTiree.serializer()) { it + seances.associateBy { une -> une.appel.cle } }
        }
        page.presences.filter { it.date >= limite }.groupBy { it.appel }.forEach { (appel, presences) ->
            modifier(session, feuilleDe(appel), PresenceTiree.serializer()) { it + presences.associateBy(PresenceTiree::inscriptionId) }
        }
        page.notes.groupBy { it.evaluationId }.forEach { (evaluation, notes) ->
            modifier(session, "$NOTES$evaluation", NoteTiree.serializer()) { it + notes.associateBy(NoteTiree::inscriptionId) }
        }
        // Les appels plus anciens se consultent en ligne.
        cache.effacer(session, SEANCES, SEANCES + limite)
        cache.effacer(session, APPELS, APPELS + limite)
    }

    /** Un élève qui change de classe quitte aussi la liste de l'ancienne. */
    private suspend fun rangerEleves(session: ProfilSession, eleves: List<EleveTire>) {
        val recus = eleves.associateBy(EleveTire::inscriptionId)
        val parClasse = eleves.groupBy(EleveTire::classeId)
        (classes(session).keys + parClasse.keys).forEach { classe ->
            modifier(session, "$ELEVES$classe", EleveTire.serializer()) { anciens ->
                (anciens - recus.keys) + parClasse[classe].orEmpty().associateBy(EleveTire::inscriptionId)
            }
        }
    }

    // --- Lectures, sous la forme des réponses ordinaires de l'API ---

    suspend fun classes(): CopieLocale<List<Classe>>? = lecture({ it.elevesA }) { session ->
        classesActives(session).map { Classe(it.id, it.nom, effectif = eleves(session, it.id).size) }
    }

    suspend fun inscrits(classeId: String): CopieLocale<List<Inscrit>>? = lecture({ it.elevesA }) { session ->
        if (classeId !in classes(session)) return@lecture null
        eleves(session, classeId).map { Inscrit(it.inscriptionId, it.eleve, it.sexe) }
    }

    /** Appels connus de ce jour, par feuille : journée, demi-journées et cours. */
    suspend fun seances(date: LocalDate): Map<CleAppel, ResumeSeance> {
        val session = profil() ?: return emptyMap()
        return withContext(io) {
            lire(session, "$SEANCES$date", SeanceTiree.serializer()).values.associate { seance ->
                val statuts = lire(session, feuilleDe(seance.appel), PresenceTiree.serializer()).values.mapNotNull { it.status }
                seance.appel to ResumeSeance(
                    id = seance.id,
                    status = seance.status,
                    typeSeance = seance.typeSeance,
                    demiJournee = seance.demiJournee,
                    creneauId = seance.creneauId,
                    presents = statuts.count { it == StatutPresence.Present },
                    absents = statuts.count { it == StatutPresence.Absent || it == StatutPresence.Justifie },
                    retards = statuts.count { it == StatutPresence.Retard },
                )
            }
        }
    }

    suspend fun journee(date: LocalDate): CopieLocale<JourneePresences>? = lecture({ it.seancesA ?: it.elevesA }) { session ->
        val seances = seances(date)
        // Le serveur revérifie : ici, seul le droit général et un jour déjà venu sont connus.
        val saisissable = session.faitAppel && date <= Formats.aujourdhui(horloge.maintenant())
        JourneePresences(
            date = date.toString(),
            classes = classesActives(session).map { classe ->
                val siennes = seances.filterKeys { it.classeId == classe.id }.values.toList()
                ClasseDuJour(
                    classe = RefClasse(classe.id, classe.nom),
                    effectif = eleves(session, classe.id).size,
                    saisissable = saisissable,
                    seance = siennes.firstOrNull { it.typeSeance == CleAppel.JOURNEE },
                    seances = siennes,
                )
            },
        )
    }

    /** Nulle si l'appel existe sans que ses statuts soient déjà sur l'appareil. */
    suspend fun feuille(appel: CleAppel): CopieLocale<FeuillePresence>? = lecture({ it.entiereA }) { session ->
        val classe = classes(session)[appel.classeId] ?: return@lecture null
        val seance = lire(session, "$SEANCES${appel.date}", SeanceTiree.serializer())[appel.cle] ?: return@lecture null
        val presences = lire(session, feuilleDe(appel), PresenceTiree.serializer())
        FeuillePresence(
            id = seance.id,
            classe = RefClasse(classe.id, classe.nom),
            date = appel.date,
            status = seance.status,
            lignes = eleves(session, appel.classeId).map { eleve ->
                val presence = presences[eleve.inscriptionId]
                LignePresence(
                    eleve.inscriptionId, eleve.eleve, presence?.status, presence?.minutesRetard, presence?.note, presence?.version,
                )
            },
        )
    }

    suspend fun evaluations(): CopieLocale<List<Evaluation>>? = lecture({ it.seancesA }) { session ->
        classesActives(session)
            .flatMap { lire(session, "$EVALUATIONS${it.id}", Evaluation.serializer()).values }
            .sortedByDescending { it.date }
    }

    suspend fun feuilleNotes(evaluationId: String): CopieLocale<FeuilleNotes>? = lecture({ it.entiereA }) { session ->
        val evaluation = classesActives(session).firstNotNullOfOrNull {
            lire(session, "$EVALUATIONS${it.id}", Evaluation.serializer())[evaluationId]
        } ?: return@lecture null
        val notes = lire(session, "$NOTES$evaluationId", NoteTiree.serializer())
        FeuilleNotes(
            evaluation = evaluation,
            modifiable = evaluation.ouverte && "grade.create" in session.permissions,
            lignes = eleves(session, evaluation.classe.id).map { eleve ->
                val note = notes[eleve.inscriptionId]
                LigneNote(
                    eleve.inscriptionId, eleve.eleve, note?.note, note?.absent ?: false, note?.commentaire, note?.status, note?.version,
                )
            },
        )
    }

    /** [depuis] : la partie de la copie dont la lecture dépend, nulle tant qu'elle n'est pas arrivée. */
    private suspend fun <T> lecture(
        depuis: (EtatCopie) -> Long?,
        composer: suspend (ProfilSession) -> T?,
    ): CopieLocale<T>? = withContext(io) {
        val session = profil() ?: return@withContext null
        val date = lireEtat()?.let(depuis) ?: return@withContext null
        composer(session)?.let { CopieLocale(it, Instant.ofEpochMilli(date)) }
    }

    private suspend fun lireEtat(): EtatCopie? =
        profil()?.let { cache.lire(it, ETAT, EtatCopie.serializer())?.valeur }

    private suspend fun classes(session: ProfilSession) = lire(session, CLASSES, ClasseTiree.serializer())

    private suspend fun classesActives(session: ProfilSession) = classes(session).values
        .filter { it.status != "archived" }
        .parNom { it.nom }

    private suspend fun eleves(session: ProfilSession, classeId: String) =
        lire(session, "$ELEVES$classeId", EleveTire.serializer()).values
            .filter { it.actif }
            .parNom { it.eleve.nom }

    /** Ordre alphabétique du serveur : ni la casse ni les accents ne comptent. */
    private fun <T> List<T>.parNom(nom: (T) -> String): List<T> {
        val ordre = Collator.getInstance(Locale.FRANCE).apply { strength = Collator.PRIMARY }
        return sortedWith { a, b -> ordre.compare(nom(a), nom(b)) }
    }

    private suspend fun <T> lire(session: ProfilSession, cle: String, valeur: KSerializer<T>): Map<String, T> =
        cache.lire(session, cle, MapSerializer(String.serializer(), valeur))?.valeur.orEmpty()

    private suspend fun <T> modifier(
        session: ProfilSession,
        cle: String,
        valeur: KSerializer<T>,
        changer: (Map<String, T>) -> Map<String, T>,
    ) {
        val avant = lire(session, cle, valeur)
        val apres = changer(avant)
        if (apres != avant) ecrire(session, cle, MapSerializer(String.serializer(), valeur), apres)
    }

    private suspend fun <T> ecrire(session: ProfilSession, cle: String, serialiseur: KSerializer<T>, valeur: T) {
        cache.ecrire(session, cle, JsonApi.encodeToString(serialiseur, valeur), empreinte = null)
        // Ranger une page prend du temps : si une déconnexion a tout effacé entre-temps, rien ne revient après elle.
        if (!session.memeContexte(profil())) cache.effacer(session, cle)
    }

    private fun feuilleDe(appel: CleAppel) = "$APPELS${appel.date}/${appel.cle}"

    private companion object {
        const val CHEMIN = "/api/v1/sync/pull"
        const val RACINE = "copie/"
        const val ETAT = "${RACINE}etat"
        const val CLASSES = "${RACINE}classes"
        const val ELEVES = "${RACINE}eleves/"
        const val EVALUATIONS = "${RACINE}evaluations/"
        const val SEANCES = "${RACINE}seances/"
        const val APPELS = "${RACINE}appels/"
        const val NOTES = "${RACINE}notes/"

        /** Une page tient dans le délai d'une liaison lente ; la suite vient au passage suivant. */
        const val PAGE = 500
        const val PETITE_PAGE = 100
        const val PAGES_PAR_PASSAGE = 12
        const val JOURS_D_APPEL = 30L

        /**
         * Le serveur ne livre que les écritures terminées, avec cinq minutes de retard au plus si
         * l'une d'elles dure : la copie ne se dit jamais plus récente qu'elle ne l'est.
         */
        val RETARD_SERVEUR: Duration = Duration.ofMinutes(5)
    }
}
