package rdc.saasetablissement.app.data.synchro

import io.ktor.http.HttpMethod
import java.time.Duration
import java.time.Instant
import kotlin.random.Random
import kotlinx.coroutines.flow.MutableStateFlow
import kotlinx.coroutines.flow.StateFlow
import kotlinx.coroutines.flow.asStateFlow
import kotlinx.coroutines.flow.update
import kotlinx.coroutines.sync.Mutex
import kotlinx.coroutines.sync.withLock
import kotlinx.serialization.Serializable
import kotlinx.serialization.json.JsonElement
import rdc.saasetablissement.app.data.reseau.ApiAuthentifiee
import rdc.saasetablissement.app.data.reseau.ErreurApi
import rdc.saasetablissement.app.data.reseau.RequeteApi
import rdc.saasetablissement.app.domain.Horloge
import rdc.saasetablissement.app.domain.modele.ContenuSaisie
import rdc.saasetablissement.app.domain.modele.ProfilSession
import rdc.saasetablissement.app.domain.modele.Saisie
import rdc.saasetablissement.app.domain.modele.StatutSaisie

data class EtatSynchro(
    val enCours: Boolean = false,
    val derniereReussite: Instant? = null,
    /** Dernier échec d'envoi, effacé à la réussite suivante. */
    val erreur: ErreurApi? = null,
)

/** Résultat d'un passage, dont dépend la reprogrammation en arrière-plan. */
enum class Bilan { Termine, AReprendre, SessionFermee }

/**
 * Envoie la file au serveur, qui reste seul juge. Chaque saisie reçoit sa
 * propre réponse : un refus ou un conflit n'arrête pas les autres.
 */
class MoteurSynchro(
    private val file: FileSaisies,
    private val api: ApiAuthentifiee,
    private val profil: () -> ProfilSession?,
    private val horloge: Horloge,
    private val hasard: Random = Random.Default,
) {
    private val verrou = Mutex()
    private val _etat = MutableStateFlow(EtatSynchro())
    val etat: StateFlow<EtatSynchro> = _etat.asStateFlow()

    /** [tout] ignore les délais d'attente : l'utilisateur a demandé l'envoi. */
    suspend fun synchroniser(tout: Boolean = false): Bilan = verrou.withLock {
        val session = profil() ?: return Bilan.SessionFermee
        _etat.update { it.copy(enCours = true) }
        try {
            // Un envoi coupé (application tuée) repart avec le même identifiant.
            file.reprendreInterrompues()
            vider(session, tout)
        } finally {
            _etat.update { it.copy(enCours = false) }
        }
    }

    private suspend fun vider(session: ProfilSession, tout: Boolean): Bilan {
        // Une saisie n'est tentée qu'une fois par passage, même sans délai d'attente.
        val tentees = mutableSetOf<String>()
        while (true) {
            val saisies = file.lister(session)
            val pretes = pretes(saisies, tout).filter { it.id !in tentees }
            if (pretes.isEmpty()) {
                file.oublierEnvoyees(horloge.maintenant().minus(CONSERVATION))
                return if (pretes(saisies, tout = true).isEmpty()) Bilan.Termine else Bilan.AReprendre
            }
            val lot = pretes
                .filter { it.contenu !is ContenuSaisie.ValidationAppel }
                .take(TAILLE_LOT)
                .ifEmpty { pretes.take(1) }
            tentees += lot.map(Saisie::id)
            try {
                if (lot.first().contenu is ContenuSaisie.ValidationAppel) {
                    valider(session, lot.first())
                } else {
                    envoyer(session, lot)
                }
                _etat.update { it.copy(derniereReussite = horloge.maintenant(), erreur = null) }
            } catch (erreur: ErreurApi) {
                _etat.update { it.copy(erreur = erreur) }
                return if (erreur is ErreurApi.SessionTerminee) Bilan.SessionFermee else Bilan.AReprendre
            }
        }
    }

    /** Premières saisies de chaque cible ; la validation d'un appel attend toutes ses lignes. */
    private fun pretes(saisies: List<Saisie>, tout: Boolean): List<Saisie> {
        val maintenant = horloge.maintenant()
        val ouvertes = saisies.filter { it.statut != StatutSaisie.Envoyee }
        val lignesOuvertes = ouvertes
            .filter { it.contenu is ContenuSaisie.Presence }
            .mapTo(mutableSetOf()) { it.contenu.groupe }
        return ouvertes
            .distinctBy { it.contenu.cible }
            .filter { it.statut == StatutSaisie.EnAttente }
            .filter { tout || it.prochainEssaiA?.isAfter(maintenant) != true }
            .filter { it.contenu !is ContenuSaisie.ValidationAppel || it.contenu.groupe !in lignesOuvertes }
    }

    private suspend fun envoyer(session: ProfilSession, lot: List<Saisie>) {
        val reponse: ReponseLot = tenter(session, lot) {
            api.envoyer(
                "/api/v1/sync/push",
                LotSaisies(
                    lot.map {
                        MutationEnvoyee(
                            id = it.id,
                            type = it.contenu.typeMutation().orEmpty(),
                            versionBase = it.contenu.versionBase,
                            saisieA = it.creeA.toString(),
                            charge = it.contenu.charge(),
                        )
                    },
                ),
            )
        } ?: return
        val parId = reponse.resultats.associateBy { it.id }
        val maintenant = horloge.maintenant()
        val reponses = mutableMapOf<String, JsonElement>()
        val suites = lot.map { saisie ->
            val resultat = parId[saisie.id]
            when (resultat?.status) {
                "applied", "duplicate" -> saisie.copy(
                    statut = StatutSaisie.Envoyee,
                    tentatives = saisie.tentatives + 1,
                    versionServeur = resultat.version,
                    envoyeeA = maintenant,
                    prochainEssaiA = null,
                    erreur = null,
                )
                "conflict" -> {
                    resultat.serveur?.let { reponses[saisie.id] = it }
                    saisie.copy(
                        statut = StatutSaisie.Conflit,
                        tentatives = saisie.tentatives + 1,
                        erreur = resultat.code ?: "VERSION_CONFLICT",
                    )
                }
                "rejected" -> saisie.copy(
                    statut = StatutSaisie.Refusee,
                    tentatives = saisie.tentatives + 1,
                    erreur = resultat.code ?: "REJECTED",
                )
                // Sans réponse pour cette saisie, son sort est inconnu : on la renverra.
                else -> saisie.reportee(maintenant)
            }
        }
        file.enregistrer(session, suites, reponses)
        enchainer(session, suites)
    }

    /** La saisie suivante d'une même cible part de la version que le serveur vient de créer. */
    private suspend fun enchainer(session: ProfilSession, envoyees: List<Saisie>) {
        val versions = envoyees
            .filter { it.statut == StatutSaisie.Envoyee && it.versionServeur != null }
            .associate { it.contenu.cible to it.versionServeur }
        if (versions.isEmpty()) return
        val suivantes = file.lister(session)
            .filter { it.statut == StatutSaisie.EnAttente && it.contenu.cible in versions }
            .map { it.copy(contenu = it.contenu.avecVersionBase(versions[it.contenu.cible])) }
        if (suivantes.isNotEmpty()) file.enregistrer(session, suivantes)
    }

    private suspend fun valider(session: ProfilSession, saisie: Saisie) {
        tenter(session, listOf(saisie)) {
            val feuille: FeuilleOuverte = api.envoyer("/api/v1/attendance/sessions", saisie.contenu.charge())
            if (feuille.status == "open") {
                api.texte(
                    RequeteApi(
                        HttpMethod.Post,
                        "/api/v1/attendance/sessions/${feuille.id}/submit",
                        corps = "{}",
                    ),
                )
            }
        } ?: return
        file.enregistrer(
            session,
            listOf(
                saisie.copy(
                    statut = StatutSaisie.Envoyee,
                    tentatives = saisie.tentatives + 1,
                    envoyeeA = horloge.maintenant(),
                    prochainEssaiA = null,
                    erreur = null,
                ),
            ),
        )
    }

    /**
     * Marque les saisies « en cours » avant l'appel, pour qu'une coupure laisse
     * une trace de la tentative. Une panne les remet en attente et remonte à
     * l'appelant ; un refus global les marque refusées et rend `null`.
     */
    private suspend fun <T : Any> tenter(
        session: ProfilSession,
        saisies: List<Saisie>,
        appel: suspend () -> T,
    ): T? {
        file.enregistrer(
            session,
            saisies.map { it.copy(statut = StatutSaisie.EnCours, tentatives = it.tentatives + 1) },
        )
        return try {
            appel()
        } catch (erreur: ErreurApi) {
            val maintenant = horloge.maintenant()
            val definitif = erreur is ErreurApi.Refus && !erreur.estTemporaire
            file.enregistrer(
                session,
                saisies.map {
                    when {
                        definitif -> it.copy(
                            statut = StatutSaisie.Refusee,
                            tentatives = it.tentatives + 1,
                            erreur = (erreur as ErreurApi.Refus).code,
                        )
                        erreur is ErreurApi.SessionTerminee ->
                            it.copy(tentatives = it.tentatives + 1, prochainEssaiA = null)
                        else -> it.reportee(
                            maintenant,
                            (erreur as? ErreurApi.Refus)?.attendreSecondes,
                        )
                    }
                },
            )
            if (definitif) null else throw erreur
        }
    }

    private fun Saisie.reportee(maintenant: Instant, delaiServeur: Int? = null): Saisie {
        val essai = tentatives + 1
        val attente = delaiAvantReprise(essai, hasard).coerceAtLeast((delaiServeur ?: 0) * 1000L)
        return copy(
            statut = StatutSaisie.EnAttente,
            tentatives = essai,
            prochainEssaiA = maintenant.plusMillis(attente),
        )
    }

    companion object {
        const val TAILLE_LOT = 100
        private val CONSERVATION: Duration = Duration.ofDays(7)
        private const val DELAI_INITIAL_MS = 15_000L
        private const val DELAI_MAXIMAL_MS = 3_600_000L

        /** 15 s, 30 s, 1 min… plafonné à une heure, à ±20 % pour étaler les reprises. */
        fun delaiAvantReprise(essai: Int, hasard: Random): Long {
            val base = (DELAI_INITIAL_MS shl (essai - 1).coerceIn(0, 8)).coerceAtMost(DELAI_MAXIMAL_MS)
            return (base * hasard.nextDouble(0.8, 1.2)).toLong()
        }
    }
}

@Serializable
private data class FeuilleOuverte(val id: String, val status: String = "open")
