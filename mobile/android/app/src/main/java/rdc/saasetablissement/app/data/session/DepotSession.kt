package rdc.saasetablissement.app.data.session

import kotlin.coroutines.CoroutineContext
import kotlinx.coroutines.Dispatchers
import kotlinx.coroutines.NonCancellable
import kotlinx.coroutines.flow.MutableStateFlow
import kotlinx.coroutines.flow.StateFlow
import kotlinx.coroutines.flow.asStateFlow
import kotlinx.coroutines.sync.Mutex
import kotlinx.coroutines.sync.withLock
import kotlinx.coroutines.withContext
import rdc.saasetablissement.app.data.reseau.ErreurApi
import rdc.saasetablissement.app.data.reseau.FournisseurJeton
import rdc.saasetablissement.app.data.reseau.sessionRefusee
import rdc.saasetablissement.app.domain.Horloge
import rdc.saasetablissement.app.domain.modele.AppareilConnecte
import rdc.saasetablissement.app.domain.modele.CleMfa
import rdc.saasetablissement.app.domain.modele.EtatSession
import rdc.saasetablissement.app.domain.modele.ProfilSession
import rdc.saasetablissement.app.domain.modele.SaisiesConservees
import rdc.saasetablissement.app.domain.modele.SuiteConnexion
import rdc.saasetablissement.app.domain.modele.masquerCourriel

/** Données métier présentes sur l'appareil, vues par la session qui en commande la purge. */
interface DonneesLocales {
    /** Efface tout, saisies non envoyées comprises. */
    suspend fun toutEffacer()

    /** Efface les données consultées ; garde les saisies que le serveur n'a pas reçues. */
    suspend fun effacerCache()

    suspend fun nombreSaisiesNonEnvoyees(): Int
}

/**
 * Session de l'utilisateur : connexion, rotation des jetons et purge.
 *
 * Le serveur révoque toute la session si un jeton de rafraîchissement est
 * présenté deux fois. Les rafraîchissements passent donc un par un, ne sont
 * jamais annulés en cours de route, et le nouveau jeton est écrit sur disque
 * avant d'être utilisé.
 */
class DepotSession(
    private val api: ApiAuth,
    private val stockage: StockageSession,
    private val donnees: DonneesLocales,
    private val horloge: Horloge,
    private val io: CoroutineContext = Dispatchers.IO,
) : FournisseurJeton {

    private class JetonAcces(val valeur: String, val valableJusqua: Long)

    private val verrou = Mutex()

    @Volatile
    private var acces: JetonAcces? = null

    private val _etat = MutableStateFlow<EtatSession>(EtatSession.Chargement)
    val etat: StateFlow<EtatSession> = _etat.asStateFlow()

    val profil: ProfilSession?
        get() = (_etat.value as? EtatSession.Ouverte)?.profil

    /** Connexions et changements d'école depuis le démarrage : distingue deux sessions d'un même compte. */
    @Volatile
    var ouvertures = 0
        private set

    /** Rouvre la session enregistrée, sans réseau : l'application doit démarrer hors ligne. */
    suspend fun demarrer() = withContext(io) {
        if (_etat.value != EtatSession.Chargement) return@withContext
        val enregistree = stockage.lire()
        _etat.value = if (enregistree != null) {
            EtatSession.Ouverte(enregistree.profil)
        } else {
            EtatSession.Fermee(saisies = saisiesConservees())
        }
    }

    suspend fun connecter(courriel: String, motDePasse: String): SuiteConnexion =
        suite(api.connecter(courriel.trim(), motDePasse))

    suspend fun verifierCode(ticket: String, code: String): SuiteConnexion =
        suite(api.verifierCode(ticket, code))

    suspend fun verifierCodeSecours(ticket: String, code: String): SuiteConnexion =
        suite(api.verifierCodeSecours(ticket, code))

    suspend fun preparerMfa(ticket: String): CleMfa = api.preparerMfa(ticket)

    /**
     * Les codes de secours ne sont communiqués qu'une fois : ils sont rendus à
     * l'écran avant l'ouverture de la session, que [terminer] déclenche ensuite.
     */
    suspend fun confirmerMfa(ticket: String, code: String): Pair<List<String>, ReponseConnexion> {
        val reponse = api.confirmerMfa(ticket, code)
        return reponse.codesSecours to reponse
    }

    suspend fun terminer(reponse: ReponseConnexion): SuiteConnexion = suite(reponse)

    suspend fun choisirEtablissement(ticket: String, etablissementId: String): SuiteConnexion =
        suite(api.choisirEtablissement(ticket, etablissementId))

    suspend fun demanderReinitialisation(courriel: String) =
        api.demanderReinitialisation(courriel.trim())

    /** Le serveur ferme l'ancienne session : la bascule purge toutes les données locales. */
    suspend fun changerEtablissement(etablissementId: String) {
        val jeton = jetonValide()
        verrou.withLock {
            withContext(NonCancellable) { ouvrir(api.changerEtablissement(jeton, etablissementId)) }
        }
    }

    suspend fun appareils(): List<AppareilConnecte> = avecJeton(api::appareils)

    suspend fun revoquerAppareil(id: String) = avecJeton { api.revoquerAppareil(it, id) }

    suspend fun revoquerAutresAppareils() = avecJeton(api::revoquerAutresAppareils)

    suspend fun confirmerIdentite(code: String, action: String): String =
        avecJeton { api.confirmerIdentite(it, code, action) }

    /** [preuve] : exigée d'un compte qui a un second facteur. Rend le nombre d'appareils déconnectés. */
    suspend fun changerMotDePasse(actuel: String, nouveau: String, preuve: String? = null): Int =
        avecJeton { api.changerMotDePasse(it, actuel, nouveau, preuve) }

    /**
     * Efface d'abord les données de l'appareil, puis prévient le serveur. Rend
     * `false` si celui-ci n'a pas pu être joint : la session y reste alors
     * ouverte jusqu'à son échéance ou sa révocation depuis un autre appareil.
     */
    suspend fun deconnecter(): Boolean = withContext(NonCancellable) {
        val jetonCourant: String?
        val jetonRafraichissement: String?
        verrou.withLock {
            jetonCourant = acces?.takeIf(::encoreValable)?.valeur
            acces = null
            // L'état change avant la purge : aucune lecture en cours ne réécrit ensuite.
            _etat.value = EtatSession.Fermee()
            jetonRafraichissement = withContext(io) {
                val enregistree = stockage.lire()
                stockage.effacer()
                stockage.ecrireProprietaire(null)
                donnees.toutEffacer()
                enregistree?.jetonRafraichissement
            }
        }
        try {
            val jeton = jetonCourant ?: jetonRafraichissement?.let { api.rafraichir(it).jetonAcces }
            jeton?.let { api.deconnecter(it) }
            true
        } catch (erreur: ErreurApi) {
            // Un refus signifie que la session n'existait déjà plus côté serveur.
            erreur is ErreurApi.Refus && !erreur.estTemporaire
        }
    }

    /** Met à jour le profil affiché (nom, rôles, permissions) sans toucher aux jetons. */
    suspend fun mettreAJourProfil(transformer: (ProfilSession) -> ProfilSession) = verrou.withLock {
        val ouverte = _etat.value as? EtatSession.Ouverte ?: return@withLock
        val profil = transformer(ouverte.profil)
        if (profil == ouverte.profil) return@withLock
        withContext(io) { stockage.lire()?.let { stockage.ecrire(it.copy(profil = profil)) } }
        _etat.value = EtatSession.Ouverte(profil)
    }

    override suspend fun jetonValide(): String {
        acces?.takeIf(::encoreValable)?.let { return it.valeur }
        return verrou.withLock {
            acces?.takeIf(::encoreValable)?.valeur ?: rafraichir()
        }
    }

    override suspend fun renouveler(jetonRefuse: String): String = verrou.withLock {
        acces?.takeIf { it.valeur != jetonRefuse && encoreValable(it) }?.valeur ?: rafraichir()
    }

    override suspend fun sessionRefusee() = verrou.withLock { interrompre() }

    private fun encoreValable(jeton: JetonAcces) = horloge.ecoule() < jeton.valableJusqua

    private suspend fun <T> avecJeton(appel: suspend (String) -> T): T {
        val jeton = jetonValide()
        return try {
            appel(jeton)
        } catch (erreur: ErreurApi.Refus) {
            // Un code refusé répond aussi 401 : le redonner compterait un second essai.
            if (!erreur.sessionRefusee) throw erreur
            appel(renouveler(jeton))
        }
    }

    /** À appeler verrou pris. */
    private suspend fun rafraichir(): String = withContext(NonCancellable) {
        val enregistree = withContext(io) { stockage.lire() }
        if (enregistree == null) {
            interrompre()
            throw ErreurApi.SessionTerminee()
        }
        val reponse = try {
            api.rafraichir(enregistree.jetonRafraichissement)
        } catch (erreur: ErreurApi.Refus) {
            if (erreur.estTemporaire) throw erreur
            interrompre()
            throw ErreurApi.SessionTerminee()
        }
        val profil = enregistree.profil.copy(
            etablissement = reponse.etablissement ?: enregistree.profil.etablissement,
            appartenances = reponse.appartenances.ifEmpty { enregistree.profil.appartenances },
        )
        installer(reponse, profil)
    }

    private suspend fun suite(reponse: ReponseConnexion): SuiteConnexion = when {
        reponse.mfaRequis -> SuiteConnexion.SecondFacteur(reponse.ticketMfa.attendu())
        reponse.activationMfaRequise ->
            SuiteConnexion.ActivationMfa(reponse.ticketActivationMfa.attendu())
        reponse.selectionRequise -> SuiteConnexion.ChoixEtablissement(
            ticket = reponse.ticketSelection.attendu(),
            etablissements = reponse.appartenances,
        )
        else -> verrou.withLock {
            withContext(NonCancellable) { SuiteConnexion.Terminee(ouvrir(reponse)) }
        }
    }

    /** Ouvre une nouvelle session ; les données d'un autre compte ou établissement sont effacées. */
    private suspend fun ouvrir(reponse: ReponseConnexion): ProfilSession {
        val profil = ProfilSession(
            utilisateurId = reponse.utilisateurId,
            courriel = reponse.courriel,
            etablissement = reponse.etablissement.attendu(),
            appartenances = reponse.appartenances,
        )
        withContext(io) {
            val proprietaire = ProprietaireLocal(
                utilisateurId = profil.utilisateurId,
                etablissementId = profil.etablissement.id,
                courrielMasque = masquerCourriel(profil.courriel),
            )
            if (stockage.lireProprietaire() != proprietaire) {
                donnees.toutEffacer()
                stockage.ecrireProprietaire(proprietaire)
            }
        }
        ouvertures++
        installer(reponse, profil)
        return profil
    }

    private suspend fun installer(reponse: ReponseConnexion, profil: ProfilSession): String {
        val jeton = reponse.jetonAcces.attendu()
        withContext(io) {
            stockage.ecrire(SessionEnregistree(reponse.jetonRafraichissement.attendu(), profil))
        }
        acces = JetonAcces(
            valeur = jeton,
            valableJusqua = horloge.ecoule() + reponse.dureeAcces * 1000 - MARGE_EXPIRATION_MS,
        )
        _etat.value = EtatSession.Ouverte(profil)
        return jeton
    }

    /**
     * Le serveur répond de la même façon à une révocation, une expiration ou un
     * rafraîchissement dont la réponse s'est perdue. Les données consultées sont
     * effacées dans tous les cas ; seules les saisies non envoyées restent,
     * chiffrées, jusqu'à la reconnexion du même compte.
     */
    private suspend fun interrompre() = withContext(NonCancellable) {
        acces = null
        withContext(io) {
            _etat.value = EtatSession.Fermee(interrompue = true, saisies = saisiesConservees())
            stockage.effacer()
            donnees.effacerCache()
        }
    }

    private suspend fun saisiesConservees(): SaisiesConservees? {
        val nombre = donnees.nombreSaisiesNonEnvoyees()
        val proprietaire = stockage.lireProprietaire()
        return if (nombre > 0 && proprietaire != null) {
            SaisiesConservees(proprietaire.courrielMasque, nombre)
        } else {
            null
        }
    }

    private companion object {
        const val MARGE_EXPIRATION_MS = 45_000L
    }
}
