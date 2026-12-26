package rdc.saasetablissement.app.ui.direction

import androidx.compose.foundation.layout.Column
import androidx.compose.foundation.layout.PaddingValues
import androidx.compose.foundation.layout.padding
import androidx.compose.foundation.lazy.itemsIndexed
import androidx.compose.runtime.Composable
import androidx.compose.runtime.getValue
import androidx.compose.runtime.mutableStateOf
import androidx.compose.runtime.saveable.rememberSaveable
import androidx.compose.runtime.setValue
import androidx.compose.ui.Modifier
import androidx.compose.ui.text.input.ImeAction
import rdc.saasetablissement.app.R
import rdc.saasetablissement.app.domain.formats.Formats
import rdc.saasetablissement.app.ui.composants.Champ
import rdc.saasetablissement.app.ui.composants.EtatVide
import rdc.saasetablissement.app.ui.composants.Filtres
import rdc.saasetablissement.app.ui.composants.Initiales
import rdc.saasetablissement.app.ui.composants.Ligne
import rdc.saasetablissement.app.ui.composants.ListeLecture
import rdc.saasetablissement.app.ui.composants.Page
import rdc.saasetablissement.app.ui.composants.Pastille
import rdc.saasetablissement.app.ui.composants.RETRAIT_PASTILLE
import rdc.saasetablissement.app.ui.composants.Separateur
import rdc.saasetablissement.app.ui.composants.etablissementOuvert
import rdc.saasetablissement.app.ui.composants.lecture
import rdc.saasetablissement.app.ui.navigation.Route
import rdc.saasetablissement.app.ui.theme.Aplat
import rdc.saasetablissement.app.ui.theme.Espace

/** Choisir l'enseignant ou la salle dont on veut lire la semaine publiée (UX-TTB-01). */
@Composable
fun EcranHoraires(onRetour: () -> Unit, ouvrir: (Route) -> Unit) {
    val horaires = lecture("horaires") { it.horairesConsultables() }
    var salles by rememberSaveable { mutableStateOf(false) }
    var recherche by rememberSaveable { mutableStateOf("") }
    Page(titre = "Emplois du temps", contexte = etablissementOuvert(), onRetour = onRetour) { marges ->
        Column(Modifier.padding(marges)) {
            Filtres(
                choix = listOf(false to "Enseignants", true to "Salles"),
                choisi = salles,
                onChoisir = { salles = it },
            )
            Champ(
                libelle = if (salles) "Rechercher une salle" else "Rechercher un enseignant",
                valeur = recherche,
                onChange = { recherche = it },
                action = ImeAction.Search,
                modifier = Modifier.padding(horizontal = Espace.l, vertical = Espace.xs),
            )
            ListeLecture(horaires.etat, horaires.actualiser, PaddingValues()) { contenu ->
                val lignes = if (salles) {
                    contenu.salles.map { it.nom to Route.HoraireSalle(it.id, it.nom) }
                } else {
                    contenu.enseignants.map { it.nom to Route.HoraireEnseignant(it.id, it.nom) }
                }
                val trouvees = lignes.filter { (nom, _) -> Formats.correspond(nom, recherche) }
                if (trouvees.isEmpty()) {
                    item(key = "vide") {
                        EtatVide(
                            when {
                                lignes.isNotEmpty() -> "Aucun résultat pour « ${recherche.trim()} »"
                                salles -> "Aucune salle"
                                else -> "Aucun enseignant"
                            },
                            texte = "Les salles et les affectations s'enregistrent sur le site.".takeIf { lignes.isEmpty() },
                            icone = R.drawable.ic_calendrier,
                        )
                    }
                }
                itemsIndexed(trouvees) { index, (nom, route) ->
                    if (index > 0) Separateur(RETRAIT_PASTILLE)
                    Ligne(
                        titre = nom,
                        debut = { if (salles) Pastille(R.drawable.ic_calendrier, Aplat.Menthe) else Initiales(nom) },
                        onClick = { ouvrir(route) },
                    )
                }
            }
        }
    }
}
