package rdc.saasetablissement.app.ui.enseignant

import androidx.activity.compose.BackHandler
import androidx.compose.foundation.background
import androidx.compose.foundation.border
import androidx.compose.foundation.clickable
import androidx.compose.foundation.layout.Arrangement
import androidx.compose.foundation.layout.Box
import androidx.compose.foundation.layout.Column
import androidx.compose.foundation.layout.PaddingValues
import androidx.compose.foundation.layout.Row
import androidx.compose.foundation.layout.Spacer
import androidx.compose.foundation.layout.fillMaxSize
import androidx.compose.foundation.layout.fillMaxWidth
import androidx.compose.foundation.layout.height
import androidx.compose.foundation.layout.heightIn
import androidx.compose.foundation.layout.padding
import androidx.compose.foundation.layout.size
import androidx.compose.foundation.lazy.LazyColumn
import androidx.compose.foundation.lazy.LazyListScope
import androidx.compose.foundation.lazy.items
import androidx.compose.foundation.lazy.itemsIndexed
import androidx.compose.foundation.lazy.rememberLazyListState
import androidx.compose.foundation.selection.selectable
import androidx.compose.foundation.selection.selectableGroup
import androidx.compose.material3.Icon
import androidx.compose.material3.IconButton
import androidx.compose.material3.MaterialTheme
import androidx.compose.material3.Text
import androidx.compose.material3.TextButton
import androidx.compose.runtime.Composable
import androidx.compose.runtime.getValue
import androidx.compose.runtime.mutableStateOf
import androidx.compose.runtime.remember
import androidx.compose.runtime.saveable.rememberSaveable
import androidx.compose.runtime.setValue
import androidx.compose.ui.Alignment
import androidx.compose.ui.Modifier
import androidx.compose.ui.draw.clip
import androidx.compose.ui.platform.LocalDensity
import androidx.compose.ui.platform.LocalWindowInfo
import androidx.compose.ui.res.painterResource
import androidx.compose.ui.semantics.LiveRegionMode
import androidx.compose.ui.semantics.Role
import androidx.compose.ui.semantics.clearAndSetSemantics
import androidx.compose.ui.semantics.contentDescription
import androidx.compose.ui.semantics.liveRegion
import androidx.compose.ui.semantics.semantics
import androidx.compose.ui.text.font.FontWeight
import androidx.compose.ui.text.input.ImeAction
import androidx.compose.ui.text.input.KeyboardType
import androidx.compose.ui.text.style.TextAlign
import androidx.compose.ui.tooling.preview.Preview
import androidx.compose.ui.unit.Dp
import androidx.compose.ui.unit.dp
import androidx.lifecycle.compose.collectAsStateWithLifecycle
import androidx.lifecycle.createSavedStateHandle
import java.time.LocalDate
import java.time.LocalTime
import rdc.saasetablissement.app.R
import rdc.saasetablissement.app.data.reseau.enMessage
import rdc.saasetablissement.app.domain.formats.Formats
import rdc.saasetablissement.app.domain.modele.CleAppel
import rdc.saasetablissement.app.domain.modele.ClasseDuJour
import rdc.saasetablissement.app.domain.modele.ContenuSaisie
import rdc.saasetablissement.app.domain.modele.CoursDuJour
import rdc.saasetablissement.app.domain.modele.ProfilSession
import rdc.saasetablissement.app.domain.modele.RefEleve
import rdc.saasetablissement.app.domain.modele.ResumeSeance
import rdc.saasetablissement.app.domain.modele.Saisie
import rdc.saasetablissement.app.domain.modele.StatutPresence
import rdc.saasetablissement.app.domain.modele.StatutSaisie
import rdc.saasetablissement.app.domain.saisie.LigneAppel
import rdc.saasetablissement.app.domain.saisie.MomentAppel
import rdc.saasetablissement.app.domain.saisie.aLieuA
import rdc.saasetablissement.app.domain.saisie.appelAttendu
import rdc.saasetablissement.app.domain.saisie.appelDuJour
import rdc.saasetablissement.app.domain.saisie.appelsTermines
import rdc.saasetablissement.app.domain.saisie.cle
import rdc.saasetablissement.app.domain.saisie.rappelAvantAppel
import rdc.saasetablissement.app.domain.saisie.seanceDe
import rdc.saasetablissement.app.ui.LocalConteneur
import rdc.saasetablissement.app.ui.composants.Avancement
import rdc.saasetablissement.app.ui.composants.Bandeau
import rdc.saasetablissement.app.ui.composants.BoutonPrincipal
import rdc.saasetablissement.app.ui.composants.Champ
import rdc.saasetablissement.app.ui.composants.Confirmation
import rdc.saasetablissement.app.ui.composants.EtatErreur
import rdc.saasetablissement.app.ui.composants.EtatVide
import rdc.saasetablissement.app.ui.composants.Explication
import rdc.saasetablissement.app.ui.composants.Filtres
import rdc.saasetablissement.app.ui.composants.Initiales
import rdc.saasetablissement.app.ui.composants.Ligne
import rdc.saasetablissement.app.ui.composants.ListeLecture
import rdc.saasetablissement.app.ui.composants.MentionCopie
import rdc.saasetablissement.app.ui.composants.Page
import rdc.saasetablissement.app.ui.composants.PageMotif
import rdc.saasetablissement.app.ui.composants.PhotoEleve
import rdc.saasetablissement.app.ui.composants.RETRAIT_PASTILLE
import rdc.saasetablissement.app.ui.composants.Separateur
import rdc.saasetablissement.app.ui.composants.Squelette
import rdc.saasetablissement.app.ui.composants.Statut
import rdc.saasetablissement.app.ui.composants.SuiviSaisie
import rdc.saasetablissement.app.ui.composants.TitreSection
import rdc.saasetablissement.app.ui.composants.Ton
import rdc.saasetablissement.app.ui.composants.couleur
import rdc.saasetablissement.app.ui.composants.ecranLarge
import rdc.saasetablissement.app.ui.composants.fond
import rdc.saasetablissement.app.ui.composants.icone
import rdc.saasetablissement.app.ui.composants.etablissementOuvert
import rdc.saasetablissement.app.ui.composants.lecture
import rdc.saasetablissement.app.ui.composants.maintenant
import rdc.saasetablissement.app.ui.composants.partFaite
import rdc.saasetablissement.app.ui.composants.photosDeClasse
import rdc.saasetablissement.app.ui.modele
import rdc.saasetablissement.app.ui.navigation.Route
import rdc.saasetablissement.app.ui.theme.Aplat
import rdc.saasetablissement.app.ui.theme.Capsule
import rdc.saasetablissement.app.ui.theme.Espace
import rdc.saasetablissement.app.ui.theme.SaasEtablissementTheme
import rdc.saasetablissement.app.ui.theme.Theme

/**
 * Appels d'un jour : toute la journée, une demi-journée, ou cours par cours (FR-ATT-001). On peut
 * revenir sur un jour passé.
 */
@Composable
fun EcranPresences(profil: ProfilSession, ouvrir: (Route) -> Unit) {
    val conteneur = LocalConteneur.current
    val maintenant = maintenant()
    val aujourdhui = maintenant.toLocalDate()
    // Le jour et le moment choisis ne valent que le jour même : l'écran retrouvé le lendemain s'ouvre sur
    // aujourd'hui, sinon l'appel du matin partirait à la date de la veille, ou sur la feuille de l'après-midi.
    var choisiLe by rememberSaveable { mutableStateOf(aujourdhui.toString()) }
    var jourChoisi by rememberSaveable { mutableStateOf(aujourdhui.toString()) }
    var momentChoisi by rememberSaveable { mutableStateOf(MomentAppel.Journee) }
    val memeJour = choisiLe == aujourdhui.toString()
    val jour = if (memeJour) jourChoisi else aujourdhui.toString()
    val moment = if (memeJour) momentChoisi else momentChoisi.leLendemain(maintenant.toLocalTime())
    val choisir = { nouveauJour: String, nouveauMoment: MomentAppel ->
        choisiLe = aujourdhui.toString()
        jourChoisi = nouveauJour
        momentChoisi = nouveauMoment
    }
    val saisies by remember(profil) { conteneur.saisies.observer(profil) }.collectAsStateWithLifecycle(emptyList())
    val vue = JourOuvert(
        date = LocalDate.parse(jour),
        aujourdhui = aujourdhui,
        // Un jour passé est terminé : son après-midi est venu, et aucun cours n'y a lieu en ce moment.
        heure = if (jour == aujourdhui.toString()) maintenant.toLocalTime() else LocalTime.MAX,
        saisies = saisies,
    )

    // Seul le total compte ici : inutile de rapatrier les motifs.
    val justificatifs = if (profil.traiteJustificatifs) lecture("justificatifs") { it.justificatifsATraiter(limite = 1) } else null

    // En tête de la liste, et non au-dessus : en grand texte, ces commandes ne laisseraient aucune place aux classes.
    val entete: LazyListScope.() -> Unit = {
        item(key = "commandes") {
            Column {
                justificatifs?.let { LigneJustificatifs(it.etat.valeur?.total) { ouvrir(Route.Justificatifs) } }
                ChoixJour(vue.date, aujourdhui) { choisir(it.toString(), moment) }
                Filtres(
                    choix = MomentAppel.entries.map { it to it.libelle },
                    choisi = moment,
                    onChoisir = { choisir(jour, it) },
                    modifier = Modifier.padding(top = Espace.xs),
                )
            }
        }
    }
    Page(titre = "Présences", contexte = etablissementOuvert()) { marges ->
        if (moment == MomentAppel.Cours) {
            AppelsParCours(vue, profil, marges, entete, ouvrir)
        } else {
            AppelsParClasse(vue, moment, profil, marges, entete, ouvrir)
        }
    }
}

/** Jour affiché, et ce que cet appareil y a déjà saisi. */
private class JourOuvert(
    val date: LocalDate,
    val aujourdhui: LocalDate,
    val heure: LocalTime,
    private val saisies: List<Saisie>,
) {
    val termines: Set<CleAppel> = appelsTermines(saisies)

    fun saisiesDe(appel: CleAppel): List<Saisie> = saisies.filter { it.contenu.groupe == appel.cle }
}

@Composable
private fun AppelsParClasse(
    vue: JourOuvert,
    moment: MomentAppel,
    profil: ProfilSession,
    marges: PaddingValues,
    entete: LazyListScope.() -> Unit,
    ouvrir: (Route) -> Unit,
) {
    val jour = vue.date.toString()
    val journee = lecture("presences/$jour") { it.presencesDuJour(vue.date) }
    ListeLecture(
        etat = journee.etat,
        onActualiser = journee.actualiser,
        marges = marges,
        entete = entete,
        estVide = { it.classes.isEmpty() },
        vide = {
            EtatVide(
                "Aucune classe ce jour",
                texte = "Aucune classe ne vous est affectée pour l'appel.",
                icone = R.drawable.ic_presences,
            )
        },
        horsLigne = "Vos classes n'ont pas encore été préparées sur ce téléphone. Ouvrez l'application une première " +
            "fois avec une connexion : l'appel se fera ensuite sans réseau.",
    ) { contenu ->
        itemsIndexed(contenu.classes, key = { _, classe -> classe.classe.id }) { index, classe ->
            if (index > 0) Separateur(RETRAIT_PASTILLE)
            // « Journée » montre l'appel que la classe fait vraiment : par demi-journée, ouvrir une
            // feuille de la journée en ferait une seconde.
            val montre = if (moment == MomentAppel.Journee) appelDuJour(classe, jour, vue.heure, vue.termines) else moment
            val seance = classe.seanceDe(montre)
            LigneClasseDuJour(
                classe = classe,
                moment = montre.takeIf { it != moment },
                seance = seance,
                saisies = vue.saisiesDe(montre.cle(classe.classe.id, jour)),
                sansFeuille = when {
                    moment != MomentAppel.Journee && classe.seanceDe(MomentAppel.Journee)?.validee == true -> "Journée faite"
                    moment != MomentAppel.Journee && classe.seanceDe(MomentAppel.Journee) != null -> "Journée commencée"
                    moment == MomentAppel.Journee &&
                        appelAttendu(classe, jour, vue.heure, vue.termines) == null -> "Par cours"
                    else -> null
                },
                onClick = { ouvrir(routeAppel(classe, montre, jour, vue.termines)) }
                    .takeIf { (profil.faitAppel && classe.saisissable) || seance != null },
            )
        }
    }
}

/** Les cours du jour, celui qui a lieu d'abord : l'enseignant voit les siens avant ceux de ses collègues. */
@Composable
private fun AppelsParCours(
    vue: JourOuvert,
    profil: ProfilSession,
    marges: PaddingValues,
    entete: LazyListScope.() -> Unit,
    ouvrir: (Route) -> Unit,
) {
    val jour = vue.date.toString()
    val journee = lecture("cours/$jour") { it.coursDuJour(vue.date) }
    val sansEmploi = journee.etat.valeur?.sansEmploi.orEmpty()
    ListeLecture(
        etat = journee.etat,
        onActualiser = journee.actualiser,
        marges = marges,
        entete = entete,
        estVide = { it.cours.isEmpty() },
        vide = {
            if (sansEmploi.isNotEmpty()) {
                EtatVide(
                    "Aucun emploi du temps publié",
                    texte = "L'appel par cours suit l'emploi du temps des classes. En attendant qu'il soit publié, " +
                        "faites l'appel de la journée.",
                    icone = R.drawable.ic_calendrier,
                )
            } else {
                EtatVide(
                    "Aucun cours ce jour-là",
                    texte = "L'emploi du temps n'en prévoit pas pour vos classes.",
                    icone = R.drawable.ic_calendrier,
                )
            }
        },
        horsLigne = "Les cours de ce jour ne sont pas sur ce téléphone. L'appel de la journée reste possible.",
    ) { contenu ->
        val enseigne = contenu.cours.any { it.mien }
        val enCeMoment = contenu.cours.filter { it.aLieuA(vue.heure) && (it.mien || !enseigne) }
        val suite = contenu.cours - enCeMoment.toSet()
        val groupes = listOf(
            "En ce moment" to enCeMoment,
            "Mes cours" to suite.filter { it.mien },
            (if (enseigne) "Autres cours de mes classes" else "Cours du jour") to suite.filter { !it.mien },
        )
        groupes.filter { it.second.isNotEmpty() }.forEach { (titre, groupe) ->
            item(key = titre) { TitreSection(titre) }
            items(groupe, key = { "${it.classe.id}-${it.creneau.id}-${it.seance?.id}" }) { cours ->
                BlocCours(
                    debut = cours.creneau.debut,
                    fin = cours.creneau.fin,
                    matiere = cours.matiere?.nom ?: "Cours",
                    detail = listOfNotNull(
                        cours.classe.nom, cours.salle?.nom, cours.enseignant.takeUnless { cours.mien },
                    ).joinToString(" · "),
                    // Sans commande pour l'ouvrir, la ligne dit au moins où en est l'appel du collègue.
                    etat = etatAppel(cours.seance, vue.saisiesDe(cours.cle(jour)))
                        ?: EtatDAppel("Pas encore fait", Ton.Neutre).takeUnless { cours.saisissable },
                    action = "Ouvrir l'appel de ce cours",
                    onClick = { ouvrir(routeAppel(cours, jour)) }
                        .takeIf { (profil.faitAppel && cours.saisissable) || cours.seance != null },
                )
            }
        }
        if (sansEmploi.isNotEmpty()) {
            item(key = "sans-emploi") {
                Explication(
                    "Sans emploi du temps publié, donc sans cours ici : ${sansEmploi.joinToString(", ") { it.nom }}.",
                    Modifier.padding(Espace.l),
                )
            }
        }
    }
}

/** Où en est un appel : ce que cet appareil doit encore envoyer passe avant ce que le serveur en sait. */
internal class EtatDAppel(val mot: String, val ton: Ton, val icone: Int = ton.icone)

internal fun etatAppel(seance: ResumeSeance?, saisies: List<Saisie>): EtatDAppel? = when {
    saisies.any { it.statut.aTraiter } -> EtatDAppel("À vérifier", Ton.Danger)
    saisies.any { it.statut == StatutSaisie.EnAttente || it.statut == StatutSaisie.EnCours } ->
        EtatDAppel("À envoyer", Ton.Info, R.drawable.ic_nuage_attente)
    seance?.validee == true || saisies.any { it.contenu is ContenuSaisie.ValidationAppel } ->
        EtatDAppel("Appel fait", Ton.Neutre)
    seance != null -> EtatDAppel("À terminer", Ton.Alerte, R.drawable.ic_retard)
    else -> null
}

/** La feuille existante garde son identifiant : la rouvrir n'en crée pas une autre. */
internal fun routeAppel(classe: ClasseDuJour, moment: MomentAppel, jour: String, termines: Set<CleAppel>): Route.Appel {
    val seance = classe.seanceDe(moment)
    return Route.Appel(
        classeId = classe.classe.id,
        classe = classe.classe.nom,
        date = jour,
        seanceId = seance?.id,
        typeSeance = moment.typeSeance,
        demiJournee = moment.demiJournee,
        moment = moment.libelle.takeIf { moment != MomentAppel.Journee },
        validee = seance?.validee == true,
        saisissable = classe.saisissable,
        rappel = rappelAvantAppel(classe, jour, moment, termines),
    )
}

internal fun routeAppel(cours: CoursDuJour, jour: String) = Route.Appel(
    classeId = cours.classe.id,
    classe = cours.classe.nom,
    date = jour,
    seanceId = cours.seance?.id,
    typeSeance = CleAppel.COURS,
    creneauId = cours.creneauDeFeuille,
    moment = "${cours.matiere?.nom ?: "Cours"}, ${heure(cours.creneau.debut)}",
    validee = cours.seance?.validee == true,
    saisissable = cours.saisissable,
)

/** Demandes des familles qui attendent une décision ; le nombre manque tant que le serveur ne l'a pas donné. */
@Composable
private fun LigneJustificatifs(nombre: Int?, onClick: () -> Unit) = Ligne(
    "Justificatifs d'absence",
    detail = when (nombre) {
        null -> null
        0 -> "Aucun à traiter"
        else -> "$nombre à traiter"
    },
    tonDetail = if (nombre == null || nombre == 0) Ton.Neutre else Ton.Alerte,
    icone = R.drawable.ic_document,
    aplat = Aplat.Menthe,
    onClick = onClick,
    modifier = Modifier.padding(bottom = Espace.s),
)

@Composable
private fun ChoixJour(date: LocalDate, aujourdhui: LocalDate, onChange: (LocalDate) -> Unit) = Row(
    Modifier
        .fillMaxWidth()
        .padding(horizontal = Espace.l)
        .background(Theme.palette.structure, Capsule),
    verticalAlignment = Alignment.CenterVertically,
) {
    IconButton(onClick = { onChange(date.minusDays(1)) }) {
        Icon(painterResource(R.drawable.ic_precedent), contentDescription = "Jour précédent")
    }
    Text(
        text = if (date == aujourdhui) "Aujourd'hui, ${Formats.dateLongue(date)}" else Formats.dateAvecJour(date),
        style = MaterialTheme.typography.bodyLarge,
        textAlign = TextAlign.Center,
        modifier = Modifier
            .weight(1f)
            .semantics { liveRegion = LiveRegionMode.Polite },
    )
    IconButton(onClick = { onChange(date.plusDays(1)) }, enabled = date < aujourdhui) {
        Icon(painterResource(R.drawable.ic_suivant), contentDescription = "Jour suivant")
    }
}

/** [moment] : dit quand il n'est pas celui que l'écran affiche ; [sansFeuille] : pourquoi rien n'attend ici. */
@Composable
private fun LigneClasseDuJour(
    classe: ClasseDuJour,
    moment: MomentAppel?,
    seance: ResumeSeance?,
    saisies: List<Saisie>,
    sansFeuille: String?,
    onClick: (() -> Unit)?,
) {
    val etat = etatAppel(seance, saisies)
    val appeles = seance?.run { presents + absents + retards } ?: 0
    Ligne(
        titre = classe.classe.nom,
        debut = { Initiales(classe.classe.nom) },
        detail = listOfNotNull(
            moment?.libelle,
            if (seance == null || appeles == 0) {
                Formats.compter(classe.effectif, "élève")
            } else {
                listOf(
                    Formats.compter(seance.presents, "présent"),
                    Formats.compter(seance.absents, "absent"),
                    Formats.compter(seance.retards, "retard"),
                ).joinToString(" · ")
            },
        ).joinToString(" · "),
        statut = {
            when {
                etat != null -> Statut(etat.mot, etat.ton, icone = etat.icone)
                sansFeuille != null -> Statut(sansFeuille, Ton.Neutre)
                // L'appel d'un collègue : à lire, jamais « à faire ».
                onClick == null -> Statut("Pas encore fait", Ton.Neutre)
                // Seul l'état qui demande une action est coloré.
                else -> Statut("À faire", Ton.Alerte, icone = R.drawable.ic_retard)
            }
        },
        onClick = onClick,
    )
}

@Composable
fun EcranAppel(profil: ProfilSession, visee: FeuilleVisee, onRetour: () -> Unit) {
    val modele = modele("appel") { conteneur ->
        AppelViewModel(
            profil, visee,
            conteneur.scolarite, conteneur.saisies, createSavedStateHandle(),
            demanderSynchro = { conteneur.demanderSynchro() },
        )
    }
    val etat by modele.etat.collectAsStateWithLifecycle()
    var quitter by remember { mutableStateOf(false) }
    val retour = { if (etat.modifie) quitter = true else onRetour() }
    BackHandler(enabled = etat.modifie) { quitter = true }

    if (quitter) {
        Confirmation(
            titre = "Quitter sans enregistrer l'appel ?",
            texte = "Les statuts choisis sur cet écran seront perdus.",
            action = "Quitter sans enregistrer",
            onConfirmer = onRetour,
            onAnnuler = { quitter = false },
            annuler = "Continuer l'appel",
        )
    }

    ContenuAppel(
        etat = etat,
        visee = visee,
        photos = photosDeClasse(visee.cle.classeId),
        annulable = modele.toutPresentAnnulable,
        onRetour = retour,
        onActualiser = modele::actualiser,
        onChoisir = modele::choisir,
        onPreciser = modele::preciser,
        onToutPresent = modele::basculerToutPresent,
        onEnregistrer = { motif -> modele.enregistrer(motif, onRetour) },
    )
}

@Composable
private fun ContenuAppel(
    etat: EtatAppel,
    visee: FeuilleVisee,
    /** Version de la photo de chaque élève qui en a une. */
    photos: Map<String, String>,
    annulable: Boolean,
    onRetour: () -> Unit,
    onActualiser: () -> Unit,
    onChoisir: (String, StatutPresence) -> Unit,
    onPreciser: (String, Int?, String?) -> Unit,
    onToutPresent: () -> Unit,
    onEnregistrer: (motif: String?) -> Unit,
) {
    val date = Formats.lireDate(visee.cle.date)?.let(Formats::dateAvecJour).orEmpty()
    // Gardée ici : revenir du motif rend la liste où on l'avait laissée.
    val liste = rememberLazyListState()
    var aMotiver by rememberSaveable { mutableStateOf(false) }
    if (aMotiver) {
        PageMotif(
            titre = "Corriger l'appel",
            contexte = listOf(visee.classe, visee.moment ?: date).joinToString(" · "),
            explication = "Cet appel est déjà validé. Le motif est inscrit au journal de l'école.",
            action = "Enregistrer la correction",
            onValider = {
                aMotiver = false
                onEnregistrer(it)
            },
            onRetour = { aMotiver = false },
        ) { Corrections(etat) }
        return
    }
    var precision by remember { mutableStateOf<LigneAppel?>(null) }
    precision?.let { ligne ->
        PrecisionAbsence(
            eleve = ligne.eleve.nom,
            choix = etat.choix(ligne),
            onValider = { minutes, note ->
                onPreciser(ligne.inscriptionId, minutes, note)
                precision = null
            },
            onFermer = { precision = null },
        )
    }
    val saisissable = etat.lignes.isNotEmpty() && etat.lectureSeule == null
    Page(
        titre = visee.classe,
        contexte = listOf(visee.moment ?: date, Formats.compter(etat.lignes.size, "élève")).joinToString(" · "),
        onRetour = onRetour,
        barreBasse = if (saisissable) {
            {
                Text(
                    text = resume(etat),
                    style = MaterialTheme.typography.bodyMedium,
                    color = Theme.palette.texte2,
                    modifier = Modifier.semantics { liveRegion = LiveRegionMode.Polite },
                )
                // Plein : élèves pointés. Hachuré : ceux qui restent, comptés dans la phrase au-dessus.
                Avancement(
                    part = partFaite(etat.lignes.size - etat.sansStatut, etat.lignes.size),
                    couleur = Theme.palette.action,
                    modifier = Modifier.padding(vertical = Espace.xs),
                )
                etat.message?.let {
                    Text(it, style = MaterialTheme.typography.bodyMedium, color = Theme.palette.danger)
                }
                Spacer(Modifier.height(Espace.s))
                if (etat.validee) {
                    BoutonPrincipal("Enregistrer la correction", { aMotiver = true }, actif = etat.modifie)
                } else {
                    BoutonPrincipal("Enregistrer l'appel", { onEnregistrer(null) })
                }
            }
        } else {
            null
        },
    ) { marges ->
        LazyColumn(
            Modifier
                .padding(marges)
                .fillMaxSize(),
            state = liste,
        ) {
            when {
                etat.lignes.isNotEmpty() -> {
                    etat.copieDu?.let { item(key = "copie") { MentionCopie(it) } }
                    // La barre du haut, sur une ligne, peut abréger le cours et sa date.
                    visee.moment?.let { moment ->
                        item(key = "moment") {
                            Explication("$moment · $date", Modifier.padding(horizontal = Espace.l, vertical = Espace.xs))
                        }
                    }
                    if (etat.lectureSeule != null) {
                        item(key = "lecture") { Explication(etat.lectureSeule, Modifier.padding(Espace.l)) }
                    } else {
                        visee.rappel?.takeUnless { etat.validee }?.let { rappel ->
                            item(key = "rappel") {
                                Bandeau(rappel, Ton.Alerte, Modifier.padding(horizontal = Espace.l, vertical = Espace.xs))
                            }
                        }
                        if (etat.validee) {
                            item(key = "validee") {
                                Explication(
                                    "Appel déjà validé. Une correction demande un motif.",
                                    Modifier.padding(horizontal = Espace.l, vertical = Espace.xs),
                                )
                            }
                        }
                        item(key = "legende") { Legende(annulable, etat.sansStatut > 0, onToutPresent) }
                    }
                    itemsIndexed(etat.lignes, key = { _, ligne -> ligne.inscriptionId }) { index, ligne ->
                        if (index > 0) Separateur()
                        LigneEleve(
                            ligne = ligne,
                            choix = etat.choix(ligne),
                            photos = photos,
                            actif = etat.lectureSeule == null,
                            onChoisir = { onChoisir(ligne.inscriptionId, it) },
                            onPreciser = { precision = ligne },
                        )
                    }
                }
                etat.chargement -> item(key = "squelette") { Squelette(lignes = 8) }
                etat.erreur != null -> item(key = "erreur") {
                    EtatErreur(
                        etat.erreur.enMessage().let {
                            if (it.horsLigne) {
                                it.copy(
                                    titre = "Liste indisponible hors ligne",
                                    texte = "La liste de cette classe n'a pas encore été téléchargée " +
                                        "sur ce téléphone. Ouvrez-la une première fois avec une connexion.",
                                )
                            } else {
                                it
                            }
                        },
                        onActualiser,
                    )
                }
                else -> item(key = "vide") {
                    EtatVide("Aucun élève inscrit", texte = "Cette classe n'a pas encore d'inscription active.")
                }
            }
        }
    }
}

/** Ce qui change, élève par élève : on signe une correction en la voyant. */
@Composable
private fun Corrections(etat: EtatAppel) = Column(verticalArrangement = Arrangement.spacedBy(Espace.s)) {
    etat.lignes.filter { it.inscriptionId in etat.brouillon }.forEach { ligne ->
        val choix = etat.choix(ligne)
        Column(Modifier.semantics(mergeDescendants = true) {}) {
            Text(ligne.eleve.nom, style = MaterialTheme.typography.titleMedium)
            Explication(
                listOf(
                    ligne.statut?.libelle ?: "Sans statut",
                    listOfNotNull(choix?.statut?.libelle, choix?.minutesRetard?.let { "$it min" }).joinToString(", "),
                ).joinToString(" → "),
            )
        }
    }
}

private fun resume(etat: EtatAppel): String {
    val comptes = etat.comptes
    val absents = (comptes[StatutPresence.Absent] ?: 0) + (comptes[StatutPresence.Justifie] ?: 0)
    return listOfNotNull(
        Formats.compter(comptes[StatutPresence.Present] ?: 0, "présent"),
        Formats.compter(absents, "absent"),
        Formats.compter(comptes[StatutPresence.Retard] ?: 0, "retard"),
        etat.sansStatut.takeIf { it > 0 }?.let { "$it sans statut" },
    ).joinToString(" · ")
}

@Composable
private fun Legende(annulable: Boolean, resteAFaire: Boolean, onToutPresent: () -> Unit) = Row(
    Modifier
        .fillMaxWidth()
        .padding(start = Espace.l, end = Espace.xs),
    verticalAlignment = Alignment.CenterVertically,
) {
    Text(
        text = if (ecranLarge()) "" else "P présent · A absent · R retard · J justifié",
        style = MaterialTheme.typography.bodySmall,
        color = Theme.palette.texte2,
        // Chaque segment annonce déjà son libellé complet.
        modifier = Modifier
            .weight(1f)
            .clearAndSetSemantics { },
    )
    if (annulable || resteAFaire) {
        TextButton(onClick = onToutPresent) { Text(if (annulable) "Annuler" else "Tout présent") }
    }
}

@Composable
private fun LigneEleve(
    ligne: LigneAppel,
    choix: ChoixPresence?,
    photos: Map<String, String>,
    actif: Boolean,
    onChoisir: (StatutPresence) -> Unit,
    onPreciser: () -> Unit,
) {
    val precisable = actif && choix != null && choix.statut != StatutPresence.Present
    val identite = @Composable { modifier: Modifier ->
        Column(
            modifier.then(
                if (precisable) {
                    Modifier.clickable(
                        onClickLabel = "Ajouter un motif",
                        role = Role.Button,
                        onClick = onPreciser,
                    )
                } else {
                    Modifier
                },
            ),
        ) {
            Text(ligne.eleve.nom, style = MaterialTheme.typography.bodyLarge)
            val details = listOfNotNull(
                choix?.minutesRetard?.let { "$it min" },
                choix?.note,
            ).joinToString(" · ")
            when {
                details.isNotEmpty() -> Explication(details)
                precisable -> Text(
                    "Ajouter un motif",
                    style = MaterialTheme.typography.bodyMedium,
                    color = MaterialTheme.colorScheme.primary,
                )
            }
            ligne.saisie?.let { SuiviSaisie(it) }
        }
    }
    val grandTexte = LocalDensity.current.fontScale > 1.3f
    val segments = @Composable { Segments(choix?.statut, actif, ecranLarge() && !grandTexte, onChoisir) }

    val large = ecranLarge()
    val photo = @Composable { taille: Dp ->
        PhotoEleve(ligne.eleve.id, ligne.eleve.nom, photos[ligne.eleve.id], taille = taille)
    }
    // La photo prend sur la largeur du nom : sur un téléphone étroit ou en texte agrandi, elle en couperait les mots.
    val place = LocalDensity.current.fontScale <= 1f &&
        with(LocalDensity.current) { LocalWindowInfo.current.containerSize.width.toDp() } >= LARGEUR_AVEC_PHOTO

    // Aux grandes tailles de texte, ou pour garder sa place à la photo, le sélecteur passe sous le nom.
    if (grandTexte || (photos.isNotEmpty() && !large && !place)) {
        Column(
            Modifier
                .fillMaxWidth()
                .padding(horizontal = Espace.l, vertical = Espace.s),
            verticalArrangement = Arrangement.spacedBy(Espace.s),
        ) {
            Row(verticalAlignment = Alignment.CenterVertically, horizontalArrangement = Arrangement.spacedBy(Espace.m)) {
                if (photos.isNotEmpty()) photo(40.dp)
                identite(Modifier.weight(1f))
            }
            segments()
        }
    } else {
        Row(
            Modifier
                .fillMaxWidth()
                .heightIn(min = 64.dp)
                .padding(horizontal = Espace.l, vertical = Espace.s),
            verticalAlignment = Alignment.CenterVertically,
            horizontalArrangement = Arrangement.spacedBy(if (large) Espace.m else Espace.s),
        ) {
            // Sur un téléphone, la largeur revient au nom et aux quatre statuts, sauf si la classe a des photos.
            if (large) photo(40.dp) else if (photos.isNotEmpty()) photo(28.dp)
            identite(Modifier.weight(1f))
            segments()
        }
    }
}

/** Un téléphone courant ; au-dessous, le nom, la photo et les quatre statuts ne tiennent pas sur une ligne. */
private val LARGEUR_AVEC_PHOTO = 360.dp

private val StatutPresence.ton: Ton
    get() = when (this) {
        StatutPresence.Present -> Ton.Succes
        StatutPresence.Absent -> Ton.Danger
        StatutPresence.Retard -> Ton.Alerte
        StatutPresence.Justifie -> Ton.Info
    }

/**
 * Quatre statuts dans une capsule : 44 dp par initiale sur téléphone (Compose étend la zone
 * tactile à 48 dp), libellé entier au-delà. Le choix s'affiche au toucher, sans animation.
 */
@Composable
private fun Segments(
    choisi: StatutPresence?,
    actif: Boolean,
    libellesEntiers: Boolean,
    onChoisir: (StatutPresence) -> Unit,
) = Row(
    Modifier
        .background(Theme.palette.structure, Capsule)
        .selectableGroup(),
) {
    StatutPresence.entries.forEach { statut ->
        val selection = statut == choisi
        Box(
            Modifier
                .then(if (libellesEntiers) Modifier.size(width = 96.dp, height = 44.dp) else Modifier.size(44.dp))
                .clip(Capsule)
                .then(
                    if (selection) {
                        Modifier
                            .background(statut.ton.fond)
                            .border(1.5.dp, statut.ton.couleur, Capsule)
                    } else {
                        Modifier
                    },
                )
                .selectable(
                    selected = selection,
                    enabled = actif,
                    role = Role.RadioButton,
                    onClick = { onChoisir(statut) },
                ),
            contentAlignment = Alignment.Center,
        ) {
            Text(
                text = if (libellesEntiers) statut.court else statut.initiale,
                style = MaterialTheme.typography.bodyLarge,
                maxLines = 1,
                fontWeight = if (selection) FontWeight.SemiBold else null,
                color = if (selection) statut.ton.couleur else Theme.palette.texte2,
                // Le lecteur d'écran annonce le libellé complet, pas l'abrégé affiché.
                modifier = Modifier.semantics { contentDescription = statut.libelle },
            )
        }
    }
}

@Composable
private fun PrecisionAbsence(
    eleve: String,
    choix: ChoixPresence?,
    onValider: (Int?, String?) -> Unit,
    onFermer: () -> Unit,
) {
    val retard = choix?.statut == StatutPresence.Retard
    var minutes by remember { mutableStateOf(choix?.minutesRetard?.toString().orEmpty()) }
    var note by remember { mutableStateOf(choix?.note.orEmpty()) }
    val duree = minutes.toIntOrNull()
    val erreur = if (minutes.isNotEmpty() && (duree == null || duree !in 1..480)) {
        "Indiquez une durée de 1 à 480 minutes."
    } else {
        null
    }
    Confirmation(
        titre = choix?.statut?.libelle ?: "Précision",
        texte = eleve,
        action = "Ajouter la précision",
        annuler = "Annuler",
        destructif = false,
        onConfirmer = { if (erreur == null) onValider(duree.takeIf { retard }, note) },
        onAnnuler = onFermer,
    ) {
        if (retard) {
            Champ(
                libelle = "Minutes de retard (facultatif)",
                valeur = minutes,
                onChange = { minutes = it.filter(Char::isDigit).take(3) },
                clavier = KeyboardType.Number,
                erreur = erreur,
            )
        }
        Champ(
            libelle = "Motif (facultatif)",
            valeur = note,
            onChange = { note = it.take(500) },
            action = ImeAction.Done,
        )
    }
}

@Preview(showBackground = true, widthDp = 360, heightDp = 640)
@Composable
private fun ApercuAppel() = SaasEtablissementTheme(sombre = false) {
    ContenuAppel(
        etat = EtatAppel(
            lignes = listOf(
                LigneAppel("1", RefEleve("1", "MUKENDI KABEYA Jean"), StatutPresence.Present),
                LigneAppel("2", RefEleve("2", "ILUNGA MUTOMBO Marie"), StatutPresence.Retard, 10),
                LigneAppel("3", RefEleve("3", "KABONGO TSHIMANGA Paul")),
            ),
            chargement = false,
        ),
        visee = FeuilleVisee(CleAppel("c1", "2026-10-16"), "1re Électronique A"),
        photos = emptyMap(),
        annulable = false,
        onRetour = {}, onActualiser = {}, onChoisir = { _, _ -> }, onPreciser = { _, _, _ -> },
        onToutPresent = {}, onEnregistrer = {},
    )
}
