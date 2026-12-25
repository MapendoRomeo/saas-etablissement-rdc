package rdc.saasetablissement.app.ui.enseignant

import androidx.compose.foundation.background
import androidx.compose.foundation.layout.Arrangement
import androidx.compose.foundation.layout.Column
import androidx.compose.foundation.layout.PaddingValues
import androidx.compose.foundation.layout.Row
import androidx.compose.foundation.layout.fillMaxWidth
import androidx.compose.foundation.layout.heightIn
import androidx.compose.foundation.layout.padding
import androidx.compose.foundation.layout.widthIn
import androidx.compose.foundation.lazy.LazyListScope
import androidx.compose.foundation.lazy.itemsIndexed
import androidx.compose.material3.MaterialTheme
import androidx.compose.material3.Text
import androidx.compose.material3.TextButton
import androidx.compose.runtime.Composable
import androidx.compose.runtime.getValue
import androidx.compose.runtime.mutableStateOf
import androidx.compose.runtime.saveable.rememberSaveable
import androidx.compose.runtime.setValue
import androidx.compose.ui.Alignment
import androidx.compose.ui.Modifier
import androidx.compose.ui.semantics.semantics
import androidx.compose.ui.unit.dp
import java.time.DayOfWeek
import java.time.LocalDate
import java.time.LocalTime
import kotlinx.coroutines.flow.Flow
import rdc.saasetablissement.app.R
import rdc.saasetablissement.app.data.depots.DepotScolarite
import rdc.saasetablissement.app.domain.formats.Formats
import rdc.saasetablissement.app.domain.modele.ClasseDuJour
import rdc.saasetablissement.app.domain.modele.CoursPlanifie
import rdc.saasetablissement.app.domain.modele.EmploiDuTemps
import rdc.saasetablissement.app.domain.modele.EtatLecture
import rdc.saasetablissement.app.domain.modele.Evaluation
import rdc.saasetablissement.app.domain.modele.ProfilSession
import rdc.saasetablissement.app.ui.LocalConteneur
import rdc.saasetablissement.app.ui.composants.BoutonPrincipal
import rdc.saasetablissement.app.ui.composants.EtatVide
import rdc.saasetablissement.app.ui.composants.Filtres
import rdc.saasetablissement.app.ui.composants.Initiales
import rdc.saasetablissement.app.ui.composants.Ligne
import rdc.saasetablissement.app.ui.composants.ListeLecture
import rdc.saasetablissement.app.ui.composants.Page
import rdc.saasetablissement.app.ui.composants.RETRAIT_PASTILLE
import rdc.saasetablissement.app.ui.composants.Separateur
import rdc.saasetablissement.app.ui.composants.StatutCapsule
import rdc.saasetablissement.app.ui.composants.SurAplat
import rdc.saasetablissement.app.ui.composants.TitreSection
import rdc.saasetablissement.app.ui.composants.Ton
import rdc.saasetablissement.app.ui.composants.etablissementOuvert
import rdc.saasetablissement.app.ui.composants.lecture
import rdc.saasetablissement.app.ui.navigation.Route
import rdc.saasetablissement.app.ui.theme.Aplat
import rdc.saasetablissement.app.ui.theme.Espace
import rdc.saasetablissement.app.ui.theme.Theme
import rdc.saasetablissement.app.ui.theme.aplatMatiere
import rdc.saasetablissement.app.ui.theme.chiffresAlignes

/** Accueil de l'enseignant : la séance du moment, les cours du jour, puis les appels et les notes en attente. */
@Composable
fun EcranMaJournee(profil: ProfilSession, ouvrir: (Route) -> Unit) {
    val maintenant = LocalConteneur.current.horloge.maintenant().atZone(Formats.FUSEAU)
    val aujourdhui = maintenant.toLocalDate()
    val emploi = lecture("emploi") { it.monEmploiDuTemps() }
    val journee = lecture("journee/$aujourdhui") { it.presencesDuJour(aujourdhui) }
    val evaluations = lecture("evaluations") { it.evaluations() }
    val faireAppel = { classe: ClasseDuJour ->
        ouvrir(Route.Appel(classe.classe.id, classe.classe.nom, aujourdhui.toString(), classe.seance?.id))
    }
    Page(
        titre = "Bonjour",
        precision = profil.nomAffiche,
        contexte = "${Formats.dateAvecJour(aujourdhui)} · ${profil.etablissement.nom}",
    ) { marges ->
        val appels = journee.etat.valeur?.classes.orEmpty()
            .filter { it.saisissable && (it.seance == null || it.seance.status == "open") }
        val notes = evaluations.etat.valeur.orEmpty().filter(Evaluation::aCompleter)
        ListeLecture(
            etat = accueilDe(emploi.etat, journee.etat.valeur != null || evaluations.etat.valeur != null),
            onActualiser = {
                emploi.actualiser()
                journee.actualiser()
                evaluations.actualiser()
            },
            marges = marges,
        ) { planning ->
            val cours = coursDu(planning, aujourdhui.dayOfWeek)
            val seance = cours.firstOrNull { (Formats.lireHeure(it.fin) ?: LocalTime.MIN) > maintenant.toLocalTime() }
            if (seance != null) {
                item(key = "seance") {
                    val commencee = (Formats.lireHeure(seance.debut) ?: LocalTime.MAX) <= maintenant.toLocalTime()
                    SeanceEnTete(seance, commencee, appels.firstOrNull { it.classe.id == seance.classe?.id }, faireAppel)
                }
            }
            item(key = "titre-cours") { TitreSection("Cours du jour") }
            if (cours.isEmpty()) {
                item(key = "aucun-cours") {
                    Ligne(
                        "Aucun cours aujourd'hui",
                        detail = if (planning.publieA == null) {
                            "Aucun emploi du temps publié n'est disponible."
                        } else {
                            "L'emploi du temps publié n'en prévoit pas."
                        },
                    )
                }
            }
            lignesCours(cours) { "${it.classe?.nom.orEmpty()}${lieu(it)}" }
            if (appels.isNotEmpty()) {
                item(key = "titre-appels") { TitreSection("Appels à faire") }
                itemsIndexed(appels.take(MAX_A_TRAITER), key = { _, classe -> "appel-${classe.classe.id}" }) { index, classe ->
                    if (index > 0) Separateur(RETRAIT_PASTILLE)
                    Ligne(
                        titre = classe.classe.nom,
                        detail = Formats.compter(classe.effectif, "élève"),
                        icone = R.drawable.ic_presences,
                        aplat = Aplat.Menthe,
                        onClick = { faireAppel(classe) },
                    )
                }
            }
            if (notes.isNotEmpty()) {
                item(key = "titre-notes") { TitreSection("Notes à saisir") }
                itemsIndexed(notes.take(MAX_A_TRAITER), key = { _, evaluation -> "note-${evaluation.id}" }) { index, evaluation ->
                    if (index > 0) Separateur(RETRAIT_PASTILLE)
                    LigneEvaluationSaisie(
                        evaluation,
                        detail = "${evaluation.classe.nom} · ${evaluation.matiere.nom}",
                    ) { ouvrir(Route.SaisieNotes(evaluation.id, evaluation.titre)) }
                }
            }
        }
    }
}

/** Séance du moment, sur la couleur de sa matière, avec l'unique bouton plein si son appel reste à faire. */
@Composable
private fun SeanceEnTete(
    seance: CoursPlanifie,
    commencee: Boolean,
    appel: ClasseDuJour?,
    faireAppel: (ClasseDuJour) -> Unit,
) = SurAplat(
    aplatMatiere(seance.matiere.nom),
    Modifier.padding(horizontal = Espace.l, vertical = Espace.s),
) {
    Column(Modifier.semantics(mergeDescendants = true) {}, verticalArrangement = Arrangement.spacedBy(Espace.xs)) {
        StatutCapsule(
            if (commencee) "Séance en cours" else "Prochaine séance",
            Ton.Neutre,
        )
        Text(
            seance.matiere.nom,
            style = MaterialTheme.typography.headlineSmall,
            modifier = Modifier.padding(top = Espace.s),
        )
        Text(
            "${heure(seance.debut)}–${heure(seance.fin)} · ${seance.classe?.nom.orEmpty()}${lieu(seance)}",
            style = MaterialTheme.typography.bodyLarge.chiffresAlignes(),
        )
    }
    if (appel != null) {
        BoutonPrincipal("Faire l'appel", { faireAppel(appel) }, Modifier.padding(top = Espace.s))
    }
}

/** Sans emploi du temps publié, l'accueil reste utile dès qu'une autre lecture a abouti. */
private fun accueilDe(emploi: EtatLecture<EmploiDuTemps>, autres: Boolean): EtatLecture<EmploiDuTemps> =
    if (emploi.valeur == null && !emploi.enCours && autres) emploi.copy(valeur = EmploiDuTemps(), erreur = null) else emploi

@Composable
fun EcranClasses(ouvrir: (Route) -> Unit) {
    val classes = lecture("classes") { it.classes() }
    Page(
        titre = "Classes",
        precision = classes.etat.valeur?.takeIf { it.isNotEmpty() }?.size?.toString(),
        contexte = etablissementOuvert(),
    ) { marges ->
        ListeLecture(
            etat = classes.etat,
            onActualiser = classes.actualiser,
            marges = marges,
            estVide = { it.isEmpty() },
            vide = {
                EtatVide(
                    "Aucune classe",
                    texte = "Aucune classe ne vous est affectée cette année. Contactez la direction.",
                    icone = R.drawable.ic_classes,
                )
            },
        ) { liste ->
            itemsIndexed(liste, key = { _, classe -> classe.id }) { index, classe ->
                if (index > 0) Separateur(RETRAIT_PASTILLE)
                Ligne(
                    titre = classe.nom,
                    debut = { Initiales(classe.nom) },
                    detail = listOfNotNull(
                        Formats.compter(classe.effectif, "élève"),
                        classe.titulaire?.takeIf(String::isNotBlank)?.let { "titulaire $it" },
                    ).joinToString(" · "),
                    onClick = { ouvrir(Route.Classe(classe.id, classe.nom)) },
                )
            }
        }
    }
}

@Composable
fun EcranClasse(
    id: String,
    nom: String,
    peutAppeler: Boolean,
    emploiDuTemps: Boolean,
    notes: Boolean,
    onRetour: () -> Unit,
    ouvrir: (Route) -> Unit,
) {
    val inscrits = lecture("inscrits/$id") { it.inscrits(id) }
    val aujourdhui = Formats.aujourdhui(LocalConteneur.current.horloge.maintenant())
    Page(
        titre = nom,
        contexte = inscrits.etat.valeur?.let { Formats.compter(it.size, "élève") },
        onRetour = onRetour,
        actions = {
            if (peutAppeler && !inscrits.etat.valeur.isNullOrEmpty()) {
                TextButton(onClick = { ouvrir(Route.Appel(id, nom, aujourdhui.toString())) }) {
                    Text("Faire l'appel")
                }
            }
        },
    ) { marges ->
        ListeLecture(
            etat = inscrits.etat,
            onActualiser = inscrits.actualiser,
            marges = marges,
            estVide = { it.isEmpty() },
            vide = { EtatVide("Aucun élève inscrit", texte = "Les inscriptions de cette classe apparaîtront ici.") },
        ) { liste ->
            if (emploiDuTemps) {
                item(key = "emploi") {
                    Ligne(
                        "Emploi du temps",
                        icone = R.drawable.ic_calendrier,
                        aplat = Aplat.Menthe,
                        onClick = { ouvrir(Route.EmploiDuTempsClasse(id, nom)) },
                    )
                }
            }
            if (notes) {
                item(key = "notes") {
                    if (emploiDuTemps) Separateur(RETRAIT_PASTILLE)
                    Ligne(
                        "Notes",
                        icone = R.drawable.ic_notes,
                        aplat = Aplat.Lilas,
                        onClick = { ouvrir(Route.NotesClasse(id, nom)) },
                    )
                }
            }
            item(key = "titre") { TitreSection("Élèves") }
            itemsIndexed(liste, key = { _, inscrit -> inscrit.inscriptionId }) { index, inscrit ->
                if (index > 0) Separateur(RETRAIT_PASTILLE)
                Ligne(
                    titre = "${index + 1}. ${inscrit.eleve.nom}",
                    detail = inscrit.eleve.matricule,
                    debut = { Initiales(inscrit.eleve.nom) },
                )
            }
        }
    }
}

@Composable
fun EcranEmploiDuTempsClasse(id: String, nom: String, onRetour: () -> Unit) =
    EcranEmploiDuTemps("emploi/$id", nom, onRetour, { it.emploiDuTempsClasse(id) })

/** Un jour à la fois, en liste chronologique, avec la bande des jours en tête. */
@Composable
fun EcranEmploiDuTemps(
    cle: String,
    contexte: String,
    onRetour: () -> Unit,
    source: (DepotScolarite) -> Flow<EtatLecture<EmploiDuTemps>>,
) {
    val emploi = lecture(cle, source)
    val aujourdhui = Formats.aujourdhui(LocalConteneur.current.horloge.maintenant()).dayOfWeek
    val jours = DayOfWeek.entries.filter { it <= DayOfWeek.SATURDAY || coursDu(emploi.etat.valeur ?: EmploiDuTemps(), it).isNotEmpty() }
    var choisi by rememberSaveable { mutableStateOf(aujourdhui.takeIf { it in jours } ?: DayOfWeek.MONDAY) }
    Page(titre = "Emploi du temps", contexte = contexte, onRetour = onRetour) { marges ->
        Column(Modifier.padding(marges)) {
            if (!emploi.etat.valeur?.cours.isNullOrEmpty()) {
                Filtres(
                    choix = jours.map { it to if (it == aujourdhui) "Aujourd'hui" else Formats.jour(it) },
                    choisi = choisi,
                    onChoisir = { choisi = it },
                )
            }
            ListeLecture(
                emploi.etat, emploi.actualiser, PaddingValues(),
                estVide = { it.cours.isEmpty() },
                vide = {
                    EtatVide(
                        "Emploi du temps non publié",
                        texte = "Il apparaîtra ici dès que l'établissement l'aura publié.",
                        icone = R.drawable.ic_calendrier,
                    )
                },
            ) {
                val cours = coursDu(it, choisi)
                if (cours.isEmpty()) {
                    item(key = "libre") { EtatVide("Aucun cours ce jour", icone = R.drawable.ic_calendrier) }
                }
                lignesCours(cours) { c -> "${c.enseignant.orEmpty()}${lieu(c)}".removePrefix(" · ") }
            }
        }
    }
}

/** Heures à gauche, puis le cours sur la couleur de sa matière : la même aux notes et chez les familles. */
private fun LazyListScope.lignesCours(cours: List<CoursPlanifie>, detail: (CoursPlanifie) -> String) {
    itemsIndexed(cours, key = { _, c -> "cours-${c.id}" }) { _, c ->
        val teinte = Theme.palette.teinte(aplatMatiere(c.matiere.nom))
        Row(
            Modifier
                .fillMaxWidth()
                .padding(horizontal = Espace.l, vertical = Espace.xs)
                .semantics(mergeDescendants = true) {},
            verticalAlignment = Alignment.CenterVertically,
            horizontalArrangement = Arrangement.spacedBy(Espace.m),
        ) {
            Column(Modifier.widthIn(min = 52.dp)) {
                Text(heure(c.debut), style = MaterialTheme.typography.titleMedium.chiffresAlignes())
                Text(
                    heure(c.fin),
                    style = MaterialTheme.typography.bodyMedium.chiffresAlignes(),
                    color = Theme.palette.texte2,
                )
            }
            Column(
                Modifier
                    .weight(1f)
                    .heightIn(min = 64.dp)
                    .background(teinte.fond, MaterialTheme.shapes.medium)
                    .padding(horizontal = Espace.l, vertical = Espace.m),
                verticalArrangement = Arrangement.Center,
            ) {
                Text(c.matiere.nom, style = MaterialTheme.typography.titleMedium, color = teinte.encre)
                detail(c).takeIf(String::isNotBlank)?.let {
                    Text(it, style = MaterialTheme.typography.bodyMedium, color = teinte.encre)
                }
            }
        }
    }
}

fun coursDu(emploi: EmploiDuTemps, jour: DayOfWeek): List<CoursPlanifie> =
    emploi.cours.filter { it.jour == jour.value }.sortedBy { it.debut }

/** Prochain cours de la semaine à partir de maintenant ; `null` si aucun n'est publié. */
fun prochainCours(emploi: EmploiDuTemps, date: LocalDate, heure: LocalTime): Pair<CoursPlanifie, LocalDate>? =
    (0L..6L).firstNotNullOfOrNull { decalage ->
        val jour = date.plusDays(decalage)
        coursDu(emploi, jour.dayOfWeek)
            .firstOrNull { decalage > 0 || (Formats.lireHeure(it.fin) ?: LocalTime.MAX) > heure }
            ?.let { it to jour }
    }

internal fun heure(texte: String): String = Formats.lireHeure(texte)?.let(Formats::heure) ?: texte

private fun lieu(cours: CoursPlanifie): String = cours.salle?.let { " · ${it.nom}" }.orEmpty()

private const val MAX_A_TRAITER = 5
