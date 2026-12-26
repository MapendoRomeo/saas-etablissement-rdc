package rdc.saasetablissement.app.data.local

import android.content.Context
import androidx.room.ColumnInfo
import androidx.room.Dao
import androidx.room.Database
import androidx.room.Entity
import androidx.room.Index
import androidx.room.PrimaryKey
import androidx.room.Query
import androidx.room.Room
import androidx.room.RoomDatabase
import androidx.room.Transaction
import androidx.room.Upsert
import kotlinx.coroutines.flow.Flow

/** Réponse de l'API conservée pour la lecture hors ligne ; [contenu] est chiffré. */
@Entity(tableName = "documents", primaryKeys = ["etablissement_id", "utilisateur_id", "cle"])
class DocumentEntite(
    @ColumnInfo(name = "etablissement_id") val etablissementId: String,
    @ColumnInfo(name = "utilisateur_id") val utilisateurId: String,
    val cle: String,
    val contenu: ByteArray,
    @ColumnInfo(name = "recu_a") val recuA: Long,
    /** `ETag` de la réponse, pour ne pas la retélécharger à l'identique. */
    val empreinte: String? = null,
)

/**
 * Saisie à transmettre au serveur (architecture § 10.2). [charge] et [reponse]
 * sont chiffrés : une note ou une absence n'apparaît jamais en clair sur le disque.
 */
@Entity(
    tableName = "mutations",
    indices = [
        Index("etablissement_id", "utilisateur_id", "statut"),
        Index("etablissement_id", "utilisateur_id", "cible"),
    ],
)
class MutationEntite(
    @PrimaryKey val id: String,
    @ColumnInfo(name = "cle_idempotence") val cleIdempotence: String,
    @ColumnInfo(name = "etablissement_id") val etablissementId: String,
    @ColumnInfo(name = "utilisateur_id") val utilisateurId: String,
    val type: String,
    /** Objet modifié (évaluation et élève, séance…) : une seule saisie en attente par cible. */
    val cible: String,
    val charge: ByteArray,
    @ColumnInfo(name = "cree_a") val creeA: Long,
    val statut: String,
    val tentatives: Int = 0,
    @ColumnInfo(name = "prochain_essai_a") val prochainEssaiA: Long = 0,
    /** Code stable de l'API, jamais un message ni une valeur métier. */
    @ColumnInfo(name = "derniere_erreur") val derniereErreur: String? = null,
    val reponse: ByteArray? = null,
    /** Version attribuée par le serveur, base de la prochaine modification. */
    @ColumnInfo(name = "version_serveur") val versionServeur: Long? = null,
    @ColumnInfo(name = "synchronise_a") val synchroniseA: Long? = null,
)

@Dao
interface DocumentDao {
    @Query(
        "SELECT * FROM documents WHERE etablissement_id = :etablissement " +
            "AND utilisateur_id = :utilisateur AND cle = :cle",
    )
    suspend fun lire(etablissement: String, utilisateur: String, cle: String): DocumentEntite?

    @Query(
        "SELECT * FROM documents WHERE etablissement_id = :etablissement " +
            "AND utilisateur_id = :utilisateur AND cle = :cle",
    )
    fun observer(etablissement: String, utilisateur: String, cle: String): Flow<DocumentEntite?>

    @Upsert
    suspend fun ecrire(document: DocumentEntite)

    @Query(
        "UPDATE documents SET recu_a = :recuA WHERE etablissement_id = :etablissement " +
            "AND utilisateur_id = :utilisateur AND cle = :cle",
    )
    suspend fun confirmer(etablissement: String, utilisateur: String, cle: String, recuA: Long)

    /** Efface les clés de [debut] compris à [fin] exclue, dans l'ordre alphabétique. */
    @Query(
        "DELETE FROM documents WHERE etablissement_id = :etablissement " +
            "AND utilisateur_id = :utilisateur AND cle >= :debut AND cle < :fin",
    )
    suspend fun effacerEntre(etablissement: String, utilisateur: String, debut: String, fin: String)

    @Query("DELETE FROM documents")
    suspend fun toutEffacer()
}

@Dao
interface MutationDao {
    @Query(
        "SELECT * FROM mutations WHERE etablissement_id = :etablissement " +
            "AND utilisateur_id = :utilisateur ORDER BY rowid",
    )
    fun observer(etablissement: String, utilisateur: String): Flow<List<MutationEntite>>

    @Query(
        "SELECT * FROM mutations WHERE etablissement_id = :etablissement " +
            "AND utilisateur_id = :utilisateur ORDER BY rowid",
    )
    suspend fun lister(etablissement: String, utilisateur: String): List<MutationEntite>

    @Query("SELECT * FROM mutations WHERE id = :id")
    suspend fun lire(id: String): MutationEntite?

    @Query("UPDATE mutations SET statut = 'PENDING' WHERE statut = 'SYNCING'")
    suspend fun reprendreInterrompues()

    @Query("SELECT COUNT(*) FROM mutations WHERE statut != 'SYNCED'")
    suspend fun compterNonEnvoyees(): Int

    @Upsert
    suspend fun ecrire(mutations: List<MutationEntite>)

    @Query("DELETE FROM mutations WHERE id IN (:ids)")
    suspend fun effacer(ids: List<String>)

    /** Une feuille s'enregistre en entier ou pas du tout. */
    @Transaction
    suspend fun remplacer(aEffacer: List<String>, aEcrire: List<MutationEntite>) {
        effacer(aEffacer)
        ecrire(aEcrire)
    }

    @Query("DELETE FROM mutations WHERE statut = 'SYNCED' AND synchronise_a < :avant")
    suspend fun effacerEnvoyeesAvant(avant: Long)

    @Query("DELETE FROM mutations")
    suspend fun toutEffacer()
}

@Database(
    entities = [DocumentEntite::class, MutationEntite::class],
    version = 1,
    exportSchema = true,
)
abstract class BaseLocale : RoomDatabase() {
    abstract fun documents(): DocumentDao
    abstract fun mutations(): MutationDao

    companion object {
        fun ouvrir(contexte: Context): BaseLocale =
            Room.databaseBuilder(contexte, BaseLocale::class.java, "saas-etablissement.db").build()
    }
}
