package rdc.saasetablissement.app.ui.enseignant

import androidx.activity.compose.BackHandler
import androidx.compose.foundation.background
import androidx.compose.foundation.border
import androidx.compose.foundation.clickable
import androidx.compose.foundation.layout.Arrangement
import androidx.compose.foundation.layout.Box
import androidx.compose.foundation.layout.Column
import androidx.compose.foundation.layout.Row
import androidx.compose.foundation.layout.Spacer
import androidx.compose.foundation.layout.fillMaxSize
import androidx.compose.foundation.layout.fillMaxWidth
import androidx.compose.foundation.layout.height
import androidx.compose.foundation.layout.heightIn
import androidx.compose.foundation.layout.padding
import androidx.compose.foundation.layout.size
import androidx.compose.foundation.lazy.LazyColumn
import androidx.compose.foundation.lazy.itemsIndexed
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
import androidx.compose.ui.unit.dp
import androidx.lifecycle.compose.collectAsStateWithLifecycle
import androidx.lifecycle.createSavedStateHandle
import java.time.LocalDate
import rdc.saasetablissement.app.R
import rdc.saasetablissement.app.data.reseau.enMessage
import rdc.saasetablissement.app.domain.formats.Formats
import rdc.saasetablissement.app.domain.modele.CleAppel
import rdc.saasetablissement.app.domain.modele.ClasseDuJour
import rdc.saasetablissement.app.domain.modele.ProfilSession
import rdc.saasetablissement.app.domain.modele.RefEleve
import rdc.saasetablissement.app.domain.modele.Saisie
import rdc.saasetablissement.app.domain.modele.StatutPresence
import rdc.saasetablissement.app.domain.modele.StatutSaisie
import rdc.saasetablissement.app.domain.saisie.LigneAppel
import rdc.saasetablissement.app.ui.LocalConteneur
import rdc.saasetablissement.app.ui.composants.Avancement
import rdc.saasetablissement.app.ui.composants.BoutonPrincipal
import rdc.saasetablissement.app.ui.composants.Champ
import rdc.saasetablissement.app.ui.composants.Confirmation
import rdc.saasetablissement.app.ui.composants.EtatErreur
import rdc.saasetablissement.app.ui.composants.EtatVide
import rdc.saasetablissement.app.ui.composants.Explication
import rdc.saasetablissement.app.ui.composants.Initiales
import rdc.saasetablissement.app.ui.composants.Ligne
import rdc.saasetablissement.app.ui.composants.ListeLecture
import rdc.saasetablissement.app.ui.composants.MentionCopie
import rdc.saasetablissement.app.ui.composants.Page
import rdc.saasetablissement.app.ui.composants.RETRAIT_PASTILLE
import rdc.saasetablissement.app.ui.composants.Separateur
import rdc.saasetablissement.app.ui.composants.Squelette
import rdc.saasetablissement.app.ui.composants.Statut
import rdc.saasetablissement.app.ui.composants.SuiviSaisie
import rdc.saasetablissement.app.ui.composants.Ton
import rdc.saasetablissement.app.ui.composants.couleur
import rdc.saasetablissement.app.ui.composants.ecranLarge
import rdc.saasetablissement.app.ui.composants.fond
import rdc.saasetablissement.app.ui.composants.etablissementOuvert
import rdc.saasetablissement.app.ui.composants.lecture
import rdc.saasetablissement.app.ui.composants.partFaite
import rdc.saasetablissement.app.ui.modele
import rdc.saasetablissement.app.ui.navigation.Route
import rdc.saasetablissement.app.ui.theme.Aplat
import rdc.saasetablissement.app.ui.theme.Capsule
import rdc.saasetablissement.app.ui.theme.Espace
import rdc.saasetablissement.app.ui.theme.SaasEtablissementTheme
import rdc.saasetablissement.app.ui.theme.Theme

/** Classes du jour et état de leur appel ; on peut revenir sur un jour passé. */
@Composable
fun EcranPresences(peutSaisir: Boolean, traiteJustificatifs: Boolean, ouvrir: (Route) -> Unit) {
    val conteneur = LocalConteneur.current
    val aujourdhui = Formats.aujourdhui(conteneur.horloge.maintenant())
    var jour by rememberSaveable { mutableStateOf(aujourdhui.toString()) }
    val date = LocalDate.parse(jour)
    val journee = lecture("presences/$jour") { it.presencesDuJour(date) }
    val profil = conteneur.session.profil
    val saisies by remember(profil) { profil?.let(conteneur.saisies::observer) ?: kotlinx.coroutines.flow.flowOf(emptyList()) }
        .collectAsStateWithLifecycle(emptyList())

    Page(titre = "Présences", contexte = etablissementOuvert()) { marges ->
        Column(Modifier.padding(marges)) {
            if (traiteJustificatifs) LigneJustificatifs { ouvrir(Route.Justificatifs) }
            ChoixJour(date, aujourdhui) { jour = it.toString() }
            ListeLecture(
                etat = journee.etat,
                onActualiser = journee.actualiser,
                marges = androidx.compose.foundation.layout.PaddingValues(),
                estVide = { it.classes.isEmpty() },
                vide = {
                    EtatVide(
                        "Aucune classe ce jour",
                        texte = "Aucune classe ne vous est affectée pour l'appel.",
                        icone = R.drawable.ic_presences,
                    )
                },
            ) { contenu ->
                itemsIndexed(contenu.classes, key = { _, classe -> classe.classe.id }) { index, classe ->
                    if (index > 0) Separateur(RETRAIT_PASTILLE)
                    LigneClasseDuJour(
                        classe = classe,
                        saisies = saisies.filter { it.contenu.groupe == CleAppel(classe.classe.id, jour).cle },
                        onClick = {
                            ouvrir(Route.Appel(classe.classe.id, classe.classe.nom, jour, classe.seance?.id))
                        }.takeIf { peutSaisir && (classe.saisissable || classe.seance != null) },
                    )
                }
            }
        }
    }
}

/** Demandes des familles qui attendent une décision ; le nombre manque tant que le serveur ne l'a pas donné. */
@Composable
private fun LigneJustificatifs(onClick: () -> Unit) {
    // Seul le total compte ici : inutile de rapatrier les motifs.
    val nombre = lecture("justificatifs") { it.justificatifsATraiter(limite = 1) }.etat.valeur?.total
    Ligne(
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
}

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

@Composable
private fun LigneClasseDuJour(classe: ClasseDuJour, saisies: List<Saisie>, onClick: (() -> Unit)?) {
    val enAttente = saisies.any { it.statut == StatutSaisie.EnAttente || it.statut == StatutSaisie.EnCours }
    val aVerifier = saisies.any { it.statut.aTraiter }
    val seance = classe.seance
    Ligne(
        titre = classe.classe.nom,
        debut = { Initiales(classe.classe.nom) },
        detail = if (seance == null || seance.presents + seance.absents + seance.retards == 0) {
            Formats.compter(classe.effectif, "élève")
        } else {
            listOf(
                Formats.compter(seance.presents, "présent"),
                Formats.compter(seance.absents, "absent"),
                Formats.compter(seance.retards, "retard"),
            ).joinToString(" · ")
        },
        fin = {
            when {
                aVerifier -> Statut("À vérifier", Ton.Danger)
                enAttente -> Statut("À envoyer", Ton.Info, icone = R.drawable.ic_nuage_attente)
                seance?.status == "submitted" || seance?.status == "locked" -> Statut("Fait", Ton.Neutre)
                saisies.any { it.statut == StatutSaisie.Envoyee } -> Statut("Fait", Ton.Neutre)
                // Seul l'état qui demande une action est coloré.
                else -> Statut("À faire", Ton.Alerte, icone = R.drawable.ic_retard)
            }
        },
        onClick = onClick,
    )
}

@Composable
fun EcranAppel(
    profil: ProfilSession,
    cle: CleAppel,
    classe: String,
    seanceId: String?,
    date: LocalDate,
    onRetour: () -> Unit,
) {
    val modele = modele("appel") { conteneur ->
        AppelViewModel(
            profil, cle, classe, seanceId,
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
        classe = classe,
        date = date,
        annulable = modele.toutPresentAnnulable,
        onRetour = retour,
        onActualiser = modele::actualiser,
        onChoisir = modele::choisir,
        onPreciser = modele::preciser,
        onToutPresent = modele::basculerToutPresent,
        onEnregistrer = { modele.enregistrer(onRetour) },
    )
}

@Composable
private fun ContenuAppel(
    etat: EtatAppel,
    classe: String,
    date: LocalDate,
    annulable: Boolean,
    onRetour: () -> Unit,
    onActualiser: () -> Unit,
    onChoisir: (String, StatutPresence) -> Unit,
    onPreciser: (String, Int?, String?) -> Unit,
    onToutPresent: () -> Unit,
    onEnregistrer: () -> Unit,
) {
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
    val saisissable = etat.lignes.isNotEmpty() && !etat.verrouillee
    Page(
        titre = classe,
        contexte = "${Formats.dateAvecJour(date)} · ${Formats.compter(etat.lignes.size, "élève")}",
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
                BoutonPrincipal("Enregistrer l'appel", onEnregistrer)
            }
        } else {
            null
        },
    ) { marges ->
        LazyColumn(
            Modifier
                .padding(marges)
                .fillMaxSize(),
        ) {
            when {
                etat.lignes.isNotEmpty() -> {
                    etat.copieDu?.let { item(key = "copie") { MentionCopie(it) } }
                    if (etat.verrouillee) {
                        item(key = "verrou") {
                            Explication(
                                "Cet appel est verrouillé. Demandez une correction à la direction.",
                                Modifier.padding(Espace.l),
                            )
                        }
                    } else {
                        item(key = "legende") { Legende(annulable, etat.sansStatut > 0, onToutPresent) }
                    }
                    itemsIndexed(etat.lignes, key = { _, ligne -> ligne.inscriptionId }) { index, ligne ->
                        if (index > 0) Separateur()
                        LigneEleve(
                            ligne = ligne,
                            choix = etat.choix(ligne),
                            actif = !etat.verrouillee,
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

    // Aux grandes tailles de texte, le sélecteur passe sous le nom.
    if (grandTexte) {
        Column(
            Modifier
                .fillMaxWidth()
                .padding(horizontal = Espace.l, vertical = Espace.s),
            verticalArrangement = Arrangement.spacedBy(Espace.s),
        ) {
            identite(Modifier.fillMaxWidth())
            segments()
        }
    } else {
        Row(
            Modifier
                .fillMaxWidth()
                .heightIn(min = 64.dp)
                .padding(horizontal = Espace.l, vertical = Espace.s),
            verticalAlignment = Alignment.CenterVertically,
            horizontalArrangement = Arrangement.spacedBy(if (ecranLarge()) Espace.m else Espace.s),
        ) {
            // Sur un téléphone, la largeur revient au nom et aux quatre statuts.
            if (ecranLarge()) Initiales(ligne.eleve.nom)
            identite(Modifier.weight(1f))
            segments()
        }
    }
}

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
        classe = "1re Électronique A",
        date = LocalDate.of(2026, 10, 16),
        annulable = false,
        onRetour = {}, onActualiser = {}, onChoisir = { _, _ -> }, onPreciser = { _, _, _ -> },
        onToutPresent = {}, onEnregistrer = {},
    )
}
