package rdc.saasetablissement.app.domain.modele

import kotlinx.serialization.SerialName
import kotlinx.serialization.Serializable

/**
 * Fiche de paie de la personne connectée (`GET /payroll/me/payslips`). Un salaire se lit en
 * ligne seulement : il n'est jamais écrit sur l'appareil.
 */
@Serializable
data class FicheDePaie(
    val id: String,
    @SerialName("number") val numero: String? = null,
    @SerialName("period_label") val periode: String,
    @SerialName("period_start") val debut: String? = null,
    @SerialName("currency") val devise: String,
    @SerialName("net_minor") val net: Long,
    /** Nulle tant que le versement n'a pas abouti. */
    @SerialName("payment_date") val verseeLe: String? = null,
    /** `paid`, `pending` ou `cancelled` ; absent d'un serveur plus ancien. */
    @SerialName("payment_status") val versement: String? = null,
) {
    val annulee: Boolean get() = versement == "cancelled"
}
