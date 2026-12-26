package rdc.saasetablissement.app.ui.enseignant

import androidx.compose.foundation.background
import androidx.compose.foundation.clickable
import androidx.compose.foundation.layout.Arrangement
import androidx.compose.foundation.layout.Column
import androidx.compose.foundation.layout.PaddingValues
import androidx.compose.foundation.layout.Row
import androidx.compose.foundation.layout.fillMaxWidth
import androidx.compose.foundation.layout.heightIn
import androidx.compose.foundation.layout.padding
import androidx.compose.foundation.layout.widthIn
import androidx.compose.foundation.lazy.itemsIndexed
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
import androidx.compose.ui.platform.LocalDensity
import androidx.compose.ui.semantics.Role
import androidx.compose.ui.semantics.semantics
import androidx.compose.ui.unit.dp
import androidx.lifecycle.compose.collectAsStateWithLifecycle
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
import rdc.saasetablissement.app.domain.modele.RefClasse
import rdc.saasetablissement.app.domain.saisie.MomentAppel
import rdc.saasetablissement.app.domain.saisie.appelAttendu
import rdc.saasetablissement.app.domain.saisie.appelDuJour
import rdc.saasetablissement.app.domain.saisie.appelsTermines
import rdc.saasetablissement.app.domain.saisie.cle
import rdc.saasetablissement.app.ui.LocalConteneur
import rdc.saasetablissement.app.ui.composants.BoutonPrincipal
import rdc.saasetablissement.app.ui.composants.EtatVide
import rdc.saasetablissement.app.ui.composants.Filtres
import rdc.saasetablissement.app.ui.composants.Fleche
import rdc.saasetablissement.app.ui.composants.Initiales
import rdc.saasetablissement.app.ui.composants.Ligne
import rdc.saasetablissement.app.ui.composants.ListeLecture
import rdc.saasetablissement.app.ui.composants.Page
import rdc.saasetablissement.app.ui.composants.PhotoEleve
import rdc.saasetablissement.app.ui.composants.RETRAIT_PASTILLE
import rdc.saasetablissement.app.ui.composants.Separateur
import rdc.saasetablissement.app.ui.composants.StatutCapsule
import rdc.saasetablissement.app.ui.composants.SurAplat
import rdc.saasetablissement.app.ui.composants.TitreSection
import rdc.saasetablissement.app.ui.composants.Ton
import rdc.saasetablissement.app.ui.composants.etablissementOuvert
import rdc.saasetablissement.app.ui.composants.lecture
import rdc.saasetablissement.app.ui.composants.photosDeClasse
import rdc.saasetablissement.app.ui.navigation.Route
import rdc.saasetablissement.app.ui.theme.Aplat
import rdc.saasetablissement.app.ui.theme.Espace
import rdc.saasetablissement.app.ui.theme.Theme
import rdc.saasetablissement.app.ui.theme.aplatMatiere
import rdc.saasetablissement.app.ui.theme.chiffresAlignes

/** Accueil de l'enseignant : la séance du moment, les cours du jour, puis les appels et les notes en attente. */
@Composable
fun EcranMaJournee(profil: ProfilSession, ouvrir: (Route) -> Unit) {
    val conteneur = LocalConteneur.current
    val maintenant = conteneur.horloge.maintenant().atZone(Formats.FUSEAU)
    val aujourdhui = maintenant.toLocalDate()
    val jour = aujourdhui.toString()
    val emploi = lecture("emploi") { it.monEmploiDuTemps() }
    val journee = lecture("journee/$aujourdhui") { it.presencesDuJour(aujourdhui) }
    val appelsDeCours = lecture("cours/$aujourdhui") { it.coursDuJour(aujourdhui) }
    val evaluations = lecture("evaluations") { it.evaluations() }
    val saisies by remember(profil) { conteneur.saisies.observer(profil) }.collectAsStateWithLifecycle(emptyList())
    val termines = appelsTermines(saisies)
    val attendu = { classe: ClasseDuJour -> appelAttendu(classe, jour, maintenant.toLocalTime(), termines) }
    val faireAppel = { classe: ClasseDuJour ->
        ouvrir(routeAppel(classe, attendu(classe) ?: MomentAppel.Journee, jour, termines))
    }
    Page(
        titre = "Bonjour",
        precision = profil.nomAffiche,
        contexte = "${Formats.dateAvecJour(aujourdhui)} · ${profil.etablissement.nom}",
    ) { marges ->
        val appels = journee.etat.valeur?.classes.orEmpty()
            .filter { profil.faitAppel && it.saisissable && attendu(it) != null }
        val notes = evaluations.etat.valeur.orEmpty().filter(Evaluation::aCompleter)
        ListeLecture(
            etat = accueilDe(emploi.etat, journee.etat.valeur != null || evaluations.etat.valeur != null),
            onActualiser = {
                emploi.actualiser()
                journee.actualiser()
                appelsDeCours.actualiser()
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
            itemsIndexed(cours, key = { _, c -> "cours-${c.id}" }) { _, c ->
                val appel = appelsDeCours.etat.valeur?.cours.orEmpty()
                    .firstOrNull { it.classe.id == c.classe?.id && it.creneau.id == c.creneauId }
                BlocCours(
                    c.debut, c.fin, c.matiere.nom, "${c.classe?.nom.orEmpty()}${lieu(c)}",
                    etat = appel?.let { un -> etatAppel(un.seance, saisies.filter { it.contenu.groupe == un.cle(jour).cle }) },
                    action = "Ouvrir l'appel de ce cours",
                    onClick = appel?.takeIf { (profil.faitAppel && it.saisissable) || it.seance != null }
                        ?.let { { ouvrir(routeAppel(it, jour)) } },
                )
            }
            if (planning.cours.isNotEmpty()) {
                item(key = "semaine") {
                    Ligne(
                        "Toute ma semaine",
                        icone = R.drawable.ic_calendrier,
                        aplat = Aplat.Menthe,
                        onClick = { ouvrir(Route.MaSemaine) },
                    )
                }
            }
            if (appels.isNotEmpty()) {
                item(key = "titre-appels") { TitreSection("Appels à faire") }
                itemsIndexed(appels.take(MAX_A_TRAITER), key = { _, classe -> "appel-${classe.classe.id}" }) { index, classe ->
                    if (index > 0) Separateur(RETRAIT_PASTILLE)
                    Ligne(
                        titre = classe.classe.nom,
                        detail = listOfNotNull(
                            attendu(classe)?.takeIf { it != MomentAppel.Journee }?.libelle,
                            Formats.compter(classe.effectif, "élève"),
                        ).joinToString(" · "),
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

/** [horaires] : la direction y trouve aussi la semaine de chaque enseignant et de chaque salle. */
@Composable
fun EcranClasses(horaires: Boolean, ouvrir: (Route) -> Unit) {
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
            if (horaires) {
                item(key = "horaires") {
                    Ligne(
                        "Semaine d'un enseignant ou d'une salle",
                        icone = R.drawable.ic_calendrier,
                        aplat = Aplat.Menthe,
                        onClick = { ouvrir(Route.Horaires) },
                    )
                    Separateur(RETRAIT_PASTILLE)
                }
            }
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
    profil: ProfilSession,
    notes: Boolean,
    onRetour: () -> Unit,
    ouvrir: (Route) -> Unit,
) {
    val conteneur = LocalConteneur.current
    val inscrits = lecture("inscrits/$id") { it.inscrits(id) }
    val photos = photosDeClasse(id)
    val emploiDuTemps = profil.litHoraires
    val maintenant = conteneur.horloge.maintenant().atZone(Formats.FUSEAU)
    val jour = maintenant.toLocalDate().toString()
    // L'appel du matin fait sur le site n'appelle pas une seconde feuille : on ouvre celui qui attend, donc
    // pas avant de savoir où en est la journée.
    val journee = if (profil.faitAppel) lecture("journee/$jour") { it.presencesDuJour(maintenant.toLocalDate()) }.etat else null
    val duJour = journee?.valeur?.classes?.firstOrNull { it.classe.id == id }
    val journeeInconnue = journee == null || (journee.enCours && journee.valeur == null)
    // Un enseignant que l'on remplace lit encore sa classe ; son appel revient à un autre.
    val peutAppeler = !journeeInconnue && duJour?.saisissable != false
    val saisies by remember(profil) { conteneur.saisies.observer(profil) }.collectAsStateWithLifecycle(emptyList())
    val faireAppel = {
        val classe = duJour ?: ClasseDuJour(RefClasse(id, nom))
        val termines = appelsTermines(saisies)
        ouvrir(routeAppel(classe, appelDuJour(classe, jour, maintenant.toLocalTime(), termines), jour, termines))
    }
    // Texte agrandi, la commande ne laisserait que quelques lettres au nom de la classe : elle rejoint la page.
    val appelEnTete = LocalDensity.current.fontScale < 1.3f
    Page(
        titre = nom,
        contexte = inscrits.etat.valeur?.let { Formats.compter(it.size, "élève") },
        onRetour = onRetour,
        actions = {
            if (peutAppeler && appelEnTete && !inscrits.etat.valeur.isNullOrEmpty()) {
                TextButton(onClick = faireAppel) { Text("Faire l'appel") }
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
            if (peutAppeler && !appelEnTete) {
                item(key = "appel") {
                    Ligne("Faire l'appel", icone = R.drawable.ic_presences, aplat = Aplat.Menthe, onClick = faireAppel)
                    if (emploiDuTemps || notes) Separateur(RETRAIT_PASTILLE)
                }
            }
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
                    debut = { PhotoEleve(inscrit.eleve.id, inscrit.eleve.nom, photos[inscrit.eleve.id]) },
                    onClick = {
                        ouvrir(Route.Eleve(inscrit.eleve.id, inscrit.eleve.nom, inscrit.eleve.matricule, nom, photos[inscrit.eleve.id]))
                    }.takeIf { profil.litPresences },
                )
            }
        }
    }
}

@Composable
fun EcranEmploiDuTempsClasse(id: String, nom: String, onRetour: () -> Unit) =
    EcranEmploiDuTemps("emploi/$id", nom, onRetour, { it.emploiDuTempsClasse(id) })

/** Semaine de l'enseignant connecté (UX-TTB-01). */
@Composable
fun EcranMaSemaine(onRetour: () -> Unit) = EcranEmploiDuTemps(
    "emploi", "Mes cours de la semaine", onRetour, { it.monEmploiDuTemps() }, detail = ::classeEtSalle,
)

@Composable
fun EcranHoraireEnseignant(id: String, nom: String, onRetour: () -> Unit) = EcranEmploiDuTemps(
    "emploi-enseignant/$id", nom, onRetour, { it.emploiDuTempsEnseignant(id) },
    detail = ::classeEtSalle,
    vide = "Aucun cours publié pour cet enseignant cette année.",
)

@Composable
fun EcranHoraireSalle(id: String, nom: String, onRetour: () -> Unit) = EcranEmploiDuTemps(
    "emploi-salle/$id", nom, onRetour, { it.emploiDuTempsSalle(id) },
    detail = { listOfNotNull(it.classe?.nom, it.enseignant?.takeIf(String::isNotBlank)).joinToString(" · ") },
    vide = "Aucun cours publié dans cette salle cette année.",
)

private fun classeEtSalle(cours: CoursPlanifie): String = "${cours.classe?.nom.orEmpty()}${lieu(cours)}"

/** Un jour à la fois, en liste chronologique, avec la bande des jours en tête. */
@Composable
fun EcranEmploiDuTemps(
    cle: String,
    contexte: String,
    onRetour: () -> Unit,
    source: (DepotScolarite) -> Flow<EtatLecture<EmploiDuTemps>>,
    detail: (CoursPlanifie) -> String = { "${it.enseignant.orEmpty()}${lieu(it)}".removePrefix(" · ") },
    vide: String = "Il apparaîtra ici dès que l'établissement l'aura publié.",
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
                        texte = vide,
                        icone = R.drawable.ic_calendrier,
                    )
                },
            ) {
                val cours = coursDu(it, choisi)
                if (cours.isEmpty()) {
                    item(key = "libre") { EtatVide("Aucun cours ce jour", icone = R.drawable.ic_calendrier) }
                }
                itemsIndexed(cours, key = { _, c -> "cours-${c.id}" }) { _, c ->
                    BlocCours(c.debut, c.fin, c.matiere.nom, detail(c))
                }
            }
        }
    }
}

/**
 * Heures à gauche, puis le cours sur la couleur de sa matière : la même aux notes et chez les
 * familles. Quand le texte est agrandi, les heures passent au-dessus.
 */
@Composable
internal fun BlocCours(
    debut: String,
    fin: String,
    matiere: String,
    detail: String,
    etat: EtatDAppel? = null,
    action: String? = null,
    onClick: (() -> Unit)? = null,
) {
    val cadre = Modifier
        .fillMaxWidth()
        .then(if (onClick != null) Modifier.clickable(onClickLabel = action, role = Role.Button, onClick = onClick) else Modifier)
        .padding(horizontal = Espace.l, vertical = Espace.xs)
        .semantics(mergeDescendants = true) {}
    if (LocalDensity.current.fontScale >= 1.3f) {
        Column(cadre, verticalArrangement = Arrangement.spacedBy(Espace.xs)) {
            Text("${heure(debut)} – ${heure(fin)}", style = MaterialTheme.typography.titleMedium.chiffresAlignes())
            CoursSurSaCouleur(matiere, detail, etat, onClick != null, Modifier.fillMaxWidth())
        }
    } else {
        Row(
            cadre,
            verticalAlignment = Alignment.CenterVertically,
            horizontalArrangement = Arrangement.spacedBy(Espace.m),
        ) {
            Column(Modifier.widthIn(min = 52.dp)) {
                Text(heure(debut), style = MaterialTheme.typography.titleMedium.chiffresAlignes())
                Text(
                    heure(fin),
                    style = MaterialTheme.typography.bodyMedium.chiffresAlignes(),
                    color = Theme.palette.texte2,
                )
            }
            CoursSurSaCouleur(matiere, detail, etat, onClick != null, Modifier.weight(1f))
        }
    }
}

@Composable
private fun CoursSurSaCouleur(
    matiere: String,
    detail: String,
    etat: EtatDAppel?,
    ouvrable: Boolean,
    modifier: Modifier,
) {
    val teinte = Theme.palette.teinte(aplatMatiere(matiere))
    Row(
        modifier
            .heightIn(min = 64.dp)
            .background(teinte.fond, MaterialTheme.shapes.medium)
            .padding(horizontal = Espace.l, vertical = Espace.m),
        verticalAlignment = Alignment.CenterVertically,
        horizontalArrangement = Arrangement.spacedBy(Espace.s),
    ) {
        Column(Modifier.weight(1f), verticalArrangement = Arrangement.spacedBy(Espace.xs)) {
            Text(matiere, style = MaterialTheme.typography.titleMedium, color = teinte.encre)
            if (detail.isNotBlank()) Text(detail, style = MaterialTheme.typography.bodyMedium, color = teinte.encre)
            if (etat != null) StatutCapsule(etat.mot, etat.ton, icone = etat.icone)
        }
        if (ouvrable) Fleche()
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
