package rdc.saasetablissement.app.ui.eleves

import androidx.compose.foundation.layout.padding
import androidx.compose.material3.MaterialTheme
import androidx.compose.material3.Text
import androidx.compose.runtime.Composable
import androidx.compose.runtime.getValue
import androidx.compose.runtime.mutableStateOf
import androidx.compose.runtime.saveable.rememberSaveable
import androidx.compose.runtime.setValue
import androidx.compose.ui.Modifier
import androidx.compose.ui.unit.dp
import rdc.saasetablissement.app.R
import rdc.saasetablissement.app.domain.modele.EntiteDocument
import rdc.saasetablissement.app.domain.modele.ProfilSession
import rdc.saasetablissement.app.ui.composants.ChoixPeriode
import rdc.saasetablissement.app.ui.composants.Ligne
import rdc.saasetablissement.app.ui.composants.ListeLecture
import rdc.saasetablissement.app.ui.composants.Page
import rdc.saasetablissement.app.ui.composants.Periode
import rdc.saasetablissement.app.ui.composants.PhotoEleve
import rdc.saasetablissement.app.ui.composants.RETRAIT_PASTILLE
import rdc.saasetablissement.app.ui.composants.Separateur
import rdc.saasetablissement.app.ui.composants.SurAplat
import rdc.saasetablissement.app.ui.composants.TitreSection
import rdc.saasetablissement.app.ui.composants.assiduite
import rdc.saasetablissement.app.ui.composants.lecture
import rdc.saasetablissement.app.ui.navigation.Route
import rdc.saasetablissement.app.ui.theme.Aplat
import rdc.saasetablissement.app.ui.theme.Espace
import rdc.saasetablissement.app.ui.theme.aplatDe

/** Un élève pour le personnel : sa classe, ses documents et son assiduité (UX-ATT-06). Le reste du dossier est sur le site. */
@Composable
fun EcranEleve(eleve: Route.Eleve, profil: ProfilSession, onRetour: () -> Unit, ouvrir: (Route) -> Unit) {
    var periode by rememberSaveable(stateSaver = Periode.Sauvegarde) { mutableStateOf(Periode()) }
    val assiduite = lecture("assiduite/$periode") { it.assiduiteEleve(eleve.id, periode.debut, periode.fin) }
    Page(titre = eleve.nom, contexte = eleve.classe, onRetour = onRetour) { marges ->
        ListeLecture(
            assiduite.etat, assiduite.actualiser, marges,
            entete = {
                item(key = "identite") {
                    // Le nom s'y lit en entier : la barre du haut l'abrège.
                    SurAplat(aplatDe(eleve.nom), Modifier.padding(horizontal = Espace.l, vertical = Espace.xs)) {
                        PhotoEleve(eleve.id, eleve.nom, eleve.photo, taille = 56.dp, surSonAplat = true)
                        Text(eleve.nom, style = MaterialTheme.typography.titleLarge)
                        Text(
                            listOfNotNull(eleve.classe ?: "Sans classe cette année", eleve.matricule).joinToString(" · "),
                            style = MaterialTheme.typography.bodyMedium,
                        )
                    }
                }
                if (profil.litDocuments) {
                    item(key = "documents") {
                        Ligne(
                            "Documents",
                            icone = R.drawable.ic_document,
                            aplat = Aplat.Brume,
                            onClick = { ouvrir(Route.DocumentsEcole(eleve.id, eleve.nom)) },
                        )
                        if (profil.depose(EntiteDocument.Eleve)) {
                            Separateur(RETRAIT_PASTILLE)
                            Ligne(
                                "Ajouter un document",
                                icone = R.drawable.ic_appareil_photo,
                                aplat = Aplat.Brume,
                                onClick = { ouvrir(Route.AjoutDocument(eleve.id, eleve.nom)) },
                            )
                        }
                    }
                }
                item(key = "titre") { TitreSection("Assiduité") }
                item(key = "periode") { ChoixPeriode(periode) { periode = it } }
            },
        ) { historique -> assiduite(historique) }
    }
}
