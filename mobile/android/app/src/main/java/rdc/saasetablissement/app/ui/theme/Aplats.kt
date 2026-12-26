package rdc.saasetablissement.app.ui.theme

import java.text.Normalizer
import java.util.Locale

/**
 * Aplats de couleur (direction artistique § 3). Un aplat dit de quoi l'on parle :
 * une matière, une rubrique, une personne. Jamais un état, qui a sa propre couleur
 * et toujours un mot. [Sarcelle] ne sert qu'aux couvertures, [Brume] est neutre.
 */
enum class Aplat { Menthe, Ciel, Lilas, Rose, Beurre, Peche, Sauge, Brume, Sarcelle }

private val SUITE = listOf(
    Aplat.Menthe, Aplat.Ciel, Aplat.Lilas, Aplat.Rose, Aplat.Beurre, Aplat.Peche, Aplat.Sauge,
)

/**
 * Couleur stable d'une clé : la même personne garde la sienne partout. Même calcul que
 * le site (`web/src/components/patterns/aplats.ts`), pour la même couleur des deux côtés.
 */
fun aplatDe(cle: String): Aplat {
    var somme = 0
    var index = 0
    while (index < cle.length) {
        val caractere = cle.codePointAt(index)
        somme = (somme * 31 + caractere) % 1_000_003
        index += Character.charCount(caractere)
    }
    return SUITE[somme % SUITE.size]
}

/** Comme les protège-cahiers : une famille de matières, une couleur. La première reconnue l'emporte. */
private val MATIERES = listOf(
    Regex("math|algebre|geometrie|calcul|arithm|statist|mesure|grandeur") to Aplat.Ciel,
    Regex("franc|lecture|ecriture|orthograph|grammaire|redaction|latin") to Aplat.Rose,
    Regex("angl|swahili|lingala|kikongo|tshiluba|langue|vocabul") to Aplat.Peche,
    Regex("phys|chim|electr|mecan|techno|dessin tech|machine|atelier") to Aplat.Lilas,
    Regex("bio|zoolog|botan|anatom|science|sante|agri|environ|micro") to Aplat.Menthe,
    Regex("hist|geo|civ|philo|socio|econom|compta|commerce|droit") to Aplat.Beurre,
    Regex("sport|gymn|physique|music|art|chant|dessin|travail manuel|jeu") to Aplat.Sauge,
)

private val ACCENTS = Regex("[\\u0300-\\u036f]")

/** Couleur d'une matière, la même à l'emploi du temps, aux notes et chez les familles. */
fun aplatMatiere(nom: String): Aplat {
    val simple = Normalizer.normalize(nom, Normalizer.Form.NFD).replace(ACCENTS, "").lowercase(Locale.ROOT)
    // « Éducation physique » est un sport, pas de la physique.
    if ("education physique" in simple) return Aplat.Sauge
    return MATIERES.firstOrNull { (motif, _) -> motif.containsMatchIn(simple) }?.second ?: aplatDe(simple)
}
