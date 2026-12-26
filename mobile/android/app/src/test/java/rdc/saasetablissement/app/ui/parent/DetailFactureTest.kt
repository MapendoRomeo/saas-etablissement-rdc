package rdc.saasetablissement.app.ui.parent

import org.junit.Assert.assertEquals
import org.junit.Test
import rdc.saasetablissement.app.domain.modele.Facture

/** Ce que la famille lit sous le numéro d'une facture. */
class DetailFactureTest {
    private val facture = Facture(
        id = "f1",
        echeance = "2026-12-14",
        devise = "USD",
        total = 12_000,
        paye = 0,
        solde = 12_000,
        status = "issued",
    )

    @Test
    fun `sans remise ni avoir, rien ne s'ajoute`() {
        assertEquals("À payer · échéance 14/12/2026", detailFacture(facture))
        assertEquals("Annulée · échéance 14/12/2026", detailFacture(facture.copy(status = "void")))
    }

    @Test
    fun `remise et avoir se lisent avant ce qui reste`() {
        assertEquals(
            "Remise déjà comprise : 20,00\u00A0USD\nAvoir déduit : 30,00\u00A0USD\n" +
                "Reste 90,00\u00A0USD · échéance 14/12/2026",
            // Rien n'est encore payé : l'avoir seul a réduit le reste.
            detailFacture(facture.copy(remise = 2_000, avoir = 3_000, solde = 9_000)),
        )
        assertEquals(
            "Avoir déduit : 30,00\u00A0USD\nEn retard, reste 50,00\u00A0USD · échéance 14/12/2026",
            detailFacture(
                facture.copy(avoir = 3_000, paye = 4_000, solde = 5_000, status = "partially_paid", enRetard = true),
            ),
        )
    }

    @Test
    fun `une facture couverte par des avoirs ne se dit pas payee`() {
        val soldee = facture.copy(avoir = 12_000, solde = 0, status = "paid")
        assertEquals("Soldée par avoir", etatFacture(soldee))
        assertEquals("Payée", etatFacture(soldee.copy(avoir = 2_000, paye = 10_000)))
        // Une exonération totale est aussi « paid », sans avoir.
        assertEquals("Payée", etatFacture(facture.copy(total = 0, solde = 0, status = "paid")))
    }
}
