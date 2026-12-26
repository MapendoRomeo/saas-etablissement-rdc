package rdc.saasetablissement.app.data.local

import android.content.Context
import androidx.test.core.app.ApplicationProvider
import kotlinx.coroutines.flow.first
import kotlinx.coroutines.test.runTest
import org.junit.After
import org.junit.Assert.assertEquals
import org.junit.Assert.assertNull
import org.junit.Test
import org.junit.runner.RunWith
import org.robolectric.RobolectricTestRunner
import org.robolectric.annotation.Config
import rdc.saasetablissement.app.data.synchro.FileSaisies
import rdc.saasetablissement.app.domain.modele.ContenuSaisie
import rdc.saasetablissement.app.domain.modele.Etablissement
import rdc.saasetablissement.app.domain.modele.ProfilSession
import rdc.saasetablissement.app.outils.ChiffreurDeTest
import rdc.saasetablissement.app.outils.HorlogeReglable

/** Requêtes SQL réelles, et persistance après fermeture de l'application. */
@RunWith(RobolectricTestRunner::class)
@Config(sdk = [34], application = android.app.Application::class)
class BaseLocaleTest {
    private val contexte = ApplicationProvider.getApplicationContext<Context>()
    private var base = BaseLocale.ouvrir(contexte)
    private val profil = ProfilSession("u1", "e@f.cd", Etablissement("t1", "École"))

    @After
    fun fermer() {
        base.close()
        contexte.deleteDatabase("saas-etablissement.db")
    }

    private fun rouvrir() {
        base.close()
        base = BaseLocale.ouvrir(contexte)
    }

    private fun file(horloge: HorlogeReglable = HorlogeReglable()) =
        FileSaisies(base.mutations(), ChiffreurDeTest, horloge)

    private fun note(eleve: String, titre: String = "Interrogation") =
        ContenuSaisie.Note("ev1", titre, eleve, eleve, null, absent = true)

    @Test
    fun `la file survit a la fermeture de l'application et garde son ordre`() = runTest {
        val horloge = HorlogeReglable()
        file(horloge).ajouter(profil, listOf(note("e2")))
        // Un réglage manuel de l'heure ne doit pas inverser les saisies.
        horloge.avancer(-3600)
        file(horloge).ajouter(profil, listOf(note("e1")))
        rouvrir()

        assertEquals(
            listOf("e2", "e1"),
            file().lister(profil).map { (it.contenu as ContenuSaisie.Note).inscriptionId },
        )
        assertEquals(2, base.mutations().compterNonEnvoyees())
    }

    @Test
    fun `une saisie interrompue redevient a envoyer`() = runTest {
        base.mutations().ecrire(listOf(mutation("a", "SYNCING"), mutation("b", "SYNCED")))

        base.mutations().reprendreInterrompues()

        assertEquals(listOf("PENDING", "SYNCED"), base.mutations().lister("t1", "u1").map { it.statut })
    }

    @Test
    fun `seules les anciennes saisies envoyees sont oubliees`() = runTest {
        base.mutations().ecrire(
            listOf(
                mutation("ancienne", "SYNCED", synchroniseA = 10),
                mutation("recente", "SYNCED", synchroniseA = 100),
                mutation("en-attente", "PENDING"),
            ),
        )

        base.mutations().effacerEnvoyeesAvant(50)

        assertEquals(listOf("recente", "en-attente"), base.mutations().lister("t1", "u1").map { it.id })
    }

    @Test
    fun `les donnees sont cloisonnees par etablissement et par compte`() = runTest {
        base.documents().ecrire(DocumentEntite("t1", "u1", "cle", byteArrayOf(1), 1))
        base.mutations().ecrire(listOf(mutation("a", "PENDING")))

        assertNull(base.documents().lire("t2", "u1", "cle"))
        assertNull(base.documents().lire("t1", "u2", "cle"))
        assertEquals(1L, base.documents().observer("t1", "u1", "cle").first()?.recuA)
        assertEquals(emptyList<MutationEntite>(), base.mutations().lister("t2", "u1"))
    }

    private fun mutation(id: String, statut: String, synchroniseA: Long? = null) = MutationEntite(
        id = id, cleIdempotence = id, etablissementId = "t1", utilisateurId = "u1", type = "mark.record",
        cible = id, charge = byteArrayOf(1), creeA = 0, statut = statut, synchroniseA = synchroniseA,
    )
}
