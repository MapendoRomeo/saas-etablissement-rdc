package rdc.saasetablissement.app.ui.navigation

import kotlinx.serialization.json.JsonObject
import kotlinx.serialization.json.JsonPrimitive
import org.junit.Assert.assertEquals
import org.junit.Assert.assertNull
import org.junit.Test
import rdc.saasetablissement.app.domain.modele.NotificationRecue

class LiensInternesTest {
    private val id = "8bda5eca-5839-8f39-ad0f-6ba5dd50febf"
    private val autre = "0ca2c504-56b2-8046-a875-4bedafd2e385"

    private fun destination(lien: String?, type: String = "", eleve: String? = null) = destinationDe(
        NotificationRecue(
            id = "n1",
            type = type,
            titre = "Titre",
            corps = "Corps",
            lien = lien,
            donnees = JsonObject(eleve?.let { mapOf("student_id" to JsonPrimitive(it)) }.orEmpty()),
            creeA = "2026-10-16T06:41:00Z",
        ),
    )

    @Test
    fun `l'onglet du lien choisit la rubrique de l'enfant`() {
        assertEquals(Destination(Route.AbsencesEnfant(id), id), destination("/famille/$id?onglet=absences"))
        assertEquals(Destination(Route.BulletinsEnfant(id), id), destination("/famille/$id?onglet=bulletins"))
        assertEquals(Destination(Route.EmploiDuTempsEnfant(id), id), destination("/famille/$id?onglet=horaires"))
        assertEquals(Destination(Route.Enfant(id), id), destination("/famille/$id"))
    }

    @Test
    fun `une facture designe l'enfant qu'elle concerne`() {
        assertEquals(
            Destination(Route.Paiements, id),
            destination("/famille/$id?onglet=paiements", "invoice.issued", id),
        )
        assertEquals(Destination(Route.Paiements, autre), destination("/famille", "payment.recorded", autre))
    }

    @Test
    fun `un lien general s'appuie sur le type et l'eleve des donnees`() {
        assertEquals(Destination(Route.BulletinsEnfant(id), id), destination("/famille", "reportcard.published", id))
        assertEquals(Destination(Route.NotesEnfant(id), id), destination("/famille", "mark.corrected", id))
        assertEquals(Destination(Route.Enfants), destination("/famille", "evaluation.published"))
    }

    @Test
    fun `les liens du personnel menent a leur ecran`() {
        assertEquals(
            Destination(Route.FichesDePaie),
            destination("/compte/fiches-de-paie", "payroll.payslip_available"),
        )
        assertEquals(
            Destination(Route.Justificatifs),
            destination("/scolarite/presences?onglet=justificatifs&status=pending", "attendance.justification_submitted"),
        )
        assertNull(destination("/scolarite/presences", "attendance.justification_submitted"))
        assertNull(destination("/compte/sessions", "account.security"))
    }

    @Test
    fun `un lien inconnu, externe ou mal forme n'ouvre rien`() {
        listOf(null, "", "/", "/finances/depenses", "/personnel/paie/$id", "https://exemple.invalid/famille")
            .forEach { assertNull(it, destination(it, "invoice.issued", id)) }
    }

    @Test
    fun `un identifiant mal forme ramene a la liste des enfants`() {
        assertEquals(Destination(Route.Enfants), destination("/famille/pas-un-identifiant?onglet=notes"))
        assertEquals(Destination(Route.Enfants), destination("/famille", "reportcard.published", "../autre"))
    }
}
