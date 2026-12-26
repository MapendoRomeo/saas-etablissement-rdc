@file:UseSerializers(SerialiseurDecimal::class)

package rdc.saasetablissement.app.domain.modele

import java.math.BigDecimal
import kotlinx.serialization.SerialName
import kotlinx.serialization.Serializable
import kotlinx.serialization.UseSerializers

// Espace famille, en lecture seule (contrats-modules.md § 4.12).

@Serializable
data class Enfant(
    @SerialName("student") val eleve: RefEleve,
    @SerialName("class") val classe: RefClasse? = null,
    @SerialName("relationship_type") val lien: String? = null,
    @SerialName("year") val annee: RefNommee? = null,
    @SerialName("alerts") val alertes: AlertesEnfant = AlertesEnfant(),
    @SerialName("latest_report_card") val dernierBulletin: BulletinPublie? = null,
    /** Nul si le compte n'a pas accès aux finances (élève). */
    @SerialName("balances") val soldes: List<TotalDevise>? = null,
)

@Serializable
data class AlertesEnfant(
    @SerialName("absences_30d") val absences30Jours: Int = 0,
    /** Part de ces absences relevée cours par cours. */
    @SerialName("absent_lessons_30d") val cours30Jours: Int = 0,
    @SerialName("late_30d") val retards30Jours: Int = 0,
    @SerialName("unread_report_cards") val bulletinsNonLus: Int = 0,
    @SerialName("overdue_invoices") val facturesEnRetard: Int = 0,
)

@Serializable
data class NotesEnfant(
    @SerialName("periods") val periodes: List<PeriodeRef> = emptyList(),
    @SerialName("subjects") val matieres: List<NotesMatiere> = emptyList(),
)

@Serializable
data class NotesMatiere(
    @SerialName("subject") val matiere: RefNommee,
    val coefficient: BigDecimal? = null,
    @Serializable(SerialiseurLibelle::class)
    @SerialName("teacher") val enseignant: String? = null,
    val evaluations: List<NotePubliee> = emptyList(),
)

@Serializable
data class NotePubliee(
    val id: String,
    @SerialName("title") val titre: String,
    @Serializable(SerialiseurLibelle::class)
    @SerialName("category") val categorie: String? = null,
    val date: String? = null,
    @SerialName("score") val note: BigDecimal? = null,
    @SerialName("max_score") val maximum: BigDecimal,
    @SerialName("is_absent") val absent: Boolean = false,
    @SerialName("comment") val commentaire: String? = null,
)

@Serializable
data class BulletinPublie(
    val id: String,
    @SerialName("number") val numero: String? = null,
    @Serializable(SerialiseurLibelle::class)
    @SerialName("period") val periode: String? = null,
    val type: String? = null,
    @SerialName("percentage") val pourcentage: BigDecimal? = null,
    @SerialName("rank") val rang: Int? = null,
    @SerialName("class_size") val effectif: Int? = null,
    @Serializable(SerialiseurLibelle::class)
    @SerialName("decision") val decision: String? = null,
    @SerialName("published_at") val publieA: String? = null,
)

@Serializable
data class FinancesEnfant(
    @SerialName("currency_totals") val totaux: List<TotalDevise> = emptyList(),
    @SerialName("invoices") val factures: List<Facture> = emptyList(),
    @SerialName("payments") val paiements: List<PaiementRecu> = emptyList(),
)

@Serializable
data class TotalDevise(
    @SerialName("currency") val devise: String,
    @SerialName("invoiced_minor") val facture: Long = 0,
    @SerialName("credited_minor") val avoirs: Long = 0,
    @SerialName("paid_minor") val paye: Long = 0,
    @SerialName("balance_minor") val solde: Long = 0,
    @SerialName("overdue_minor") val enRetard: Long = 0,
    /** Versé d'avance, encore à utiliser : sans rapport avec les avoirs. */
    @SerialName("credit_minor") val avance: Long = 0,
)

@Serializable
data class Facture(
    val id: String,
    @SerialName("number") val numero: String? = null,
    @SerialName("issue_date") val emission: String? = null,
    @SerialName("due_date") val echeance: String? = null,
    @SerialName("currency") val devise: String,
    /** Remise déjà déduite du total. */
    @SerialName("discount_minor") val remise: Long = 0,
    @SerialName("total_minor") val total: Long,
    /** Avoirs, à déduire du total pour retrouver le reste. */
    @SerialName("credited_minor") val avoir: Long = 0,
    @SerialName("paid_minor") val paye: Long = 0,
    @SerialName("balance_minor") val solde: Long = 0,
    val status: String = "",
    @SerialName("overdue") val enRetard: Boolean = false,
    @SerialName("next_due_date") val prochaineEcheance: String? = null,
    /** Échéances en vigueur : celles accordées à la famille s'il y en a, sinon celles des frais. */
    @SerialName("installments") val echeances: List<Echeance> = emptyList(),
    /** Dates de paiement accordées à cette seule famille ; nul si aucune. */
    @SerialName("payment_plan") val echeancier: Echeancier? = null,
) {
    /** Des avoirs couvrent tout : personne n'a payé, « Payée » serait faux. */
    val soldeeParAvoir: Boolean get() = status == "paid" && avoir > 0 && avoir >= total
}

@Serializable
data class Echeance(
    @SerialName("label") val libelle: String = "",
    @SerialName("due_date") val date: String? = null,
    @SerialName("amount_minor") val montant: Long,
    @SerialName("paid_minor") val couvert: Long = 0,
    @SerialName("overdue") val enRetard: Boolean = false,
) {
    val reste: Long get() = (montant - couvert).coerceAtLeast(0)
}

@Serializable
data class Echeancier(
    @SerialName("reason") val motif: String? = null,
    @SerialName("granted_at") val accordeA: String? = null,
)

/** Remise demandée pour un enfant (`GET /finance/discounts`) ; une famille ne reçoit que les décisions. */
@Serializable
data class Remise(
    val id: String,
    @SerialName("year") val annee: RefNommee? = null,
    /** Nul : la remise porte sur tous les frais de l'année. */
    @SerialName("fee") val frais: RefNommee? = null,
    @SerialName("percentage") val pourcentage: BigDecimal? = null,
    @SerialName("amount_minor") val montant: Long? = null,
    @SerialName("currency") val devise: String? = null,
    @SerialName("reason") val motif: String = "",
    val status: String,
    @SerialName("decided_at") val decideeA: String? = null,
    /** Mot de l'école, écrit pour la famille. */
    @SerialName("decision_note") val reponse: String? = null,
    /** Ce que les factures de l'enfant ont déjà eu en moins grâce à elle. */
    @SerialName("applied") val deduit: List<MontantDeduit> = emptyList(),
) {
    val accordee: Boolean get() = status == "approved"
}

@Serializable
data class MontantDeduit(
    @SerialName("amount_minor") val montant: Long,
    @SerialName("currency") val devise: String,
)

@Serializable
data class PaiementRecu(
    val id: String,
    @SerialName("number") val numero: String? = null,
    @SerialName("paid_at") val payeA: String? = null,
    @SerialName("amount_minor") val montant: Long,
    @SerialName("currency") val devise: String,
    @Serializable(SerialiseurLibelle::class)
    @SerialName("method") val moyen: String? = null,
    @SerialName("receipt_id") val recuId: String? = null,
    @SerialName("receipt_number") val recuNumero: String? = null,
)

/** Document que l'école partage avec la famille (`GET /documents`, contrats-modules.md § 4). */
@Serializable
data class DocumentPartage(
    val id: String,
    @SerialName("title") val titre: String? = null,
    @SerialName("category_label") val categorie: String? = null,
    @SerialName("original_filename") val nomFichier: String? = null,
    @SerialName("mime_type") val typeMime: String? = null,
    @SerialName("can_download") val telechargeable: Boolean = false,
    @SerialName("created_at") val creeA: String? = null,
) {
    val nom: String get() = listOf(titre, nomFichier).firstOrNull { !it.isNullOrBlank() } ?: "Document"
}

/** Demande d'un lien signé pour un seul PDF, désigné par son chemin dans l'API (`POST /downloads`). */
@Serializable
data class DemandeLien(@SerialName("path") val chemin: String)

/** Adresse, relative à l'API, qui vaut autorisation pendant quelques minutes. */
@Serializable
data class LienSigne(val url: String)

/** Adresse de lecture de courte durée : elle porte sa propre autorisation, le jeton de session n'y va jamais. */
@Serializable
data class LienDocument(
    val url: String,
    @SerialName("original_filename") val nomFichier: String? = null,
    @SerialName("mime_type") val typeMime: String? = null,
)
