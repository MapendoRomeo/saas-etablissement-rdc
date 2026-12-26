package rdc.saasetablissement.app.domain.modele

import java.math.BigDecimal
import kotlinx.serialization.serializer
import org.junit.Assert.assertEquals
import org.junit.Assert.assertNull
import org.junit.Assert.assertTrue
import org.junit.Test
import rdc.saasetablissement.app.data.reseau.decoder

/** Lit les formes JSON décrites dans docs/architecture/contrats-modules.md. */
class ContratsTest {
    private inline fun <reified T> lire(texte: String): T = decoder(serializer<T>(), texte)

    @Test
    fun `l'identite et les droits`() {
        val moi: Moi = lire(
            """{"user":{"id":"u1","email":"e@f.cd"},"tenant":{"id":"t1","name":"École","status":"active",
                "base_currency":"USD","timezone":"Africa/Kinshasa"},"membership_id":"m1","is_owner":false,
                "roles":[{"kind":"system","code":"ENSEIGNANT","name":"Enseignant"}],
                "permissions":["attendance.create"],"platform_permissions":[],"person":null,
                "profiles":{"teacher_id":"p1","student_id":null,"guardian_id":null,"employee_id":null},
                "current_year":{"id":"y1","name":"2026-2027","status":"active"},"periods":[]}""",
        )
        assertEquals("p1", moi.profils.enseignantId)
        assertNull(moi.personne)
        assertEquals("2026-2027", moi.annee?.nom)
    }

    @Test
    fun `une feuille de notes, decimaux en chaine ou en nombre`() {
        val feuille: FeuilleNotes = lire(
            """{"evaluation":{"id":"e1","title":"Interro","class_subject_id":"cs","class":{"id":"c1","display_name":"1re A"},
                "subject":{"id":"m1","name":"Maths"},"period":{"id":"p1","name":"P1","status":"open"},
                "category":{"id":"k","name":"Interrogation","kind":"continuous"},"evaluation_date":"2026-10-10",
                "max_score":"20.00","weight":"1.00","status":"open","entered_count":1,"student_count":2,"version":1},
                "editable":true,"marks":[
                {"enrollment_id":"i1","student":{"id":"s1","matricule":"ELV-1","display_name":"Kabila Aline"},
                 "mark_id":"n1","score":"16.50","is_absent":false,"comment":null,"status":"draft","version":3},
                {"enrollment_id":"i2","student":{"id":"s2","matricule":"ELV-2","display_name":"Mukendi Jean"},
                 "mark_id":null,"score":null,"is_absent":false,"comment":null,"status":null,"version":null}]}""",
        )
        assertEquals("Interrogation", feuille.evaluation.categorie)
        assertEquals(BigDecimal("16.50"), feuille.lignes[0].note)
        assertNull(feuille.lignes[1].note)
        assertNull(feuille.lignes[1].version)
    }

    @Test
    fun `une feuille d'appel et son historique`() {
        val feuille: FeuillePresence = lire(
            """{"id":"s1","class":{"id":"c1","display_name":"1re A"},"date":"2026-10-16","session_type":"daily",
                "status":"locked","version":2,"records":[
                {"enrollment_id":"i1","student":{"id":"e1","display_name":"A"},"status":"absent_justified","minutes_late":null,"note":null,"version":1},
                {"enrollment_id":"i2","student":{"id":"e2","display_name":"B"},"status":null,"minutes_late":null,"note":null,"version":null}]}""",
        )
        assertTrue(feuille.verrouillee)
        assertEquals(StatutPresence.Justifie, feuille.lignes[0].status)
        assertNull(feuille.lignes[1].status)

        val historique: HistoriquePresences = lire(
            """{"summary":{"present":20,"absent":1,"justified":1,"late":2,"rate":"91.7"},
                "records":[{"date":"2026-10-01","session_type":"daily","status":"statut_futur","minutes_late":null,"note":null}]}""",
        )
        assertEquals(2, historique.bilan.retards)
        // Un statut inconnu de cette version n'empêche pas de lire le reste.
        assertNull(historique.evenements.single().status)
    }

    @Test
    fun `la situation financiere d'un enfant`() {
        val finances: FinancesEnfant = lire(
            """{"currency_totals":[{"currency":"CDF","invoiced_minor":125000,"paid_minor":25000,"balance_minor":100000,"overdue_minor":0}],
                "invoices":[{"id":"f1","number":"FAC-2026-00001","student":{},"class":{},"issue_date":"2026-09-01","due_date":"2026-10-01",
                "currency":"CDF","subtotal_minor":125000,"discount_minor":0,"total_minor":125000,"paid_minor":25000,"balance_minor":100000,
                "status":"partially_paid","overdue":true}],
                "payments":[{"id":"p1","number":"PAI-1","paid_at":"2026-09-15T08:00:00Z","amount_minor":25000,"currency":"CDF",
                "method":"Espèces","receipt_id":"r1","receipt_number":"REC-1"}]}""",
        )
        assertEquals(100_000L, finances.totaux.single().solde)
        assertTrue(finances.factures.single().enRetard)
        assertEquals("Espèces", finances.paiements.single().moyen)
        // Une API plus ancienne ne parle pas d'avoirs.
        assertEquals(0L, finances.totaux.single().avoirs)
        assertEquals(0L, finances.factures.single().avoir)
    }

    @Test
    fun `une facture porte sa remise et ses avoirs`() {
        val finances: FinancesEnfant = lire(
            """{"currency_totals":[{"currency":"USD","invoiced_minor":12000,"credited_minor":3000,"paid_minor":0,
                "balance_minor":9000,"overdue_minor":0}],
                "invoices":[{"id":"f1","number":"FAC-2026-00001","issue_date":"2026-09-01","due_date":"2026-10-01",
                "currency":"USD","subtotal_minor":14000,"discount_minor":2000,"total_minor":12000,"credited_minor":3000,
                "paid_minor":0,"balance_minor":9000,"status":"issued","overdue":false,
                "credit_notes":[{"id":"a1","number":"AV-2026-00001","amount_minor":3000,"released_minor":0,
                "reason":"Erreur de tarif","issued_at":"2026-09-10T08:00:00Z"}]}],"payments":[]}""",
        )
        assertEquals(3_000L, finances.totaux.single().avoirs)
        assertEquals(2_000L, finances.factures.single().remise)
        assertEquals(3_000L, finances.factures.single().avoir)
    }

    @Test
    fun `un libelle peut etre un texte ou une reference`() {
        val texte: BulletinPublie = lire("""{"id":"b1","period":"1er semestre","percentage":"70.5","rank":3,"class_size":28}""")
        val objet: BulletinPublie = lire("""{"id":"b1","period":{"id":"p1","name":"1er semestre"},"decision":null}""")
        assertEquals("1er semestre", texte.periode)
        assertEquals("1er semestre", objet.periode)
        assertNull(objet.decision)
    }
}
