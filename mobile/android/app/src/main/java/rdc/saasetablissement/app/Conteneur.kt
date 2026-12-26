package rdc.saasetablissement.app

import android.content.Context
import io.ktor.client.engine.HttpClientEngine
import java.io.File
import kotlinx.coroutines.CoroutineScope
import kotlinx.coroutines.Dispatchers
import kotlinx.coroutines.SupervisorJob
import kotlinx.coroutines.flow.MutableSharedFlow
import kotlinx.coroutines.flow.MutableStateFlow
import kotlinx.coroutines.flow.combine
import kotlinx.coroutines.launch
import rdc.saasetablissement.app.data.appareil.AutorisationNotifications
import rdc.saasetablissement.app.data.appareil.ChoixEspace
import rdc.saasetablissement.app.data.appareil.EtatReseau
import rdc.saasetablissement.app.data.appareil.HorlogeSysteme
import rdc.saasetablissement.app.data.appareil.InscriptionTelephone
import rdc.saasetablissement.app.data.appareil.MessagesTelephone
import rdc.saasetablissement.app.data.appareil.ServicePush
import rdc.saasetablissement.app.data.appareil.VerrouLocal
import rdc.saasetablissement.app.data.appareil.agentUtilisateur
import rdc.saasetablissement.app.data.appareil.modeleAppareil
import rdc.saasetablissement.app.data.appareil.servicePush
import rdc.saasetablissement.app.data.depots.DepotDocuments
import rdc.saasetablissement.app.data.depots.DepotPhotos
import rdc.saasetablissement.app.data.depots.DepotScolarite
import rdc.saasetablissement.app.data.depots.Lecteur
import rdc.saasetablissement.app.data.local.BaseLocale
import rdc.saasetablissement.app.data.local.CacheLocal
import rdc.saasetablissement.app.data.reseau.ApiAuthentifiee
import rdc.saasetablissement.app.data.reseau.ClientApi
import rdc.saasetablissement.app.data.reseau.moteurOkHttp
import rdc.saasetablissement.app.data.session.ApiAuth
import rdc.saasetablissement.app.data.session.Chiffreur
import rdc.saasetablissement.app.data.session.ChiffreurAesGcm
import rdc.saasetablissement.app.data.session.CleDonneesLocales
import rdc.saasetablissement.app.data.session.CleKeystore
import rdc.saasetablissement.app.data.session.DepotSession
import rdc.saasetablissement.app.data.session.DonneesLocales
import rdc.saasetablissement.app.data.session.StockageSessionChiffre
import rdc.saasetablissement.app.data.synchro.CopieHorsLigne
import rdc.saasetablissement.app.data.synchro.FileSaisies
import rdc.saasetablissement.app.data.synchro.MoteurSynchro
import rdc.saasetablissement.app.data.synchro.PlanificateurSynchro
import rdc.saasetablissement.app.domain.Horloge
import rdc.saasetablissement.app.ui.documents.AppareilPhoto
import rdc.saasetablissement.app.ui.documents.AppareilPhotoDuTelephone

/**
 * Assemblage des dépendances, à la main : l'application est assez petite pour
 * se passer d'un moteur d'injection. Les tests remplacent le réseau, l'heure,
 * l'appareil photo et Keystore, absents de la JVM.
 */
class Conteneur(
    contexte: Context,
    moteurHttp: HttpClientEngine = moteurOkHttp(),
    urlApi: String = BuildConfig.URL_API,
    val horloge: Horloge = HorlogeSysteme,
    chiffreurSession: Chiffreur = ChiffreurAesGcm(CleKeystore("saas_etablissement_v1")::obtenir),
    val push: ServicePush = servicePush(contexte),
    val appareilPhoto: AppareilPhoto = AppareilPhotoDuTelephone(contexte),
) {
    val portee = CoroutineScope(SupervisorJob() + Dispatchers.Default)

    private val coffre = contexte.getSharedPreferences("coffre", Context.MODE_PRIVATE)
    private val cleDonnees = CleDonneesLocales(chiffreurSession, coffre)
    private val chiffreurDonnees = ChiffreurAesGcm(cleDonnees::obtenir)

    private val base = BaseLocale.ouvrir(contexte)
    private val client = ClientApi(urlApi, moteurHttp, agentUtilisateur())

    private val preferences = contexte.getSharedPreferences("preferences", Context.MODE_PRIVATE)

    val reseau = EtatReseau(contexte)
    val verrou = VerrouLocal(preferences, horloge)
    val choixEspace = ChoixEspace(preferences)
    val autorisation = AutorisationNotifications(contexte, preferences)
    val messages = MessagesTelephone(contexte)

    val session: DepotSession = DepotSession(
        api = ApiAuth(client),
        stockage = StockageSessionChiffre(chiffreurSession, coffre),
        donnees = object : DonneesLocales {
            override suspend fun toutEffacer() {
                base.documents().toutEffacer()
                base.mutations().toutEffacer()
                // Sans sa clé, un reliquat éventuel sur le disque est illisible.
                cleDonnees.detruire()
                dossierDocuments.deleteRecursively()
                // Une autre personne ne doit pas trouver ces messages ; la même, qui change d'école, si.
                if (session.profil == null) messages.toutRetirer()
            }

            override suspend fun effacerCache() {
                base.documents().toutEffacer()
                dossierDocuments.deleteRecursively()
            }

            override suspend fun nombreSaisiesNonEnvoyees(): Int =
                base.mutations().compterNonEnvoyees()
        },
        horloge = horloge,
    )

    private val api = ApiAuthentifiee(client, session)
    private val cache = CacheLocal(base.documents(), chiffreurDonnees, horloge)

    private val lecteur = Lecteur(api, cache, { session.profil })
    private val copie = CopieHorsLigne(api, cache, { session.profil }, horloge)

    val scolarite = DepotScolarite(lecteur, api, session, copie)
    val documents = DepotDocuments(api, horloge)
    val photos = DepotPhotos(api, lecteur, cache, { session.profil })
    val saisies = FileSaisies(base.mutations(), chiffreurDonnees, horloge)
    val synchro = MoteurSynchro(saisies, api, { session.profil }, horloge)
    val planificateur = PlanificateurSynchro(contexte)
    val telephone = InscriptionTelephone(push, api, session, { autorisation.accordee }, modeleAppareil())

    /** Enfant suivi dans l'espace famille, partagé entre ses onglets. */
    val enfantChoisi = MutableStateFlow<String?>(null)

    /** Message touché sur le téléphone, gardé jusqu'à ce qu'une session puisse l'ouvrir. */
    val messageTouche = MutableStateFlow<String?>(null)

    /** Un message est arrivé, ou vient d'être lu : la liste et le compteur affichés se relisent. */
    val notificationsChangees = MutableSharedFlow<Unit>(extraBufferCapacity = 1)

    /** Un document vient d'être ajouté, ou son analyse de finir : les listes ouvertes se relisent. */
    val documentsChanges = MutableSharedFlow<Unit>(extraBufferCapacity = 1)

    val dossierDocuments = File(contexte.cacheDir, "documents")

    init {
        // Un arrêt brutal pendant une lecture a pu laisser un document : rien ne survit à un redémarrage.
        dossierDocuments.deleteRecursively()
        if (push.disponible) {
            messages.preparerCanaux()
            // Connexion, changement d'école, déconnexion, retour du réseau : chacun peut changer l'inscription.
            portee.launch { combine(session.etat, reseau.connecte) { _, _ -> }.collect { telephone.accorder() } }
        }
    }

    @Volatile
    var auPremierPlan = false

    /** Envoie tout de suite si possible ; sinon Android s'en charge au retour du réseau. */
    fun demanderSynchro(tout: Boolean = false) {
        planificateur.planifier()
        portee.launch { synchro.synchroniser(tout) }
    }

    /** Déconnexion demandée : la personne suivante n'hérite pas du message que celle-ci allait lire. */
    fun deconnecter() {
        messageTouche.value = null
        portee.launch { session.deconnecter() }
    }

    suspend fun saisiesATraiter(): Int =
        session.profil?.let { profil -> saisies.lister(profil).count { it.statut.aTraiter } } ?: 0
}
