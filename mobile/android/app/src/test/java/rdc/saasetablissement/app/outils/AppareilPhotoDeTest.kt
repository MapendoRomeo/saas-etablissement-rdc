package rdc.saasetablissement.app.outils

import androidx.compose.foundation.background
import androidx.compose.foundation.layout.Box
import androidx.compose.runtime.Composable
import androidx.compose.runtime.LaunchedEffect
import androidx.compose.ui.Modifier
import androidx.compose.ui.graphics.Color
import rdc.saasetablissement.app.ui.documents.AppareilPhoto
import rdc.saasetablissement.app.ui.documents.PriseDeVue

/** Tient la place de l'objectif : [photo] rend ce qu'il aurait vu, ou tombe en panne. */
class AppareilPhotoDeTest(private val photo: () -> ByteArray) : AppareilPhoto {
    override val existe = true

    @Composable
    override fun Apercu(onPret: (PriseDeVue?) -> Unit, onPanne: () -> Unit, modifier: Modifier) {
        LaunchedEffect(Unit) { onPret(PriseDeVue { photo() }) }
        Box(modifier.background(Color.DarkGray))
    }
}
