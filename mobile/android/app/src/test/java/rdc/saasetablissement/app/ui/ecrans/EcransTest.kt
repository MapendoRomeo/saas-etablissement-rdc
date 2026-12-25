package rdc.saasetablissement.app.ui.ecrans

import android.app.Application
import android.content.Context
import android.graphics.Bitmap
import android.graphics.Canvas
import androidx.activity.ComponentActivity
import androidx.compose.runtime.CompositionLocalProvider
import androidx.compose.ui.semantics.SemanticsProperties
import androidx.compose.ui.semantics.getOrNull
import androidx.compose.ui.test.hasClickAction
import androidx.compose.ui.test.hasContentDescription
import androidx.compose.ui.test.hasSetTextAction
import androidx.compose.ui.test.hasText
import androidx.compose.ui.test.junit4.createAndroidComposeRule
import androidx.compose.ui.test.onAllNodesWithText
import androidx.compose.ui.test.onFirst
import androidx.compose.ui.test.onNodeWithContentDescription
import androidx.compose.ui.test.onNodeWithText
import androidx.compose.ui.test.performClick
import androidx.compose.ui.test.performScrollTo
import androidx.compose.ui.test.performTextInput
import androidx.test.core.app.ApplicationProvider
import androidx.work.Configuration
import androidx.work.WorkManager
import java.io.File
import java.time.Instant
import org.junit.After
import org.junit.Assert.assertNull
import org.junit.Assert.assertTrue
import org.junit.Rule
import org.junit.Test
import org.junit.runner.RunWith
import org.robolectric.RobolectricTestRunner
import org.robolectric.RuntimeEnvironment
import org.robolectric.annotation.Config
import org.robolectric.annotation.GraphicsMode
import rdc.saasetablissement.app.Conteneur
import rdc.saasetablissement.app.outils.ChiffreurDeTest
import rdc.saasetablissement.app.outils.HorlogeReglable
import rdc.saasetablissement.app.ui.LocalConteneur
import rdc.saasetablissement.app.ui.Racine
import rdc.saasetablissement.app.ui.theme.SaasEtablissementTheme

/**
 * Parcourt l'application entière au-dessus d'un serveur simulé : chaque écran
 * doit s'afficher, rester utilisable au doigt et au lecteur d'écran. Les images
 * produites dans `build/captures` servent à la recette visuelle.
 */
@RunWith(RobolectricTestRunner::class)
@GraphicsMode(GraphicsMode.Mode.NATIVE)
@Config(sdk = [34], application = Application::class, qualifiers = "w360dp-h740dp-xhdpi")
class EcransTest {
    @get:Rule
    val regle = createAndroidComposeRule<ComponentActivity>()

    private val contexte = ApplicationProvider.getApplicationContext<Context>()
    private lateinit var serveur: ServeurDeDemonstration
    private lateinit var conteneur: Conteneur

    @After
    fun fermer() {
        contexte.deleteDatabase("saas-etablissement.db")
    }

    private fun lancer(role: String = "ENSEIGNANT") {
        // androidx.startup l'initialise dans l'application, pas sous Robolectric.
        if (!WorkManager.isInitialized()) WorkManager.initialize(contexte, Configuration.Builder().build())
        serveur = ServeurDeDemonstration(role)
        conteneur = Conteneur(
            contexte = contexte,
            moteurHttp = serveur.moteur,
            urlApi = "https://api.test",
            // Vendredi 16 octobre 2026, 07 h 41 à Kinshasa.
            horloge = HorlogeReglable(Instant.parse("2026-10-16T06:41:00Z")),
            chiffreurSession = ChiffreurDeTest,
        )
        regle.setContent {
            SaasEtablissementTheme {
                CompositionLocalProvider(LocalConteneur provides conteneur) { Racine() }
            }
        }
        kotlinx.coroutines.runBlocking { conteneur.session.demarrer() }
    }

    private fun connecter(role: String) {
        lancer(role)
        attendre("Se connecter")
        regle.onAllNodes(hasSetTextAction())[0].performTextInput("jean@ecole.cd")
        regle.onAllNodes(hasSetTextAction())[1].performTextInput("mot-de-passe-de-test")
        regle.onAllNodes(hasText("Se connecter") and hasClickAction()).onFirst().performScrollTo().performClick()
    }

    private fun attendre(texte: String) = regle.waitUntil(15_000) {
        regle.onAllNodesWithText(texte, substring = true).fetchSemanticsNodes().isNotEmpty()
    }

    private fun toucher(texte: String) {
        attendre(texte)
        regle.onAllNodes(hasText(texte, substring = true) and hasClickAction()).onFirst().performClick()
        regle.waitForIdle()
    }

    private fun retour() {
        regle.onNodeWithContentDescription("Retour").performClick()
        regle.waitForIdle()
    }

    /** Enregistre l'image puis contrôle libellés et tailles des éléments actionnables. */
    private fun controler(nom: String) {
        regle.waitForIdle()
        val vue = regle.activity.window.decorView
        val image = Bitmap.createBitmap(vue.width, vue.height, Bitmap.Config.ARGB_8888)
        regle.runOnUiThread { vue.draw(Canvas(image)) }
        File("build/captures").apply { mkdirs() }.resolve("$nom.png").outputStream().use {
            image.compress(Bitmap.CompressFormat.PNG, 100, it)
        }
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

    @Test
    fun `la connexion explique ses erreurs et propose la recuperation`() {
        lancer()
        attendre("Mot de passe oublié")
        controler("connexion")

        regle.onAllNodes(hasText("Se connecter") and hasClickAction()).onFirst().performClick()
        attendre("Indiquez une adresse e-mail valide")
        controler("connexion-erreur")

        toucher("Mot de passe oublié")
        attendre("Envoyer le lien")
        controler("mot-de-passe-oublie")
    }

    @Test
    fun `l'enseignant fait l'appel et saisit ses notes`() {
        connecter("ENSEIGNANT")
        attendre("Faire l'appel")
        attendre("Mathématiques")
        controler("enseignant-accueil")

        toucher("Présences")
        attendre("1re Électronique A")
        controler("enseignant-presences")
        toucher("1re Électronique A")
        attendre("ILUNGA MUTOMBO Marie")
        controler("enseignant-appel-vide")
        toucher("Tout présent")
        regle.onAllNodes(hasContentDescription("Absent")).onFirst().performClick()
        attendre("Ajouter un motif")
        controler("enseignant-appel")
        toucher("Enregistrer l'appel")
        attendre("Aujourd'hui")

        toucher("Notes")
        toucher("Interrogation 2")
        attendre("MUKENDI KABEYA Jean")
        controler("enseignant-notes")

        retour()
        toucher("Classes")
        toucher("2e Commerciale")
        attendre("Élèves")
        controler("enseignant-classe")
    }

    @Test
    fun `hors ligne, l'appel reste possible et les saisies restent visibles`() {
        connecter("ENSEIGNANT")
        attendre("Faire l'appel")
        toucher("Présences")
        toucher("1re Électronique A")
        attendre("ILUNGA MUTOMBO Marie")
        serveur.enLigne = false
        toucher("Tout présent")
        toucher("Enregistrer l'appel")

        attendre("à envoyer")
        controler("enseignant-hors-ligne")
        toucher("Voir")
        attendre("Tout synchroniser")
        controler("synchronisation")
    }

    @Test
    fun `le parent suit la scolarite et les paiements de ses enfants`() {
        connecter("PARENT")
        attendre("Dernier bulletin")
        attendre("70,5")
        attendre("Solde à payer")
        controler("parent-accueil")

        toucher("Assiduité")
        attendre("Absent")
        controler("parent-absences")
        retour()

        toucher("Enfants")
        attendre("Mukendi Ilunga Grâce")
        controler("parent-enfants")
        toucher("Mukendi Kabeya Jean")
        toucher("Notes")
        attendre("Interrogation 1")
        controler("parent-notes")

        toucher("Paiements")
        attendre("FAC-2026-00031")
        attendre("Avoirs déduits : 200,00")
        attendre("Remise déjà comprise : 150,00")
        attendre("Avoir déduit : 200,00")
        controler("parent-paiements")

        toucher("Notifications")
        attendre("Réunion des parents")
        controler("parent-notifications")
        toucher("Bulletin publié")
        attendre("Mukendi Kabeya Jean")
        attendre("1re période")
        controler("parent-bulletins")
        retour()

        toucher("Profil")
        attendre("Se déconnecter")
        controler("parent-profil")
    }

    @Test
    fun `le parent ouvre un document de son enfant et rien n'en reste`() {
        connecter("PARENT")
        toucher("Enfants")
        attendre("Mukendi Ilunga Grâce")
        toucher("Mukendi Kabeya Jean")
        attendre("Année scolaire")
        controler("parent-enfant")
        toucher("Emploi du temps")
        attendre("Mathématiques")
        controler("parent-emploi-du-temps")
        retour()
        toucher("Documents")
        attendre("Règlement intérieur")
        attendre("Indisponible")
        controler("parent-documents")

        toucher("Photo de classe")
        regle.waitUntil(15_000) {
            regle.onAllNodes(hasContentDescription("Photo de classe")).fetchSemanticsNodes().isNotEmpty()
        }
        controler("parent-document-image")
        assertNull("jeton envoyé au stockage", serveur.lecturesStockage.single().headers["Authorization"])
        assertTrue("la visionneuse lit une copie", copies().isNotEmpty())
        retour()
        regle.waitUntil(15_000) { copies().isEmpty() }

        toucher("Liste des fournitures")
        attendre("Choisir une application")
        controler("parent-document-autre")
        retour()
        regle.waitUntil(15_000) { copies().isEmpty() }
    }

    private fun copies(): List<File> = conteneur.dossierDocuments.walk().filter(File::isFile).toList()

    @Test
    @Config(qualifiers = "w360dp-h740dp-night-xhdpi")
    fun `le theme sombre couvre les ecrans principaux`() {
        connecter("PARENT")
        attendre("Dernier bulletin")
        attendre("70,5")
        controler("sombre-parent-accueil")
        toucher("Paiements")
        attendre("FAC-2026-00031")
        controler("sombre-parent-paiements")
    }

    @Test
    fun `les grandes tailles de texte gardent toutes les commandes`() {
        RuntimeEnvironment.setFontScale(2f)
        connecter("ENSEIGNANT")
        attendre("Faire l'appel")
        controler("grand-texte-accueil")
        toucher("Présences")
        toucher("1re Électronique A")
        attendre("ILUNGA MUTOMBO Marie")
        controler("grand-texte-appel")
        regle.onNodeWithText("Enregistrer l'appel").assertExists()
    }

    @Test
    fun `les grandes tailles de texte gardent l'espace des familles`() {
        RuntimeEnvironment.setFontScale(2f)
        connecter("PARENT")
        attendre("Prochain cours")
        controler("grand-texte-parent-accueil")
        toucher("Enfants")
        attendre("Mukendi Kabeya Jean")
        controler("grand-texte-parent-enfants")
        toucher("Paiements")
        attendre("Solde à payer")
        controler("grand-texte-parent-paiements")
    }

    @Test
    @Config(qualifiers = "w840dp-h900dp-xhdpi")
    fun `une tablette affiche un rail de navigation`() {
        connecter("ENSEIGNANT")
        attendre("Faire l'appel")
        controler("tablette-accueil")
        toucher("Présences")
        toucher("1re Électronique A")
        attendre("ILUNGA MUTOMBO Marie")
        attendre("Justifié")
        controler("tablette-appel")
    }
}
