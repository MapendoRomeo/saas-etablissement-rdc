package rdc.saasetablissement.app.domain.formats

import java.math.BigDecimal
import java.math.RoundingMode
import java.text.Normalizer
import java.time.DateTimeException
import java.time.DayOfWeek
import java.time.Instant
import java.time.LocalDate
import java.time.LocalTime
import java.time.OffsetDateTime
import java.time.ZoneId
import java.time.format.DateTimeFormatter
import java.time.format.TextStyle
import java.util.Locale

/** Formats d'affichage du produit (docs/ux/ux-design.md § 12.3). */
object Formats {
    /** Fuseau de référence de l'établissement, indépendant du réglage du téléphone. */
    val FUSEAU: ZoneId = ZoneId.of("Africa/Kinshasa")

    private val FRANCAIS: Locale = Locale.FRANCE
    private const val INSECABLE = '\u00A0'
    private const val KILO = 1024L
    private const val MEGA = KILO * KILO
    private val DATE_COURTE = DateTimeFormatter.ofPattern("dd/MM/yyyy", FRANCAIS)
    private val DATE_LONGUE = DateTimeFormatter.ofPattern("d MMMM yyyy", FRANCAIS)
    private val HEURE = DateTimeFormatter.ofPattern("HH:mm", FRANCAIS)

    fun dateCourte(date: LocalDate): String = DATE_COURTE.format(date)

    /** « 1er janvier 2027 », « 17 octobre 2026 ». */
    fun dateLongue(date: LocalDate): String {
        val texte = DATE_LONGUE.format(date)
        return if (date.dayOfMonth == 1) texte.replaceFirst("1 ", "1er ") else texte
    }

    /** « Vendredi 17 octobre 2026 ». */
    fun dateAvecJour(date: LocalDate): String = "${jour(date.dayOfWeek)} ${dateLongue(date)}"

    fun jour(jour: DayOfWeek): String =
        jour.getDisplayName(TextStyle.FULL, FRANCAIS).replaceFirstChar { it.titlecase(FRANCAIS) }

    fun heure(heure: LocalTime): String = HEURE.format(heure)

    fun heure(instant: Instant): String = HEURE.format(instant.atZone(FUSEAU))

    fun dateHeure(instant: Instant): String {
        val local = instant.atZone(FUSEAU)
        return "${DATE_COURTE.format(local)} à ${HEURE.format(local)}"
    }

    /** « aujourd'hui à 08:41 », « hier à 17:05 » ou la date complète. */
    fun dateHeureRelative(instant: Instant, maintenant: Instant): String {
        val jour = instant.atZone(FUSEAU).toLocalDate()
        val aujourdhui = maintenant.atZone(FUSEAU).toLocalDate()
        return when (jour) {
            aujourdhui -> "aujourd'hui à ${heure(instant)}"
            aujourdhui.minusDays(1) -> "hier à ${heure(instant)}"
            else -> dateHeure(instant)
        }
    }

    fun aujourdhui(maintenant: Instant): LocalDate = maintenant.atZone(FUSEAU).toLocalDate()

    /**
     * Montant en unités mineures : centimes pour l'USD (`120000` donne
     * « 1 200,00 USD »), francs entiers pour le CDF (`125000` donne « 125 000 CDF »).
     */
    fun montant(unitesMineures: Long, devise: String): String {
        val decimales = if (devise in DEVISES_SANS_DECIMALE) 0 else 2
        val valeur = BigDecimal.valueOf(unitesMineures, decimales)
        val parties = valeur.abs().toPlainString().split('.')
        val fraction = parties.getOrNull(1)?.let { ",$it" }.orEmpty()
        val signe = if (valeur.signum() < 0) "−" else ""
        return "$signe${grouper(parties[0])}$fraction$INSECABLE$devise"
    }

    /** « 70,5 % », une décimale au plus près. */
    fun pourcentage(valeur: BigDecimal): String =
        "${valeur.setScale(1, RoundingMode.HALF_UP).toPlainString().replace('.', ',')}$INSECABLE%"

    /** « 14,5 / 20 » ; les zéros décimaux inutiles sont retirés. */
    fun note(valeur: BigDecimal, maximum: BigDecimal): String =
        "${nombre(valeur)}$INSECABLE/$INSECABLE${nombre(maximum)}"

    fun nombre(valeur: BigDecimal): String {
        val texte = valeur.stripTrailingZeros().toPlainString()
        val negatif = texte.startsWith('-')
        val parties = texte.removePrefix("-").split('.')
        val decimales = parties.getOrNull(1)?.let { ",$it" }.orEmpty()
        return (if (negatif) "-" else "") + grouper(parties[0]) + decimales
    }

    /** Lit une note saisie avec une virgule ou un point ; `null` si ce n'est pas un nombre. */
    fun lireNombre(saisie: String): BigDecimal? {
        val texte = saisie.trim().replace(',', '.')
        if (!MOTIF_NOMBRE.matches(texte)) return null
        return texte.toBigDecimalOrNull()
    }

    /** Recherche comme celle du serveur : chaque mot, dans n'importe quel ordre, sans casse ni accents. */
    fun correspond(texte: String, recherche: String): Boolean {
        val simple = simplifier(texte)
        return simplifier(recherche).split(' ').all { it in simple }
    }

    private fun simplifier(texte: String): String =
        Normalizer.normalize(texte.trim(), Normalizer.Form.NFD).replace(ACCENTS, "").lowercase(FRANCAIS)

    /** « NOM POST-NOM Prénom », ordre des documents scolaires congolais. */
    fun nomComplet(nom: String?, postNom: String?, prenom: String?): String = listOfNotNull(
        nom?.trim()?.uppercase(FRANCAIS),
        postNom?.trim()?.uppercase(FRANCAIS),
        prenom?.trim(),
    ).filter(String::isNotEmpty).joinToString(" ")

    fun lireDate(texte: String?): LocalDate? = analyser(texte) { LocalDate.parse(it.take(10)) }

    fun lireHeure(texte: String?): LocalTime? = analyser(texte) { LocalTime.parse(it) }

    fun lireInstant(texte: String?): Instant? = analyser(texte) { OffsetDateTime.parse(it).toInstant() }

    /** « 640 Ko », « 1,8 Mo », comme sur le site. */
    fun taille(octets: Long): String {
        val (base, unite) = if (octets >= MEGA) MEGA to "Mo" else KILO to "Ko"
        val valeur = BigDecimal(octets).divide(BigDecimal(base), 1, RoundingMode.HALF_UP).max(BigDecimal.ONE)
        return "${nombre(valeur)}$INSECABLE$unite"
    }

    /** « 1 élève », « 28 élèves » ; en français, zéro reste au singulier. */
    fun compter(nombre: Int, singulier: String, pluriel: String = "${singulier}s"): String =
        "$nombre${INSECABLE}${if (nombre < 2) singulier else pluriel}"

    private fun grouper(entier: String): String = buildString {
        entier.forEachIndexed { index, chiffre ->
            if (index > 0 && (entier.length - index) % 3 == 0) append(INSECABLE)
            append(chiffre)
        }
    }

    private inline fun <T> analyser(texte: String?, lecture: (String) -> T): T? = try {
        texte?.trim()?.takeIf(String::isNotEmpty)?.let(lecture)
    } catch (_: DateTimeException) {
        null
    }

    private val DEVISES_SANS_DECIMALE = setOf("CDF")
    private val ACCENTS = Regex("[\\u0300-\\u036f]")
    private val MOTIF_NOMBRE = Regex("""\d{1,6}(\.\d{1,4})?""")
}
