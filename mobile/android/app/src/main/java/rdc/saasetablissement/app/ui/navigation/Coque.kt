package rdc.saasetablissement.app.ui.navigation

import androidx.compose.animation.core.tween
import androidx.compose.animation.fadeIn
import androidx.compose.animation.fadeOut
import androidx.compose.animation.slideInVertically
import androidx.compose.foundation.background
import androidx.compose.foundation.layout.Box
import androidx.compose.foundation.layout.Column
import androidx.compose.foundation.layout.Row
import androidx.compose.foundation.layout.WindowInsets
import androidx.compose.foundation.layout.consumeWindowInsets
import androidx.compose.foundation.layout.fillMaxSize
import androidx.compose.foundation.layout.navigationBarsPadding
import androidx.compose.foundation.layout.padding
import androidx.compose.foundation.layout.wrapContentWidth
import androidx.compose.material3.Badge
import androidx.compose.material3.BadgedBox
import androidx.compose.material3.Icon
import androidx.compose.material3.NavigationBar
import androidx.compose.material3.NavigationBarItem
import androidx.compose.material3.NavigationBarItemDefaults
import androidx.compose.material3.NavigationRail
import androidx.compose.material3.NavigationRailItem
import androidx.compose.material3.NavigationRailItemDefaults
import androidx.compose.material3.Scaffold
import androidx.compose.material3.Text
import androidx.compose.runtime.Composable
import androidx.compose.runtime.LaunchedEffect
import androidx.compose.runtime.getValue
import androidx.compose.runtime.key
import androidx.compose.runtime.mutableStateOf
import androidx.compose.runtime.saveable.rememberSaveable
import androidx.compose.runtime.setValue
import androidx.compose.ui.Modifier
import androidx.compose.ui.platform.LocalDensity
import androidx.compose.ui.res.painterResource
import androidx.compose.ui.semantics.contentDescription
import androidx.compose.ui.semantics.semantics
import androidx.compose.ui.text.style.TextOverflow
import androidx.compose.ui.unit.dp
import androidx.compose.ui.unit.sp
import androidx.lifecycle.compose.LifecycleStartEffect
import androidx.lifecycle.compose.collectAsStateWithLifecycle
import androidx.navigation.NavDestination
import androidx.navigation.NavDestination.Companion.hasRoute
import androidx.navigation.NavGraph.Companion.findStartDestination
import androidx.navigation.NavHostController
import androidx.navigation.compose.NavHost
import androidx.navigation.compose.composable
import androidx.navigation.compose.currentBackStackEntryAsState
import androidx.navigation.compose.rememberNavController
import androidx.navigation.toRoute
import rdc.saasetablissement.app.R
import rdc.saasetablissement.app.domain.formats.Formats
import rdc.saasetablissement.app.domain.modele.CleAppel
import rdc.saasetablissement.app.domain.modele.ProfilSession
import rdc.saasetablissement.app.domain.navigation.Espace
import rdc.saasetablissement.app.domain.navigation.Onglet
import rdc.saasetablissement.app.domain.navigation.consulteHoraires
import rdc.saasetablissement.app.domain.navigation.espaceActif
import rdc.saasetablissement.app.domain.navigation.espacesDe
import rdc.saasetablissement.app.domain.navigation.ongletsDe
import rdc.saasetablissement.app.ui.LocalConteneur
import rdc.saasetablissement.app.ui.composants.Bandeau
import rdc.saasetablissement.app.ui.composants.EtatErreur
import rdc.saasetablissement.app.ui.composants.Page
import rdc.saasetablissement.app.ui.composants.Squelette
import rdc.saasetablissement.app.ui.composants.Ton
import rdc.saasetablissement.app.ui.composants.ecranLarge
import rdc.saasetablissement.app.ui.consultation.EcranAccueilConsultation
import rdc.saasetablissement.app.ui.direction.EcranEvaluationsCours
import rdc.saasetablissement.app.ui.direction.EcranHoraires
import rdc.saasetablissement.app.ui.direction.EcranNotesClasse
import rdc.saasetablissement.app.ui.direction.EcranNotesEvaluation
import rdc.saasetablissement.app.ui.document.EcranDocument
import rdc.saasetablissement.app.ui.documents.EcranAjoutDocument
import rdc.saasetablissement.app.ui.documents.EcranDocumentsEcole
import rdc.saasetablissement.app.ui.eleves.EcranEleve
import rdc.saasetablissement.app.ui.eleves.EcranEleves
import rdc.saasetablissement.app.ui.enseignant.EcranAppel
import rdc.saasetablissement.app.ui.enseignant.EcranClasse
import rdc.saasetablissement.app.ui.enseignant.EcranClasses
import rdc.saasetablissement.app.ui.enseignant.EcranEmploiDuTempsClasse
import rdc.saasetablissement.app.ui.enseignant.EcranEvaluations
import rdc.saasetablissement.app.ui.enseignant.EcranHoraireEnseignant
import rdc.saasetablissement.app.ui.enseignant.EcranHoraireSalle
import rdc.saasetablissement.app.ui.enseignant.EcranMaJournee
import rdc.saasetablissement.app.ui.enseignant.EcranMaSemaine
import rdc.saasetablissement.app.ui.enseignant.EcranPresences
import rdc.saasetablissement.app.ui.enseignant.EcranSaisieNotes
import rdc.saasetablissement.app.ui.enseignant.FeuilleVisee
import rdc.saasetablissement.app.ui.justificatifs.EcranJustificatifs
import rdc.saasetablissement.app.ui.modele
import rdc.saasetablissement.app.ui.notifications.EcranNotifications
import rdc.saasetablissement.app.ui.notifications.EcranPreferences
import rdc.saasetablissement.app.ui.paie.EcranFichesDePaie
import rdc.saasetablissement.app.ui.parent.EcranAbsencesEnfant
import rdc.saasetablissement.app.ui.parent.EcranAccueilFamille
import rdc.saasetablissement.app.ui.parent.EcranBulletinsEnfant
import rdc.saasetablissement.app.ui.parent.EcranDocumentsEnfant
import rdc.saasetablissement.app.ui.parent.EcranEmploiDuTempsEnfant
import rdc.saasetablissement.app.ui.parent.EcranEnfant
import rdc.saasetablissement.app.ui.parent.EcranEnfants
import rdc.saasetablissement.app.ui.parent.EcranMesDocuments
import rdc.saasetablissement.app.ui.parent.EcranMesNotes
import rdc.saasetablissement.app.ui.parent.EcranNotesEnfant
import rdc.saasetablissement.app.ui.parent.EcranPaiements
import rdc.saasetablissement.app.ui.profil.EcranAppareils
import rdc.saasetablissement.app.ui.profil.EcranEtablissements
import rdc.saasetablissement.app.ui.profil.EcranLicences
import rdc.saasetablissement.app.ui.profil.EcranMotDePasse
import rdc.saasetablissement.app.ui.profil.EcranProfil
import rdc.saasetablissement.app.ui.synchro.EcranSynchronisation
import rdc.saasetablissement.app.ui.theme.Couverture
import rdc.saasetablissement.app.ui.theme.Espace as Espacement
import rdc.saasetablissement.app.ui.theme.Theme

/** Coque de l'application connectée : onglets selon l'espace, bandeau d'état, pile d'écrans. */
@Composable
fun Coque(profil: ProfilSession) {
    val conteneur = LocalConteneur.current
    val modele = modele("coque") { CoqueViewModel(it, profil) }
    LifecycleStartEffect(modele) {
        modele.actualiser()
        onStopOrDispose { }
    }

    if (!profil.droitsConnus) {
        val erreur by modele.erreurDroits.collectAsStateWithLifecycle()
        Page(titre = profil.etablissement.nom) { marges ->
            Box(Modifier.padding(marges)) {
                erreur?.let { EtatErreur(it, modele::actualiser) } ?: Squelette()
            }
        }
        return
    }

    val choix by conteneur.choixEspace.nom.collectAsStateWithLifecycle()
    val espaces = espacesDe(profil)
    val espace = espaceActif(espaces, choix)
    // Changer d'espace repart d'une pile neuve : les onglets ne sont plus les mêmes.
    key(espace) { CoqueEspace(profil, espace, espaces, modele) }
}

@Composable
private fun CoqueEspace(
    profil: ProfilSession,
    espace: Espace,
    espaces: List<Espace>,
    modele: CoqueViewModel,
) {
    val navigateur = rememberNavController()
    val onglets = ongletsDe(espace, profil.permissions, profil.modules)
    val entree by navigateur.currentBackStackEntryAsState()
    var courant by rememberSaveable { mutableStateOf(onglets.first()) }
    val racine = onglets.firstOrNull { entree?.destination.estSur(it.route) }
    LaunchedEffect(racine) { if (racine != null) courant = racine }

    val saisies by modele.saisies.collectAsStateWithLifecycle()
    val nonLues by modele.nonLues.collectAsStateWithLifecycle()
    val connecte by modele.connecte.collectAsStateWithLifecycle()

    val pastilles = mapOf(
        Onglet.Notifications to nonLues,
        Onglet.Plus to saisies.aTraiter,
        Onglet.Profil to if (Onglet.Plus in onglets) 0 else saisies.aTraiter,
    )
    val pleinEcran = PLEIN_ECRAN.any { entree?.destination?.hasRoute(it) == true }
    val large = ecranLarge()
    val ouvrirOnglet = { onglet: Onglet ->
        if (onglet == courant) {
            navigateur.popBackStack(onglet.route, inclusive = false)
        } else {
            // Il peut revenir sur une page intérieure, qui ne dirait pas de quel onglet elle vient.
            courant = onglet
            navigateur.navigate(onglet.route) {
                popUpTo(navigateur.graph.findStartDestination().id) { saveState = true }
                launchSingleTop = true
                restoreState = true
            }
        }
        Unit
    }

    // La page d'un message se relit, même déjà affichée, et rien ne reste ouvert par-dessus. Un onglet remplace celui
    // d'où l'on vient : posé dessus, il serait restauré avec lui, et l'onglet d'origine ne répondrait plus.
    val ouvrirMessage = { route: Route ->
        val onglet = onglets.firstOrNull { it.route == route }
        if (onglet != null) courant = onglet
        navigateur.navigate(route) {
            if (onglet != null) {
                popUpTo(navigateur.graph.findStartDestination().id) { saveState = true }
                launchSingleTop = true
                // L'onglet Notes, lui, revient tel qu'on l'a laissé : des notes pas encore enregistrées peuvent y attendre.
                restoreState = route == Route.Notes
            } else {
                popUpTo(route) { inclusive = true }
            }
        }
    }

    // Une page se pose au-dessus ; un onglet, lui, ne s'ouvre jamais par-dessus celui d'où vient le lien.
    val ouvrir = { route: Route ->
        if (onglets.any { it.route == route }) ouvrirMessage(route) else navigateur.navigate(route) { launchSingleTop = true }
    }

    Couverture(cahierDe(entree?.destination, espace)) {
        val couverture = Theme.couverture
        Row(
            Modifier
                .fillMaxSize()
                .background(couverture.fond),
        ) {
            if (large && !pleinEcran) {
                NavigationRail(containerColor = couverture.fond) {
                    onglets.forEach { onglet ->
                        NavigationRailItem(
                            selected = onglet == courant,
                            onClick = { ouvrirOnglet(onglet) },
                            icon = { IconeOnglet(onglet, pastilles[onglet] ?: 0) },
                            label = { Text(onglet.libelle) },
                            colors = NavigationRailItemDefaults.colors(
                                selectedIconColor = couverture.encre,
                                selectedTextColor = couverture.encre,
                                indicatorColor = Theme.palette.selectionNav,
                                unselectedIconColor = Theme.palette.texte2,
                                unselectedTextColor = Theme.palette.texte2,
                            ),
                        )
                    }
                }
            }
            Scaffold(
                modifier = Modifier.weight(1f),
                containerColor = couverture.fond,
                contentWindowInsets = WindowInsets(0),
                bottomBar = {
                    Column {
                        val bandeau = (if (large || pleinEcran) Modifier.navigationBarsPadding() else Modifier)
                            .padding(horizontal = Espacement.s, vertical = Espacement.xs)
                        OuvertureMessage(
                            profil = profil,
                            ouvrir = ouvrirMessage,
                            modifier = bandeau,
                        )
                        BandeauEtat(
                            connecte = connecte,
                            saisies = saisies,
                            onOuvrir = { navigateur.navigate(Route.Synchronisation) },
                            modifier = bandeau,
                        )
                        if (!large && !pleinEcran) {
                            NavigationBar(containerColor = couverture.fond, tonalElevation = 0.dp) {
                                onglets.forEach { onglet ->
                                    NavigationBarItem(
                                        selected = onglet == courant,
                                        onClick = { ouvrirOnglet(onglet) },
                                        icon = { IconeOnglet(onglet, pastilles[onglet] ?: 0) },
                                        label = { LibelleOnglet(onglet.libelle) },
                                        colors = NavigationBarItemDefaults.colors(
                                            selectedIconColor = couverture.encre,
                                            selectedTextColor = couverture.encre,
                                            indicatorColor = Theme.palette.selectionNav,
                                            unselectedIconColor = Theme.palette.texte2,
                                            unselectedTextColor = Theme.palette.texte2,
                                        ),
                                    )
                                }
                            }
                        }
                    }
                },
            ) { marges ->
                Destinations(
                    navigateur = navigateur,
                    depart = onglets.first().route,
                    profil = profil,
                    espace = espace,
                    espaces = espaces,
                    modele = modele,
                    ouvrir = ouvrir,
                    modifier = Modifier
                        .padding(marges)
                        .consumeWindowInsets(marges),
                )
            }
        }
    }
}

/** Écrans de saisie et documents : toute la place, sans barre d'onglets. */
private val PLEIN_ECRAN = listOf(Route.Appel::class, Route.SaisieNotes::class, Route.Document::class, Route.AjoutDocument::class)

private fun NavDestination?.estSur(route: Route): Boolean = this?.hasRoute(route::class) == true

@Composable
private fun IconeOnglet(onglet: Onglet, pastille: Int) {
    val icone = @Composable { Icon(painterResource(onglet.icone), contentDescription = null) }
    if (pastille == 0) {
        icone()
    } else {
        val annonce = when (onglet) {
            Onglet.Notifications -> "$pastille non lues"
            else -> "$pastille à vérifier"
        }
        BadgedBox(
            badge = {
                Badge(Modifier.semantics { contentDescription = annonce }) {
                    Text(if (pastille > 99) "99+" else "$pastille")
                }
            },
        ) { icone() }
    }
}

/** Un seul bandeau à la fois : hors ligne, puis saisies refusées, puis saisies en attente. */
@Composable
private fun BandeauEtat(
    connecte: Boolean,
    saisies: ResumeSaisies,
    onOuvrir: () -> Unit,
    modifier: Modifier,
) {
    val enAttente = Formats.compter(saisies.aEnvoyer, "saisie")
    when {
        !connecte -> Bandeau(
            texte = if (saisies.aEnvoyer > 0) "Hors ligne. $enAttente à envoyer." else "Hors ligne.",
            ton = Ton.Alerte,
            icone = R.drawable.ic_hors_ligne,
            action = if (saisies.aEnvoyer > 0) "Voir" else null,
            onAction = onOuvrir,
            modifier = modifier,
        )
        saisies.aTraiter > 0 -> Bandeau(
            texte = "${Formats.compter(saisies.aTraiter, "saisie")} à vérifier.",
            ton = Ton.Danger,
            action = "Voir",
            onAction = onOuvrir,
            modifier = modifier,
        )
        saisies.aEnvoyer > 0 -> Bandeau(
            texte = "$enAttente à envoyer.",
            ton = Ton.Info,
            icone = R.drawable.ic_nuage_attente,
            action = "Voir",
            onAction = onOuvrir,
            modifier = modifier,
        )
    }
}

@Composable
private fun Destinations(
    navigateur: NavHostController,
    depart: Route,
    profil: ProfilSession,
    espace: Espace,
    espaces: List<Espace>,
    modele: CoqueViewModel,
    ouvrir: (Route) -> Unit,
    modifier: Modifier,
) {
    val retour: () -> Unit = { navigateur.popBackStack() }
    val montee = with(LocalDensity.current) { MONTEE.roundToPx() }
    NavHost(
        navController = navigateur,
        startDestination = depart,
        modifier = modifier,
        // La feuille reste, le contenu monte de 10 dp (direction artistique § 6).
        enterTransition = { fadeIn(tween(ENTREE_MS)) + slideInVertically(tween(ENTREE_MS)) { montee } },
        exitTransition = { fadeOut(tween(SORTIE_MS)) },
        popEnterTransition = { fadeIn(tween(ENTREE_MS)) },
        popExitTransition = { fadeOut(tween(SORTIE_MS)) },
    ) {
        composable<Route.Accueil> {
            when (espace) {
                Espace.Parent -> EcranAccueilFamille(profil, ouvrir)
                Espace.Eleve -> EcranAccueilFamille(profil, ouvrir, eleve = true)
                Espace.Consultation -> EcranAccueilConsultation(profil, ouvrir)
                else -> EcranMaJournee(profil, ouvrir)
            }
        }
        composable<Route.Classes> { EcranClasses(consulteHoraires(profil, espace), ouvrir) }
        composable<Route.MaSemaine> { EcranMaSemaine(retour) }
        composable<Route.Horaires> { EcranHoraires(retour, ouvrir) }
        composable<Route.HoraireEnseignant> {
            val route = it.toRoute<Route.HoraireEnseignant>()
            EcranHoraireEnseignant(route.id, route.nom, retour)
        }
        composable<Route.HoraireSalle> {
            val route = it.toRoute<Route.HoraireSalle>()
            EcranHoraireSalle(route.id, route.nom, retour)
        }
        composable<Route.Classe> {
            val route = it.toRoute<Route.Classe>()
            EcranClasse(
                route.id,
                route.nom,
                profil,
                // L'enseignant a son onglet Notes, où il les saisit.
                notes = espace != Espace.Enseignant && profil.consulteNotes,
                onRetour = retour,
                ouvrir = ouvrir,
            )
        }
        composable<Route.NotesClasse> {
            val route = it.toRoute<Route.NotesClasse>()
            EcranNotesClasse(route.id, route.classe, retour, ouvrir)
        }
        composable<Route.EvaluationsCours> { EcranEvaluationsCours(it.toRoute(), retour, ouvrir) }
        composable<Route.NotesEvaluation> {
            val route = it.toRoute<Route.NotesEvaluation>()
            EcranNotesEvaluation(route.id, route.titre, retour)
        }
        composable<Route.EmploiDuTempsClasse> {
            val route = it.toRoute<Route.EmploiDuTempsClasse>()
            EcranEmploiDuTempsClasse(route.id, route.nom, retour)
        }
        composable<Route.Presences> { EcranPresences(profil, ouvrir) }
        composable<Route.Justificatifs> {
            val pieces = "document.read" in profil.permissions && profil.souscrit("documents")
            EcranJustificatifs(pieces, retour, ouvrir)
        }
        composable<Route.Appel> {
            val route = it.toRoute<Route.Appel>()
            val visee = FeuilleVisee(
                cle = CleAppel(route.classeId, route.date, route.typeSeance, route.demiJournee, route.creneauId),
                classe = route.classe,
                moment = route.moment,
                seanceId = route.seanceId,
                validee = route.validee,
                saisissable = route.saisissable,
                rappel = route.rappel,
            )
            EcranAppel(profil, visee, retour)
        }
        composable<Route.Notes> {
            if (espace == Espace.Eleve) {
                EcranMesNotes(profil)
            } else {
                EcranEvaluations(ouvrir, retour.takeUnless { espace == Espace.Enseignant })
            }
        }
        composable<Route.Documents> { EcranMesDocuments(profil, ouvrir) }
        composable<Route.SaisieNotes> {
            val route = it.toRoute<Route.SaisieNotes>()
            EcranSaisieNotes(profil, route.evaluationId, route.titre, retour)
        }
        composable<Route.Eleves> { EcranEleves(profil.litPresences, ouvrir) }
        composable<Route.Eleve> { EcranEleve(it.toRoute(), profil, retour, ouvrir) }
        composable<Route.DocumentsEcole> { EcranDocumentsEcole(profil, it.toRoute(), retour, ouvrir) }
        composable<Route.AjoutDocument> { EcranAjoutDocument(profil, it.toRoute(), retour) }
        // Onglets de l'espace des parents ; ailleurs, une notification y mène et il faut pouvoir en revenir.
        composable<Route.Enfants> { EcranEnfants(ouvrir, retour.takeUnless { espace == Espace.Parent }) }
        composable<Route.Enfant> {
            val route = it.toRoute<Route.Enfant>()
            EcranEnfant(route.id, route.nom, retour, ouvrir)
        }
        composable<Route.NotesEnfant> {
            val route = it.toRoute<Route.NotesEnfant>()
            EcranNotesEnfant(route.id, route.nom, retour)
        }
        composable<Route.BulletinsEnfant> {
            val route = it.toRoute<Route.BulletinsEnfant>()
            EcranBulletinsEnfant(route.id, route.nom, retour, ouvrir)
        }
        composable<Route.AbsencesEnfant> {
            val route = it.toRoute<Route.AbsencesEnfant>()
            EcranAbsencesEnfant(route.id, route.nom, retour)
        }
        composable<Route.EmploiDuTempsEnfant> {
            val route = it.toRoute<Route.EmploiDuTempsEnfant>()
            EcranEmploiDuTempsEnfant(route.id, route.nom, retour)
        }
        composable<Route.DocumentsEnfant> {
            val route = it.toRoute<Route.DocumentsEnfant>()
            EcranDocumentsEnfant(route.id, route.nom, retour, ouvrir)
        }
        composable<Route.Paiements> { EcranPaiements(ouvrir, retour.takeUnless { espace == Espace.Parent }) }
        composable<Route.Document> {
            val route = it.toRoute<Route.Document>()
            EcranDocument(TypeDocument.valueOf(route.type), route.id, route.titre, retour)
        }
        composable<Route.Notifications> {
            val racine = Onglet.Notifications in ongletsDe(espace, profil.permissions, profil.modules)
            EcranNotifications(
                accessible = { route -> peutOuvrir(route, profil) },
                ouvrir = ouvrir,
                onChange = modele::compterNonLues,
                onRetour = retour.takeUnless { racine },
            )
        }
        composable<Route.Profil> { EcranProfil(profil, espace, espaces, false, ouvrir) }
        composable<Route.Plus> { EcranProfil(profil, espace, espaces, true, ouvrir) }
        composable<Route.MotDePasse> { EcranMotDePasse(retour) }
        composable<Route.FichesDePaie> { EcranFichesDePaie(retour, ouvrir) }
        composable<Route.Preferences> { EcranPreferences(retour) }
        composable<Route.Synchronisation> { EcranSynchronisation(profil, retour) }
        composable<Route.Appareils> { EcranAppareils(retour) }
        composable<Route.Etablissements> { EcranEtablissements(profil, retour) }
        composable<Route.Licences> { EcranLicences(retour) }
    }
}

/**
 * Sur 360 dp, « Notifications » dépasse de 2 dp la largeur d'un onglet : à la taille de texte
 * normale il déborde dans l'intervalle, au-delà il est abrégé.
 */
@Composable
private fun LibelleOnglet(libelle: String) {
    val entier = LocalDensity.current.fontScale <= 1.1f
    Text(
        text = libelle,
        maxLines = 1,
        softWrap = false,
        letterSpacing = 0.sp,
        overflow = if (entier) TextOverflow.Visible else TextOverflow.Ellipsis,
        modifier = if (entier) Modifier.wrapContentWidth(unbounded = true) else Modifier,
    )
}

private val MONTEE = 10.dp
private const val ENTREE_MS = 260
private const val SORTIE_MS = 120
