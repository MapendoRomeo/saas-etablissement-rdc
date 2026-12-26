package rdc.saasetablissement.app.data.appareil

import io.ktor.http.HttpHeaders
import io.ktor.http.HttpMethod
import java.io.IOException
import kotlinx.coroutines.test.StandardTestDispatcher
import kotlinx.coroutines.test.runTest
import org.junit.Assert.assertEquals
import org.junit.Assert.assertFalse
import org.junit.Assert.assertTrue
import org.junit.Test
import rdc.saasetablissement.app.data.reseau.ApiAuthentifiee
import rdc.saasetablissement.app.outils.BancScolaire
import rdc.saasetablissement.app.outils.PushDeTest
import rdc.saasetablissement.app.outils.json
import rdc.saasetablissement.app.outils.sessionOuverte
import rdc.saasetablissement.app.outils.texte

/** Le téléphone est inscrit pour la session ouverte, et pour elle seule (US-21-07). */
class InscriptionTelephoneTest {
    private val repartiteur = StandardTestDispatcher()
    private val push = PushDeTest()
    private var autorisee = true
    private var enPanne = false

    private val banc = BancScolaire(repartiteur) { requete ->
        if (enPanne) throw IOException("coupure")
        val chemin = requete.url.encodedPath
        when {
            chemin.endsWith("/auth/login") -> json(sessionOuverte("a3", "r4"))
            chemin.endsWith("/auth/switch-tenant") -> json(sessionOuverte("a2", "r3", etablissement = "t2"))
            else -> json("{}")
        }
    }

    private fun telephone(service: ServicePush = push) = InscriptionTelephone(
        service, ApiAuthentifiee(banc.serveur.client, banc.session), banc.session, { autorisee }, "samsung SM-A155F",
    )

    private fun inscriptions() = banc.serveur.requetes.filter { it.url.encodedPath.endsWith("/notifications/devices") }

    @Test
    fun `le telephone s'inscrit une fois, avec son jeton et son modele`() = runTest(repartiteur) {
        val telephone = telephone()
        telephone.accorder()
        assertEquals("la session n'est pas encore relue", 0, push.demandes)

        banc.session.demarrer()
        repeat(3) { telephone.accorder() }

        val envoi = inscriptions().single()
        assertEquals(HttpMethod.Post, envoi.method)
        assertEquals("https://api.test/api/v1/notifications/devices", envoi.url.toString())
        assertEquals("Bearer a1", envoi.headers[HttpHeaders.Authorization])
        assertEquals("""{"platform":"android","token":"jeton-1","device_name":"samsung SM-A155F"}""", envoi.texte)
        assertFalse(telephone.echec.value)
    }

    @Test
    fun `un jeton renouvele est transmis`() = runTest(repartiteur) {
        banc.session.demarrer()
        val telephone = telephone()
        telephone.accorder()
        push.valeur = "jeton-2"
        telephone.accorder()

        assertEquals(2, inscriptions().size)
        assertTrue("\"token\":\"jeton-2\"" in inscriptions().last().texte)
    }

    @Test
    fun `sans autorisation, aucun jeton n'est cree ni transmis`() = runTest(repartiteur) {
        autorisee = false
        banc.session.demarrer()
        val telephone = telephone()
        telephone.accorder()
        assertEquals(0, push.demandes)
        assertTrue(inscriptions().isEmpty())
        assertFalse("un refus n'est pas une panne", telephone.echec.value)

        autorisee = true
        telephone.accorder()
        assertEquals(1, inscriptions().size)

        // Coupées ensuite dans les réglages du téléphone : Google n'apprend plus rien.
        autorisee = false
        telephone.accorder()
        assertEquals(2, push.oublis)
        assertEquals(1, inscriptions().size)
    }

    @Test
    fun `la deconnexion detruit le jeton, meme sans reseau`() = runTest(repartiteur) {
        banc.session.demarrer()
        val telephone = telephone()
        telephone.accorder()
        enPanne = true
        assertFalse("le serveur n'a pas pu être prévenu", banc.session.deconnecter())
        telephone.accorder()

        assertEquals(1, push.oublis)
        assertEquals(1, inscriptions().size)
    }

    @Test
    fun `chaque session s'inscrit pour elle-meme`() = runTest(repartiteur) {
        banc.session.demarrer()
        val telephone = telephone()
        telephone.accorder()
        // Le serveur a retiré le téléphone avec la session de la première école.
        banc.session.changerEtablissement("t2")
        telephone.accorder()
        assertEquals("Bearer a2", inscriptions().last().headers[HttpHeaders.Authorization])

        // Même compte, même jeton : c'est pourtant une autre session, même si la fermeture est passée inaperçue.
        banc.session.deconnecter()
        banc.session.connecter("jean@ecole.cd", "mot-de-passe-de-test")
        telephone.accorder()
        assertEquals(listOf("Bearer a1", "Bearer a2", "Bearer a3"), inscriptions().map { it.headers[HttpHeaders.Authorization] })
    }

    @Test
    fun `une inscription manquee se dit, puis se reprend`() = runTest(repartiteur) {
        banc.session.demarrer()
        val telephone = telephone()
        enPanne = true
        telephone.accorder()
        assertTrue(telephone.echec.value)
        enPanne = false
        telephone.accorder()
        assertFalse(telephone.echec.value)
        assertTrue(inscriptions().isNotEmpty())
    }

    @Test
    fun `sans les services de Google, le telephone n'est pas dit inscrit`() = runTest(repartiteur) {
        push.valeur = null
        banc.session.demarrer()
        val telephone = telephone()
        telephone.accorder()
        assertTrue(telephone.echec.value)
        assertTrue(inscriptions().isEmpty())
    }

    @Test
    fun `sans reglages Firebase, rien n'est demande ni envoye`() = runTest(repartiteur) {
        banc.session.demarrer()
        val telephone = telephone(PushAbsent)
        telephone.accorder()
        assertTrue(banc.serveur.requetes.isEmpty())
        assertFalse(telephone.echec.value)
    }
}
