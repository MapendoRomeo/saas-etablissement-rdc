package rdc.saasetablissement.app.ui.composants

import android.app.DatePickerDialog
import android.content.Context
import androidx.compose.foundation.layout.Column
import androidx.compose.foundation.layout.padding
import androidx.compose.foundation.lazy.LazyListScope
import androidx.compose.foundation.lazy.itemsIndexed
import androidx.compose.runtime.Composable
import androidx.compose.runtime.getValue
import androidx.compose.runtime.mutableStateOf
import androidx.compose.runtime.saveable.listSaver
import androidx.compose.runtime.saveable.rememberSaveable
import androidx.compose.runtime.setValue
import androidx.compose.ui.Modifier
import androidx.compose.ui.platform.LocalContext
import java.time.LocalDate
import java.time.LocalTime
import java.time.ZoneId
import rdc.saasetablissement.app.R
import rdc.saasetablissement.app.domain.formats.Formats
import rdc.saasetablissement.app.domain.modele.CleAppel
import rdc.saasetablissement.app.domain.modele.EvenementPresence
import rdc.saasetablissement.app.domain.modele.HistoriquePresences
import rdc.saasetablissement.app.domain.modele.StatutPresence
import rdc.saasetablissement.app.ui.LocalConteneur
import rdc.saasetablissement.app.ui.theme.Aplat
import rdc.saasetablissement.app.ui.theme.Espace

/** Jours retenus pour lire une assiduité ; sans dates, toute l'année scolaire. */
data class Periode(val debut: LocalDate? = null, val fin: LocalDate? = null) {
    companion object {
        val Sauvegarde = listSaver<Periode, String>(
            save = { listOf(it.debut?.toString().orEmpty(), it.fin?.toString().orEmpty()) },
            restore = { (debut, fin) -> Periode(Formats.lireDate(debut), Formats.lireDate(fin)) },
        )
    }
}

private enum class Raccourci(val libelle: String) {
    Annee("Toute l'année"),
    Mois("Ce mois-ci"),
    TrenteJours("30 derniers jours"),
    Dates("Choisir les dates"),
}

/** Raccourcis d'abord ; les deux dates ne se montrent qu'à qui veut les choisir. */
@Composable
fun ChoixPeriode(periode: Periode, onChange: (Periode) -> Unit) {
    val contexte = LocalContext.current
    val aujourdhui = Formats.aujourdhui(LocalConteneur.current.horloge.maintenant())
    var raccourci by rememberSaveable { mutableStateOf(Raccourci.Annee) }
    Column {
        Filtres(
            choix = Raccourci.entries.map { it to it.libelle },
            choisi = raccourci,
            onChoisir = {
                raccourci = it
                onChange(
                    when (it) {
                        Raccourci.Annee -> Periode()
                        Raccourci.Mois -> Periode(aujourdhui.withDayOfMonth(1), aujourdhui)
                        Raccourci.TrenteJours, Raccourci.Dates -> Periode(aujourdhui.minusDays(30), aujourdhui)
                    },
                )
            },
        )
        if (raccourci == Raccourci.Dates) {
            val debut = periode.debut ?: aujourdhui.minusDays(30)
            val fin = periode.fin ?: aujourdhui
            Ligne(
                "Du ${Formats.dateLongue(debut)}",
                icone = R.drawable.ic_calendrier,
                onClick = {
                    // Une fin antérieure au début ne veut rien dire : elle suit.
                    demanderDate(contexte, debut, aujourdhui) { onChange(Periode(it, maxOf(it, fin))) }
                },
            )
            Ligne(
                "Au ${Formats.dateLongue(fin)}",
                icone = R.drawable.ic_calendrier,
                onClick = { demanderDate(contexte, fin, aujourdhui) { onChange(Periode(minOf(it, debut), it)) } },
            )
        }
    }
}

/** Calendrier du téléphone : il suit déjà la langue, la taille du texte et le lecteur d'écran. */
private fun demanderDate(contexte: Context, choisie: LocalDate, derniere: LocalDate, onChoisir: (LocalDate) -> Unit) {
    DatePickerDialog(
        contexte,
        { _, annee, mois, jour -> onChoisir(LocalDate.of(annee, mois + 1, jour)) },
        choisie.year, choisie.monthValue - 1, choisie.dayOfMonth,
    ).apply {
        datePicker.maxDate = derniere.atTime(LocalTime.MAX).atZone(ZoneId.systemDefault()).toInstant().toEpochMilli()
    }.show()
}

/** Part des appels où l'élève était là, puis chaque absence et chaque retard, du plus récent au plus ancien. */
fun LazyListScope.assiduite(historique: HistoriquePresences) {
    val bilan = historique.bilan
    val evenements = historique.evenements
        .filter { it.status != null && it.status != StatutPresence.Present }
        .sortedByDescending { it.date }
    item(key = "bilan") {
        Tuile(
            titre = "Présent aux appels",
            aplat = Aplat.Menthe,
            valeur = bilan.taux?.let(Formats::pourcentage),
            detail = bilanPresences(historique),
            modifier = Modifier.padding(horizontal = Espace.l, vertical = Espace.xs),
        )
    }
    if (historique.evenements.any { !it.compte }) {
        item(key = "decompte") {
            Explication(
                "Une journée ne compte qu'une fois, même si l'élève a manqué plusieurs cours ce jour-là.",
                Modifier.padding(horizontal = Espace.l, vertical = Espace.s),
            )
        }
    }
    if (evenements.isEmpty()) {
        item(key = "aucune-absence") {
            EtatVide(
                "Aucune absence enregistrée",
                texte = "Les absences apparaissent après validation de l'appel.",
                icone = R.drawable.ic_succes,
            )
        }
    }
    itemsIndexed(evenements) { index, evenement ->
        if (index > 0) Separateur()
        Ligne(
            titre = Formats.lireDate(evenement.date)?.let(Formats::dateAvecJour) ?: evenement.date,
            detail = listOfNotNull(
                momentDe(evenement),
                evenement.minutesRetard?.let { "$it minutes" },
                evenement.note?.takeIf(String::isNotBlank),
            ).joinToString(" · "),
            statut = {
                when (evenement.status) {
                    StatutPresence.Absent -> Statut("Absent", Ton.Danger)
                    StatutPresence.Retard -> Statut("Retard", Ton.Alerte)
                    else -> Statut("Justifié", Ton.Info)
                }
            },
        )
    }
}

/** « Matin », « 07:30 · Mathématiques » ; rien pour l'appel de la journée. */
internal fun momentDe(evenement: EvenementPresence): String? = when {
    evenement.demiJournee == "morning" -> "Matin"
    evenement.demiJournee == "afternoon" -> "Après-midi"
    evenement.typeSeance == CleAppel.COURS ->
        listOfNotNull(evenement.heure ?: evenement.creneau, evenement.matiere).joinToString(" · ").ifEmpty { "Cours" }
    else -> null
}

/**
 * Un total d'absences avec son unité : « 6 cours manqués » dans une école qui n'appelle que ses
 * cours, « 5 absences, dont 3 cours » si des journées s'y mêlent. [cours] : la part faite de cours.
 */
internal fun compterAbsences(nombre: Int, cours: Int, justifiees: Boolean? = null): String {
    val seulementDesCours = cours > 0 && cours == nombre
    val nom = if (seulementDesCours) "cours manqué" else "absence"
    val pluriel = if (seulementDesCours) "cours manqués" else "absences"
    val total = when (justifiees) {
        null -> Formats.compter(nombre, nom, pluriel)
        false -> Formats.compter(nombre, "$nom à justifier", "$pluriel à justifier")
        true -> if (seulementDesCours) {
            Formats.compter(nombre, "$nom justifié", "$pluriel justifiés")
        } else {
            Formats.compter(nombre, "$nom justifiée", "$pluriel justifiées")
        }
    }
    return if (cours in 1..<nombre) "$total, dont $cours cours" else total
}

internal fun bilanPresences(historique: HistoriquePresences): String = historique.bilan.run {
    listOfNotNull(
        absents.takeIf { it > 0 }?.let { compterAbsences(it, absentsDeCours, justifiees = false) },
        justifies.takeIf { it > 0 }?.let { compterAbsences(it, justifiesDeCours, justifiees = true) },
        retards.takeIf { it > 0 }?.let { Formats.compter(it, "retard") },
    ).joinToString(" · ").ifEmpty { "Aucune absence ni retard" }
}
