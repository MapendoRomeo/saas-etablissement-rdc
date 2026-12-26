package rdc.saasetablissement.app.ui.documents

import android.annotation.SuppressLint
import android.content.Context
import android.content.pm.PackageManager
import android.graphics.ImageFormat
import android.hardware.camera2.CameraAccessException
import android.hardware.camera2.CameraCaptureSession
import android.hardware.camera2.CameraCharacteristics
import android.hardware.camera2.CameraDevice
import android.hardware.camera2.CameraManager
import android.hardware.camera2.CameraMetadata
import android.hardware.camera2.CaptureFailure
import android.hardware.camera2.CaptureRequest
import android.hardware.camera2.CaptureResult
import android.hardware.camera2.TotalCaptureResult
import android.media.ImageReader
import android.os.Handler
import android.os.Looper
import android.util.Size
import android.view.OrientationEventListener
import android.view.Surface
import android.view.SurfaceHolder
import android.view.SurfaceView
import androidx.compose.foundation.layout.Box
import androidx.compose.foundation.layout.aspectRatio
import androidx.compose.runtime.Composable
import androidx.compose.runtime.DisposableEffect
import androidx.compose.runtime.LaunchedEffect
import androidx.compose.runtime.getValue
import androidx.compose.runtime.mutableStateOf
import androidx.compose.runtime.remember
import androidx.compose.runtime.rememberUpdatedState
import androidx.compose.runtime.setValue
import androidx.compose.ui.Alignment
import androidx.compose.ui.Modifier
import androidx.compose.ui.platform.LocalContext
import androidx.compose.ui.platform.LocalView
import androidx.compose.ui.viewinterop.AndroidView
import java.io.IOException
import kotlin.coroutines.resume
import kotlin.coroutines.resumeWithException
import kotlin.math.abs
import kotlinx.coroutines.CancellableContinuation
import kotlinx.coroutines.CancellationException
import kotlinx.coroutines.CompletableDeferred
import kotlinx.coroutines.suspendCancellableCoroutine
import kotlinx.coroutines.withTimeoutOrNull
import rdc.saasetablissement.app.BuildConfig

/**
 * Appareil photo du téléphone, ouvert dans l'application et non dans celle du fabricant : la photo d'un papier ne
 * passe ni par la galerie ni par un fichier, et le lieu n'y est pas inscrit. Un petit téléphone n'arrête pas non plus
 * l'application pour faire place à une autre.
 */
interface AppareilPhoto {
    val existe: Boolean

    /**
     * Ce que voit l'objectif. [onPret] reçoit de quoi photographier, puis nul quand l'objectif se ferme ; [onPanne] :
     * il ne s'ouvre pas, ou une autre application l'a pris.
     */
    @Composable
    fun Apercu(onPret: (PriseDeVue?) -> Unit, onPanne: () -> Unit, modifier: Modifier)
}

/** Prend une photo et la rend en JPEG, en mémoire ; `IOException` si elle n'a pas pu l'être. */
fun interface PriseDeVue {
    suspend fun photographier(): ByteArray
}

class AppareilPhotoDuTelephone(contexte: Context) : AppareilPhoto {
    private val gestionnaire = contexte.getSystemService(CameraManager::class.java)

    override val existe = contexte.packageManager.hasSystemFeature(PackageManager.FEATURE_CAMERA_ANY)

    @Composable
    override fun Apercu(onPret: (PriseDeVue?) -> Unit, onPanne: () -> Unit, modifier: Modifier) {
        val pret by rememberUpdatedState(onPret)
        val panne by rememberUpdatedState(onPanne)
        val objectif = remember { Objectif.choisir(gestionnaire) }
        if (objectif == null) {
            LaunchedEffect(Unit) { panne() }
            return
        }
        val ecran = LocalView.current.display?.rotation ?: Surface.ROTATION_0
        val contexte = LocalContext.current
        val sens = remember { SensDuTelephone(contexte, ecran) }
        DisposableEffect(sens) {
            sens.enable()
            onDispose(sens::disable)
        }
        var surface by remember { mutableStateOf<Surface?>(null) }
        LaunchedEffect(surface) {
            val seance = SeanceCamera(gestionnaire, objectif, surface ?: return@LaunchedEffect)
            try {
                seance.ouvrir()
                pret(PriseDeVue { seance.photographier(objectif.redressement(sens.degres)) })
                seance.perdue.await()
                panne()
            } catch (_: IOException) {
                panne()
            } finally {
                pret(null)
                seance.fermer()
            }
        }
        Box(modifier, contentAlignment = Alignment.Center) {
            AndroidView(
                factory = {
                    SurfaceView(it).apply {
                        // La protection de la fenêtre contre les captures ne couvre pas toujours cette surface.
                        setSecure(!BuildConfig.DEBUG)
                        holder.setFixedSize(objectif.apercu.width, objectif.apercu.height)
                        holder.addCallback(
                            object : SurfaceHolder.Callback {
                                override fun surfaceCreated(holder: SurfaceHolder) = Unit

                                // Appelée au moins une fois après la création, une fois la taille appliquée.
                                override fun surfaceChanged(holder: SurfaceHolder, format: Int, largeur: Int, hauteur: Int) {
                                    surface = holder.surface
                                }

                                override fun surfaceDestroyed(holder: SurfaceHolder) {
                                    surface = null
                                }
                            },
                        )
                    }
                },
                // Le système tourne l'image pour l'écran, mais l'étire si la vue n'a pas ses proportions.
                modifier = Modifier.aspectRatio(objectif.proportions(ecran)),
            )
        }
    }
}

/** Sens dans lequel la personne tient le téléphone, même si l'écran ne tourne pas ; posé à plat, le dernier connu. */
private class SensDuTelephone(contexte: Context, ecran: Int) : OrientationEventListener(contexte) {
    var degres = (360 - ecran * 90) % 360
        private set

    override fun onOrientationChanged(orientation: Int) {
        if (orientation != ORIENTATION_UNKNOWN) degres = (orientation + 45) / 90 * 90 % 360
    }
}

/** L'objectif du dos, et les tailles retenues pour l'aperçu et la photo. */
private class Objectif(
    val id: String,
    val apercu: Size,
    val photo: Size,
    val miseAuPoint: Int,
    private val capteur: Int,
    private val devant: Boolean,
) {
    /** Rotation à noter dans la photo pour qu'elle se lise droite. */
    fun redressement(telephone: Int): Int = (capteur + (if (devant) -telephone else telephone) + 360) % 360

    /** Le capteur est couché dans la plupart des téléphones : l'aperçu se montre alors debout. */
    fun proportions(ecran: Int): Float {
        val couche = (capteur - ecran * 90) % 180 != 0
        return if (couche) apercu.height.toFloat() / apercu.width else apercu.width.toFloat() / apercu.height
    }

    companion object {
        /** Nul si le téléphone n'a pas d'objectif utilisable. */
        fun choisir(gestionnaire: CameraManager): Objectif? = try {
            val connus = gestionnaire.cameraIdList.map { it to gestionnaire.getCameraCharacteristics(it) }
            val dos = connus.firstOrNull { (_, traits) -> traits[CameraCharacteristics.LENS_FACING] == CameraMetadata.LENS_FACING_BACK }
            (dos ?: connus.firstOrNull())?.let { (id, traits) -> decrire(id, traits) }
        } catch (_: CameraAccessException) {
            null
        } catch (_: IllegalArgumentException) {
            null
        }

        private fun decrire(id: String, traits: CameraCharacteristics): Objectif? {
            val formats = traits[CameraCharacteristics.SCALER_STREAM_CONFIGURATION_MAP] ?: return null
            // Une feuille A4 remplit mieux une photo 4:3 qu'une photo large.
            val photos = formats.getOutputSizes(ImageFormat.JPEG).orEmpty().sortedBy(::surfaceDe)
                .let { toutes -> toutes.filter { abs(rapport(it) - 4f / 3) < 0.02f }.ifEmpty { toutes } }
            val photo = photos.firstOrNull { maxOf(it.width, it.height) >= COTE_PHOTO_PX } ?: photos.lastOrNull() ?: return null
            // Le même cadre que la photo : ce que l'on voit est ce qui part.
            val apercu = formats.getOutputSizes(SurfaceHolder::class.java).orEmpty()
                .filter { maxOf(it.width, it.height) <= COTE_APERCU_PX }
                .minWithOrNull(compareBy({ abs(rapport(it) - rapport(photo)) }, { -surfaceDe(it) })) ?: return null
            val modes = traits[CameraCharacteristics.CONTROL_AF_AVAILABLE_MODES] ?: intArrayOf()
            return Objectif(
                id = id,
                apercu = apercu,
                photo = photo,
                miseAuPoint = listOf(CameraMetadata.CONTROL_AF_MODE_CONTINUOUS_PICTURE, CameraMetadata.CONTROL_AF_MODE_AUTO)
                    .firstOrNull { it in modes } ?: CameraMetadata.CONTROL_AF_MODE_OFF,
                capteur = traits[CameraCharacteristics.SENSOR_ORIENTATION] ?: 90,
                devant = traits[CameraCharacteristics.LENS_FACING] == CameraMetadata.LENS_FACING_FRONT,
            )
        }

        private fun rapport(taille: Size) = maxOf(taille.width, taille.height).toFloat() / minOf(taille.width, taille.height)

        private fun surfaceDe(taille: Size) = taille.width.toLong() * taille.height
    }
}

/** L'objectif ouvert : l'aperçu tourne, puis une photo part. Les réponses arrivent sur le fil principal. */
private class SeanceCamera(
    private val gestionnaire: CameraManager,
    private val objectif: Objectif,
    private val surface: Surface,
) {
    private val fil = Handler(Looper.getMainLooper())
    private val lecteur = ImageReader.newInstance(objectif.photo.width, objectif.photo.height, ImageFormat.JPEG, 1)
    private var camera: CameraDevice? = null
    private lateinit var seance: CameraCaptureSession
    private lateinit var vue: CaptureRequest.Builder

    /** Aboutit quand une autre application, ou une panne, a pris l'objectif. */
    val perdue = CompletableDeferred<Unit>()

    suspend fun ouvrir() = sansPanne {
        val ouverte = ouvrirCamera()
        camera = ouverte
        seance = ouvrirSeance(ouverte)
        vue = ouverte.createCaptureRequest(CameraDevice.TEMPLATE_PREVIEW).apply {
            addTarget(surface)
            set(CaptureRequest.CONTROL_AF_MODE, objectif.miseAuPoint)
        }
        seance.setRepeatingRequest(vue.build(), null, fil)
    }

    suspend fun photographier(redressement: Int): ByteArray = sansPanne {
        withTimeoutOrNull(MISE_AU_POINT_MS) { mettreAuPoint() }
        withTimeoutOrNull(PHOTO_MS) { declencher(redressement) } ?: throw IOException("Photo sans réponse")
    }

    fun fermer() {
        camera?.close()
        camera = null
        lecteur.close()
    }

    // L'écran demande l'autorisation juste avant d'ouvrir l'aperçu.
    @SuppressLint("MissingPermission")
    private suspend fun ouvrirCamera(): CameraDevice = suspendCancellableCoroutine { suite ->
        gestionnaire.openCamera(
            objectif.id,
            object : CameraDevice.StateCallback() {
                override fun onOpened(ouverte: CameraDevice) = suite.resume(ouverte) { _, camera, _ -> camera.close() }

                override fun onDisconnected(ouverte: CameraDevice) = perdre(ouverte)

                override fun onError(ouverte: CameraDevice, erreur: Int) = perdre(ouverte)

                private fun perdre(ouverte: CameraDevice) {
                    ouverte.close()
                    suite.echouer("Appareil photo indisponible")
                    perdue.complete(Unit)
                }
            },
            fil,
        )
    }

    // Sa remplaçante demande Android 9 ; l'application accepte Android 8.
    @Suppress("DEPRECATION")
    private suspend fun ouvrirSeance(ouverte: CameraDevice): CameraCaptureSession = suspendCancellableCoroutine { suite ->
        ouverte.createCaptureSession(
            listOf(surface, lecteur.surface),
            object : CameraCaptureSession.StateCallback() {
                override fun onConfigured(prete: CameraCaptureSession) = suite.resume(prete)

                override fun onConfigureFailed(refusee: CameraCaptureSession) = suite.echouer("Aperçu refusé")
            },
            fil,
        )
    }

    /** Un papier flou ne se lit pas : la photo attend que l'objectif ait fini de chercher. */
    private suspend fun mettreAuPoint() {
        if (objectif.miseAuPoint == CameraMetadata.CONTROL_AF_MODE_OFF) return
        suspendCancellableCoroutine { suite ->
            val suivi = object : CameraCaptureSession.CaptureCallback() {
                override fun onCaptureCompleted(seance: CameraCaptureSession, demande: CaptureRequest, resultat: TotalCaptureResult) {
                    if (resultat[CaptureResult.CONTROL_AF_STATE] in MISE_AU_POINT_FINIE && suite.isActive) suite.resume(Unit)
                }
            }
            vue.set(CaptureRequest.CONTROL_AF_TRIGGER, CameraMetadata.CONTROL_AF_TRIGGER_START)
            seance.capture(vue.build(), suivi, fil)
            vue.set(CaptureRequest.CONTROL_AF_TRIGGER, CameraMetadata.CONTROL_AF_TRIGGER_IDLE)
            seance.setRepeatingRequest(vue.build(), suivi, fil)
        }
    }

    private suspend fun declencher(redressement: Int): ByteArray = suspendCancellableCoroutine { suite ->
        lecteur.setOnImageAvailableListener(
            { source ->
                val octets = source.acquireNextImage()?.use { image ->
                    val contenu = image.planes[0].buffer
                    ByteArray(contenu.remaining()).also(contenu::get)
                }
                if (octets != null && suite.isActive) suite.resume(octets)
            },
            fil,
        )
        val demande = seance.device.createCaptureRequest(CameraDevice.TEMPLATE_STILL_CAPTURE).apply {
            addTarget(lecteur.surface)
            set(CaptureRequest.CONTROL_AF_MODE, objectif.miseAuPoint)
            set(CaptureRequest.JPEG_ORIENTATION, redressement)
        }
        val suivi = object : CameraCaptureSession.CaptureCallback() {
            override fun onCaptureFailed(seance: CameraCaptureSession, demande: CaptureRequest, echec: CaptureFailure) =
                suite.echouer("Photo manquée")
        }
        seance.capture(demande.build(), suivi, fil)
    }

    private fun CancellableContinuation<*>.echouer(raison: String) {
        if (isActive) resumeWithException(IOException(raison))
    }

    /** Une panne de l'appareil photo a plusieurs visages ; l'écran n'en connaît qu'un. */
    private suspend fun <T> sansPanne(geste: suspend () -> T): T = try {
        geste()
    } catch (annulee: CancellationException) {
        throw annulee
    } catch (panne: CameraAccessException) {
        throw IOException(panne)
    } catch (panne: IllegalStateException) {
        throw IOException(panne)
    } catch (panne: IllegalArgumentException) {
        throw IOException(panne)
    } catch (panne: SecurityException) {
        throw IOException(panne)
    }

    private companion object {
        const val MISE_AU_POINT_MS = 1_500L
        const val PHOTO_MS = 10_000L
        val MISE_AU_POINT_FINIE = setOf(
            CameraMetadata.CONTROL_AF_STATE_FOCUSED_LOCKED,
            CameraMetadata.CONTROL_AF_STATE_NOT_FOCUSED_LOCKED,
        )
    }
}

/** Côté à partir duquel une photo garde le texte d'une feuille A4 ; elle est ensuite ramenée à cette taille. */
private const val COTE_PHOTO_PX = 2400
private const val COTE_APERCU_PX = 1920
