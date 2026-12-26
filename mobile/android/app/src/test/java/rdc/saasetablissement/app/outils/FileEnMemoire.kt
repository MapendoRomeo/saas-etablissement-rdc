package rdc.saasetablissement.app.outils

import kotlinx.coroutines.flow.Flow
import kotlinx.coroutines.flow.MutableStateFlow
import kotlinx.coroutines.flow.map
import rdc.saasetablissement.app.data.local.MutationDao
import rdc.saasetablissement.app.data.local.MutationEntite
import rdc.saasetablissement.app.data.session.Chiffreur

/** Reproduit l'ordre d'insertion et la mise à jour sur place de la table SQLite. */
class MutationsEnMemoire : MutationDao {
    val lignes = MutableStateFlow<List<MutationEntite>>(emptyList())

    override fun observer(etablissement: String, utilisateur: String): Flow<List<MutationEntite>> =
        lignes.map { it.de(etablissement, utilisateur) }

    override suspend fun lister(etablissement: String, utilisateur: String) =
        lignes.value.de(etablissement, utilisateur)

    override suspend fun lire(id: String) = lignes.value.firstOrNull { it.id == id }

    override suspend fun reprendreInterrompues() {
        lignes.value = lignes.value.map { if (it.statut == "SYNCING") it.avecStatut("PENDING") else it }
    }

    override suspend fun compterNonEnvoyees() = lignes.value.count { it.statut != "SYNCED" }

    override suspend fun ecrire(mutations: List<MutationEntite>) {
        val nouvelles = lignes.value.toMutableList()
        mutations.forEach { mutation ->
            val index = nouvelles.indexOfFirst { it.id == mutation.id }
            if (index >= 0) nouvelles[index] = mutation else nouvelles += mutation
        }
        lignes.value = nouvelles
    }

    override suspend fun effacer(ids: List<String>) {
        lignes.value = lignes.value.filter { it.id !in ids }
    }

    override suspend fun effacerEnvoyeesAvant(avant: Long) {
        lignes.value = lignes.value.filterNot { it.statut == "SYNCED" && (it.synchroniseA ?: 0) < avant }
    }

    override suspend fun toutEffacer() {
        lignes.value = emptyList()
    }

    private fun List<MutationEntite>.de(etablissement: String, utilisateur: String) =
        filter { it.etablissementId == etablissement && it.utilisateurId == utilisateur }

    private fun MutationEntite.avecStatut(statut: String) = MutationEntite(
        id, cleIdempotence, etablissementId, utilisateurId, type, cible, charge, creeA, statut,
        tentatives, prochainEssaiA, derniereErreur, reponse, versionServeur, synchroniseA,
    )
}

/** Transformation réversible qui laisse voir, dans les tests, si un texte est resté en clair. */
object ChiffreurDeTest : Chiffreur {
    override fun chiffrer(clair: ByteArray) = ByteArray(clair.size) { (clair[it].toInt() xor 0x5A).toByte() }
    override fun dechiffrer(chiffre: ByteArray) = chiffrer(chiffre)
}
