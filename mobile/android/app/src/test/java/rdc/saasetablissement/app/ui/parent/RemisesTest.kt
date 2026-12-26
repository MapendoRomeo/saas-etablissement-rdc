package rdc.saasetablissement.app.ui.parent

import io.ktor.http.HttpStatusCode
import kotlinx.coroutines.flow.last
import kotlinx.coroutines.test.StandardTestDispatcher
import kotlinx.coroutines.test.runTest
import kotlinx.serialization.serializer
import org.junit.Assert.assertEquals
import org.junit.Assert.assertFalse
import org.junit.Assert.assertNull
import org.junit.Assert.assertTrue
import org.junit.Test
import rdc.saasetablissement.app.data.reseau.decoder
import rdc.saasetablissement.app.domain.modele.Echeance
import rdc.saasetablissement.app.domain.modele.FinancesEnfant
import rdc.saasetablissement.app.domain.modele.MontantDeduit
import rdc.saasetablissement.app.outils.BancScolaire
import rdc.saasetablissement.app.outils.json
import rdc.saasetablissement.app.outils.refus

/** Ce que la famille lit des décisions de l'école sur ses frais (US-13-06). */
class RemisesTest {
    private val repartiteur = StandardTestDispatcher()

    @Test
    fun `une remise accordee ou refusee se lit avec sa date et son motif`() = runTest(repartiteur) {
        val banc = BancScolaire(repartiteur) { json(REMISES) }
        banc.session.demarrer()

        val remises = banc.scolarite.remisesEnfant("e1").last().valeur.orEmpty()

        val requete = banc.serveur.requetes.last()
        assertEquals("/api/v1/finance/discounts", requete.url.encodedPath)
        assertEquals("e1", requete.url.parameters["student_id"])
        assertEquals(listOf("25\u00A0% sur Minerval", "50,00\u00A0USD sur tous les frais"), remises.map(::titreRemise))
        assertEquals(
            "Accordée le 25 décembre 2026 · 2026-2027\nMotif de la demande : Deuxième enfant inscrit\n" +
                "Réponse de l'école : Valable toute l'année.\nDéjà déduit de vos factures : 50,00\u00A0USD",
            detailRemise(remises[0]),
        )
        assertEquals(
            "Refusée le 1er décembre 2026 · 2026-2027\nMotif de la demande : Demande tardive\n" +
                "Pour en parler, adressez-vous à l'école.",
            detailRemise(remises[1]),
        )
    }

    @Test
    fun `une remise pas encore deduite l'annonce, seulement pour l'annee en cours`() = runTest(repartiteur) {
        val banc = BancScolaire(repartiteur) { json(REMISES) }
        banc.session.demarrer()
        val accordee = banc.scolarite.remisesEnfant("e1").last().valeur.orEmpty().first().copy(deduit = emptyList())
        assertTrue(detailRemise(accordee, "2026-2027").endsWith("Elle sera déduite de la prochaine facture."))
        assertFalse(detailRemise(accordee, "2027-2028").contains("prochaine facture"))
        // Deux devises ne s'additionnent jamais.
        val deuxDevises = accordee.copy(deduit = listOf(MontantDeduit(5_000, "USD"), MontantDeduit(125_000, "CDF")))
        assertTrue(detailRemise(deuxDevises).endsWith("Déjà déduit de vos factures : 50,00\u00A0USD et 125\u00A0000\u00A0CDF"))
    }

    @Test
    fun `un compte sans acces aux finances ne lit aucune remise`() = runTest(repartiteur) {
        val banc = BancScolaire(repartiteur) { refus(HttpStatusCode.Forbidden, "FORBIDDEN") }
        banc.session.demarrer()
        val etat = banc.scolarite.remisesEnfant("e1").last()
        assertNull(etat.valeur)
        assertEquals(false, etat.erreur?.estTemporaire)
    }

    @Test
    fun `les echeances accordees suivent la facture qu'elles concernent`() {
        val finances = decoder(serializer<FinancesEnfant>(), FINANCES)
        val (avecPlan, sansPlan) = finances.factures

        assertEquals("Le 25 décembre 2026\nMotif : Perte d'emploi du père", detailEcheancier(avecPlan.echeancier!!))
        assertEquals(listOf(6_668L, 6_666L, 6_666L), avecPlan.echeances.map { it.montant })
        // La prochaine date attendue, pas la dernière.
        assertTrue(detailFacture(avecPlan).endsWith("échéance 15/01/2027"))
        assertNull(sansPlan.echeancier)
        assertTrue(detailFacture(sansPlan).endsWith("échéance 01/10/2026"))
    }

    @Test
    fun `chaque echeance dit ou elle en est`() {
        val echeance = Echeance(libelle = "Échéance 1", date = "2027-01-15", montant = 6_668)
        assertEquals("Avant le 15/01/2027", etatEcheance(echeance))
        assertEquals("Avant le 15/01/2027, déjà payée en partie", etatEcheance(echeance.copy(couvert = 1_000)))
        assertEquals("En retard depuis le 15/01/2027", etatEcheance(echeance.copy(enRetard = true)))
        assertEquals("Payée", etatEcheance(echeance.copy(couvert = 6_668)))
        // Un avoir couvre les échéances des frais sans que personne n'ait payé.
        assertEquals("Soldée", etatEcheance(echeance.copy(couvert = 6_668), parAvoir = true))
        assertEquals("Avant le 15/01/2027, déjà soldée en partie", etatEcheance(echeance.copy(couvert = 1_000), parAvoir = true))
    }

    private companion object {
        const val REMISES = """{"items":[
            {"id":"r1","student":{"id":"e1","matricule":"ELV-1","display_name":"Kabila Aline"},"class":null,
             "academic_year_id":"y1","year":{"id":"y1","name":"2026-2027"},"fee":{"id":"f1","name":"Minerval"},
             "discount_type":"percentage","percentage":"25","amount_minor":null,"currency":null,"remaining_minor":null,
             "applied":[{"currency":"USD","amount_minor":5000,"invoice_count":1}],"reason":"Deuxième enfant inscrit",
             "status":"approved","decided_at":"2026-12-25T10:12:00Z","decision_note":"Valable toute l'année.",
             "requested_by":null,"decided_by":null,"created_at":"2026-12-24T08:00:00Z"},
            {"id":"r2","student":{"id":"e1","matricule":"ELV-1","display_name":"Kabila Aline"},"class":null,
             "academic_year_id":"y1","year":{"id":"y1","name":"2026-2027"},"fee":null,
             "discount_type":"fixed","percentage":null,"amount_minor":5000,"currency":"USD","remaining_minor":5000,
             "applied":[],"reason":"Demande tardive","status":"rejected","decided_at":"2026-12-01T10:12:00Z",
             "decision_note":null,"requested_by":null,"decided_by":null,"created_at":"2026-11-24T08:00:00Z"}],
            "page":1,"page_size":100,"total":2,"pending_count":0}"""
        const val FINANCES = """{"currency_totals":[],"payments":[],"invoices":[
            {"id":"f1","number":"FAC-1","currency":"USD","total_minor":30000,"paid_minor":10000,"credited_minor":0,
             "balance_minor":20000,"status":"partially_paid","due_date":"2027-04-15","next_due_date":"2027-01-15","overdue":false,
             "payment_plan":{"amount_minor":20000,"reason":"Perte d'emploi du père","granted_at":"2026-12-25T10:12:00Z"},
             "installments":[
              {"sequence":1,"label":"Échéance 1","due_date":"2027-01-15","amount_minor":6668,"paid_minor":0,"overdue":false},
              {"sequence":2,"label":"Échéance 2","due_date":"2027-02-15","amount_minor":6666,"paid_minor":0,"overdue":false},
              {"sequence":3,"label":"Échéance 3","due_date":"2027-04-15","amount_minor":6666,"paid_minor":0,"overdue":false}]},
            {"id":"f2","number":"FAC-2","currency":"USD","total_minor":5000,"paid_minor":0,"balance_minor":5000,
             "status":"issued","due_date":"2026-10-01","next_due_date":null,"overdue":true,"payment_plan":null,"installments":[]}]}"""
    }
}
