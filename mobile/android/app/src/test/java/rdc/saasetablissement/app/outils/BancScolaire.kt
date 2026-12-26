package rdc.saasetablissement.app.outils

import io.ktor.client.engine.mock.MockRequestHandleScope
import io.ktor.client.request.HttpRequestData
import io.ktor.client.request.HttpResponseData
import kotlinx.coroutines.flow.Flow
import kotlinx.coroutines.flow.MutableStateFlow
import kotlinx.coroutines.flow.map
import kotlinx.coroutines.test.TestDispatcher
import rdc.saasetablissement.app.data.depots.DepotDocuments
import rdc.saasetablissement.app.data.depots.DepotPhotos
import rdc.saasetablissement.app.data.depots.DepotScolarite
import rdc.saasetablissement.app.data.depots.Lecteur
import rdc.saasetablissement.app.data.local.CacheLocal
import rdc.saasetablissement.app.data.local.DocumentDao
import rdc.saasetablissement.app.data.local.DocumentEntite
import rdc.saasetablissement.app.data.reseau.ApiAuthentifiee
import rdc.saasetablissement.app.data.session.ApiAuth
import rdc.saasetablissement.app.data.session.DepotSession
import rdc.saasetablissement.app.data.session.ProprietaireLocal
import rdc.saasetablissement.app.data.session.SessionEnregistree
import rdc.saasetablissement.app.data.synchro.CopieHorsLigne
import rdc.saasetablissement.app.data.synchro.FileSaisies
import rdc.saasetablissement.app.domain.modele.Etablissement
import rdc.saasetablissement.app.domain.modele.ProfilSession

class DocumentsEnMemoire : DocumentDao {
    val lignes = MutableStateFlow<List<DocumentEntite>>(emptyList())

    /** Ce qui arrive pendant une écriture : une déconnexion, par exemple. */
    var pendantEcriture: suspend () -> Unit = {}

    override suspend fun lire(etablissement: String, utilisateur: String, cle: String) =
        lignes.value.firstOrNull { it.etablissementId == etablissement && it.utilisateurId == utilisateur && it.cle == cle }

    override fun observer(etablissement: String, utilisateur: String, cle: String): Flow<DocumentEntite?> =
        lignes.map { lire(etablissement, utilisateur, cle) }

    override suspend fun ecrire(document: DocumentEntite) {
        pendantEcriture()
        lignes.value = lignes.value.filterNot {
            it.etablissementId == document.etablissementId && it.utilisateurId == document.utilisateurId && it.cle == document.cle
        } + document
    }

    override suspend fun confirmer(etablissement: String, utilisateur: String, cle: String, recuA: Long) {
        lire(etablissement, utilisateur, cle)?.let {
            ecrire(DocumentEntite(etablissement, utilisateur, cle, it.contenu, recuA, it.empreinte))
        }
    }

    override suspend fun effacerEntre(etablissement: String, utilisateur: String, debut: String, fin: String) {
        lignes.value = lignes.value.filterNot {
            it.etablissementId == etablissement && it.utilisateurId == utilisateur && it.cle >= debut && it.cle < fin
        }
    }

    override suspend fun toutEffacer() {
        lignes.value = emptyList()
    }
}

/** Assemble la couche de données réelle au-dessus d'un serveur simulé et de tables en mémoire. */
class BancScolaire(
    repartiteur: TestDispatcher,
    permissions: Set<String> = PERMISSIONS_ENSEIGNANT,
    roles: List<String> = listOf("ENSEIGNANT"),
    reponse: suspend MockRequestHandleScope.(HttpRequestData) -> HttpResponseData,
) {
    val horloge = HorlogeReglable()
    val documents = DocumentsEnMemoire()
    val mutations = MutationsEnMemoire()
    val profil = ProfilSession(
        "u1", "jean@ecole.cd", Etablissement("t1", "École Lumière", "m1"),
        roles = roles, permissions = permissions, droitsConnus = true,
    )

    val serveur = ServeurSimule { requete ->
        if (requete.url.encodedPath.endsWith("/auth/refresh")) json(sessionOuverte("a1", "r2")) else reponse(requete)
    }

    val session = DepotSession(
        ApiAuth(serveur.client),
        StockageEnMemoire(
            SessionEnregistree("r1", profil),
            ProprietaireLocal("u1", "t1", "j***@ecole.cd"),
        ),
        DonneesEnMemoire(),
        horloge,
        repartiteur,
    )
    private val api = ApiAuthentifiee(serveur.client, session)
    private val cache = CacheLocal(documents, ChiffreurDeTest, horloge)
    private val lecteur = Lecteur(api, cache, { session.profil }, repartiteur)
    val copie = CopieHorsLigne(api, cache, { session.profil }, horloge, repartiteur)

    val scolarite = DepotScolarite(lecteur, api, session, copie)
    val depotDocuments = DepotDocuments(api, horloge)
    val photos = DepotPhotos(api, lecteur, cache, { session.profil }, repartiteur)
    val file = FileSaisies(mutations, ChiffreurDeTest, horloge, io = repartiteur)

    fun cheminsMetier(): List<String> = serveur.chemins().filterNot { it.contains("/auth/") }

    companion object {
        val PERMISSIONS_ENSEIGNANT = setOf(
            "academic.class.read", "attendance.read", "attendance.create", "attendance.update",
            "grade.read", "grade.create", "timetable.read", "student.read",
        )
    }
}
