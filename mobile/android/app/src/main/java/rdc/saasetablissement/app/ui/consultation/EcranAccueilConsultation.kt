package rdc.saasetablissement.app.ui.consultation

import androidx.compose.foundation.layout.Column
import androidx.compose.foundation.layout.fillMaxSize
import androidx.compose.foundation.layout.padding
import androidx.compose.foundation.rememberScrollState
import androidx.compose.foundation.verticalScroll
import androidx.compose.material3.MaterialTheme
import androidx.compose.material3.Text
import androidx.compose.runtime.Composable
import androidx.compose.ui.Modifier
import rdc.saasetablissement.app.R
import rdc.saasetablissement.app.domain.modele.ProfilSession
import rdc.saasetablissement.app.domain.navigation.justificatifsDepuisLeProfil
import rdc.saasetablissement.app.ui.composants.Ligne
import rdc.saasetablissement.app.ui.composants.Page
import rdc.saasetablissement.app.ui.composants.RETRAIT_PASTILLE
import rdc.saasetablissement.app.ui.composants.Separateur
import rdc.saasetablissement.app.ui.composants.SurAplat
import rdc.saasetablissement.app.ui.composants.TitreSection
import rdc.saasetablissement.app.ui.navigation.Route
import rdc.saasetablissement.app.ui.theme.Aplat
import rdc.saasetablissement.app.ui.theme.Espace

/**
 * Accueil d'un rôle dont le travail se fait sur le site : comptable, bibliothécaire, rôle propre à
 * l'école. Il le dit, puis mène à ce que le téléphone sait faire pour lui.
 */
@Composable
fun EcranAccueilConsultation(profil: ProfilSession, ouvrir: (Route) -> Unit) = Page(
    titre = "Bonjour",
    precision = profil.nomAffiche,
    contexte = profil.etablissement.nom,
) { marges ->
    Column(
        Modifier
            .padding(marges)
            .fillMaxSize()
            .verticalScroll(rememberScrollState())
            .padding(bottom = Espace.xl),
    ) {
        SurAplat(Aplat.Brume, Modifier.padding(horizontal = Espace.l, vertical = Espace.xs)) {
            Text("Votre travail se fait sur le site de l'école.", style = MaterialTheme.typography.headlineSmall)
            Text(
                "Ouvrez-le dans un navigateur, avec le même compte que cette application.",
                style = MaterialTheme.typography.bodyLarge,
            )
        }
        val acces = listOfNotNull(
            Acces("Documents de l'école", R.drawable.ic_document, Aplat.Brume, Route.DocumentsEcole())
                .takeIf { profil.litDocuments },
            Acces("Mes fiches de paie", R.drawable.ic_paiements, Aplat.Rose, Route.FichesDePaie)
                .takeIf { profil.litSesFichesDePaie },
            Acces("Justificatifs d'absence", R.drawable.ic_document, Aplat.Menthe, Route.Justificatifs)
                .takeIf { justificatifsDepuisLeProfil(profil) },
            Acces("Choisir mes notifications", R.drawable.ic_reglages, Aplat.Brume, Route.Preferences),
        )
        TitreSection("Sur ce téléphone")
        acces.forEachIndexed { index, un ->
            if (index > 0) Separateur(RETRAIT_PASTILLE)
            Ligne(un.titre, icone = un.icone, aplat = un.aplat, onClick = { ouvrir(un.route) })
        }
    }
}

private class Acces(val titre: String, val icone: Int, val aplat: Aplat, val route: Route)
