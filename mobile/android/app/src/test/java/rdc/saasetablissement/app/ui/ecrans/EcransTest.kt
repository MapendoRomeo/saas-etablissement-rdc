package rdc.saasetablissement.app.ui.ecrans

import android.app.Application
import android.app.DatePickerDialog
import android.content.DialogInterface
import android.content.pm.PackageManager.PERMISSION_DENIED
import android.content.pm.PackageManager.PERMISSION_GRANTED
import android.provider.Settings
import androidx.compose.ui.test.assertCountEquals
import androidx.compose.ui.test.assertIsDisplayed
import androidx.compose.ui.test.assertIsNotEnabled
import androidx.compose.ui.test.assertIsOff
import androidx.compose.ui.test.assertIsOn
import androidx.compose.ui.test.assertTextContains
import androidx.compose.ui.test.hasClickAction
import androidx.compose.ui.test.hasContentDescription
import androidx.compose.ui.test.hasSetTextAction
import androidx.compose.ui.test.hasText
import androidx.compose.ui.test.isToggleable
import androidx.compose.ui.test.onAllNodesWithText
import androidx.compose.ui.test.onFirst
import androidx.compose.ui.test.onNodeWithContentDescription
import androidx.compose.ui.test.onNodeWithText
import androidx.compose.ui.test.performClick
import androidx.compose.ui.test.performScrollTo
import androidx.compose.ui.test.performTextClearance
import androidx.compose.ui.test.performTextInput
import androidx.lifecycle.Lifecycle
import io.ktor.client.engine.mock.MockRequestHandleScope
import io.ktor.client.request.HttpRequestData
import io.ktor.client.request.HttpResponseData
import io.ktor.http.HttpHeaders
import io.ktor.http.HttpMethod
import io.ktor.http.HttpStatusCode
import java.time.LocalDate
import kotlinx.coroutines.CoroutineScope
import kotlinx.coroutines.Dispatchers
import kotlinx.coroutines.async
import org.junit.Assert.assertEquals
import org.junit.Assert.assertNull
import org.junit.Assert.assertTrue
import org.junit.Test
import org.junit.runner.RunWith
import org.robolectric.RobolectricTestRunner
import org.robolectric.RuntimeEnvironment
import org.robolectric.Shadows.shadowOf
import org.robolectric.annotation.Config
import org.robolectric.annotation.GraphicsMode
import org.robolectric.shadows.ShadowDialog
import rdc.saasetablissement.app.outils.PushDeTest
import rdc.saasetablissement.app.outils.json
import rdc.saasetablissement.app.outils.sessionOuverte
import rdc.saasetablissement.app.outils.texte

/**
 * Parcourt l'application entière au-dessus d'un serveur simulé : chaque écran
 * doit s'afficher, rester utilisable au doigt et au lecteur d'écran.
 */
@RunWith(RobolectricTestRunner::class)
@GraphicsMode(GraphicsMode.Mode.NATIVE)
@Config(sdk = [34], application = Application::class, qualifiers = "w360dp-h740dp-xhdpi")
class EcransTest : BancEcrans() {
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
        // Un mot pour l'élève et sa famille, derrière la note.
        toucher("Commenter")
        attendre("L'élève et sa famille le lisent avec la note")
        champ("Commentaire").performTextInput("Bon début")
        controler("enseignant-commentaire")
        toucher("Garder ce commentaire")
        attendre("Bon début")
        controler("enseignant-notes-commentaire")
        toucher("Enregistrer les notes")
        attendreQue { serveur.lots.any { "Bon début" in it } }
        // La note part avec son commentaire, sinon le serveur l'effacerait.
        val envoi = serveur.lots.single { "Bon début" in it }
        assertTrue(envoi, "\"comment\":\"Bon début\"" in envoi && "\"score\":\"15.5\"" in envoi)

        retour()
        toucher("Classes")
        toucher("2e Commerciale")
        attendre("Élèves")
        controler("enseignant-classe")
    }

    @Test
    fun `l'appel d'un cours se fait depuis la journee et depuis les presences`() {
        horloge.avancer(3_000)
        connecter("ENSEIGNANT")
        attendre("Séance en cours")
        // « Mathématiques » ouvre l'appel de ce cours, pas celui de la journée.
        toucher("08:00")
        attendre("Mathématiques, 08:00")
        controler("enseignant-appel-cours")
        toucher("Tout présent")
        toucher("Enregistrer l'appel")
        attendreQue { serveur.lots.isNotEmpty() }
        assertTrue(serveur.lots.first().contains("\"session_type\":\"course\",\"slot_id\":\"h-a\""))
        // De retour à la journée, ce cours porte son état.
        attendre("Appel fait")

        toucher("Présences")
        attendre("1re Électronique A")
        toucherPlusBas("Après-midi")
        controler("enseignant-presences-apres-midi")
        toucherPlusBas("Cours")
        attendre("En ce moment")
        controler("enseignant-presences-cours")
        defilerVers("Chimie")
        attendre("Ngoy Henri")
        attendre("Pas encore fait")
        assertTrue(
            "l'appel d'un collègue ne se fait pas ici",
            regle.onAllNodes(hasText("Chimie") and hasClickAction()).fetchSemanticsNodes().isEmpty(),
        )
        defilerVers("Sans emploi du temps publié")
        attendre("Sans emploi du temps publié, donc sans cours ici : 3e Latin.")
        controler("enseignant-presences-cours-collegue")
        defilerVers("Physique")
        toucher("Physique")
        attendre("Physique, 10:00")
        assertTrue("une autre heure, une autre feuille", regle.onAllNodesWithText("6 sans statut", substring = true).fetchSemanticsNodes().isNotEmpty())
    }

    @Test
    fun `l'appel du matin fait sur le site se rouvre et se corrige avec un motif`() {
        connecter("ENSEIGNANT")
        attendre("Faire l'appel")
        toucher("Présences")
        attendre("3e Latin")
        attendre("Matin")
        toucher("3e Latin")
        attendre("Appel déjà validé")
        controler("enseignant-appel-valide")
        regle.onAllNodes(hasContentDescription("Retard")).onFirst().performClick()
        toucher("Enregistrer la correction")
        attendre("Le motif est inscrit au journal de l'école")
        attendre("Absent → Retard")
        toucher("Enregistrer la correction")
        attendre("Indiquez le motif de la correction")
        controler("enseignant-correction")
        assertTrue("rien ne part sans motif", serveur.lots.isEmpty())
        champ("Motif").performTextInput("Arrivée à 8 h 15")
        toucher("Enregistrer la correction")
        attendreQue { serveur.lots.isNotEmpty() }
        val lot = serveur.lots.single()
        assertTrue(lot, "\"reason\":\"Arrivée à 8 h 15\"" in lot && "\"half_day\":\"morning\"" in lot && "\"base_version\":2" in lot)
    }

    @Test
    fun `un jour commence sans reseau permet l'appel d'une classe jamais ouverte`() {
        connecter("SURVEILLANT")
        attendre("1re Électronique A")
        // La préparation s'est faite seule, à la connexion.
        attendreQue { serveur.lectures.any { it.startsWith("/sync/pull") } }
        // La demande est partie ; une seconde attend son tour, donc que la première soit écrite.
        val ecrite = CoroutineScope(Dispatchers.IO).async { conteneur.scolarite.preparerHorsLigne(LocalDate.of(2026, 10, 16)) }
        attendreQue { ecrite.isCompleted }
        // Vendredi, l'écran reste ouvert sur l'après-midi de la veille ; lundi matin, il se retrouve sans réseau.
        toucherPlusBas("Après-midi")
        regle.onNodeWithContentDescription("Jour précédent").performClick()
        attendre("Jeudi 15 octobre 2026")
        regle.activityRule.scenario.moveToState(Lifecycle.State.CREATED)
        serveur.enLigne = false
        horloge.avancer(3 * 86_400)
        regle.activityRule.scenario.moveToState(Lifecycle.State.RESUMED)
        attendre("Aujourd'hui, 19 octobre 2026")
        attendre("3e Latin")
        attendre("Données enregistrées")
        controler("surveillant-jour-sans-reseau")
        toucher("3e Latin")
        attendre("NGALULA WA NGALULA Marie-Chantal")
        toucher("Tout présent")
        toucher("Enregistrer l'appel")
        attendre("à envoyer")
        controler("surveillant-hors-ligne")
        // L'appel porte la date du jour où il est fait, pas celle où l'écran avait été ouvert.
        serveur.enLigne = true
        conteneur.demanderSynchro(tout = true)
        attendreQue { serveur.lots.isNotEmpty() }
        val lot = serveur.lots.first()
        assertTrue(lot, "\"date\":\"2026-10-19\"" in lot && "\"half_day\":\"morning\"" in lot && "2026-10-15" !in lot)
    }

    @Test
    fun `un second appel de la meme classe dit d'abord qu'il ne comptera pas`() {
        connecter("ENSEIGNANT")
        attendre("Faire l'appel")
        toucher("Présences")
        attendre("1re Électronique A")
        toucherPlusBas("Matin")
        attendre("Journée faite")
        toucher("2e Commerciale")
        attendre("Cette classe a déjà un appel de la journée")
        controler("enseignant-second-appel")
        retour()
        toucher("1re Électronique A")
        attendre("ILUNGA MUTOMBO Marie")
        assertTrue(regle.onAllNodesWithText("c'est lui qui compte", substring = true).fetchSemanticsNodes().isEmpty())
    }

    @Test
    fun `un enseignant remplace lit sa classe sans pouvoir en faire l'appel`() {
        supplement = { requete ->
            if (!requete.url.encodedPath.endsWith("/attendance/today")) {
                null
            } else {
                json(
                    """{"date":"2026-10-16","classes":[{"class":{"id":"c1","display_name":"1re Électronique A"},"student_count":28,
                        "can_record":false,"session":null,"sessions":[]}]}""",
                )
            }
        }
        connecter("ENSEIGNANT")
        attendre("Mathématiques")
        toucher("Présences")
        attendre("Pas encore fait")
        absents("À faire")
        assertTrue(
            "la liste ne l'ouvre pas",
            regle.onAllNodes(hasText("1re Électronique A") and hasClickAction()).fetchSemanticsNodes().isEmpty(),
        )
        toucher("Classes")
        toucher("1re Électronique A")
        attendre("ILUNGA MUTOMBO Marie")
        absents("Faire l'appel")
        controler("enseignant-remplace-classe")
    }

    @Test
    fun `la direction ouvre un eleve, une semaine d'enseignant et de salle`() {
        connecter("DIRECTEUR")
        attendre("1 à traiter")
        toucher("Élèves")
        attendre("KABASELE Aline")
        toucher("ILUNGA MUTOMBO Marie")
        attendre("Présent aux appels")
        lisibleEnEntier("ILUNGA MUTOMBO Marie")
        controler("direction-eleve")
        toucherPlusBas("30 derniers jours")
        attendreQue { serveur.lectures.any { "from=2026-09-16&to=2026-10-16" in it } }
        defilerVers("Une journée ne compte qu'une fois")
        retour()

        toucher("Classes")
        toucher("Semaine d'un enseignant ou d'une salle")
        attendre("Kalala Grâce")
        controler("direction-horaires")
        regle.onNode(hasSetTextAction()).performTextInput("grace")
        regle.waitForIdle()
        absents("Ngoy Henri")
        toucher("Kalala Grâce")
        attendre("Salle 12")
        controler("direction-horaire-enseignant")
        retour()
        toucher("Salles")
        regle.waitForIdle()
        attendre("Aucun résultat pour « grace »")
        assertTrue(serveur.lectures.any { it.startsWith("/timetable/teachers/t1") })
        regle.onNode(hasSetTextAction()).performTextClearance()
        attendre("Laboratoire")
        toucher("Salle 12")
        // Une salle ne dit pas la sienne : la classe et l'enseignant de chaque cours.
        attendre("1re Électronique A · Kalala Grâce")
        controler("direction-horaire-salle")
        assertTrue(serveur.lectures.any { it.startsWith("/timetable/rooms/r1/week") })
    }

    @Test
    fun `l'enseignant lit toute sa semaine`() {
        connecter("ENSEIGNANT")
        attendre("Mathématiques")
        defilerVers("Toute ma semaine")
        toucher("Toute ma semaine")
        attendre("Mes cours de la semaine")
        controler("enseignant-semaine")
        toucherPlusBas("Lundi")
        attendre("Français")
    }

    @Test
    fun `l'eleve lit ses notes et ses documents, jamais les paiements`() {
        connecter("ELEVE")
        attendre("Dernier bulletin")
        attendre("Mukendi Kabeya Jean")
        absents("Mukendi Ilunga Grâce", "Solde à payer", "Paiements")
        controler("eleve-accueil")
        toucher("Notes")
        attendre("Interrogation 1")
        attendre("Bon raisonnement")
        controler("eleve-notes")
        toucher("Documents")
        attendre("Règlement intérieur")
        controler("eleve-documents")
        assertTrue(serveur.lectures.any { it.startsWith("/family/children/11111111-1111-1111-1111-111111111111/marks") })
        assertTrue(serveur.lectures.any { it.startsWith("/documents?") && "owner_id=11111111-1111-1111-1111-111111111111" in it })
        assertTrue(serveur.lectures.none { "finance" in it })
    }

    @Test
    fun `un comptable apprend que son travail se fait sur le site`() {
        connecter("COMPTABLE")
        attendre("Votre travail se fait sur le site de l'école.")
        controler("comptable-accueil")
        toucher("Choisir mes notifications")
        attendre("Absence d'un élève")
        retour()
        toucher("Classes")
        toucher("1re Électronique A")
        attendre("ILUNGA MUTOMBO Marie")
        absents("Faire l'appel")
        controler("comptable-classe")
    }

    @Test
    fun `les notifications non lues se filtrent`() {
        connecter("PARENT")
        toucher("Notifications")
        attendre("Réunion des parents")
        toucher("Non lues")
        regle.waitUntil(15_000) { regle.onAllNodesWithText("Réunion des parents").fetchSemanticsNodes().isEmpty() }
        attendre("Bulletin publié")
        assertTrue(serveur.lectures.any { it.startsWith("/notifications?") && "unread=true" in it })
        controler("parent-notifications-non-lues")
        toucher("Toutes")
        attendre("Réunion des parents")
    }

    @Test
    fun `chacun change son mot de passe, avec un code si son compte en exige un`() {
        connecter("ENSEIGNANT")
        serveur.secondFacteur = true
        toucher("Plus")
        toucherPlusBas("Changer mon mot de passe")
        attendre("Vos autres appareils seront déconnectés")
        controler("mot-de-passe")
        toucherPlusBas("Changer mon mot de passe")
        attendre("Indiquez votre mot de passe actuel.")
        champ("Mot de passe actuel").performTextInput("ancien-mot-1234")
        champ("Nouveau mot de passe").performTextInput("nouveau-mot-5678")
        toucherPlusBas("Changer mon mot de passe")
        attendre("Code de vérification")
        controler("mot-de-passe-code")
        champ("Code de vérification").performScrollTo().performTextInput("123456")
        toucherPlusBas("Changer mon mot de passe")
        attendre("Votre mot de passe est changé. Votre autre appareil est déconnecté.")
        controler("mot-de-passe-change")
        absents("Mot de passe actuel")
    }

    @Test
    @Config(qualifiers = "w360dp-h740dp-night-xhdpi")
    fun `les ecrans ajoutes tiennent en sombre et en grand texte`() {
        RuntimeEnvironment.setFontScale(2f)
        connecter("DIRECTEUR")
        attendre("1 à traiter")
        toucherPlusBas("Matin")
        controler("sombre-grand-texte-matin")
        regle.onAllNodes(hasText("Cours") and hasClickAction()).onFirst().performScrollTo().performClick()
        attendre("Mes cours")
        controler("sombre-grand-texte-cours")
        toucher("Élèves")
        toucher("ILUNGA MUTOMBO Marie")
        attendre("Assiduité")
        controler("sombre-grand-texte-eleve")
        defilerVers("Mathématiques")
        controler("sombre-grand-texte-eleve-absences")
        retour()
        toucher("Classes")
        toucher("Semaine d'un enseignant ou d'une salle")
        attendre("Kalala Grâce")
        controler("sombre-grand-texte-horaires")
        retour()
        toucher("Plus")
        toucherPlusBas("Changer mon mot de passe")
        controler("sombre-grand-texte-mot-de-passe")
    }

    @Test
    @Config(qualifiers = "w360dp-h640dp-xhdpi")
    fun `sur un petit telephone en grand texte, une classe a appeler tient en entier`() {
        RuntimeEnvironment.setFontScale(2f)
        connecter("DIRECTEUR")
        attendre("1 à traiter")
        attendre("1re Électronique A")
        defilerVers("3e Latin")
        val ligne = regle.onAllNodes(hasText("3e Latin") and hasClickAction()).onFirst().fetchSemanticsNode()
        assertTrue("visible : ${ligne.boundsInRoot}, sur ${ligne.size}", ligne.boundsInRoot.height >= ligne.size.height - 1)
        controler("petit-telephone-grand-texte-presences")
    }

    @Test
    @Config(qualifiers = "w360dp-h740dp-night-xhdpi")
    fun `corriger un appel et commenter une note tiennent en sombre et en grand texte`() {
        RuntimeEnvironment.setFontScale(2f)
        connecter("ENSEIGNANT")
        attendre("Faire l'appel")
        toucher("Présences")
        attendre("1re Électronique A")
        defilerVers("3e Latin")
        toucher("3e Latin")
        attendre("Appel déjà validé")
        controler("sombre-grand-texte-appel-valide")
        regle.onAllNodes(hasContentDescription("Retard")).onFirst().performScrollTo().performClick()
        toucher("Enregistrer la correction")
        attendre("Absent → Retard")
        controler("sombre-grand-texte-correction")
        champ("Motif").performScrollTo().performTextInput("Arrivée à 8 h 15")
        toucher("Enregistrer la correction")
        attendreQue { serveur.lots.isNotEmpty() }

        toucher("Notes")
        toucher("Interrogation 2")
        toucher("Commenter")
        attendre("L'élève et sa famille le lisent avec la note")
        controler("sombre-grand-texte-commentaire")
    }

    @Test
    @Config(qualifiers = "w360dp-h740dp-night-xhdpi")
    fun `le second facteur impose s'active a la connexion, en sombre et en grand texte`() {
        RuntimeEnvironment.setFontScale(2f)
        supplement = { requete ->
            when (requete.url.encodedPath.removePrefix("/api/v1/auth/")) {
                "login" -> json("""{"mfa_enrollment_required":true,"mfa_enrollment_ticket":"t"}""")
                "mfa/enroll" -> json("""{"manual_key":"JBSWY3DPEHPK3PXP","otpauth_uri":"otpauth://totp/SaaS:jean?secret=JBSWY3DPEHPK3PXP"}""")
                "mfa/confirm" -> json(sessionOuverte("a1", "r1").replaceFirst("{", """{"recovery_codes":["ABCD-1234","EFGH-5678"],"""))
                else -> null
            }
        }
        connecter("ENSEIGNANT")
        attendre("Ouvrir l'application d'authentification")
        controler("sombre-grand-texte-second-facteur")
        toucherPlusBas("Utiliser un autre téléphone")
        attendreImage("Code QR d'activation")
        champ("Code à 6 chiffres").performScrollTo().performTextInput("123456")
        controler("sombre-grand-texte-second-facteur-code")
        toucherPlusBas("Activer la vérification")
        attendre("ABCD-1234")
        controler("sombre-grand-texte-codes-de-secours")
        toucherPlusBas("J'ai noté mes codes")
        attendre("Faire l'appel")
    }

    @Test
    fun `maintenir sa valeur devant celle d'un collegue demande un motif`() {
        var envois = 0
        supplement = { requete ->
            // Au premier envoi, un collègue a déjà noté l'élève absente : les autres lignes passent.
            if (requete.url.encodedPath.endsWith("/sync/push") && envois++ == 0) {
                val saisies = Regex(""""client_mutation_id":"([^"]+)"""").findAll(requete.texte).map { it.groupValues[1] }.toList()
                json(
                    saisies.mapIndexed { i, id ->
                        if (i == 0) {
                            """{"client_mutation_id":"$id","status":"conflict","version":7,"code":"VERSION_CONFLICT",
                                "server":{"status":"absent","version":7,"recorded_by":{"id":"u2","label":"Ngoy Henri"}}}"""
                        } else {
                            """{"client_mutation_id":"$id","status":"applied","version":5}"""
                        }
                    }.joinToString(",", """{"results":[""", "]}"),
                )
            } else {
                null
            }
        }
        connecter("ENSEIGNANT")
        attendre("Faire l'appel")
        toucher("Présences")
        toucher("1re Électronique A")
        attendre("ILUNGA MUTOMBO Marie")
        toucher("Tout présent")
        toucher("Enregistrer l'appel")
        attendre("À vérifier")
        toucher("Voir")
        attendre("Valeur du serveur : Ngoy Henri")
        controler("synchronisation-conflit")
        toucher("Envoyer la mienne")
        attendre("absent → présent")
        toucher("Envoyer la mienne")
        attendre("Indiquez le motif de la correction")
        controler("synchronisation-motif")
        assertTrue("rien ne part sans motif", serveur.lots.isEmpty())
        champ("Motif").performTextInput("Arrivée avant la sonnerie")
        toucher("Envoyer la mienne")
        attendreQue { serveur.lots.isNotEmpty() }
        val lot = serveur.lots.first()
        assertTrue(lot, "\"reason\":\"Arrivée avant la sonnerie\"" in lot && "\"base_version\":7" in lot)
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
        defilerVers("07:30 · Mathématiques")
        defilerVers("Toute l'année")
        toucherPlusBas("Choisir les dates")
        attendre("Du 16 septembre 2026")
        attendre("Au 16 octobre 2026")
        attendreQue { serveur.lectures.any { "/attendance?from=2026-09-16&to=2026-10-16" in it } }
        controler("parent-absences-dates")
        // Le calendrier du téléphone donne la date ; la fin suit si le début la dépasse.
        toucher("Du 16 septembre 2026")
        val calendrier = ShadowDialog.getLatestDialog() as DatePickerDialog
        regle.runOnUiThread {
            calendrier.updateDate(2026, 8, 1)
            calendrier.getButton(DialogInterface.BUTTON_POSITIVE).performClick()
        }
        attendre("Du 1er septembre 2026")
        attendreQue { serveur.lectures.any { "/attendance?from=2026-09-01&to=2026-10-16" in it } }
        retour()

        toucher("Enfants")
        attendre("Mukendi Ilunga Grâce")
        controler("parent-enfants")
        toucher("Mukendi Kabeya Jean")
        toucher("Notes")
        attendre("Interrogation 1")
        controler("parent-notes")

        toucher("Paiements")
        attendre("Avoirs déduits : 200,00")
        attendre("Avance disponible : 15,00")
        controler("parent-soldes")
        defilerVers("FAC-2026-00031")
        attendre("Remise déjà comprise : 150,00")
        attendre("Avoir déduit : 200,00")
        controler("parent-paiements")
        defilerVers("Échéance 2")
        attendre("Échéancier accordé")
        attendre("En retard depuis le 10/10/2026")
        controler("parent-echeancier")
        defilerVers("Deuxième trimestre")
        attendre("Avant le 10/01/2027")
        controler("parent-echeances")
        defilerVers("25\u00A0% sur Minerval")
        attendre("Déjà déduit de vos factures : 150,00")
        attendre("Accordée le 25 septembre 2026")
        defilerVers("sur tous les frais")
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
        // Coupé dans l'application, un message ne part plus par e-mail : l'écran ne doit pas le promettre.
        val absence = hasText("Absence d'un élève", substring = true) and isToggleable()
        regle.onNode(absence).assertIsOn().performClick()
        regle.waitUntil(15_000) { serveur.ecritures.isNotEmpty() }
        toucher("E-mail")
        attendre("ce message est coupé dans l'application")
        regle.onNode(absence).assertIsOff().assertIsNotEnabled()
        controler("parent-preferences-coupees")
    }

    @Test
    fun `une famille ne voit que les modules souscrits par l'ecole`() {
        connecter("PARENT", modules = listOf("family", "assessment"))
        attendre("Dernier bulletin")
        attendre("70,5")
        // Le serveur envoie quand même soldes, absences et horaires.
        absents("Solde à payer", "Paiements", "Assiduité sur 30 jours", "Prochain cours")
        controler("parent-accueil-notes-seules")
        toucher("Enfants")
        attendre("Mukendi Ilunga Grâce")
        absents("Facture en retard")
        toucher("Mukendi Kabeya Jean")
        attendre("Bulletins")
        absents("Absences et retards", "Emploi du temps", "Documents")
        controler("parent-enfant-notes-seules")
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
        regle.onNodeWithText("Indiquez pourquoi le justificatif est refusé", substring = true).assertDoesNotExist()
        controler("direction-decision-sans-reseau")
        serveur.enLigne = true
        toucherPlusBas("Accepter le justificatif")
        attendre("2\u00A0jours d'absence justifiés")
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
        // La direction lit le mot de l'enseignant avec la note (FR-NOT-001).
        attendre("Travail soigné")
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
        // Deux élèves peuvent ne différer que par leur prénom : la décision doit nommer le bon.
        lisibleEnEntier("ILUNGA MUTOMBO Marie")
        controler("sombre-grand-texte-justificatif")
        regle.onAllNodes(hasText("Accepter le justificatif") and hasClickAction()).onFirst().performScrollTo()
        controler("sombre-grand-texte-decision")
        retour()
        retour()

        toucher("Plus")
        attendre("Synchronisation")
        controler("sombre-grand-texte-plus")
        toucherPlusBas("Mes fiches de paie")
        attendre("Septembre 2026")
        controler("sombre-grand-texte-fiches")
        // Le montant passe sous le mois au lieu de l'écraser : le mois tient sur une ligne ou deux.
        val mois = regle.onNodeWithText("Septembre 2026", useUnmergedTree = true).fetchSemanticsNode().boundsInRoot
        assertTrue("le mois garde sa largeur : $mois", mois.width > contexte.resources.displayMetrics.widthPixels / 2)
        retour()
        toucherPlusBas("Choisir ce que je reçois")
        attendre("Sécurité du compte")
        controler("sombre-grand-texte-preferences")
        defilerVers("Absence d'un élève")
        controler("sombre-grand-texte-preferences-reglage")
    }

    @Test
    fun `la direction lit les notes d'une classe en grand texte`() {
        RuntimeEnvironment.setFontScale(2f)
        connecter("DIRECTEUR")
        toucher("Classes")
        toucher("1re Électronique A")
        attendre("Élèves")
        attendre("Faire l'appel")
        lisibleEnEntier("1re Électronique A")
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
        attendre("Faire l'appel")
        controler("texte-130-accueil")
        toucher("Présences")
        attendre("2e Commerciale")
        controler("texte-130-presences")
        toucher("Plus")
        toucherPlusBas("Mes fiches de paie")
        attendre("Septembre 2026")
        controler("texte-130-fiches")
    }

    @Test
    fun `un texte un peu agrandi garde l'espace des familles lisible`() {
        RuntimeEnvironment.setFontScale(1.3f)
        connecter("PARENT")
        attendre("Dernier bulletin")
        attendre("70,5")
        controler("texte-130-parent-accueil")
        toucher("Paiements")
        attendre("Avoirs déduits")
        controler("texte-130-parent-paiements")
        defilerVers("Échéance 2")
        controler("texte-130-parent-echeancier")
    }

    @Test
    fun `un enseignant ouvre aussi ce qui concerne son propre enfant`() {
        connecter("ENSEIGNANT", tuteur = true)
        toucher("Plus")
        toucherPlusBas("Notifications reçues")
        toucher("Facture à consulter")
        attendre("Solde à payer")
        controler("enseignant-parent-paiements")
        // « Paiements » n'est pas un de ses onglets : sans flèche, il ne saurait pas revenir.
        retour()
        attendre("Réunion des parents")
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
        attendre("Avoirs déduits")
        defilerVers("REC-2026-00020")
        toucher("REC-2026-00020")
        attendre("Accès refusé")
        controler("parent-document-refuse")
        assertEquals("""POST /downloads {"path":"/api/v1/finance/receipts/r1/pdf"}""", serveur.ecritures.single())
        assertNull("jeton de session joint au lien", serveur.lecturesSignees.single().headers["Authorization"])
        assertTrue("rien n'est écrit sur l'appareil", copies().isEmpty())
    }

    @Test
    @Config(qualifiers = "w360dp-h740dp-night-xhdpi")
    fun `le theme sombre couvre les ecrans principaux`() {
        connecter("PARENT")
        attendre("Dernier bulletin")
        attendre("70,5")
        controler("sombre-parent-accueil")
        toucher("Paiements")
        attendre("Avoirs déduits")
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
        toucher("Mukendi Kabeya Jean")
        toucherPlusBas("Notes")
        attendre("Interrogation 1")
        controler("grand-texte-parent-notes")
        retour()
        toucherPlusBas("Bulletins")
        attendre("1re période")
        controler("grand-texte-parent-bulletins")
        toucher("Paiements")
        attendre("Solde à payer")
        controler("grand-texte-parent-paiements")
        defilerVers("Échéance 2")
        controler("grand-texte-parent-echeancier")
        defilerVers("sur tous les frais")
        controler("grand-texte-parent-remises")
    }

    /** Une école qui sait écrire aux téléphones Android ; [AILLEURS] est un message de l'autre école du compte. */
    private val ecoleAvecTelephones: suspend MockRequestHandleScope.(HttpRequestData) -> HttpResponseData? = { requete ->
        val chemin = requete.url.encodedPath.removePrefix("/api/v1")
        val bascule = requete.headers[HttpHeaders.Authorization] == "Bearer a2"
        if (chemin.startsWith("/notifications/") && requete.method == HttpMethod.Post) {
            serveur.ecritures += "POST ${requete.url.encodedPathAndQuery.removePrefix("/api/v1")} ${requete.texte}"
        }
        when {
            chemin == "/notifications/preferences" && requete.method == HttpMethod.Get -> json(PREFERENCES_AVEC_TELEPHONE)
            chemin == "/notifications/devices" -> json("{}")
            chemin == "/notifications/$AILLEURS" && !bascule -> json(
                """{"code":"NOTIFICATION_OTHER_SCHOOL","message":"interne","details":[],"request_id":"r",
                    "data":{"tenant_id":"t2","tenant_name":"École du Fleuve"}}""",
                HttpStatusCode.Conflict,
            )
            chemin == "/notifications/$MESSAGE" || chemin == "/notifications/$AILLEURS" -> json(MESSAGE_DE_BULLETIN)
            chemin == "/notifications/$NOTES_A_COMPLETER" -> json(RAPPEL_DE_NOTES)
            chemin == "/auth/switch-tenant" -> json(sessionOuverte("a2", "r2", etablissement = "t2"))
            chemin == "/me" && bascule -> json(MOI_AILLEURS)
            else -> null
        }
    }

    /** L'accueil montre aussi ce bulletin : seule la page qu'ouvre le message porte une flèche de retour. */
    private fun attendreLaPageDuMessage() {
        attendreImage("Retour")
        attendre("1re période")
        attendre("Mukendi Kabeya Jean")
        assertNull("ouvert, le message ne revient pas", conteneur.messageTouche.value)
    }

    @Test
    fun `le telephone dit a quoi sert l'autorisation avant qu'Android la demande`() {
        val google = PushDeTest()
        push = google
        supplement = ecoleAvecTelephones
        connecter("PARENT")
        attendre("Dernier bulletin")
        assertNull("aucune question au lancement", shadowOf(regle.activity).lastRequestedPermission)
        toucher("Notifications")
        attendre("Il n'affiche qu'un titre")
        attendre("Réunion des parents")
        controler("parent-proposition-telephone")
        assertEquals("aucun jeton avant l'accord", 0, google.demandes)

        // L'accord ne suffit pas : sans les services de Google, l'écran ne promet rien.
        google.valeur = null
        toucher("Activer les notifications")
        repondreAAndroid(PERMISSION_GRANTED)
        absents("Activer les notifications", "Ouvrir les réglages")
        // Comme MainActivity au retour de la question d'Android.
        kotlinx.coroutines.runBlocking { conteneur.telephone.accorder() }
        attendre("Ce téléphone n'a pas encore pu être inscrit")
        assertTrue(serveur.ecritures.isEmpty())
        google.valeur = "jeton-1"
        kotlinx.coroutines.runBlocking { conteneur.telephone.accorder() }
        regle.waitUntil(15_000) {
            regle.onAllNodesWithText("n'a pas encore pu être inscrit", substring = true).fetchSemanticsNodes().isEmpty()
        }
        assertTrue(serveur.ecritures.single().startsWith("""POST /notifications/devices {"platform":"android","token":"jeton-1","""))

        toucher("Profil")
        toucherPlusBas("Choisir ce que je reçois")
        attendre("Absence d'un élève")
        absents("Activer les notifications", "Ouvrir les réglages")
        toucher("Téléphone")
        regle.onNode(hasText("Absence d'un élève", substring = true) and isToggleable()).assertIsOn()
        controler("parent-preferences-telephone")
    }

    @Test
    fun `un refus laisse l'application entiere et dit comment changer d'avis`() {
        val google = PushDeTest()
        push = google
        supplement = ecoleAvecTelephones
        connecter("PARENT")
        toucher("Notifications")
        toucher("Plus tard")
        absents("Activer les notifications")
        attendre("Réunion des parents")

        toucher("Profil")
        toucherPlusBas("Choisir ce que je reçois")
        toucher("Activer les notifications")
        repondreAAndroid(PERMISSION_DENIED)
        attendre("Tout reste lisible dans l'application")
        controler("parent-preferences-refus")
        toucher("Ouvrir les réglages")
        assertEquals(Settings.ACTION_APP_NOTIFICATION_SETTINGS, shadowOf(regle.activity).nextStartedActivity.action)
        assertEquals("un refus ne crée aucun jeton", 0, google.demandes)

        toucher("Notifications")
        attendre("Réunion des parents")
        absents("Activer les notifications", "Ouvrir les réglages")
    }

    @Test
    fun `la question d'Android se pose une seule fois, quel que soit l'ecran`() {
        push = PushDeTest()
        supplement = ecoleAvecTelephones
        connecter("ENSEIGNANT")
        toucher("Plus")
        toucherPlusBas("Synchronisation")
        toucher("Être prévenu d'un refus")
        repondreAAndroid(PERMISSION_DENIED)
        // Android ne montrerait plus rien : la ligne dit où changer d'avis, et y mène.
        attendre("dans les réglages du téléphone")
        controler("synchronisation-alertes-refusees")
        toucher("Être prévenu d'un refus")
        assertEquals(Settings.ACTION_APP_NOTIFICATION_SETTINGS, shadowOf(regle.activity).nextStartedActivity.action)
        assertTrue("la liste des notifications ne la repose pas", !conteneur.autorisation.aDemander)

        retour()
        toucherPlusBas("Notifications reçues")
        attendre("Réunion des parents")
        absents("Activer les notifications")
    }

    @Test
    fun `un rappel ouvre les notes a completer et garde celles en cours`() {
        supplement = ecoleAvecTelephones
        connecter("ENSEIGNANT")
        attendre("Faire l'appel")
        conteneur.messageTouche.value = NOTES_A_COMPLETER
        attendre("À compléter")
        toucher("Interrogation 2")
        attendre("ILUNGA MUTOMBO Marie")
        regle.onAllNodes(hasSetTextAction())[2].performTextInput("12")
        regle.waitForIdle()

        conteneur.messageTouche.value = NOTES_A_COMPLETER
        attendreQue { conteneur.messageTouche.value == null }
        regle.onAllNodes(hasSetTextAction())[2].assertTextContains("12", substring = true)
    }

    @Test
    fun `un onglet repond encore apres un lien vers un autre onglet`() {
        connecter("PARENT")
        toucher("Solde à payer")
        attendre("Avoirs déduits : 200,00")
        toucher("Accueil")
        attendre("Dernier bulletin")

        toucher("Notifications")
        toucher("Facture à consulter")
        attendre("Solde à payer")
        toucher("Notifications")
        attendre("Réunion des parents")
    }

    @Test
    fun `un onglet laisse plus loin revient a sa premiere page d'un second appui`() {
        connecter("PARENT")
        toucher("Enfants")
        toucher("Mukendi Kabeya Jean")
        attendre("Absences et retards")
        toucher("Notifications")
        attendre("Réunion des parents")
        toucher("Enfants")
        attendre("Absences et retards")
        toucher("Enfants")
        attendre("Mukendi Ilunga Grâce")
    }

    @Test
    fun `sans les reglages de Firebase, rien n'est propose et l'ecran le dit`() {
        supplement = ecoleAvecTelephones
        connecter("PARENT")
        toucher("Notifications")
        attendre("Réunion des parents")
        absents("Activer les notifications")
        toucher("Profil")
        toucherPlusBas("Choisir ce que je reçois")
        attendre("Ce téléphone n'affiche encore rien quand l'application est fermée")
        absents("Activer les notifications", "Ouvrir les réglages")
        assertTrue(serveur.ecritures.isEmpty())
    }

    @Test
    fun `un message touche session fermee s'ouvre apres la connexion`() {
        supplement = ecoleAvecTelephones
        lancer("PARENT")
        conteneur.messageTouche.value = MESSAGE
        attendre("Votre message s'ouvrira après la connexion")
        controler("connexion-message")
        seConnecter()
        attendreLaPageDuMessage()
        regle.waitUntil(15_000) { serveur.ecritures.isNotEmpty() }
        assertEquals("POST /notifications/$MESSAGE/read?source=push ", serveur.ecritures.single())
        // La page vient par-dessus l'accueil : on en revient.
        retour()
        attendre("Dernier bulletin")
    }

    @Test
    fun `un message d'une autre ecole la nomme et propose de l'ouvrir`() {
        supplement = ecoleAvecTelephones
        connecter("PARENT")
        attendre("Dernier bulletin")
        conteneur.messageTouche.value = AILLEURS
        attendre("Ouvrir École du Fleuve ?")
        attendre("Ce message vient de « École du Fleuve »")
        controler("message-autre-ecole")
        toucher("Ouvrir l'établissement")
        attendreLaPageDuMessage()
        assertEquals("t2", conteneur.session.profil?.etablissement?.id)
    }

    @Test
    fun `un message dont le droit est perdu le dit et reste lisible`() {
        supplement = ecoleAvecTelephones
        connecter("ENSEIGNANT")
        attendre("Faire l'appel")
        conteneur.messageTouche.value = MESSAGE
        attendre("Votre compte n'ouvre plus la page de ce message")
        controler("message-droit-perdu")
        toucher("Voir mes notifications")
        attendre("Réunion des parents")
        assertNull(conteneur.messageTouche.value)
    }

    @Test
    @Config(qualifiers = "w360dp-h740dp-night-xhdpi")
    fun `la proposition du telephone tient en sombre et en grand texte`() {
        RuntimeEnvironment.setFontScale(2f)
        push = PushDeTest()
        supplement = ecoleAvecTelephones
        connecter("PARENT")
        attendre("Prochain cours")
        toucher("Notifications")
        attendre("Il n'affiche qu'un titre")
        controler("sombre-grand-texte-proposition-telephone")
        toucherPlusBas("Plus tard")
        absents("Plus tard")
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

    private companion object {
        const val MESSAGE = "0199b2c4-6f10-7a3e-9c51-2f6f0d1b7a01"
        const val AILLEURS = "0199b2c4-6f10-7a3e-9c51-2f6f0d1b7a02"
        const val NOTES_A_COMPLETER = "0199b2c4-6f10-7a3e-9c51-2f6f0d1b7a03"

        const val RAPPEL_DE_NOTES = """{"id":"$NOTES_A_COMPLETER","notification_type":"evaluation.marks_missing",
            "title":"Notes à compléter","body":"Il manque 2 notes à Interrogation 2.","link":"/enseignement/evaluations/ev1",
            "data":{"evaluation_ids":["ev1"]},"read_at":null,"created_at":"2026-10-15T15:20:00Z"}"""

        const val MESSAGE_DE_BULLETIN = """{"id":"$MESSAGE","notification_type":"reportcard.published",
            "title":"Bulletin publié","body":"Le bulletin de Jean est disponible.","link":"/famille",
            "data":{"student_id":"11111111-1111-1111-1111-111111111111"},"read_at":null,"created_at":"2026-10-15T15:20:00Z"}"""

        const val PREFERENCES_AVEC_TELEPHONE = """{"items":[
            {"notification_type":"attendance.absence","label":"Absence d'un élève","description":"Une absence est enregistrée à l'appel.",
             "category":"attendance","locked_channels":[],"in_app":true,"email":true,"push":true}],
            "categories":[{"code":"attendance","label":"Présences"}],
            "channels":{"in_app":true,"email":true,"push":true},"push_platforms":["android"]}"""

        const val MOI_AILLEURS = """{"tenant":{"id":"t2","name":"École du Fleuve"},"roles":[{"code":"PARENT","name":"Parent / Tuteur"}],
            "permissions":[],"profiles":{"guardian_id":"g2"}}"""
    }
}
