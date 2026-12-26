package rdc.saasetablissement.app.ui.navigation

import androidx.navigation.NavDestination
import androidx.navigation.NavDestination.Companion.hasRoute
import kotlin.reflect.KClass
import rdc.saasetablissement.app.domain.navigation.Espace
import rdc.saasetablissement.app.ui.theme.Aplat

/**
 * Un domaine, un cahier (direction artistique § 1) : la couverture change avec l'écran
 * ouvert. Avant le premier écran, [destination] est nulle : celle de l'accueil sert déjà.
 */
internal fun cahierDe(destination: NavDestination?, espace: Espace): Aplat {
    val famille = espace == Espace.Parent || espace == Espace.Eleve
    val sur = { routes: List<KClass<out Route>> -> routes.any { destination?.hasRoute(it) == true } }
    return when {
        sur(COMPTE) -> Aplat.Sarcelle
        sur(PAIE) -> Aplat.Rose
        famille -> Aplat.Peche
        sur(CLASSES) -> Aplat.Menthe
        sur(NOTES) -> Aplat.Lilas
        sur(ELEVES) -> Aplat.Ciel
        sur(DOCUMENTS) -> Aplat.Brume
        else -> Aplat.Sarcelle
    }
}

private val COMPTE = listOf(
    Route.Notifications::class, Route.Profil::class, Route.Plus::class, Route.Synchronisation::class,
    Route.Appareils::class, Route.Etablissements::class, Route.Licences::class, Route.Preferences::class,
    Route.MotDePasse::class,
)
private val PAIE = listOf(Route.FichesDePaie::class)
private val CLASSES = listOf(
    Route.Classes::class, Route.Classe::class, Route.EmploiDuTempsClasse::class,
    Route.Presences::class, Route.Appel::class, Route.Justificatifs::class,
    Route.MaSemaine::class, Route.Horaires::class, Route.HoraireEnseignant::class, Route.HoraireSalle::class,
)
private val NOTES = listOf(
    Route.Notes::class, Route.SaisieNotes::class, Route.NotesClasse::class,
    Route.EvaluationsCours::class, Route.NotesEvaluation::class,
)
private val ELEVES = listOf(Route.Eleves::class, Route.Eleve::class)
private val DOCUMENTS = listOf(Route.DocumentsEcole::class, Route.AjoutDocument::class)
