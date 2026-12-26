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
import androidx.compose.foundation.layout.width
import androidx.compose.foundation.lazy.LazyColumn
import androidx.compose.foundation.lazy.LazyListState
import androidx.compose.foundation.lazy.itemsIndexed
import androidx.compose.foundation.lazy.rememberLazyListState
import androidx.compose.foundation.selection.toggleable
import androidx.compose.foundation.text.BasicTextField
import androidx.compose.foundation.text.KeyboardActions
import androidx.compose.foundation.text.KeyboardOptions
import androidx.compose.material3.Icon
import androidx.compose.material3.MaterialTheme
import androidx.compose.material3.Text
import androidx.compose.runtime.Composable
import androidx.compose.runtime.getValue
import androidx.compose.runtime.mutableStateOf
import androidx.compose.runtime.remember
import androidx.compose.runtime.rememberCoroutineScope
import androidx.compose.runtime.saveable.rememberSaveable
import androidx.compose.runtime.setValue
import androidx.compose.runtime.withFrameNanos
import androidx.compose.ui.Alignment
import androidx.compose.ui.Modifier
import androidx.compose.ui.draw.clip
import androidx.compose.ui.focus.FocusRequester
import androidx.compose.ui.focus.focusRequester
import androidx.compose.ui.focus.onFocusChanged
import androidx.compose.ui.graphics.SolidColor
import androidx.compose.ui.platform.LocalFocusManager
import androidx.compose.ui.res.painterResource
import androidx.compose.ui.semantics.LiveRegionMode
import androidx.compose.ui.semantics.Role
import androidx.compose.ui.semantics.clearAndSetSemantics
import androidx.compose.ui.semantics.contentDescription
import androidx.compose.ui.semantics.error
import androidx.compose.ui.semantics.liveRegion
import androidx.compose.ui.semantics.semantics
import androidx.compose.ui.text.font.FontWeight
import androidx.compose.ui.text.input.ImeAction
import androidx.compose.ui.text.input.KeyboardType
import androidx.compose.ui.text.style.TextAlign
import androidx.compose.ui.unit.dp
import androidx.lifecycle.compose.collectAsStateWithLifecycle
import androidx.lifecycle.createSavedStateHandle
import kotlinx.coroutines.launch
import rdc.saasetablissement.app.R
import rdc.saasetablissement.app.data.reseau.enMessage
import rdc.saasetablissement.app.domain.formats.Formats
import rdc.saasetablissement.app.domain.modele.Evaluation
import rdc.saasetablissement.app.domain.modele.ProfilSession
import rdc.saasetablissement.app.domain.saisie.LigneEvaluation
import rdc.saasetablissement.app.ui.composants.Avancement
import rdc.saasetablissement.app.ui.composants.BoutonPrincipal
import rdc.saasetablissement.app.ui.composants.Confirmation
import rdc.saasetablissement.app.ui.composants.EtatErreur
import rdc.saasetablissement.app.ui.composants.EtatVide
import rdc.saasetablissement.app.ui.composants.Explication
import rdc.saasetablissement.app.ui.composants.Filtres
import rdc.saasetablissement.app.ui.composants.ListeLecture
import rdc.saasetablissement.app.ui.composants.MentionCopie
import rdc.saasetablissement.app.ui.composants.Page
import rdc.saasetablissement.app.ui.composants.PageTexte
import rdc.saasetablissement.app.ui.composants.Pastille
import rdc.saasetablissement.app.ui.composants.RETRAIT_PASTILLE
import rdc.saasetablissement.app.ui.composants.Separateur
import rdc.saasetablissement.app.ui.composants.Squelette
import rdc.saasetablissement.app.ui.composants.SuiviSaisie
import rdc.saasetablissement.app.ui.composants.TitreSection
import rdc.saasetablissement.app.ui.composants.Valeur
import rdc.saasetablissement.app.ui.composants.etablissementOuvert
import rdc.saasetablissement.app.ui.composants.lecture
import rdc.saasetablissement.app.ui.composants.partFaite
import rdc.saasetablissement.app.ui.modele
import rdc.saasetablissement.app.ui.navigation.Route
import rdc.saasetablissement.app.ui.theme.Espace
import rdc.saasetablissement.app.ui.theme.Theme
import rdc.saasetablissement.app.ui.theme.aplatMatiere
import rdc.saasetablissement.app.ui.theme.chiffresAlignes

/** Évaluations accessibles à l'enseignant, groupées par état et filtrables par période. */
@Composable
fun EcranEvaluations(ouvrir: (Route) -> Unit, onRetour: (() -> Unit)? = null) {
    val evaluations = lecture("evaluations") { it.evaluations() }
    var periode by rememberSaveable { mutableStateOf<String?>(null) }
    val periodes = evaluations.etat.valeur.orEmpty().map { it.periode }.distinctBy { it.id }
    Page(titre = "Notes", contexte = etablissementOuvert(), onRetour = onRetour) { marges ->
        Column(Modifier.padding(marges)) {
            if (periodes.size > 1) {
                Filtres(
                    choix = listOf<Pair<String?, String>>(null to "Toutes") + periodes.map { it.id to it.nom },
                    choisi = periode,
                    onChoisir = { periode = it },
                )
            }
            ListeLecture(
                etat = evaluations.etat,
                onActualiser = evaluations.actualiser,
                marges = androidx.compose.foundation.layout.PaddingValues(),
                estVide = { liste -> liste.none { periode == null || it.periode.id == periode } },
                vide = {
                    EtatVide(
                        "Aucune évaluation",
                        texte = "Les évaluations se créent depuis l'espace web. Elles apparaîtront ici.",
                        icone = R.drawable.ic_notes,
                    )
                },
            ) { liste ->
                val visibles = liste.filter { periode == null || it.periode.id == periode }
                    .sortedByDescending { it.date }
                // L'état qui demande une action vient en premier (direction artistique § 8).
                val groupes = listOf(
                    "À compléter" to visibles.filter(Evaluation::aCompleter),
                    "Complètes ou clôturées" to visibles.filter { !it.aCompleter && !it.publiee },
                    "Publiées" to visibles.filter(Evaluation::publiee),
                )
                groupes.filter { it.second.isNotEmpty() }.forEach { (titre, groupe) ->
                    item(key = titre) { TitreSection(titre) }
                    itemsIndexed(groupe, key = { _, evaluation -> evaluation.id }) { index, evaluation ->
                        if (index > 0) Separateur(RETRAIT_PASTILLE)
                        LigneListeEvaluation(evaluation) {
                            ouvrir(Route.SaisieNotes(evaluation.id, evaluation.titre))
                        }
                    }
                }
            }
        }
    }
}

@Composable
private fun LigneListeEvaluation(evaluation: Evaluation, onClick: () -> Unit) = LigneEvaluationSaisie(
    evaluation = evaluation,
    detail = listOfNotNull(
        evaluation.classe.nom,
        evaluation.matiere.nom,
        Formats.lireDate(evaluation.date)?.let(Formats::dateCourte),
    ).joinToString(" · "),
    onClick = onClick,
)

/** Évaluation sur la couleur de sa matière, avec ses notes saisies en plein et le reste hachuré. */
@Composable
internal fun LigneEvaluationSaisie(evaluation: Evaluation, detail: String, onClick: () -> Unit) {
    val aplat = aplatMatiere(evaluation.matiere.nom)
    Row(
        Modifier
            .fillMaxWidth()
            .clickable(role = Role.Button, onClick = onClick)
            .heightIn(min = 64.dp)
            .padding(horizontal = Espace.l, vertical = Espace.m),
        verticalAlignment = Alignment.CenterVertically,
        horizontalArrangement = Arrangement.spacedBy(Espace.m),
    ) {
        Pastille(R.drawable.ic_notes, aplat)
        Column(Modifier.weight(1f), verticalArrangement = Arrangement.spacedBy(Espace.xs)) {
            Text(evaluation.titre, style = MaterialTheme.typography.bodyLarge, fontWeight = FontWeight.SemiBold)
            Explication(detail)
            Avancement(
                part = partFaite(evaluation.saisies, evaluation.effectif),
                couleur = Theme.palette.teinte(aplat).encre,
                hauteur = 8.dp,
                modifier = Modifier.padding(top = Espace.xs),
            )
        }
        Valeur(
            "${evaluation.saisies}/${evaluation.effectif}",
            Modifier.semantics {
                contentDescription = "${evaluation.saisies} notes saisies sur ${evaluation.effectif}"
            },
        )
        Icon(
            painterResource(R.drawable.ic_suivant),
            contentDescription = null,
            tint = Theme.palette.texte3,
            modifier = Modifier.size(20.dp),
        )
    }
}

@Composable
fun EcranSaisieNotes(profil: ProfilSession, evaluationId: String, titre: String, onRetour: () -> Unit) {
    val modele = modele("notes") { conteneur ->
        NotesViewModel(
            profil, evaluationId, conteneur.scolarite, conteneur.saisies, conteneur.horloge,
            createSavedStateHandle(),
            demanderSynchro = { conteneur.demanderSynchro() },
        )
    }
    val etat by modele.etat.collectAsStateWithLifecycle()
    var quitter by remember { mutableStateOf(false) }
    BackHandler(enabled = etat.modifie) { quitter = true }
    if (quitter) {
        Confirmation(
            titre = "Quitter sans enregistrer les notes ?",
            texte = "Les notes modifiées sur cet écran seront perdues.",
            action = "Quitter sans enregistrer",
            onConfirmer = onRetour,
            onAnnuler = { quitter = false },
            annuler = "Continuer la saisie",
        )
    }
    // Gardée ici : revenir du commentaire rend la liste où on l'avait laissée.
    val liste = rememberLazyListState()
    var aCommenter by rememberSaveable { mutableStateOf<String?>(null) }
    etat.lignes.firstOrNull { it.inscriptionId == aCommenter }?.let { ligne ->
        PageCommentaire(
            eleve = ligne.eleve.nom,
            actuel = etat.saisie(ligne).commentaire.orEmpty(),
            onValider = {
                modele.commenter(ligne.inscriptionId, it)
                aCommenter = null
            },
            onRetour = { aCommenter = null },
        )
        return
    }
    val evaluation = etat.evaluation
    Page(
        titre = titre,
        contexte = evaluation?.let {
            "${it.classe.nom} · ${it.matiere.nom} · sur ${Formats.nombre(it.maximum)}"
        },
        onRetour = { if (etat.modifie) quitter = true else onRetour() },
        barreBasse = if (etat.modifiable) {
            { BarreNotes(etat, modele::enregistrer) }
        } else {
            null
        },
    ) { marges ->
        GrilleNotes(etat, liste, marges, modele::actualiser, modele::saisir, modele::basculerAbsent) { aCommenter = it }
    }
}

@Composable
private fun BarreNotes(etat: EtatNotes, onEnregistrer: () -> Unit) {
    Text(
        text = listOfNotNull(
            "${etat.renseignees} sur ${etat.lignes.size}",
            etat.manquantes.takeIf { it > 0 }?.let { Formats.compter(it, "manquante") },
            etat.enregistreA?.takeIf { !etat.modifie }?.let { "enregistré à ${Formats.heure(it)}" },
        ).joinToString(" · "),
        style = MaterialTheme.typography.bodyMedium,
        color = Theme.palette.texte2,
        modifier = Modifier.semantics { liveRegion = LiveRegionMode.Polite },
    )
    Avancement(
        part = partFaite(etat.renseignees, etat.lignes.size),
        couleur = Theme.palette.action,
        modifier = Modifier.padding(vertical = Espace.xs),
    )
    etat.message?.let {
        Text(it, style = MaterialTheme.typography.bodyMedium, color = Theme.palette.danger)
    }
    Spacer(Modifier.height(Espace.s))
    BoutonPrincipal("Enregistrer les notes", onEnregistrer, actif = etat.modifie)
}

@Composable
private fun GrilleNotes(
    etat: EtatNotes,
    liste: LazyListState,
    marges: androidx.compose.foundation.layout.PaddingValues,
    onActualiser: () -> Unit,
    onSaisir: (String, String) -> Unit,
    onAbsent: (String) -> Unit,
    onCommenter: (String) -> Unit,
) {
    val portee = rememberCoroutineScope()
    val clavier = LocalFocusManager.current
    val focus = remember(etat.lignes.size) { List(etat.lignes.size) { FocusRequester() } }
    val suivant = { index: Int ->
        if (index >= etat.lignes.lastIndex) {
            clavier.clearFocus()
        } else {
            portee.launch {
                // L'élève suivant peut ne pas être encore composé : il faut d'abord le montrer.
                if (liste.layoutInfo.visibleItemsInfo.none { it.key == etat.lignes[index + 1].inscriptionId }) {
                    liste.scrollToItem(index)
                    withFrameNanos { }
                }
                focus[index + 1].requestFocus()
            }
        }
        Unit
    }
    LazyColumn(
        state = liste,
        modifier = Modifier
            .padding(marges)
            .fillMaxSize(),
    ) {
        when {
            etat.lignes.isNotEmpty() -> {
                etat.copieDu?.let { item(key = "copie") { MentionCopie(it) } }
                if (!etat.modifiable) {
                    item(key = "lecture") { Explication(raisonLecture(etat), Modifier.padding(Espace.l)) }
                }
                itemsIndexed(etat.lignes, key = { _, ligne -> ligne.inscriptionId }) { index, ligne ->
                    if (index > 0) Separateur()
                    LigneNoteEleve(
                        numero = index + 1,
                        ligne = ligne,
                        saisie = etat.saisie(ligne),
                        erreur = etat.erreur(ligne),
                        actif = etat.modifiable,
                        focus = remember(focus, index) { focus.getOrElse(index) { FocusRequester() } },
                        dernier = index == etat.lignes.lastIndex,
                        onSaisir = { onSaisir(ligne.inscriptionId, it) },
                        onAbsent = { onAbsent(ligne.inscriptionId) },
                        onCommenter = { onCommenter(ligne.inscriptionId) },
                        onSuivant = { suivant(index) },
                    )
                }
            }
            etat.erreur != null -> item(key = "erreur") {
                EtatErreur(
                    etat.erreur.enMessage().let {
                        if (it.horsLigne) {
                            it.copy(
                                titre = "Évaluation indisponible hors ligne",
                                texte = "Cette évaluation n'a pas encore été téléchargée sur ce téléphone. " +
                                    "Ouvrez-la une première fois avec une connexion.",
                            )
                        } else {
                            it
                        }
                    },
                    onActualiser,
                )
            }
            etat.chargement -> item(key = "squelette") { Squelette(lignes = 8) }
            else -> item(key = "vide") { EtatVide("Aucun élève", texte = "Cette classe n'a pas d'inscription active.") }
        }
    }
}

private fun raisonLecture(etat: EtatNotes): String = when {
    etat.evaluation?.status == "published" ->
        "Ces notes sont publiées. Une correction se demande depuis l'espace web, avec un motif."
    etat.evaluation?.periode?.status in setOf("closed", "locked") ->
        "Cette période est clôturée. Demandez une réouverture à la direction."
    else -> "Ces notes sont en lecture seule."
}

@Composable
private fun LigneNoteEleve(
    numero: Int,
    ligne: LigneEvaluation,
    saisie: SaisieNote,
    erreur: String?,
    actif: Boolean,
    focus: FocusRequester,
    dernier: Boolean,
    onSaisir: (String) -> Unit,
    onAbsent: () -> Unit,
    onCommenter: () -> Unit,
    onSuivant: () -> Unit,
) = Column(
    Modifier
        .fillMaxWidth()
        .padding(horizontal = Espace.l, vertical = Espace.s),
) {
    Row(
        Modifier.heightIn(min = 48.dp),
        verticalAlignment = Alignment.CenterVertically,
        horizontalArrangement = Arrangement.spacedBy(Espace.s),
    ) {
        // Un commentaire accompagne une note ou une absence : rien à commenter avant elle.
        val commentable = actif && (saisie.absent || saisie.texte.isNotBlank() || saisie.commentaire != null)
        val commenter = if (saisie.commentaire == null) "Ajouter un commentaire" else "Modifier le commentaire"
        Column(
            Modifier
                .weight(1f)
                .then(
                    if (commentable) {
                        Modifier.clickable(onClickLabel = commenter, role = Role.Button, onClick = onCommenter)
                    } else {
                        Modifier
                    },
                ),
        ) {
            Text("$numero. ${ligne.eleve.nom}", style = MaterialTheme.typography.bodyLarge)
            val saisieLocale = ligne.saisie
            when {
                saisieLocale != null -> SuiviSaisie(saisieLocale)
                saisie.absent -> Explication("Absent à l'évaluation")
                saisie.texte.isBlank() -> Text(
                    "Manquante",
                    style = MaterialTheme.typography.bodyMedium,
                    color = Theme.palette.texte3,
                )
            }
            when {
                saisie.commentaire != null -> Explication(saisie.commentaire)
                commentable -> Text(
                    "Commenter",
                    style = MaterialTheme.typography.bodyMedium,
                    color = MaterialTheme.colorScheme.primary,
                )
            }
        }
        BasculeAbsent(saisie.absent, actif, ligne.eleve.nom, onAbsent)
        CelluleNote(
            texte = if (saisie.absent) "" else saisie.texte,
            description = "Note de ${ligne.eleve.nom}",
            erreur = erreur,
            actif = actif && !saisie.absent,
            focus = focus,
            dernier = dernier,
            onSaisir = onSaisir,
            onSuivant = onSuivant,
        )
    }
    if (erreur != null) {
        Text(erreur, style = MaterialTheme.typography.bodyMedium, color = Theme.palette.danger)
    }
}

@Composable
private fun PageCommentaire(eleve: String, actuel: String, onValider: (String) -> Unit, onRetour: () -> Unit) = PageTexte(
    titre = "Commentaire",
    contexte = eleve,
    explication = "L'élève et sa famille le lisent avec la note, une fois celle-ci publiée.",
    libelle = "Commentaire",
    action = { if (it.isBlank() && actuel.isNotEmpty()) "Retirer le commentaire" else "Garder ce commentaire" },
    onValider = onValider,
    onRetour = onRetour,
    depart = actuel,
    maximum = NotesViewModel.LONGUEUR_COMMENTAIRE,
) {
    // La barre du haut abrège un nom long : il se lit ici en entier.
    Text(eleve, style = MaterialTheme.typography.titleMedium)
}

@Composable
private fun BasculeAbsent(absent: Boolean, actif: Boolean, eleve: String, onChange: () -> Unit) = Box(
    Modifier
        .size(48.dp)
        .clip(MaterialTheme.shapes.small)
        .background(if (absent) Theme.palette.alerteFond else MaterialTheme.colorScheme.background)
        .border(1.dp, Theme.palette.bordureChamp, MaterialTheme.shapes.small)
        .toggleable(value = absent, enabled = actif, role = Role.Checkbox, onValueChange = { onChange() }),
    contentAlignment = Alignment.Center,
) {
    Text(
        "Abs.",
        style = MaterialTheme.typography.bodyMedium,
        fontWeight = if (absent) FontWeight.SemiBold else null,
        color = if (absent) Theme.palette.alerte else Theme.palette.texte2,
        modifier = Modifier.clearAndSetSemantics { contentDescription = "$eleve absent à l'évaluation" },
    )
}

@Composable
private fun CelluleNote(
    texte: String,
    description: String,
    erreur: String?,
    actif: Boolean,
    focus: FocusRequester,
    dernier: Boolean,
    onSaisir: (String) -> Unit,
    onSuivant: () -> Unit,
) {
    var concentre by remember { mutableStateOf(false) }
    val contour = when {
        erreur != null -> Theme.palette.danger
        concentre -> Theme.palette.action
        else -> Theme.palette.bordureChamp
    }
    BasicTextField(
        value = texte,
        onValueChange = onSaisir,
        enabled = actif,
        singleLine = true,
        textStyle = MaterialTheme.typography.bodyLarge.chiffresAlignes().copy(
            textAlign = TextAlign.End,
            color = Theme.palette.texte1,
        ),
        cursorBrush = SolidColor(Theme.palette.action),
        keyboardOptions = KeyboardOptions(
            keyboardType = KeyboardType.Decimal,
            imeAction = if (dernier) ImeAction.Done else ImeAction.Next,
        ),
        keyboardActions = KeyboardActions(onNext = { onSuivant() }, onDone = { onSuivant() }),
        modifier = Modifier
            .width(96.dp)
            .height(48.dp)
            .focusRequester(focus)
            .onFocusChanged { concentre = it.isFocused }
            .semantics {
                contentDescription = description
                if (erreur != null) error(erreur)
            },
        decorationBox = { champ ->
            Box(
                Modifier
                    .clip(MaterialTheme.shapes.extraSmall)
                    .background(if (actif) MaterialTheme.colorScheme.background else Theme.palette.structure)
                    .border(if (concentre) 2.dp else 1.dp, contour, MaterialTheme.shapes.extraSmall)
                    .padding(horizontal = Espace.m),
                contentAlignment = Alignment.CenterEnd,
            ) { champ() }
        },
    )
}
