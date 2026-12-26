package rdc.saasetablissement.app.ui.documents

import androidx.activity.compose.BackHandler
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
import kotlinx.coroutines.flow.Flow
import kotlinx.coroutines.flow.map
import rdc.saasetablissement.app.R
import rdc.saasetablissement.app.data.depots.DepotScolarite
import rdc.saasetablissement.app.domain.formats.Formats
import rdc.saasetablissement.app.domain.modele.EntiteDocument
import rdc.saasetablissement.app.domain.modele.EtatLecture
import rdc.saasetablissement.app.domain.modele.SujetDocument
import rdc.saasetablissement.app.ui.composants.Champ
import rdc.saasetablissement.app.ui.composants.EtatVide
import rdc.saasetablissement.app.ui.composants.Explication
import rdc.saasetablissement.app.ui.composants.Ligne
import rdc.saasetablissement.app.ui.composants.ListeLecture
import rdc.saasetablissement.app.ui.composants.Page
import rdc.saasetablissement.app.ui.composants.PhotoEleve
import rdc.saasetablissement.app.ui.composants.RETRAIT_PASTILLE
import rdc.saasetablissement.app.ui.composants.Separateur
import rdc.saasetablissement.app.ui.composants.lecture
import rdc.saasetablissement.app.ui.theme.Espace

/** Personnes ou classes trouvées ; [detail] distingue deux homonymes. */
internal class SujetsTrouves(val lignes: List<SujetTrouve>, val total: Int)

internal class SujetTrouve(val sujet: SujetDocument, val detail: String, val photo: String? = null)

internal fun sujets(depot: DepotScolarite, entite: EntiteDocument, recherche: String): Flow<EtatLecture<SujetsTrouves>> =
    when (entite) {
        EntiteDocument.Classe -> depot.classes().lignes { classes ->
            val trouvees = classes.filter { Formats.correspond(it.nom, recherche) }
            SujetsTrouves(
                trouvees.map { SujetTrouve(SujetDocument(entite, it.id, it.nom), Formats.compter(it.effectif, "élève")) },
                trouvees.size,
            )
        }
        EntiteDocument.Employe -> depot.employes(recherche).lignes { page ->
            SujetsTrouves(page.elements.map { SujetTrouve(SujetDocument(entite, it.id, it.nom), it.numero.orEmpty()) }, page.total)
        }
        else -> depot.eleves(recherche).lignes { page ->
            SujetsTrouves(
                page.elements.map {
                    SujetTrouve(
                        SujetDocument(entite, it.id, it.nom),
                        listOfNotNull(it.classe?.nom, it.matricule).joinToString(" · "),
                        it.photo,
                    )
                },
                page.total,
            )
        }
    }

private fun <T, R> Flow<EtatLecture<T>>.lignes(transformer: (T) -> R): Flow<EtatLecture<R>> =
    map { EtatLecture(it.valeur?.let(transformer), it.recuA, it.enCours, it.erreur) }

/** De qui, ou de quelle classe, est le document : une recherche, puis un toucher. */
@Composable
internal fun PageChoixSujet(entite: EntiteDocument, onChoisir: (SujetDocument) -> Unit, onRetour: () -> Unit) {
    BackHandler(onBack = onRetour)
    var saisie by rememberSaveable { mutableStateOf("") }
    var recherche by rememberSaveable { mutableStateOf("") }
    LaunchedEffect(saisie) {
        delay(DELAI_RECHERCHE_MS)
        recherche = saisie.trim()
    }
    val trouves = lecture("sujets/$entite/$recherche") { sujets(it, entite, recherche) }
    Page(
        titre = when (entite) {
            EntiteDocument.Classe -> "Choisir la classe"
            EntiteDocument.Employe -> "Choisir la personne"
            else -> "Choisir l'élève"
        },
        onRetour = onRetour,
    ) { marges ->
        Column(Modifier.padding(marges)) {
            Champ(
                libelle = when (entite) {
                    EntiteDocument.Classe -> "Rechercher une classe"
                    EntiteDocument.Employe -> "Rechercher un nom ou un numéro"
                    else -> "Rechercher un nom ou un matricule"
                },
                valeur = saisie,
                onChange = { saisie = it },
                action = ImeAction.Search,
                modifier = Modifier.padding(horizontal = Espace.l),
            )
            ListeLecture(
                trouves.etat, trouves.actualiser, PaddingValues(),
                estVide = { it.lignes.isEmpty() },
                vide = {
                    EtatVide(
                        when {
                            recherche.isNotEmpty() -> "Aucun résultat pour « $recherche »"
                            entite == EntiteDocument.Classe -> "Aucune classe"
                            entite == EntiteDocument.Employe -> "Aucun membre du personnel"
                            else -> "Aucun élève"
                        },
                        texte = if (recherche.isEmpty()) null else "Vérifiez l'orthographe du nom.",
                        icone = R.drawable.ic_eleve,
                    )
                },
            ) { resultat ->
                itemsIndexed(resultat.lignes) { index, ligne ->
                    if (index > 0) Separateur(RETRAIT_PASTILLE)
                    Ligne(
                        titre = ligne.sujet.nom,
                        detail = ligne.detail,
                        debut = { PhotoEleve(ligne.sujet.id.orEmpty(), ligne.sujet.nom, ligne.photo) },
                        chevron = false,
                        onClick = { onChoisir(ligne.sujet) },
                    )
                }
                if (resultat.total > resultat.lignes.size) {
                    item(key = "suite") {
                        Explication(
                            "${resultat.lignes.size} noms affichés sur ${Formats.nombre(resultat.total.toBigDecimal())}. " +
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
