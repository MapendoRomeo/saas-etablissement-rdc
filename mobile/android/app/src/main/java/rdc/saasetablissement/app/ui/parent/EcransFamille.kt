package rdc.saasetablissement.app.ui.parent

import androidx.compose.foundation.background
import androidx.compose.foundation.clickable
import androidx.compose.foundation.layout.Arrangement
import androidx.compose.foundation.layout.Box
import androidx.compose.foundation.layout.Column
import androidx.compose.foundation.layout.IntrinsicSize
import androidx.compose.foundation.layout.PaddingValues
import androidx.compose.foundation.layout.Row
import androidx.compose.foundation.layout.fillMaxHeight
import androidx.compose.foundation.layout.fillMaxWidth
import androidx.compose.foundation.layout.height
import androidx.compose.foundation.layout.heightIn
import androidx.compose.foundation.layout.padding
import androidx.compose.foundation.lazy.itemsIndexed
import androidx.compose.foundation.rememberScrollState
import androidx.compose.foundation.verticalScroll
import androidx.compose.material3.DropdownMenu
import androidx.compose.material3.DropdownMenuItem
import androidx.compose.material3.Icon
import androidx.compose.material3.MaterialTheme
import androidx.compose.material3.Text
import androidx.compose.runtime.Composable
import androidx.compose.runtime.getValue
import androidx.compose.runtime.mutableStateOf
import androidx.compose.runtime.remember
import androidx.compose.runtime.saveable.rememberSaveable
import androidx.compose.runtime.setValue
import androidx.compose.ui.Alignment
import androidx.compose.ui.Modifier
import androidx.compose.ui.platform.LocalDensity
import androidx.compose.ui.res.painterResource
import androidx.compose.ui.semantics.Role
import androidx.compose.ui.semantics.heading
import androidx.compose.ui.semantics.semantics
import androidx.compose.ui.unit.dp
import androidx.lifecycle.compose.collectAsStateWithLifecycle
import java.time.ZonedDateTime
import rdc.saasetablissement.app.R
import rdc.saasetablissement.app.domain.formats.Formats
import rdc.saasetablissement.app.domain.modele.AlertesEnfant
import rdc.saasetablissement.app.domain.modele.BulletinPublie
import rdc.saasetablissement.app.domain.modele.DocumentPartage
import rdc.saasetablissement.app.domain.modele.EmploiDuTemps
import rdc.saasetablissement.app.domain.modele.Enfant
import rdc.saasetablissement.app.domain.modele.EtatLecture
import rdc.saasetablissement.app.domain.modele.Facture
import rdc.saasetablissement.app.domain.modele.FinancesEnfant
import rdc.saasetablissement.app.domain.modele.NotePubliee
import rdc.saasetablissement.app.domain.modele.NotesMatiere
import rdc.saasetablissement.app.domain.modele.ProfilSession
import rdc.saasetablissement.app.domain.modele.Remise
import rdc.saasetablissement.app.domain.modele.TotalDevise
import rdc.saasetablissement.app.ui.LocalConteneur
import rdc.saasetablissement.app.ui.composants.Avancement
import rdc.saasetablissement.app.ui.composants.ChoixPeriode
import rdc.saasetablissement.app.ui.composants.EtatVide
import rdc.saasetablissement.app.ui.composants.Explication
import rdc.saasetablissement.app.ui.composants.Filtres
import rdc.saasetablissement.app.ui.composants.Fleche
import rdc.saasetablissement.app.ui.composants.GrandChiffre
import rdc.saasetablissement.app.ui.composants.Initiales
import rdc.saasetablissement.app.ui.composants.Ligne
import rdc.saasetablissement.app.ui.composants.ListeLecture
import rdc.saasetablissement.app.ui.composants.NoteObtenue
import rdc.saasetablissement.app.ui.composants.Page
import rdc.saasetablissement.app.ui.composants.Periode
import rdc.saasetablissement.app.ui.composants.RETRAIT_PASTILLE
import rdc.saasetablissement.app.ui.composants.Separateur
import rdc.saasetablissement.app.ui.composants.Statut
import rdc.saasetablissement.app.ui.composants.StatutCapsule
import rdc.saasetablissement.app.ui.composants.SurAplat
import rdc.saasetablissement.app.ui.composants.TitreSection
import rdc.saasetablissement.app.ui.composants.Ton
import rdc.saasetablissement.app.ui.composants.Tuile
import rdc.saasetablissement.app.ui.composants.assiduite
import rdc.saasetablissement.app.ui.composants.compterAbsences
import rdc.saasetablissement.app.ui.composants.etablissementOuvert
import rdc.saasetablissement.app.ui.composants.lecture
import rdc.saasetablissement.app.ui.composants.partFaite
import rdc.saasetablissement.app.ui.enseignant.EcranEmploiDuTemps
import rdc.saasetablissement.app.ui.enseignant.heure
import rdc.saasetablissement.app.ui.enseignant.prochainCours
import rdc.saasetablissement.app.ui.navigation.Route
import rdc.saasetablissement.app.ui.navigation.TypeDocument
import rdc.saasetablissement.app.ui.theme.Aplat
import rdc.saasetablissement.app.ui.theme.Espace
import rdc.saasetablissement.app.ui.theme.Theme
import rdc.saasetablissement.app.ui.theme.aplatDe
import rdc.saasetablissement.app.ui.theme.aplatMatiere

/** Enfant suivi dans tout l'espace famille ; le premier de la liste par défaut. */
@Composable
private fun enfantChoisi(enfants: List<Enfant>): Enfant? {
    val choix by LocalConteneur.current.enfantChoisi.collectAsStateWithLifecycle()
    return enfants.firstOrNull { it.eleve.id == choix } ?: enfants.firstOrNull()
}

/** Onglet Notes d'un élève : les siennes, dès que l'école les publie. */
@Composable
fun EcranMesNotes(profil: ProfilSession) =
    profil.eleveId?.let { EcranNotesEnfant(it, "", null) } ?: SansDossier("Notes")

/** Onglet Documents d'un élève : ce que l'école partage avec lui. */
@Composable
fun EcranMesDocuments(profil: ProfilSession, ouvrir: (Route) -> Unit) =
    profil.eleveId?.let { EcranDocumentsEnfant(it, "", null, ouvrir) } ?: SansDossier("Documents")

@Composable
private fun SansDossier(titre: String) = Page(titre = titre, contexte = etablissementOuvert()) { marges ->
    Box(Modifier.padding(marges)) { AucunEnfant(eleve = true) }
}

/** Un élève peut aussi être parent d'un autre : seul son dossier compte dans son espace. */
private fun sonDossier(profil: ProfilSession, dossiers: List<Enfant>): Enfant? =
    dossiers.firstOrNull { it.eleve.id == profil.eleveId }

/** Menu sous le titre : changer d'enfant recharge entièrement l'écran. */
@Composable
private fun SelecteurEnfant(enfants: List<Enfant>, choisi: Enfant) {
    val conteneur = LocalConteneur.current
    var ouvert by remember { mutableStateOf(false) }
    Box {
        Row(
            Modifier
                .fillMaxWidth()
                .then(
                    if (enfants.size > 1) {
                        Modifier.clickable(
                            role = Role.DropdownList,
                            onClickLabel = "Changer d'enfant",
                        ) { ouvert = true }
                    } else {
                        Modifier
                    },
                )
                .heightIn(min = 64.dp)
                .padding(horizontal = Espace.l, vertical = Espace.s),
            verticalAlignment = Alignment.CenterVertically,
            horizontalArrangement = Arrangement.spacedBy(Espace.m),
        ) {
            Initiales(choisi.eleve.nom, taille = 48.dp)
            Column(Modifier.weight(1f)) {
                Text(choisi.eleve.nom, style = MaterialTheme.typography.titleMedium)
                Explication(choisi.classe?.nom ?: "Sans classe cette année")
            }
            if (enfants.size > 1) {
                Icon(painterResource(R.drawable.ic_deplier), contentDescription = null, tint = Theme.palette.texte2)
            }
        }
        DropdownMenu(
            ouvert,
            { ouvert = false },
            shape = MaterialTheme.shapes.medium,
            containerColor = Theme.palette.eleve,
        ) {
            enfants.forEach { enfant ->
                DropdownMenuItem(
                    leadingIcon = { Initiales(enfant.eleve.nom, taille = 32.dp) },
                    text = { Text(listOfNotNull(enfant.eleve.nom, enfant.classe?.nom).joinToString(" · ")) },
                    onClick = {
                        conteneur.enfantChoisi.value = enfant.eleve.id
                        ouvert = false
                    },
                )
            }
        }
    }
}

/** Le serveur remplit le dossier d'un enfant même sans le module : « 0 absence » ne voudrait alors rien dire. */
@Composable
private fun souscrit(module: String): Boolean = LocalConteneur.current.session.profil?.souscrit(module) ?: true

@Composable
private fun AucunEnfant(eleve: Boolean = false) = if (eleve) {
    EtatVide(
        "Dossier introuvable",
        texte = "Votre compte n'est pas encore relié à votre dossier d'élève. Contactez le secrétariat.",
        icone = R.drawable.ic_eleve,
    )
} else {
    EtatVide(
        "Aucun enfant rattaché",
        texte = "L'école doit d'abord valider votre lien avec votre enfant. Contactez son secrétariat.",
        icone = R.drawable.ic_enfants,
    )
}

/**
 * L'enfant choisi, son prochain cours, puis trois chiffres : bulletin, assiduité, reste dû.
 * [eleve] : l'élève y lit son propre dossier, jamais celui d'un autre.
 */
@Composable
fun EcranAccueilFamille(profil: ProfilSession, ouvrir: (Route) -> Unit, eleve: Boolean = false) {
    val enfants = lecture("enfants") { it.enfants() }
    val dossiers = enfants.etat.valeur.orEmpty()
    val choisi = if (eleve) sonDossier(profil, dossiers) else enfantChoisi(dossiers)
    val emploi = choisi?.eleve?.id?.let { id -> lecture("emploi/$id") { it.emploiDuTempsEnfant(id) } }
    val maintenant = LocalConteneur.current.horloge.maintenant().atZone(Formats.FUSEAU)
    val notes = profil.souscrit("assessment")
    val presences = profil.souscrit("attendance")
    Page(titre = "Bonjour", precision = profil.nomAffiche, contexte = profil.etablissement.nom) { marges ->
        ListeLecture(
            etat = enfants.etat,
            onActualiser = {
                enfants.actualiser()
                emploi?.actualiser?.invoke()
            },
            marges = marges,
            estVide = { choisi == null },
            vide = { AucunEnfant(eleve) },
        ) { liste ->
            if (choisi == null || emploi == null) return@ListeLecture
            val id = choisi.eleve.id
            val nom = choisi.eleve.nom
            item(key = "enfant") { SelecteurEnfant(if (eleve) listOf(choisi) else liste, choisi) }
            if (profil.souscrit("timetable")) {
                item(key = "cours") {
                    TuileProchainCours(
                        emploi.etat, maintenant,
                        Modifier.padding(horizontal = Espace.l, vertical = Espace.xs),
                    ) { ouvrir(Route.EmploiDuTempsEnfant(id, nom)) }
                }
            }
            if (notes || presences) {
                item(key = "chiffres") {
                    val bulletin: @Composable (Modifier) -> Unit =
                        { TuileBulletin(choisi.dernierBulletin, it) { ouvrir(Route.BulletinsEnfant(id, nom)) } }
                    val assiduite: @Composable (Modifier) -> Unit =
                        { TuileAssiduite(choisi.alertes, it) { ouvrir(Route.AbsencesEnfant(id, nom)) } }
                    DeuxTuiles(listOfNotNull(bulletin.takeIf { notes }, assiduite.takeIf { presences }))
                }
            }
            choisi.soldes?.takeIf { profil.souscrit("finance") }?.let { soldes ->
                item(key = "finances") {
                    TuileSoldes(
                        soldes,
                        Modifier.padding(horizontal = Espace.l, vertical = Espace.xs),
                    ) { ouvrir(Route.Paiements) }
                }
            }
        }
    }
}

@Composable
private fun TuileBulletin(bulletin: BulletinPublie?, modifier: Modifier, onClick: () -> Unit) = Tuile(
    titre = "Dernier bulletin",
    aplat = Aplat.Lilas,
    valeur = bulletin?.pourcentage?.let(Formats::pourcentage),
    detail = when {
        bulletin == null -> "Aucun bulletin publié"
        bulletin.pourcentage == null -> resumeBulletin(bulletin)
        else -> resumeBulletin(bulletin.copy(pourcentage = null))
    },
    onClick = onClick,
    modifier = modifier,
)

@Composable
private fun TuileAssiduite(alertes: AlertesEnfant, modifier: Modifier, onClick: () -> Unit) = Tuile(
    titre = "Assiduité sur 30 jours",
    aplat = Aplat.Menthe,
    // La part de cours passe dessous : le grand chiffre garde un seul mot.
    valeur = alertes.run { compterAbsences(absences30Jours, cours30Jours.takeIf { it == absences30Jours } ?: 0) },
    detail = listOfNotNull(
        "dont ${alertes.cours30Jours} cours".takeIf { alertes.cours30Jours in 1..<alertes.absences30Jours },
        Formats.compter(alertes.retards30Jours, "retard"),
    ).joinToString(" · "),
    onClick = onClick,
    modifier = modifier,
)

/** Deux tuiles au plus, côte à côte et de même hauteur ; l'une sous l'autre quand le texte est agrandi. */
@Composable
private fun DeuxTuiles(tuiles: List<@Composable (Modifier) -> Unit>) {
    val cadre = Modifier
        .fillMaxWidth()
        .padding(horizontal = Espace.l, vertical = Espace.xs)
    if (LocalDensity.current.fontScale > 1.3f) {
        Column(cadre, verticalArrangement = Arrangement.spacedBy(Espace.s)) {
            tuiles.forEach { tuile -> tuile(Modifier) }
        }
    } else {
        Row(cadre.height(IntrinsicSize.Max), horizontalArrangement = Arrangement.spacedBy(Espace.s)) {
            tuiles.forEach { tuile -> tuile(Modifier.weight(1f).fillMaxHeight()) }
        }
    }
}

/** Prochain cours sur la couleur de sa matière ; une rubrique indisponible n'empêche pas de lire les autres. */
@Composable
private fun TuileProchainCours(
    etat: EtatLecture<EmploiDuTemps>,
    maintenant: ZonedDateTime,
    modifier: Modifier,
    onClick: () -> Unit,
) {
    val prochain = etat.valeur?.let { prochainCours(it, maintenant.toLocalDate(), maintenant.toLocalTime()) }
    SurAplat(prochain?.first?.matiere?.nom?.let(::aplatMatiere) ?: Aplat.Brume, modifier, onClick) {
        Row(verticalAlignment = Alignment.CenterVertically, horizontalArrangement = Arrangement.spacedBy(Espace.s)) {
            Icon(painterResource(R.drawable.ic_calendrier), contentDescription = null)
            Text("Prochain cours", style = MaterialTheme.typography.labelLarge, modifier = Modifier.weight(1f))
            Fleche()
        }
        if (prochain == null) {
            Text(
                when {
                    etat.valeur != null -> "Emploi du temps non publié"
                    etat.enCours -> "Chargement…"
                    else -> "Indisponible pour le moment"
                },
                style = MaterialTheme.typography.bodyMedium,
            )
        } else {
            val (cours, date) = prochain
            val jour = if (date == maintenant.toLocalDate()) "Aujourd'hui" else Formats.jour(date.dayOfWeek)
            Text(cours.matiere.nom, style = MaterialTheme.typography.headlineSmall)
            Text(
                listOfNotNull("$jour, ${heure(cours.debut)}", cours.salle?.nom).joinToString(" · "),
                style = MaterialTheme.typography.bodyLarge,
            )
        }
    }
}

/** Reste dû en grand, une ligne par devise : les soldes ne sont jamais additionnés ni convertis ici. */
@Composable
private fun TuileSoldes(soldes: List<TotalDevise>, modifier: Modifier, onClick: () -> Unit) {
    val dus = soldes.filter { it.solde > 0 }
    Tuile(
        titre = if (dus.isEmpty()) "Situation financière" else "Solde à payer",
        aplat = Aplat.Beurre,
        icone = R.drawable.ic_paiements,
        detail = "Aucun solde à payer".takeIf { dus.isEmpty() },
        onClick = onClick,
        modifier = modifier,
    ) {
        dus.forEach { total ->
            GrandChiffre(Formats.montant(total.solde, total.devise))
            if (total.enRetard > 0) {
                // Le retard s'écrit : la couleur seule n'atteint ni TalkBack ni un œil daltonien.
                StatutCapsule("Dont ${Formats.montant(total.enRetard, total.devise)} en retard", Ton.Danger)
            }
        }
    }
}

internal fun resumeBulletin(bulletin: BulletinPublie): String = listOfNotNull(
    bulletin.periode?.takeIf(String::isNotBlank) ?: "Bulletin annuel".takeIf { bulletin.type == "annual" },
    bulletin.pourcentage?.let(Formats::pourcentage),
    bulletin.rang?.let { rang -> "${ordinal(rang)}${bulletin.effectif?.let { " sur $it" }.orEmpty()}" },
).joinToString(" · ")

internal fun ordinal(rang: Int): String = if (rang == 1) "1er" else "${rang}e"

/** Une grande tuile par enfant, à sa couleur : la même que ses initiales partout ailleurs. */
@Composable
fun EcranEnfants(ouvrir: (Route) -> Unit, onRetour: (() -> Unit)? = null) {
    val enfants = lecture("enfants") { it.enfants() }
    Page(
        titre = "Enfants",
        precision = enfants.etat.valeur?.takeIf { it.isNotEmpty() }?.size?.toString(),
        contexte = etablissementOuvert(),
        onRetour = onRetour,
    ) { marges ->
        ListeLecture(
            enfants.etat, enfants.actualiser, marges,
            estVide = { it.isEmpty() },
            vide = { AucunEnfant() },
        ) { liste ->
            itemsIndexed(liste, key = { _, enfant -> enfant.eleve.id }) { _, enfant ->
                val nom = enfant.eleve.nom
                SurAplat(
                    aplatDe(nom),
                    Modifier.padding(horizontal = Espace.l, vertical = Espace.xs),
                    onClick = { ouvrir(Route.Enfant(enfant.eleve.id, nom)) },
                ) {
                    Row(
                        verticalAlignment = Alignment.CenterVertically,
                        horizontalArrangement = Arrangement.spacedBy(Espace.m),
                    ) {
                        Initiales(nom, taille = 56.dp, surSonAplat = true)
                        Column(Modifier.weight(1f)) {
                            Text(nom, style = MaterialTheme.typography.titleLarge)
                            Text(classeEtAnnee(enfant), style = MaterialTheme.typography.bodyMedium)
                        }
                        Fleche()
                    }
                    AlerteEnfant(enfant)
                }
            }
        }
    }
}

private fun classeEtAnnee(enfant: Enfant): String =
    listOfNotNull(enfant.classe?.nom, enfant.annee?.nom).joinToString(" · ").ifEmpty { "Sans classe cette année" }

/** Ce qui demande une attention, une seule à la fois ; rien si tout va bien. */
@Composable
private fun AlerteEnfant(enfant: Enfant) {
    val alertes = enfant.alertes
    when {
        alertes.facturesEnRetard > 0 && souscrit("finance") -> StatutCapsule("Facture en retard", Ton.Danger)
        alertes.bulletinsNonLus > 0 && souscrit("assessment") -> StatutCapsule("Nouveau bulletin", Ton.Info)
        alertes.absences30Jours > 0 && souscrit("attendance") ->
            StatutCapsule("${compterAbsences(alertes.absences30Jours, alertes.cours30Jours)} sur 30 jours", Ton.Alerte)
    }
}

@Composable
fun EcranEnfant(id: String, nom: String, onRetour: () -> Unit, ouvrir: (Route) -> Unit) {
    val enfants = lecture("enfants") { it.enfants() }
    val enfant = enfants.etat.valeur?.firstOrNull { it.eleve.id == id }
    val affiche = enfant?.eleve?.nom ?: nom
    Page(titre = affiche, onRetour = onRetour) { marges ->
        Column(
            Modifier
                .padding(marges)
                .verticalScroll(rememberScrollState())
                .padding(bottom = Espace.xl),
        ) {
            if (enfant != null) {
                SurAplat(aplatDe(affiche), Modifier.padding(horizontal = Espace.l, vertical = Espace.xs)) {
                    Initiales(affiche, taille = 72.dp, surSonAplat = true)
                    Text(
                        enfant.classe?.nom ?: "Sans classe cette année",
                        style = MaterialTheme.typography.headlineSmall,
                        modifier = Modifier.padding(top = Espace.xs),
                    )
                    enfant.annee?.let { Text("Année scolaire ${it.nom}", style = MaterialTheme.typography.bodyMedium) }
                    AlerteEnfant(enfant)
                }
            }
            rubriquesDe(id, nom).filter { souscrit(it.module) }.forEachIndexed { index, rubrique ->
                if (index > 0) Separateur(RETRAIT_PASTILLE)
                Ligne(
                    rubrique.titre,
                    icone = rubrique.icone,
                    aplat = rubrique.aplat,
                    onClick = { ouvrir(rubrique.route) },
                    modifier = Modifier.heightIn(min = 64.dp),
                )
            }
        }
    }
}

private class Rubrique(val titre: String, val icone: Int, val aplat: Aplat, val module: String, val route: Route)

private fun rubriquesDe(id: String, nom: String) = listOf(
    Rubrique("Notes", R.drawable.ic_notes, Aplat.Lilas, "assessment", Route.NotesEnfant(id, nom)),
    Rubrique("Bulletins", R.drawable.ic_bulletin, Aplat.Lilas, "assessment", Route.BulletinsEnfant(id, nom)),
    Rubrique("Absences et retards", R.drawable.ic_presences, Aplat.Menthe, "attendance", Route.AbsencesEnfant(id, nom)),
    Rubrique("Emploi du temps", R.drawable.ic_calendrier, Aplat.Menthe, "timetable", Route.EmploiDuTempsEnfant(id, nom)),
    Rubrique("Documents", R.drawable.ic_document, Aplat.Brume, "documents", Route.DocumentsEnfant(id, nom)),
)

/** Fichiers que l'école partage avec la famille de l'enfant, et rien d'autre : le serveur en juge. */
@Composable
fun EcranDocumentsEnfant(id: String, nom: String, onRetour: (() -> Unit)?, ouvrir: (Route) -> Unit) {
    val documents = lecture("documents/$id") { it.documentsEnfant(id) }
    Page(titre = "Documents", contexte = nomEnfant(id, nom), onRetour = onRetour) { marges ->
        ListeLecture(
            documents.etat, documents.actualiser, marges,
            estVide = { it.elements.isEmpty() },
            vide = {
                EtatVide(
                    "Aucun document partagé",
                    texte = "Les documents que l'école partage avec vous apparaissent ici.",
                    icone = R.drawable.ic_document,
                )
            },
        ) { page ->
            itemsIndexed(page.elements, key = { _, document -> document.id }) { index, document ->
                if (index > 0) Separateur(RETRAIT_PASTILLE)
                LigneDocument(document) {
                    ouvrir(Route.Document(TypeDocument.Partage, document.id, document.nom))
                }
            }
            if (page.total > page.elements.size) {
                item(key = "suite") {
                    Explication(
                        "Les ${page.elements.size} plus récents sur ${Formats.nombre(page.total.toBigDecimal())}. " +
                            "Les autres se lisent sur le site.",
                        Modifier.padding(Espace.l),
                    )
                }
            }
        }
    }
}

@Composable
private fun LigneDocument(document: DocumentPartage, onClick: () -> Unit) = Ligne(
    titre = document.nom,
    detail = listOfNotNull(
        document.categorie?.takeIf(String::isNotBlank),
        formatFichier(document.typeMime),
        Formats.lireInstant(document.creeA)?.let { Formats.dateCourte(Formats.aujourdhui(it)) },
    ).joinToString(" · "),
    icone = R.drawable.ic_document,
    aplat = Aplat.Brume,
    statut = if (document.telechargeable) null else ({ Statut("Indisponible", Ton.Neutre) }),
    onClick = onClick.takeIf { document.telechargeable },
)

internal fun formatFichier(typeMime: String?): String? = when {
    typeMime == null -> null
    typeMime == "application/pdf" -> "PDF"
    typeMime.startsWith("image/") -> "Image"
    else -> null
}

/** Nom transmis par l'écran précédent, ou relu dans la liste si une notification a ouvert celui-ci. */
@Composable
private fun nomEnfant(id: String, nom: String): String = nom.ifBlank {
    lecture("enfants") { it.enfants() }.etat.valeur?.firstOrNull { it.eleve.id == id }?.eleve?.nom.orEmpty()
}

@Composable
fun EcranNotesEnfant(id: String, nom: String, onRetour: (() -> Unit)?) {
    var periode by rememberSaveable { mutableStateOf<String?>(null) }
    val notes = lecture("notes/$id/$periode") { it.notesEnfant(id, periode) }
    // Les périodes restent proposées pendant le chargement de la suivante.
    var periodes by remember { mutableStateOf(notes.etat.valeur?.periodes.orEmpty()) }
    notes.etat.valeur?.periodes?.takeIf { it.isNotEmpty() && it != periodes }?.let { periodes = it }
    Page(titre = "Notes", contexte = nomEnfant(id, nom), onRetour = onRetour) { marges ->
        Column(Modifier.padding(marges)) {
            if (periodes.size > 1) {
                Filtres(
                    choix = listOf<Pair<String?, String>>(null to "Toutes") + periodes.map { it.id to it.nom },
                    choisi = periode,
                    onChoisir = { periode = it },
                )
            }
            ListeLecture(
                notes.etat, notes.actualiser, PaddingValues(),
                estVide = { contenu -> contenu.matieres.all { it.evaluations.isEmpty() } },
                vide = {
                    EtatVide(
                        "Aucune note publiée",
                        texte = "Les notes apparaissent ici dès que l'école les publie.",
                        icone = R.drawable.ic_notes,
                    )
                },
            ) { contenu ->
                contenu.matieres.filter { it.evaluations.isNotEmpty() }.forEach { matiere ->
                    item(key = "matiere-${matiere.matiere.id}") { TitreMatiere(matiere) }
                    itemsIndexed(matiere.evaluations, key = { _, note -> note.id }) { index, note ->
                        if (index > 0) Separateur()
                        LigneNotePubliee(note)
                    }
                }
            }
        }
    }
}

/** Matière sur sa couleur, avec son enseignant et son coefficient. */
@Composable
private fun TitreMatiere(matiere: NotesMatiere) {
    val teinte = Theme.palette.teinte(aplatMatiere(matiere.matiere.nom))
    Column(
        Modifier
            .fillMaxWidth()
            .padding(start = Espace.l, end = Espace.l, top = Espace.l, bottom = Espace.xs)
            .background(teinte.fond, MaterialTheme.shapes.medium)
            .padding(horizontal = Espace.l, vertical = Espace.m),
    ) {
        Text(
            matiere.matiere.nom,
            style = MaterialTheme.typography.titleMedium,
            color = teinte.encre,
            modifier = Modifier.semantics { heading() },
        )
        val detail = listOfNotNull(
            matiere.enseignant?.takeIf(String::isNotBlank),
            matiere.coefficient?.let { "coefficient ${Formats.nombre(it)}" },
        ).joinToString(" · ")
        if (detail.isNotEmpty()) Text(detail, style = MaterialTheme.typography.bodyMedium, color = teinte.encre)
    }
}

@Composable
private fun LigneNotePubliee(note: NotePubliee) = Ligne(
    titre = note.titre,
    detail = listOfNotNull(
        Formats.lireDate(note.date)?.let(Formats::dateCourte),
        note.categorie?.takeIf(String::isNotBlank),
        note.commentaire?.takeIf(String::isNotBlank),
    ).joinToString(" · "),
    statut = { NoteObtenue(note.note, note.maximum, note.absent, sinon = "Non notée") },
)

@Composable
fun EcranBulletinsEnfant(id: String, nom: String, onRetour: () -> Unit, ouvrir: (Route) -> Unit) {
    val bulletins = lecture("bulletins/$id") { it.bulletinsEnfant(id) }
    Page(titre = "Bulletins", contexte = nomEnfant(id, nom), onRetour = onRetour) { marges ->
        ListeLecture(
            bulletins.etat, bulletins.actualiser, marges,
            estVide = { it.isEmpty() },
            vide = {
                EtatVide(
                    "Aucun bulletin publié",
                    texte = "Les bulletins apparaissent ici dès que l'école les publie.",
                    icone = R.drawable.ic_bulletin,
                )
            },
        ) { liste ->
            itemsIndexed(liste, key = { _, bulletin -> bulletin.id }) { index, bulletin ->
                if (index > 0) Separateur(RETRAIT_PASTILLE)
                val pourcentage = bulletin.pourcentage
                Ligne(
                    titre = bulletin.periode?.takeIf(String::isNotBlank) ?: "Bulletin annuel",
                    icone = R.drawable.ic_bulletin,
                    aplat = Aplat.Lilas,
                    statut = if (pourcentage == null) {
                        null
                    } else {
                        {
                            GrandChiffre(
                                Formats.pourcentage(pourcentage),
                                style = MaterialTheme.typography.titleLarge,
                                couleur = Theme.palette.texte1,
                            )
                        }
                    },
                    detail = listOfNotNull(
                        bulletin.rang?.let { "${ordinal(it)}${bulletin.effectif?.let { n -> " sur $n" }.orEmpty()}" },
                        bulletin.decision?.takeIf(String::isNotBlank),
                        Formats.lireInstant(bulletin.publieA)?.let {
                            "publié le ${Formats.dateCourte(Formats.aujourdhui(it))}"
                        },
                    ).joinToString(" · "),
                    onClick = {
                        ouvrir(
                            Route.Document(TypeDocument.Bulletin, bulletin.id, "Bulletin ${bulletin.periode.orEmpty()}".trim()),
                        )
                    },
                )
            }
        }
    }
}

@Composable
fun EcranAbsencesEnfant(id: String, nom: String, onRetour: () -> Unit) {
    var periode by rememberSaveable(stateSaver = Periode.Sauvegarde) { mutableStateOf(Periode()) }
    val presences = lecture("presences/$id/$periode") { it.presencesEnfant(id, periode.debut, periode.fin) }
    Page(titre = "Absences et retards", contexte = nomEnfant(id, nom), onRetour = onRetour) { marges ->
        ListeLecture(
            presences.etat, presences.actualiser, marges,
            entete = { item(key = "periode") { ChoixPeriode(periode) { periode = it } } },
        ) { historique -> assiduite(historique) }
    }
}

@Composable
fun EcranEmploiDuTempsEnfant(id: String, nom: String, onRetour: () -> Unit) =
    EcranEmploiDuTemps("emploi/$id", nomEnfant(id, nom), onRetour, { it.emploiDuTempsEnfant(id) })

/** Lecture seule : aucun paiement ni aucune écriture financière depuis le téléphone. */
@Composable
fun EcranPaiements(ouvrir: (Route) -> Unit, onRetour: (() -> Unit)? = null) {
    val enfants = lecture("enfants") { it.enfants() }
    val choisi = enfantChoisi(enfants.etat.valeur.orEmpty())
    Page(titre = "Paiements", contexte = etablissementOuvert(), onRetour = onRetour) { marges ->
        if (choisi == null) {
            ListeLecture(
                enfants.etat, enfants.actualiser, marges,
                estVide = { it.isEmpty() },
                vide = { AucunEnfant() },
            ) { }
        } else {
            val id = choisi.eleve.id
            val finances = lecture("finances/$id") { it.financesEnfant(id) }
            val remises = lecture("remises/$id") { it.remisesEnfant(id) }
            val annee = LocalConteneur.current.session.profil?.annee
            val actualiser = {
                finances.actualiser()
                remises.actualiser()
            }
            Column(Modifier.padding(marges)) {
                SelecteurEnfant(enfants.etat.valeur.orEmpty(), choisi)
                ListeLecture(finances.etat, actualiser, PaddingValues()) { contenu ->
                    lignesFinances(contenu, remises.etat, annee, ouvrir)
                }
            }
        }
    }
}

private fun androidx.compose.foundation.lazy.LazyListScope.lignesFinances(
    finances: FinancesEnfant,
    remises: EtatLecture<List<Remise>>,
    anneeOuverte: String?,
    ouvrir: (Route) -> Unit,
) {
    if (finances.totaux.isEmpty()) {
        item(key = "aucun-frais") { Ligne("Aucun frais facturé", detail = "Les factures de l'école apparaîtront ici.") }
    }
    finances.totaux.forEach { total ->
        item(key = "total-${total.devise}") {
            BlocDevise(total)
        }
    }
    if (finances.factures.isNotEmpty()) {
        item(key = "titre-factures") { TitreSection("Factures") }
        itemsIndexed(finances.factures, key = { _, facture -> "facture-${facture.id}" }) { index, facture ->
            if (index > 0) Separateur()
            Ligne(
                titre = facture.numero ?: "Facture",
                detail = detailFacture(facture),
                valeur = Formats.montant(facture.total, facture.devise),
                onClick = {
                    ouvrir(Route.Document(TypeDocument.Facture, facture.id, facture.numero ?: "Facture"))
                },
            )
            Echeances(facture)
        }
    }
    lignesRemises(remises, anneeOuverte)
    if (finances.paiements.isNotEmpty()) {
        item(key = "titre-paiements") { TitreSection("Paiements et reçus") }
        itemsIndexed(finances.paiements, key = { _, paiement -> "paiement-${paiement.id}" }) { index, paiement ->
            if (index > 0) Separateur()
            val recu = paiement.recuId
            Ligne(
                titre = paiement.recuNumero ?: paiement.numero ?: "Paiement",
                detail = listOfNotNull(
                    Formats.lireInstant(paiement.payeA)?.let { Formats.dateCourte(Formats.aujourdhui(it)) }
                        ?: Formats.lireDate(paiement.payeA)?.let(Formats::dateCourte),
                    paiement.moyen?.takeIf(String::isNotBlank),
                ).joinToString(" · "),
                valeur = Formats.montant(paiement.montant, paiement.devise),
                onClick = recu?.let {
                    { ouvrir(Route.Document(TypeDocument.Recu, it, paiement.recuNumero ?: "Reçu")) }
                },
            )
        }
    }
    item(key = "mention") {
        Explication(
            "Les montants sont calculés par l'établissement. Les paiements se font auprès de l'école.",
            Modifier.padding(horizontal = Espace.l, vertical = Espace.xl),
        )
    }
}

/** Reste dû d'une devise, en grand, et ce qui en est déjà payé : plein, le reste hachuré. */
@Composable
private fun BlocDevise(total: TotalDevise) = SurAplat(
    Aplat.Beurre,
    Modifier.padding(horizontal = Espace.l, vertical = Espace.xs),
) {
    Text(
        if (total.solde > 0) "Solde à payer" else "Aucun solde à payer",
        style = MaterialTheme.typography.labelLarge,
    )
    // Une devise soldée n'a pas de reste à montrer en grand.
    if (total.solde > 0) GrandChiffre(Formats.montant(total.solde, total.devise))
    // Le hachuré est ce qui reste dû : les avoirs n'en font plus partie.
    val du = total.facture - total.avoirs
    if (du > 0) Avancement(partFaite(total.paye, du))
    // Une famille qui a payé d'avance peut n'avoir encore aucune facture dans cette devise.
    if (total.facture > 0) {
        Text(
            "Payé ${Formats.montant(total.paye, total.devise)} sur ${Formats.montant(total.facture, total.devise)} facturés",
            style = MaterialTheme.typography.bodyMedium,
        )
    }
    if (total.avoirs > 0) {
        Text(
            "Avoirs déduits : ${Formats.montant(total.avoirs, total.devise)}",
            style = MaterialTheme.typography.bodyMedium,
        )
    }
    if (total.avance > 0) {
        Text(
            "Avance disponible : ${Formats.montant(total.avance, total.devise)}",
            style = MaterialTheme.typography.bodyMedium,
        )
    }
    if (total.enRetard > 0) {
        StatutCapsule("Dont ${Formats.montant(total.enRetard, total.devise)} en retard", Ton.Danger)
    }
}

internal fun etatFacture(facture: Facture): String = when {
    facture.enRetard -> "En retard, reste ${Formats.montant(facture.solde, facture.devise)}"
    facture.soldeeParAvoir -> "Soldée par avoir"
    facture.status == "paid" -> "Payée"
    facture.status == "void" -> "Annulée"
    // Un avoir réduit le reste même quand rien n'est encore payé.
    facture.status == "partially_paid" || facture.avoir > 0 ->
        "Reste ${Formats.montant(facture.solde, facture.devise)}"
    else -> "À payer"
}

/** Sous le numéro : la remise que le total comprend déjà, puis l'avoir qui l'a baissé. */
internal fun detailFacture(facture: Facture): String {
    fun deduction(libelle: String, montant: Long) =
        if (montant > 0) "$libelle : ${Formats.montant(montant, facture.devise)}" else null
    return listOfNotNull(
        deduction("Remise déjà comprise", facture.remise),
        deduction("Avoir déduit", facture.avoir),
        listOfNotNull(
            etatFacture(facture),
            // Une facture payable en plusieurs fois annonce la prochaine date, pas la dernière.
            Formats.lireDate(facture.prochaineEcheance ?: facture.echeance)?.let { "échéance ${Formats.dateCourte(it)}" },
        ).joinToString(" · "),
    ).joinToString("\n")
}
