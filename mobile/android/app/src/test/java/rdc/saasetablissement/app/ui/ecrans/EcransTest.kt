package rdc.saasetablissement.app.ui.ecrans

import android.app.Application
import android.content.Context
import android.database.sqlite.SQLiteDatabase
import android.graphics.Bitmap
import android.graphics.Canvas
import androidx.activity.ComponentActivity
import androidx.compose.runtime.CompositionLocalProvider
import androidx.compose.ui.semantics.SemanticsProperties
import androidx.compose.ui.semantics.getOrNull
import androidx.compose.ui.test.assertCountEquals
import androidx.compose.ui.test.assertIsDisplayed
import androidx.compose.ui.test.assertIsOff
import androidx.compose.ui.test.assertIsOn
import androidx.compose.ui.test.hasClickAction
import androidx.compose.ui.test.hasContentDescription
import androidx.compose.ui.test.hasScrollToNodeAction
import androidx.compose.ui.test.hasSetTextAction
import androidx.compose.ui.test.hasText
import androidx.compose.ui.test.isToggleable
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
import java.io.File
import java.time.Instant
import org.junit.After
import org.junit.Assert.assertEquals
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
import rdc.saasetablissement.app.outils.motsCoupes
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

    /** Pour un élément d'une page défilante, qui peut commencer hors de l'écran. */
    private fun toucherPlusBas(texte: String) {
        attendre(texte)
        regle.onAllNodes(hasText(texte, substring = true) and hasClickAction()).onFirst().performScrollTo().performClick()
        regle.waitForIdle()
    }

    /** Une liste ne compose que ce qui est à l'écran : elle défile jusqu'au texte cherché. */
    private fun defilerVers(texte: String) {
        regle.onAllNodes(hasScrollToNodeAction()).onFirst().performScrollToNode(hasText(texte, substring = true))
        regle.waitForIdle()
    }

    private fun attendreImage(description: String) = regle.waitUntil(15_000) {
        regle.onAllNodes(hasContentDescription(description)).fetchSemanticsNodes().isNotEmpty()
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
        File("build/captures/mots-coupes.txt").appendText("$nom ${regle.motsCoupes()}\n")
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
        defilerVers("Échéance 2")
        attendre("Échéancier accordé")
        attendre("En retard depuis le 10/10/2026")
        controler("parent-echeancier")
        defilerVers("sur tous les frais")
        attendre("25\u00A0% sur Minerval")
        attendre("Accordée le 25 septembre 2026")
        attendre("Refusée le 1er octobre 2026")
        assertTrue("une demande en attente ne se montre pas", regle.onAllNodesWithText("Bourse demandée", substring = true).fetchSemanticsNodes().isEmpty())
        controler("parent-remises")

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
        regle.onNodeWithText("Mes fiches de paie").assertDoesNotExist()
        toucherPlusBas("Choisir ce que je reçois")
        attendre("Absence d'un élève")
        controler("parent-preferences")
    }

    @Test
    fun `la direction traite un justificatif et consulte les notes d'une classe`() {
        connecter("DIRECTEUR")
        attendre("1 à traiter")
        attendre("1re Électronique A")
        controler("direction-presences")
        toucher("Justificatifs d'absence")
        attendre("12/10/2026 au 14/10/2026")
        controler("direction-justificatifs")
        toucher("ILUNGA MUTOMBO Marie")
        attendre("Certificat médical de trois jours")
        controler("direction-justificatif")
        toucherPlusBas("Refuser")
        attendre("Indiquez pourquoi le justificatif est refusé")
        controler("direction-refus-sans-raison")
        assertTrue("un refus sans raison ne part pas", serveur.ecritures.isEmpty())
        toucherPlusBas("Voir la pièce jointe")
        attendreImage("Pièce du justificatif")
        retour()
        serveur.enLigne = false
        toucherPlusBas("Accepter le justificatif")
        attendre("Le serveur est injoignable")
        // La page a défilé jusqu'aux boutons : l'échec doit se lire là où l'on vient de toucher.
        regle.onNodeWithText("Le serveur est injoignable", substring = true).assertIsDisplayed()
        controler("direction-decision-sans-reseau")
        serveur.enLigne = true
        toucherPlusBas("Accepter le justificatif")
        attendre("2\u00A0absences justifiées")
        attendre("Aucun justificatif à traiter")
        controler("direction-justificatif-traite")
        assertEquals("""POST /attendance/justifications/j1/review {"status":"accepted"}""", serveur.ecritures.single())
        retour()
        attendre("Aucun à traiter")

        toucher("Classes")
        toucher("1re Électronique A")
        toucher("Notes")
        attendre("Aucun enseignant")
        controler("direction-notes-matieres")
        toucher("Mathématiques")
        attendre("1re période")
        controler("direction-notes-evaluations")
        toucher("Interrogation 2")
        attendre("pas encore publiées")
        attendre("Manquante")
        controler("direction-notes")
        regle.onAllNodes(hasSetTextAction()).assertCountEquals(0)
    }

    @Test
    fun `le personnel lit ses fiches de paie en ligne et choisit ses notifications`() {
        connecter("ENSEIGNANT")
        toucher("Plus")
        attendre("Mes fiches de paie")
        controler("personnel-plus")
        toucherPlusBas("Mes fiches de paie")
        attendre("Septembre 2026")
        attendre("1\u00A0250\u00A0000\u00A0CDF")
        attendre("En attente de versement")
        controler("personnel-fiches-de-paie")
        assertEquals("fiche de paie gardée sur l'appareil", 0, copiesDe("payroll"))
        assertTrue("les autres lectures le sont", copiesDe("timetable") > 0)
        toucher("Septembre 2026")
        attendre("Accès refusé")
        assertEquals("""POST /downloads {"path":"/api/v1/payroll/payslips/fp2/pdf"}""", serveur.ecritures.single())
        retour()

        retour()
        serveur.enLigne = false
        toucherPlusBas("Mes fiches de paie")
        attendre("Vos fiches de paie ne sont pas gardées sur ce téléphone")
        controler("personnel-fiches-hors-ligne")
        retour()
        serveur.enLigne = true

        toucherPlusBas("Choisir ce que je reçois")
        attendre("Toujours")
        controler("personnel-preferences")
        toucher("E-mail")
        val absence = hasText("Absence d'un élève", substring = true) and isToggleable()
        regle.onNode(absence).assertIsOn().performClick()
        regle.waitUntil(15_000) { serveur.ecritures.size == 2 }
        assertEquals(
            """PUT /notifications/preferences {"items":[{"notification_type":"attendance.absence","email":false}]}""",
            serveur.ecritures.last(),
        )
        regle.waitForIdle()
        regle.onNode(absence).assertIsOff()
    }

    /** Réponses gardées dans la base locale pour les adresses contenant [morceau]. */
    private fun copiesDe(morceau: String): Int =
        SQLiteDatabase.openDatabase(contexte.getDatabasePath("saas-etablissement.db").path, null, SQLiteDatabase.OPEN_READONLY).use { base ->
            base.rawQuery("SELECT count(*) FROM documents WHERE cle LIKE ?", arrayOf("%$morceau%")).use {
                it.moveToFirst()
                it.getInt(0)
            }
        }

    @Test
    @Config(qualifiers = "w360dp-h740dp-night-xhdpi")
    fun `les ecrans du personnel tiennent en sombre et en grand texte`() {
        RuntimeEnvironment.setFontScale(2f)
        connecter("DIRECTEUR")
        attendre("1 à traiter")
        controler("sombre-grand-texte-presences")
        toucher("Justificatifs d'absence")
        toucher("ILUNGA MUTOMBO Marie")
        attendre("Certificat médical de trois jours")
        controler("sombre-grand-texte-justificatif")
        regle.onAllNodes(hasText("Accepter le justificatif") and hasClickAction()).onFirst().performScrollTo()
        controler("sombre-grand-texte-decision")
        retour()
        retour()

        toucher("Plus")
        toucherPlusBas("Mes fiches de paie")
        attendre("Septembre 2026")
        controler("sombre-grand-texte-fiches")
        // Le montant passe sous le mois au lieu de l'écraser : le mois tient sur une ligne ou deux.
        val mois = regle.onNodeWithText("Septembre 2026", useUnmergedTree = true).fetchSemanticsNode().boundsInRoot
        assertTrue("le mois garde sa largeur : $mois", mois.width > contexte.resources.displayMetrics.widthPixels / 2)
        retour()
        toucherPlusBas("Choisir ce que je reçois")
        attendre("Absence d'un élève")
        controler("sombre-grand-texte-preferences")
    }

    @Test
    fun `la direction lit les notes d'une classe en grand texte`() {
        RuntimeEnvironment.setFontScale(2f)
        connecter("DIRECTEUR")
        toucher("Classes")
        toucher("1re Électronique A")
        controler("grand-texte-classe")
        toucher("Notes")
        attendre("Aucun enseignant")
        controler("grand-texte-notes-matieres")
        toucher("Mathématiques")
        attendre("1re période")
        controler("grand-texte-notes-evaluations")
        toucher("Interrogation 2")
        attendre("pas encore publiées")
        controler("grand-texte-notes")
    }

    @Test
    fun `un texte un peu agrandi garde les montants lisibles`() {
        RuntimeEnvironment.setFontScale(1.3f)
        connecter("ENSEIGNANT")
        toucher("Plus")
        toucherPlusBas("Mes fiches de paie")
        attendre("Septembre 2026")
        controler("texte-130-fiches")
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
        attendreImage("Photo de classe")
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

    @Test
    fun `un PDF s'ouvre par son lien signe et un droit retire entre-temps s'explique`() {
        connecter("PARENT")
        toucher("Paiements")
        attendre("FAC-2026-00031")
        defilerVers("REC-2026-00020")
        toucher("REC-2026-00020")
        attendre("Accès refusé")
        controler("parent-document-refuse")
        assertEquals("""POST /downloads {"path":"/api/v1/finance/receipts/r1/pdf"}""", serveur.ecritures.single())
        assertNull("jeton de session joint au lien", serveur.lecturesSignees.single().headers["Authorization"])
        assertTrue("rien n'est écrit sur l'appareil", copies().isEmpty())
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
        defilerVers("sur tous les frais")
        controler("sombre-parent-remises")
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
        defilerVers("Échéance 2")
        controler("grand-texte-parent-echeancier")
        defilerVers("sur tous les frais")
        controler("grand-texte-parent-remises")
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
