package rdc.saasetablissement.app.ui.theme

import org.junit.Assert.assertEquals
import org.junit.Test

/** Mêmes couleurs que le site : valeurs obtenues en exécutant `web/src/components/patterns/aplats.ts`. */
class AplatsTest {
    @Test
    fun `une personne garde la couleur qu'elle a sur le site`() {
        val attendus = mapOf(
            "Mukendi Kabeya Jean" to Aplat.Lilas,
            "Mukendi Ilunga Grâce" to Aplat.Menthe,
            "ILUNGA MUTOMBO Marie" to Aplat.Lilas,
            "KABEYA NGOY Esther" to Aplat.Ciel,
            "NGALULA WA NGALULA Marie-Chantal" to Aplat.Ciel,
            "1re Électronique A" to Aplat.Peche,
            "Jean Mukendi" to Aplat.Menthe,
            // Hors du plan multilingue de base : un seul caractère, deux unités UTF-16.
            "🎒 Sac" to Aplat.Menthe,
            "" to Aplat.Menthe,
        )
        attendus.forEach { (nom, aplat) -> assertEquals(nom, aplat, aplatDe(nom)) }
    }

    @Test
    fun `une famille de matieres partage une couleur, accents et casse compris`() {
        val attendus = mapOf(
            "Mathématiques" to Aplat.Ciel,
            "GÉOMÉTRIE" to Aplat.Ciel,
            "Français" to Aplat.Rose,
            "Anglais" to Aplat.Peche,
            "Physique" to Aplat.Lilas,
            "Chimie" to Aplat.Lilas,
            "Dessin technique" to Aplat.Lilas,
            "Biologie" to Aplat.Menthe,
            "Histoire" to Aplat.Beurre,
            "Géographie" to Aplat.Beurre,
            "Musique" to Aplat.Sauge,
            "Éducation physique" to Aplat.Sauge,
            // Matières sans famille : couleur stable tirée du nom.
            "Religion" to Aplat.Peche,
            "Informatique" to Aplat.Ciel,
        )
        attendus.forEach { (nom, aplat) -> assertEquals(nom, aplat, aplatMatiere(nom)) }
    }
}
