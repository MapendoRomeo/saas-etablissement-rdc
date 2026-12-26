package rdc.saasetablissement.app.ui.ecrans

import android.Manifest.permission.POST_NOTIFICATIONS
import android.app.Application
import android.content.Context
import android.content.pm.PackageManager.PERMISSION_GRANTED
import android.database.sqlite.SQLiteDatabase
import android.graphics.Bitmap
import android.graphics.Canvas
import androidx.activity.ComponentActivity
import androidx.compose.runtime.CompositionLocalProvider
import androidx.compose.ui.semantics.SemanticsProperties
import androidx.compose.ui.semantics.getOrNull
import androidx.compose.ui.test.hasClickAction
import androidx.compose.ui.test.hasContentDescription
import androidx.compose.ui.test.hasScrollToNodeAction
import androidx.compose.ui.test.hasSetTextAction
import androidx.compose.ui.test.hasText
import androidx.compose.ui.test.junit4.createAndroidComposeRule
import androidx.compose.ui.test.onAllNodesWithText
import androidx.compose.ui.test.onFirst
import androidx.compose.ui.test.onNodeWithContentDescription
import androidx.compose.ui.test.onNodeWithText
import androidx.compose.ui.test.performClick
import androidx.compose.ui.test.performScrollTo
import androidx.compose.ui.test.performScrollToNode
import androidx.compose.ui.test.performTextInput
import androidx.test.core.app.ApplicationProvider
import androidx.work.Configuration
import androidx.work.WorkManager
import io.ktor.client.engine.mock.MockRequestHandleScope
import io.ktor.client.request.HttpRequestData
import io.ktor.client.request.HttpResponseData
import java.io.File
import java.time.Instant
import org.junit.After
import org.junit.Assert.assertEquals
import org.junit.Assert.assertTrue
import org.junit.Rule
import org.robolectric.Shadows.shadowOf
import rdc.saasetablissement.app.Conteneur
import rdc.saasetablissement.app.data.appareil.PushAbsent
import rdc.saasetablissement.app.data.appareil.ServicePush
import rdc.saasetablissement.app.outils.ChiffreurDeTest
import rdc.saasetablissement.app.outils.HorlogeReglable
import rdc.saasetablissement.app.outils.motsCoupes
import rdc.saasetablissement.app.outils.textesEntiers
import rdc.saasetablissement.app.ui.LocalConteneur
import rdc.saasetablissement.app.ui.Racine
import rdc.saasetablissement.app.ui.documents.AppareilPhoto
import rdc.saasetablissement.app.ui.documents.AppareilPhotoDuTelephone
import rdc.saasetablissement.app.ui.theme.SaasEtablissementTheme

/**
 * L'application entière au-dessus d'un serveur simulé, et les gestes d'une personne : toucher, écrire, défiler.
 * [controler] exige de chaque écran des mots entiers, un nom et 48 dp pour tout ce qui se touche ; l'image produite
 * dans `build/captures` sert à la recette visuelle.
 */
abstract class BancEcrans {
    @get:Rule
    val regle = createAndroidComposeRule<ComponentActivity>()

    protected val contexte = ApplicationProvider.getApplicationContext<Context>()
    protected lateinit var serveur: ServeurDeDemonstration
    protected lateinit var conteneur: Conteneur

    /** Google, quand le test suppose une application construite avec ses réglages Firebase. */
    protected var push: ServicePush = PushAbsent
    protected var supplement: suspend MockRequestHandleScope.(HttpRequestData) -> HttpResponseData? = { null }

    /** L'objectif du téléphone, que la JVM n'a pas. */
    protected var appareilPhoto: AppareilPhoto? = null

    /** Vendredi 16 octobre 2026, 07 h 41 à Kinshasa. */
    protected val horloge = HorlogeReglable(Instant.parse("2026-10-16T06:41:00Z"))

    @After
    fun fermer() {
        contexte.deleteDatabase("saas-etablissement.db")
    }

    protected fun lancer(role: String = "ENSEIGNANT", modules: List<String>? = null, tuteur: Boolean = role == "PARENT") {
        // androidx.startup l'initialise dans l'application, pas sous Robolectric.
        if (!WorkManager.isInitialized()) WorkManager.initialize(contexte, Configuration.Builder().build())
        serveur = ServeurDeDemonstration(role, modules, tuteur)
        serveur.supplement = supplement
        conteneur = Conteneur(
            contexte = contexte,
            moteurHttp = serveur.moteur,
            urlApi = "https://api.test",
            horloge = horloge,
            chiffreurSession = ChiffreurDeTest,
            push = push,
            appareilPhoto = appareilPhoto ?: AppareilPhotoDuTelephone(contexte),
        )
        regle.setContent {
            SaasEtablissementTheme {
                CompositionLocalProvider(LocalConteneur provides conteneur) { Racine() }
            }
        }
        kotlinx.coroutines.runBlocking { conteneur.session.demarrer() }
    }

    protected fun connecter(role: String, modules: List<String>? = null, tuteur: Boolean = role == "PARENT") {
        lancer(role, modules, tuteur)
        seConnecter()
    }

    protected fun seConnecter() {
        attendre("Se connecter")
        regle.onAllNodes(hasSetTextAction())[0].performTextInput("jean@ecole.cd")
        regle.onAllNodes(hasSetTextAction())[1].performTextInput("mot-de-passe-de-test")
        regle.onAllNodes(hasText("Se connecter") and hasClickAction()).onFirst().performScrollTo().performClick()
    }

    protected fun attendre(texte: String) = regle.waitUntil(15_000) {
        regle.onAllNodesWithText(texte, substring = true).fetchSemanticsNodes().isNotEmpty()
    }

    /** Une condition sur le serveur seul ne fait pas avancer l'application : l'attente la fait tourner. */
    protected fun attendreQue(condition: () -> Boolean) = regle.waitUntil(15_000) {
        regle.waitForIdle()
        condition()
    }

    protected fun toucher(texte: String) {
        attendre(texte)
        regle.onAllNodes(hasText(texte, substring = true) and hasClickAction()).onFirst().performClick()
        regle.waitForIdle()
    }

    /** Pour un élément d'une page défilante, qui peut commencer hors de l'écran. */
    protected fun toucherPlusBas(texte: String) {
        attendre(texte)
        regle.onAllNodes(hasText(texte, substring = true) and hasClickAction()).onFirst().performScrollTo().performClick()
        regle.waitForIdle()
    }

    /** Une liste ne compose que ce qui est à l'écran : elle défile jusqu'au texte cherché. */
    protected fun defilerVers(texte: String) {
        regle.onAllNodes(hasScrollToNodeAction()).onFirst().performScrollToNode(hasText(texte, substring = true))
        regle.waitForIdle()
    }

    protected fun attendreImage(description: String) = regle.waitUntil(15_000) {
        regle.onAllNodes(hasContentDescription(description)).fetchSemanticsNodes().isNotEmpty()
    }

    protected fun retour() {
        regle.onNodeWithContentDescription("Retour").performClick()
        regle.waitForIdle()
    }

    /** La barre du haut, sur une ligne, peut abréger [texte] : il doit alors se lire en entier ailleurs. */
    protected fun lisibleEnEntier(texte: String) {
        regle.waitForIdle()
        assertTrue("« $texte » n'est écrit en entier nulle part", texte in regle.textesEntiers())
    }

    /** Enregistre l'image puis contrôle les mots coupés, les libellés et les tailles des éléments actionnables. */
    protected fun controler(nom: String) {
        regle.waitForIdle()
        val vue = regle.activity.window.decorView
        val image = Bitmap.createBitmap(vue.width, vue.height, Bitmap.Config.ARGB_8888)
        regle.runOnUiThread { vue.draw(Canvas(image)) }
        File("build/captures").apply { mkdirs() }.resolve("$nom.png").outputStream().use {
            image.compress(Bitmap.CompressFormat.PNG, 100, it)
        }
        assertEquals("$nom : mots coupés en deux", emptyList<String>(), regle.motsCoupes())
        val minimum = 48 * contexte.resources.displayMetrics.density - 1
        regle.onAllNodes(hasClickAction()).fetchSemanticsNodes().forEach { noeud ->
            // Un élément rogné par le défilement serait mesuré sur sa seule partie visible.
            val visible = noeud.boundsInRoot
            if (visible.height < noeud.size.height - 1 || visible.width < noeud.size.width - 1) return@forEach
            val config = noeud.config
            val libelle = config.getOrNull(SemanticsProperties.ContentDescription).orEmpty() +
                config.getOrNull(SemanticsProperties.Text).orEmpty().map { it.text } +
                listOfNotNull(config.getOrNull(SemanticsProperties.EditableText)?.text)
            assertTrue("$nom : élément actionnable sans libellé", libelle.any(String::isNotBlank))
            val cible = noeud.touchBoundsInRoot
            assertTrue("$nom : « $libelle » mesure $cible", cible.height >= minimum && cible.width >= minimum)
        }
    }

    protected fun champ(libelle: String) = regle.onNode(hasSetTextAction() and hasContentDescription(libelle))

    protected fun absents(vararg textes: String) = textes.forEach { regle.onNodeWithText(it).assertDoesNotExist() }

    /** Réponses gardées dans la base locale pour les adresses contenant [morceau]. */
    protected fun copiesDe(morceau: String): Int =
        SQLiteDatabase.openDatabase(contexte.getDatabasePath("saas-etablissement.db").path, null, SQLiteDatabase.OPEN_READONLY).use { base ->
            base.rawQuery("SELECT count(*) FROM documents WHERE cle LIKE ?", arrayOf("%$morceau%")).use {
                it.moveToFirst()
                it.getInt(0)
            }
        }

    protected fun copies(): List<File> = conteneur.dossierDocuments.walk().filter(File::isFile).toList()

    /** La question d'Android est posée : la personne répond. */
    protected fun repondreAAndroid(reponse: Int, permission: String = POST_NOTIFICATIONS) {
        val question = shadowOf(regle.activity).lastRequestedPermission
        assertEquals(listOf(permission), question.requestedPermissions.toList())
        if (reponse == PERMISSION_GRANTED) shadowOf(contexte as Application).grantPermissions(permission)
        regle.runOnUiThread {
            @Suppress("DEPRECATION")
            regle.activity.onRequestPermissionsResult(question.requestCode, question.requestedPermissions, intArrayOf(reponse))
        }
        regle.waitForIdle()
    }
}
