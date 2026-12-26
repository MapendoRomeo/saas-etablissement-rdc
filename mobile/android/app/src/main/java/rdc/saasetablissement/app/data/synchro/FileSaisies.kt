package rdc.saasetablissement.app.data.synchro

import java.security.GeneralSecurityException
import java.time.Instant
import java.util.UUID
import kotlin.coroutines.CoroutineContext
import kotlinx.coroutines.Dispatchers
import kotlinx.coroutines.flow.Flow
import kotlinx.coroutines.flow.flowOn
import kotlinx.coroutines.flow.map
import kotlinx.coroutines.sync.Mutex
import kotlinx.coroutines.sync.withLock
import kotlinx.coroutines.withContext
import kotlinx.serialization.SerializationException
import kotlinx.serialization.json.JsonElement
import rdc.saasetablissement.app.data.local.MutationDao
import rdc.saasetablissement.app.data.local.MutationEntite
import rdc.saasetablissement.app.data.reseau.JsonApi
import rdc.saasetablissement.app.data.session.Chiffreur
import rdc.saasetablissement.app.domain.Horloge
import rdc.saasetablissement.app.domain.modele.ContenuSaisie
import rdc.saasetablissement.app.domain.modele.ProfilSession
import rdc.saasetablissement.app.domain.modele.Saisie
import rdc.saasetablissement.app.domain.modele.StatutSaisie

/**
 * File des saisies à transmettre, persistée et chiffrée, propre à un compte et
 * à un établissement. Une saisie garde son identifiant jusqu'à la réponse du
 * serveur : la renvoyer après une coupure ne crée jamais de doublon.
 */
class FileSaisies(
    private val dao: MutationDao,
    private val chiffreur: Chiffreur,
    private val horloge: Horloge,
    private val nouvelId: () -> String = { UUID.randomUUID().toString() },
    private val io: CoroutineContext = Dispatchers.IO,
) {
    private val verrou = Mutex()

    fun observer(profil: ProfilSession): Flow<List<Saisie>> =
        dao.observer(profil.etablissement.id, profil.utilisateurId)
            .map { lignes -> lignes.mapNotNull(::versSaisie) }
            .flowOn(io)

    suspend fun lister(profil: ProfilSession): List<Saisie> = withContext(io) {
        dao.lister(profil.etablissement.id, profil.utilisateurId).mapNotNull(::versSaisie)
    }

    /**
     * Ajoute des saisies. Une saisie de même cible jamais envoyée est remplacée ;
     * si elle a déjà été tentée, le serveur l'a peut-être appliquée : elle reste
     * en file et la nouvelle passera après elle.
     */
    suspend fun ajouter(profil: ProfilSession, contenus: List<ContenuSaisie>) = verrou.withLock {
        withContext(io) {
            val maintenant = horloge.maintenant()
            val presentes = lister(profil).groupBy { it.contenu.cible }
            val aEffacer = mutableListOf<String>()
            val aEcrire = contenus.map { contenu ->
                val memeCible = presentes[contenu.cible].orEmpty()
                val remplacees = memeCible.filter {
                    it.statut.aTraiter || (it.statut == StatutSaisie.EnAttente && it.tentatives == 0)
                }
                aEffacer += remplacees.map(Saisie::id)
                // Reprendre une saisie en conflit, valeur du serveur sous les yeux, vaut correction.
                val version = remplacees.firstNotNullOfOrNull { it.serveur?.version }
                versEntite(
                    profil,
                    Saisie(
                        id = nouvelId(),
                        contenu = if (version != null) contenu.avecVersionBase(version) else contenu,
                        statut = StatutSaisie.EnAttente,
                        creeA = maintenant,
                    ),
                )
            }
            dao.remplacer(aEffacer, aEcrire)
        }
    }

    suspend fun enregistrer(profil: ProfilSession, saisies: List<Saisie>, reponses: Map<String, JsonElement> = emptyMap()) =
        withContext(io) { dao.ecrire(saisies.map { versEntite(profil, it, reponses[it.id]) }) }

    /**
     * L'utilisateur garde la valeur du serveur ou renonce à une saisie refusée. Pour un
     * conflit, cette valeur est renvoyée à l'identique : le serveur la reconnaît, ne
     * change rien et inscrit la décision au journal d'audit.
     */
    suspend fun accepterServeur(profil: ProfilSession, saisie: Saisie) = verrou.withLock {
        withContext(io) {
            val contenu = saisie.serveur
                ?.takeIf { saisie.statut == StatutSaisie.Conflit && it.version != null }
                ?.commeContenu(saisie.contenu)
            if (contenu == null) {
                dao.effacer(listOf(saisie.id))
            } else {
                val decision = Saisie(nouvelId(), contenu, StatutSaisie.EnAttente, horloge.maintenant())
                dao.remplacer(listOf(saisie.id), listOf(versEntite(profil, decision)))
            }
        }
    }

    /**
     * L'utilisateur maintient sa valeur, en connaissance de celle du serveur. [motif] accompagne
     * une présence : remplacer celle d'un collègue est une correction, que le journal doit expliquer.
     */
    suspend fun renvoyer(profil: ProfilSession, saisie: Saisie, motif: String? = null) = verrou.withLock {
        withContext(io) {
            val local = saisie.contenu
            val motive = if (local is ContenuSaisie.Presence && motif != null) local.copy(motif = motif) else local
            val contenu = saisie.serveur?.version?.let(motive::avecVersionBase) ?: motive
            val nouvelle = Saisie(nouvelId(), contenu, StatutSaisie.EnAttente, horloge.maintenant())
            dao.remplacer(listOf(saisie.id), listOf(versEntite(profil, nouvelle)))
        }
    }

    suspend fun reprendreInterrompues() = withContext(io) { dao.reprendreInterrompues() }

    suspend fun oublierEnvoyees(avant: Instant) =
        withContext(io) { dao.effacerEnvoyeesAvant(avant.toEpochMilli()) }

    /** Une ligne indéchiffrable ne peut plus être ni envoyée ni montrée : elle est ignorée. */
    private fun versSaisie(entite: MutationEntite): Saisie? = try {
        val serveur = entite.reponse?.let {
            JsonApi.parseToJsonElement(String(chiffreur.dechiffrer(it)))
        }
        Saisie(
            id = entite.id,
            contenu = JsonApi.decodeFromString(
                ContenuSaisie.serializer(),
                String(chiffreur.dechiffrer(entite.charge)),
            ),
            statut = StatutSaisie.depuis(entite.statut),
            creeA = Instant.ofEpochMilli(entite.creeA),
            tentatives = entite.tentatives,
            prochainEssaiA = entite.prochainEssaiA.takeIf { it > 0 }?.let(Instant::ofEpochMilli),
            erreur = entite.derniereErreur,
            serveur = lireValeurServeur(serveur),
            versionServeur = entite.versionServeur,
            envoyeeA = entite.synchroniseA?.let(Instant::ofEpochMilli),
        )
    } catch (_: GeneralSecurityException) {
        null
    } catch (_: SerializationException) {
        null
    }

    private fun versEntite(profil: ProfilSession, saisie: Saisie, reponse: JsonElement? = null) =
        MutationEntite(
            id = saisie.id,
            cleIdempotence = saisie.id,
            etablissementId = profil.etablissement.id,
            utilisateurId = profil.utilisateurId,
            type = saisie.contenu.typeMutation() ?: "attendance.submit",
            cible = saisie.contenu.cible,
            charge = chiffreur.chiffrer(
                JsonApi.encodeToString(ContenuSaisie.serializer(), saisie.contenu).toByteArray(),
            ),
            creeA = saisie.creeA.toEpochMilli(),
            statut = saisie.statut.code,
            tentatives = saisie.tentatives,
            prochainEssaiA = saisie.prochainEssaiA?.toEpochMilli() ?: 0,
            derniereErreur = saisie.erreur,
            reponse = reponse?.let { chiffreur.chiffrer(it.toString().toByteArray()) },
            versionServeur = saisie.versionServeur,
            synchroniseA = saisie.envoyeeA?.toEpochMilli(),
        )
}
