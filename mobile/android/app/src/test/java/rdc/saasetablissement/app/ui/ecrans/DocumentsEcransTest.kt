package rdc.saasetablissement.app.ui.ecrans

import android.Manifest.permission.CAMERA
import android.app.Activity
import android.app.Application
import android.content.Intent
import android.content.pm.PackageManager.PERMISSION_DENIED
import android.content.pm.PackageManager.PERMISSION_GRANTED
import android.graphics.Bitmap
import android.graphics.Canvas
import android.graphics.Color
import android.net.Uri
import android.provider.Settings
import androidx.compose.ui.test.hasClickAction
import androidx.compose.ui.test.hasText
import androidx.compose.ui.test.onFirst
import androidx.compose.ui.test.onNodeWithText
import androidx.compose.ui.test.performClick
import androidx.compose.ui.test.performScrollTo
import androidx.compose.ui.test.performTextInput
import io.ktor.client.engine.mock.respond
import io.ktor.http.HttpMethod
import java.io.File
import java.util.concurrent.atomic.AtomicInteger
import kotlinx.coroutines.CompletableDeferred
import org.junit.Assert.assertEquals
import org.junit.Assert.assertFalse
import org.junit.Assert.assertNull
import org.junit.Assert.assertTrue
import org.junit.Test
import org.junit.runner.RunWith
import org.robolectric.RobolectricTestRunner
import org.robolectric.RuntimeEnvironment
import org.robolectric.Shadows.shadowOf
import org.robolectric.annotation.Config
import org.robolectric.annotation.GraphicsMode
import rdc.saasetablissement.app.outils.AppareilPhotoDeTest
import rdc.saasetablissement.app.outils.EcoleDeDocuments
import rdc.saasetablissement.app.outils.EcoleDeDocuments.Moment
import rdc.saasetablissement.app.outils.FournisseurDeFichiers
import rdc.saasetablissement.app.outils.avecNotes
import rdc.saasetablissement.app.outils.contient
import rdc.saasetablissement.app.outils.imageAvecCoin
import rdc.saasetablissement.app.outils.imageUnie
import rdc.saasetablissement.app.outils.json
import rdc.saasetablissement.app.outils.versLeStockage

/** Les documents de l'école et la photo des élèves, sur le téléphone du personnel (UX-DOC-01, UX-DOC-02, FR-STD-001). */
@RunWith(RobolectricTestRunner::class)
@GraphicsMode(GraphicsMode.Mode.NATIVE)
@Config(sdk = [34], application = Application::class, qualifiers = "w360dp-h740dp-xhdpi")
class DocumentsEcransTest : BancEcrans() {
    private val ecole = EcoleDeDocuments()

    private fun brancherLEcole() {
        supplement = { requete -> ecole.repondre(this, requete) }
        appareilPhoto = AppareilPhotoDeTest { imageAvecCoin(1200, 900).avecNotes(orientation = 6, lieu = "KINSHASA-GPS") }
    }

    /** Fichiers écrits par l'application, hors base et préférences. */
    private fun fichiers(): Set<File> = listOf(contexte.cacheDir, contexte.filesDir)
        .flatMap { it.walk().filter(File::isFile) }.toSet()

    private fun ouvrirLaFicheDeMarie() {
        connecter("DIRECTEUR")
        attendre("1 à traiter")
        toucher("Élèves")
        toucher("ILUNGA MUTOMBO Marie")
        attendre("Assiduité")
    }

    @Test
    fun `la direction cherche un document, le filtre et l'ouvre sans rien garder`() {
        connecter("DIRECTEUR")
        attendre("1 à traiter")
        toucher("Plus")
        toucherPlusBas("Documents de l'école")
        attendre("Photo de classe")
        attendre("Classe : 1re Électronique A")
        attendre("Fichier refusé : il est endommagé ou incomplet.")
        attendre("Réservé")
        controler("documents-liste")
        assertTrue(
            "un document refusé ne s'ouvre pas",
            regle.onAllNodes(hasText("Règlement intérieur", substring = true) and hasClickAction()).fetchSemanticsNodes().isEmpty(),
        )

        toucher("Type de document")
        controler("documents-filtre")
        toucher("Pièce d'identité")
        attendreQue { serveur.lectures.any { it.startsWith("/documents?") && "category=identity" in it } }
        toucher("Rattaché à")
        // Le mot seul : la ligne d'un document dit aussi « Personnel : KALALA Grâce ».
        regle.onNode(hasText("Personnel") and hasClickAction()).performClick()
        attendreQue { serveur.lectures.any { "category=identity" in it && "owner_type=employee" in it } }
        champ("Rechercher un document ou une personne").performTextInput("acte")
        attendreQue { serveur.lectures.any { "q=acte" in it && "category=identity" in it } }
        controler("documents-recherche")

        toucher("Photo de classe")
        attendreImage("Photo de classe")
        assertTrue("la visionneuse lit une copie", copies().isNotEmpty())
        retour()
        regle.waitUntil(15_000) { copies().isEmpty() }
        // Un titre dit déjà la santé ou la situation d'un élève.
        assertEquals("liste gardée sur l'appareil", 0, copiesDe("/documents"))
    }

    @Test
    fun `un papier photographie arrive dans le dossier de l'eleve`() {
        brancherLEcole()
        ouvrirLaFicheDeMarie()
        controler("document-fiche-eleve")
        val avant = fichiers()
        assertNull("rien n'est demandé avant le geste", shadowOf(regle.activity).lastRequestedPermission)
        toucher("Ajouter un document")
        attendre("Dossier")
        controler("document-ajout-vide")
        toucher("Prendre une photo")
        repondreAAndroid(PERMISSION_GRANTED, CAMERA)
        attendre("Posez le papier à plat")
        controler("document-appareil-photo")
        toucher("Prendre la photo")
        attendreImage("Image choisie")
        controler("document-photo-prise")

        toucherPlusBas("Dossier scolaire")
        champ("Nom du document").performScrollTo()
        attendre("Dossier scolaire - ILUNGA MUTOMBO Marie")
        controler("document-ajout-rempli")
        toucher("Envoyer le document")
        attendre("Analyse en cours")
        attendre("vérifie qu'il est sans danger")
        controler("document-recu")

        val fiche = ecole.fiches.single()
        assertEquals(listOf("student", "s1", "school_record", "image/jpeg"), listOf("owner_type", "owner_id", "category", "mime_type").map(fiche::champ))
        val envoye = requireNotNull(fiche.fichier)
        assertFalse("le lieu de la prise de vue est parti", envoye.contient("KINSHASA-GPS") || envoye.contient("Exif"))
        assertEquals("la photo est restée sur l'appareil", emptySet<File>(), fichiers() - avant)

        ecole.analyser("clean", "Fichier contrôlé, prêt à être téléchargé.")
        attendre("Le document est dans le dossier")
        controler("document-disponible")
        toucher("Terminer")
        attendre("Assiduité")
    }

    @Test
    fun `l'accord refuse laisse l'image et le PDF, et dit ou changer d'avis`() {
        brancherLEcole()
        ouvrirLaFicheDeMarie()
        toucher("Ajouter un document")
        toucher("Prendre une photo")
        repondreAAndroid(PERMISSION_DENIED, CAMERA)
        attendre("Choisissez une image ou un PDF")
        controler("document-photo-refusee")
        toucher("Réglages")
        assertEquals(Settings.ACTION_APPLICATION_DETAILS_SETTINGS, shadowOf(regle.activity).nextStartedActivity.action)

        toucher("Choisir un PDF")
        choisirAilleurs(Intent.ACTION_OPEN_DOCUMENT, FournisseurDeFichiers.preter("Acte de naissance.pdf", "%PDF-1.7 acte".toByteArray()))
        attendre("Acte de naissance")
        controler("document-pdf-choisi")
        toucher("Changer de fichier")
        toucher("Choisir une image")
        choisirAilleurs(null, FournisseurDeFichiers.preter("1000012345.jpg", imageAvecCoin(900, 600)))
        attendreImage("Image choisie")
        regle.onNodeWithText("1000012345", substring = true).assertDoesNotExist()
    }

    /** L'application du téléphone qui sert à choisir un fichier rend [fichier]. */
    private fun choisirAilleurs(action: String?, fichier: Uri) {
        val demande = shadowOf(regle.activity).nextStartedActivityForResult.intent
        if (action != null) assertEquals(action, demande.action)
        regle.runOnUiThread { shadowOf(regle.activity).receiveResult(demande, Activity.RESULT_OK, Intent().setData(fichier)) }
        regle.waitForIdle()
    }

    @Test
    fun `un envoi coupe se reprend d'un geste, et ne se quitte pas sans le dire`() {
        brancherLEcole()
        ouvrirLaFicheDeMarie()
        remplirLAjout()
        ecole.couper(Moment.AvantTraitement) { it.versLeStockage && it.method == HttpMethod.Put }
        toucher("Envoyer le document")
        attendre("L'envoi s'est arrêté")
        controler("document-envoi-coupe")
        retour()
        attendre("L'envoi n'est pas terminé")
        controler("document-envoi-quitter")
        toucher("Rester ici")
        toucher("Reprendre l'envoi")
        attendre("Analyse en cours")
        assertEquals("un seul document", 1, ecole.fiches.size)

        // Un second papier pour le même élève, abandonné en route : l'école n'en garde rien.
        toucher("Ajouter un autre document")
        choisirLaPhoto()
        toucherPlusBas("Autre document")
        ecole.couper(Moment.AvantTraitement) { it.versLeStockage }
        toucher("Envoyer le document")
        attendre("L'envoi s'est arrêté")
        assertEquals(2, ecole.fiches.size)
        retour()
        toucher("Abandonner l'envoi")
        attendre("Assiduité")
        attendreQue { ecole.fiches.size == 1 }
    }

    @Test
    fun `un message touche pendant un envoi s'ouvre sans l'arreter`() {
        brancherLEcole()
        ouvrirLaFicheDeMarie()
        remplirLAjout()
        val retenu = CompletableDeferred<Unit>().also { ecole.envoiRetenu = it }
        toucher("Envoyer le document")
        attendre("Gardez cet écran ouvert")
        controler("document-envoi")
        // Un message sans page à lui ouvre l'onglet des notifications, à la place de l'écran d'envoi.
        val ordinaire = supplement
        serveur.supplement = { requete ->
            if (requete.url.encodedPath.endsWith("/notifications/m1")) json(ANNONCE) else ordinaire(requete)
        }
        conteneur.messageTouche.value = "m1"
        attendre("Réunion des parents")
        retenu.complete(Unit)
        attendreQue { ecole.fiches.single().etat == "pending" }
        toucher("Élèves")
        attendre("Analyse en cours")
    }

    private fun choisirLaPhoto() {
        toucher("Prendre une photo")
        if (shadowOf(regle.activity).lastRequestedPermission != null && contexte.checkSelfPermission(CAMERA) != PERMISSION_GRANTED) {
            repondreAAndroid(PERMISSION_GRANTED, CAMERA)
        }
        toucher("Prendre la photo")
        attendreImage("Image choisie")
    }

    private fun remplirLAjout() {
        toucher("Ajouter un document")
        choisirLaPhoto()
        toucherPlusBas("Dossier scolaire")
    }

    @Test
    fun `depuis la liste, la personne choisit a qui est le document`() {
        brancherLEcole()
        connecter("DIRECTEUR")
        attendre("1 à traiter")
        toucher("Plus")
        toucherPlusBas("Documents de l'école")
        attendre("Aucun document pour l'instant")
        controler("documents-vide")
        toucher("Ajouter un document")
        choisirLaPhoto()
        toucher("Envoyer le document")
        attendre("Choisissez l'élève concerné.")
        toucherPlusBas("Choisir l'élève")
        attendre("KABASELE Aline")
        controler("document-choix-eleve")
        champ("Rechercher un nom ou un matricule").performTextInput("mari")
        attendreQue { serveur.lectures.any { it.startsWith("/students?") && "q=mari" in it } }
        toucher("ILUNGA MUTOMBO Marie")
        toucherPlusBas("Pièce d'identité")
        attendre("Seules les personnes habilitées par l'école pourront le lire.")
        toucher("Envoyer le document")
        attendre("Analyse en cours")
        ecole.analyser("infected", "Fichier bloqué : un contenu malveillant a été détecté.")
        attendre("Fichier bloqué : un contenu malveillant a été détecté.")
        controler("document-bloque")
        toucher("Choisir un autre fichier")
        attendre("Choisir un PDF")

        // Un membre du personnel, puis une classe.
        toucherPlusBas("Personnel")
        toucherPlusBas("Choisir la personne")
        toucher("KALALA Grâce")
        attendre("KALALA Grâce")
        toucherPlusBas("Classe")
        toucherPlusBas("Choisir la classe")
        champ("Rechercher une classe").performTextInput("commerciale")
        toucher("2e Commerciale")
        attendre("Règlement ou circulaire")
        retour()
        attendre("ILUNGA MUTOMBO Marie")
    }

    @Test
    fun `une famille n'a rien des documents du personnel`() {
        connecter("PARENT")
        toucher("Profil")
        attendre("Sécurité")
        absents("Documents de l'école", "Ajouter un document")
        assertTrue(serveur.lectures.none { it.startsWith("/documents/settings") || it.startsWith("/students/photos") })
    }

    @Test
    fun `un eleve n'a que les documents partages avec lui`() {
        connecter("ELEVE")
        attendre("Dernier bulletin")
        toucher("Documents")
        attendre("Règlement intérieur")
        absents("Ajouter un document", "Type de document")
        toucher("Profil")
        attendre("Sécurité")
        absents("Documents de l'école")
    }

    @Test
    fun `un comptable ouvre les documents depuis son accueil`() {
        connecter("COMPTABLE")
        toucher("Documents de l'école")
        attendre("Photo de classe")
        attendre("Ajouter un document")
    }

    @Test
    fun `hors ligne, les documents disent qu'ils ne sont pas gardes`() {
        connecter("DIRECTEUR")
        attendre("1 à traiter")
        serveur.enLigne = false
        toucher("Plus")
        toucherPlusBas("Documents de l'école")
        attendre("Les documents ne sont pas gardés sur ce téléphone")
        controler("documents-hors-ligne")
    }

    private fun parcourir(nom: String) {
        brancherLEcole()
        connecter("DIRECTEUR")
        attendre("1 à traiter")
        toucher("Élèves")
        toucher("ILUNGA MUTOMBO Marie")
        attendre("Assiduité")
        controler("$nom-document-fiche")
        toucherPlusBas("Ajouter un document")
        attendre("Dossier")
        controler("$nom-document-ajout")
        toucherPlusBas("Prendre une photo")
        repondreAAndroid(PERMISSION_GRANTED, CAMERA)
        attendre("Posez le papier à plat")
        controler("$nom-document-appareil-photo")
        toucher("Prendre la photo")
        attendreImage("Image choisie")
        toucherPlusBas("Dossier scolaire")
        champ("Nom du document").performScrollTo()
        controler("$nom-document-nom")
        ecole.couper(Moment.AvantTraitement) { it.versLeStockage }
        toucher("Envoyer le document")
        attendre("L'envoi s'est arrêté")
        controler("$nom-document-coupe")
        toucher("Reprendre l'envoi")
        attendre("Analyse en cours")
        controler("$nom-document-recu")
        ecole.analyser("rejected", "Fichier refusé : il est endommagé ou incomplet.")
        attendre("Fichier refusé")
        controler("$nom-document-refuse")
        retour()
        toucherPlusBas("Documents")
        attendre("Refusé")
        controler("$nom-documents-dossier")
    }

    @Test
    fun `l'ajout d'un document tient en texte un peu agrandi`() {
        RuntimeEnvironment.setFontScale(1.3f)
        parcourir("texte-130")
    }

    @Test
    fun `l'ajout d'un document tient en grand texte`() {
        RuntimeEnvironment.setFontScale(2f)
        parcourir("grand-texte")
    }

    @Test
    @Config(qualifiers = "w360dp-h740dp-night-xhdpi")
    fun `l'ajout d'un document tient en sombre`() = parcourir("sombre")

    @Test
    @Config(qualifiers = "w360dp-h740dp-night-xhdpi")
    fun `l'ajout d'un document tient en sombre et en texte un peu agrandi`() {
        RuntimeEnvironment.setFontScale(1.3f)
        parcourir("sombre-texte-130")
    }

    @Test
    @Config(qualifiers = "w360dp-h740dp-night-xhdpi")
    fun `l'ajout d'un document tient en sombre et en grand texte`() {
        RuntimeEnvironment.setFontScale(2f)
        parcourir("sombre-grand-texte")
    }

    @Test
    @Config(qualifiers = "w360dp-h740dp-night-xhdpi")
    fun `la liste des documents tient en sombre et en grand texte`() {
        RuntimeEnvironment.setFontScale(2f)
        connecter("DIRECTEUR")
        attendre("1 à traiter")
        toucher("Plus")
        toucherPlusBas("Documents de l'école")
        attendre("Règlement intérieur")
        controler("sombre-grand-texte-documents")
        defilerVers("Photo de classe")
        controler("sombre-grand-texte-documents-milieu")
        defilerVers("Liste des fournitures")
        controler("sombre-grand-texte-documents-suite")
    }

    // --- Photo d'un élève ---

    private val lecturesDePhoto = AtomicInteger()

    private fun donnerUnePhotoAMarie() {
        supplement = { requete ->
            when (requete.url.encodedPath) {
                "/api/v1/students" -> json(ELEVES_AVEC_PHOTO)
                "/api/v1/students/photos" -> json("""{"items":[{"student_id":"s1","photo_version":"v1"}]}""")
                "/api/v1/students/s1/photo" -> respond(imageUnie(256, Color.RED)).also { lecturesDePhoto.incrementAndGet() }
                else -> null
            }
        }
    }

    /** Part de rouge, la couleur de la photo, au bord gauche de la première ligne qui porte [texte], ou de toute la page. */
    private fun rougeur(texte: String? = null): Float {
        regle.waitForIdle()
        val vue = regle.activity.window.decorView
        val image = Bitmap.createBitmap(vue.width, vue.height, Bitmap.Config.ARGB_8888)
        regle.runOnUiThread { vue.draw(Canvas(image)) }
        val ligne = texte?.let { regle.onAllNodes(hasText(it, substring = true)).onFirst().fetchSemanticsNode().boundsInRoot }
        val haut = ligne?.top?.toInt()?.coerceAtLeast(0) ?: 0
        val bas = ligne?.bottom?.toInt()?.coerceAtMost(image.height) ?: image.height
        val points = (haut until bas step 4).flatMap { y ->
            (0 until image.width / 4 step 4).map { x -> image.getPixel(x, y) }
        }
        return points.count { Color.red(it) > 200 && Color.green(it) < 60 && Color.blue(it) < 60 }.toFloat() / points.size
    }

    private fun attendreLaPhoto(texte: String) {
        attendre(texte)
        attendreQue { rougeur(texte) > 0.05f }
    }

    @Test
    fun `la photo d'un eleve remplace ses initiales dans la liste, la fiche et l'appel`() {
        donnerUnePhotoAMarie()
        connecter("DIRECTEUR")
        attendre("1 à traiter")
        toucher("Élèves")
        attendreLaPhoto("ILUNGA MUTOMBO Marie")
        assertEquals("sans photo, les initiales", 0f, rougeur("KABASELE Aline"))
        controler("photo-liste-eleves")
        toucher("ILUNGA MUTOMBO Marie")
        attendre("Assiduité")
        // Plus grande que dans la liste, et au-dessus du nom.
        attendreQue { rougeur() > 0.03f }
        controler("photo-fiche-eleve")
        retour()

        toucher("Classes")
        toucher("1re Électronique A")
        attendreLaPhoto("ILUNGA MUTOMBO Marie")
        controler("photo-classe")
        toucher("Faire l'appel")
        attendre("sans statut")
        attendreLaPhoto("ILUNGA MUTOMBO Marie")
        controler("photo-appel")
        assertEquals("lue une fois, puis gardée sur l'appareil", 1, lecturesDePhoto.get())

        // La déconnexion l'emporte avec le reste.
        assertEquals(1, copiesDe("/s1/photo"))
        kotlinx.coroutines.runBlocking { conteneur.session.deconnecter() }
        assertEquals(0, copiesDe("/s1/photo"))
    }

    @Test
    fun `l'appel avec photos garde les noms entiers en texte agrandi`() {
        RuntimeEnvironment.setFontScale(1.15f)
        donnerUnePhotoAMarie()
        connecter("ENSEIGNANT")
        attendre("Faire l'appel")
        toucher("Présences")
        toucher("1re Électronique A")
        attendreLaPhoto("ILUNGA MUTOMBO Marie")
        controler("photo-appel-texte-115")
    }

    @Test
    @Config(qualifiers = "w320dp-h640dp-night-xhdpi")
    fun `l'appel avec photos tient sur un petit telephone en grand texte`() {
        RuntimeEnvironment.setFontScale(2f)
        donnerUnePhotoAMarie()
        connecter("ENSEIGNANT")
        attendre("Faire l'appel")
        toucher("Présences")
        defilerVers("1re Électronique A")
        toucher("1re Électronique A")
        attendreLaPhoto("ILUNGA MUTOMBO Marie")
        controler("photo-appel-petit-grand-texte")
    }

    private companion object {
        const val ANNONCE = """{"id":"m1","notification_type":"announcement.published","title":"Réunion des parents","body":"Samedi à 9 h.",
            "link":null,"data":{},"read_at":null,"created_at":"2026-10-15T15:20:00Z"}"""

        const val ELEVES_AVEC_PHOTO = """{"items":[
            {"id":"s1","display_name":"ILUNGA MUTOMBO Marie","matricule":"ELV-2026-00001","photo_version":"v1","class":{"id":"c1","display_name":"1re Électronique A"}},
            {"id":"s9","display_name":"KABASELE Aline","matricule":"ELV-2026-00009","photo_version":null,"class":null}],"page":1,"page_size":100,"total":2}"""
    }
}
