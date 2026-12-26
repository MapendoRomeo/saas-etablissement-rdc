package rdc.saasetablissement.app.ui.composants

import android.graphics.BitmapFactory
import androidx.compose.foundation.Image
import androidx.compose.foundation.layout.size
import androidx.compose.foundation.shape.CircleShape
import androidx.compose.runtime.Composable
import androidx.compose.runtime.getValue
import androidx.compose.runtime.produceState
import androidx.compose.ui.Modifier
import androidx.compose.ui.draw.clip
import androidx.compose.ui.graphics.ImageBitmap
import androidx.compose.ui.graphics.asImageBitmap
import androidx.compose.ui.layout.ContentScale
import androidx.compose.ui.unit.Dp
import androidx.compose.ui.unit.dp
import androidx.lifecycle.ViewModel
import kotlinx.coroutines.Dispatchers
import kotlinx.coroutines.withContext
import rdc.saasetablissement.app.data.depots.DepotPhotos
import rdc.saasetablissement.app.ui.LocalConteneur
import rdc.saasetablissement.app.ui.modele

/** Images déjà lues par l'écran : une ligne qui y revient ne repasse pas par les initiales. Elles partent avec lui. */
class PhotosViewModel(private val photos: DepotPhotos) : ViewModel() {
    private val images = mutableMapOf<String, ImageBitmap>()

    fun dejaLue(eleveId: String, version: String): ImageBitmap? = images["$eleveId/$version"]

    suspend fun lire(eleveId: String, version: String): ImageBitmap? = dejaLue(eleveId, version)
        ?: photos.image(eleveId, version)?.let { decoder(it) }?.also { images["$eleveId/$version"] = it }

    private suspend fun decoder(octets: ByteArray): ImageBitmap? = withContext(Dispatchers.Default) {
        BitmapFactory.decodeByteArray(octets, 0, octets.size)?.asImageBitmap()
    }
}

/**
 * Photo d'un élève (FR-STD-001), facultative : sans elle, ses initiales. Son nom est toujours écrit à côté, le lecteur
 * d'écran l'ignore donc. [version] change avec la photo ; nulle, il n'en a pas.
 */
@Composable
fun PhotoEleve(
    id: String,
    nom: String,
    version: String?,
    modifier: Modifier = Modifier,
    taille: Dp = 40.dp,
    surSonAplat: Boolean = false,
) {
    val image = version?.let { photo(id, it) }
    if (image == null) {
        Initiales(nom, modifier, taille, surSonAplat)
    } else {
        Image(
            image,
            contentDescription = null,
            contentScale = ContentScale.Crop,
            modifier = modifier
                .size(taille)
                .clip(CircleShape),
        )
    }
}

@Composable
private fun photo(id: String, version: String): ImageBitmap? {
    val modele = modele("photos") { PhotosViewModel(it.photos) }
    val lue by produceState(modele.dejaLue(id, version), id, version) { value = modele.lire(id, version) }
    return lue
}

/** Version de la photo de chaque élève de la classe qui en a une. Un échec ne s'annonce pas : les initiales suffisent. */
@Composable
fun photosDeClasse(classeId: String): Map<String, String> {
    val conteneur = LocalConteneur.current
    if ("student.read" !in conteneur.session.profil?.permissions.orEmpty()) return emptyMap()
    val photos = conteneur.photos
    return lecture("photos/$classeId") { photos.deLaClasse(classeId) }.etat.valeur.orEmpty()
}
