package rdc.saasetablissement.app.ui.eleves

import androidx.compose.foundation.layout.Column
import androidx.compose.foundation.layout.PaddingValues
import androidx.compose.foundation.layout.padding
import androidx.compose.foundation.lazy.itemsIndexed
import androidx.compose.runtime.Composable
import androidx.compose.runtime.LaunchedEffect
import androidx.compose.runtime.getValue
import androidx.compose.runtime.mutableStateOf
import androidx.compose.runtime.saveable.rememberSaveable
import androidx.compose.runtime.setValue
import androidx.compose.ui.Modifier
import androidx.compose.ui.text.input.ImeAction
import kotlinx.coroutines.delay
import rdc.saasetablissement.app.R
import rdc.saasetablissement.app.domain.formats.Formats
import rdc.saasetablissement.app.ui.composants.Champ
import rdc.saasetablissement.app.ui.composants.EtatVide
import rdc.saasetablissement.app.ui.composants.Explication
import rdc.saasetablissement.app.ui.composants.Ligne
import rdc.saasetablissement.app.ui.composants.ListeLecture
import rdc.saasetablissement.app.ui.composants.Page
import rdc.saasetablissement.app.ui.composants.PhotoEleve
import rdc.saasetablissement.app.ui.composants.RETRAIT_PASTILLE
import rdc.saasetablissement.app.ui.composants.Separateur
import rdc.saasetablissement.app.ui.composants.etablissementOuvert
import rdc.saasetablissement.app.ui.composants.lecture
import rdc.saasetablissement.app.ui.navigation.Route
import rdc.saasetablissement.app.ui.theme.Espace

/** Recherche d'élèves en consultation, limitée par le serveur au périmètre du compte ; [fiches] : chacun a la sienne. */
@Composable
fun EcranEleves(fiches: Boolean, ouvrir: (Route) -> Unit) {
    var saisie by rememberSaveable { mutableStateOf("") }
    var recherche by rememberSaveable { mutableStateOf("") }
    LaunchedEffect(saisie) {
        delay(DELAI_RECHERCHE_MS)
        recherche = saisie.trim()
    }
    val eleves = lecture("eleves/$recherche") { it.eleves(recherche) }
    Page(
        titre = "Élèves",
        precision = eleves.etat.valeur?.total?.takeIf { it > 0 }?.let { Formats.nombre(it.toBigDecimal()) },
        contexte = etablissementOuvert(),
    ) { marges ->
        Column(Modifier.padding(marges)) {
            Champ(
                libelle = "Rechercher un nom ou un matricule",
                valeur = saisie,
                onChange = { saisie = it },
                action = ImeAction.Search,
                modifier = Modifier.padding(horizontal = Espace.l),
            )
            ListeLecture(
                eleves.etat, eleves.actualiser, PaddingValues(),
                estVide = { it.elements.isEmpty() },
                vide = {
                    EtatVide(
                        if (recherche.isEmpty()) "Aucun élève" else "Aucun résultat pour « $recherche »",
                        texte = if (recherche.isEmpty()) null else "Vérifiez l'orthographe du nom.",
                        icone = R.drawable.ic_eleve,
                        action = if (recherche.isEmpty()) null else "Effacer la recherche",
                        onAction = { saisie = "" },
                    )
                },
            ) { page ->
                itemsIndexed(page.elements, key = { _, eleve -> eleve.id }) { index, eleve ->
                    if (index > 0) Separateur(RETRAIT_PASTILLE)
                    Ligne(
                        titre = eleve.nom,
                        debut = { PhotoEleve(eleve.id, eleve.nom, eleve.photo) },
                        detail = listOfNotNull(eleve.classe?.nom, eleve.matricule).joinToString(" · "),
                        onClick = { ouvrir(Route.Eleve(eleve.id, eleve.nom, eleve.matricule, eleve.classe?.nom, eleve.photo)) }
                            .takeIf { fiches },
                    )
                }
                if (page.total > page.elements.size) {
                    item(key = "suite") {
                        Explication(
                            "${page.elements.size} élèves affichés sur ${Formats.nombre(page.total.toBigDecimal())}. " +
                                "Précisez la recherche.",
                            Modifier.padding(Espace.l),
                        )
                    }
                }
            }
        }
    }
}

private const val DELAI_RECHERCHE_MS = 350L
