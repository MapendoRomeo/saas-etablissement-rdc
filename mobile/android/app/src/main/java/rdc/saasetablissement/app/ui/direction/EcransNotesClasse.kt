package rdc.saasetablissement.app.ui.direction

import androidx.compose.foundation.layout.padding
import androidx.compose.foundation.lazy.itemsIndexed
import androidx.compose.runtime.Composable
import androidx.compose.ui.Modifier
import rdc.saasetablissement.app.R
import rdc.saasetablissement.app.domain.formats.Formats
import rdc.saasetablissement.app.domain.modele.Evaluation
import rdc.saasetablissement.app.ui.composants.EtatVide
import rdc.saasetablissement.app.ui.composants.Explication
import rdc.saasetablissement.app.ui.composants.Initiales
import rdc.saasetablissement.app.ui.composants.Ligne
import rdc.saasetablissement.app.ui.composants.ListeLecture
import rdc.saasetablissement.app.ui.composants.NoteObtenue
import rdc.saasetablissement.app.ui.composants.Page
import rdc.saasetablissement.app.ui.composants.RETRAIT_PASTILLE
import rdc.saasetablissement.app.ui.composants.Separateur
import rdc.saasetablissement.app.ui.composants.TitreSection
import rdc.saasetablissement.app.ui.composants.lecture
import rdc.saasetablissement.app.ui.enseignant.LigneEvaluationSaisie
import rdc.saasetablissement.app.ui.navigation.Route
import rdc.saasetablissement.app.ui.theme.Espace
import rdc.saasetablissement.app.ui.theme.aplatMatiere

// Notes d'une classe pour la direction : la matière, l'évaluation, puis chaque élève. En lecture
// seule, même pour un rôle qui peut corriger : une correction se fait sur le site, avec un motif.

@Composable
fun EcranNotesClasse(id: String, classe: String, onRetour: () -> Unit, ouvrir: (Route) -> Unit) {
    val cours = lecture("cours/$id") { it.coursDeClasse(id) }
    Page(titre = "Notes", contexte = classe, onRetour = onRetour) { marges ->
        ListeLecture(
            cours.etat, cours.actualiser, marges,
            estVide = { it.isEmpty() },
            vide = {
                EtatVide(
                    "Aucune matière",
                    texte = "Les matières de cette classe s'ajoutent sur le site. Elles apparaîtront ici.",
                    icone = R.drawable.ic_notes,
                )
            },
        ) { liste ->
            itemsIndexed(liste, key = { _, un -> un.id }) { index, un ->
                if (index > 0) Separateur(RETRAIT_PASTILLE)
                Ligne(
                    titre = un.matiere.nom,
                    detail = un.enseignant?.takeIf(String::isNotBlank) ?: "Aucun enseignant",
                    icone = R.drawable.ic_notes,
                    aplat = aplatMatiere(un.matiere.nom),
                    onClick = { ouvrir(Route.EvaluationsCours(un.id, un.matiere.nom, classe)) },
                )
            }
        }
    }
}

@Composable
fun EcranEvaluationsCours(route: Route.EvaluationsCours, onRetour: () -> Unit, ouvrir: (Route) -> Unit) {
    val evaluations = lecture("evaluations/${route.id}") { it.evaluationsDuCours(route.id) }
    Page(titre = route.matiere, contexte = route.classe, onRetour = onRetour) { marges ->
        ListeLecture(
            evaluations.etat, evaluations.actualiser, marges,
            estVide = { it.isEmpty() },
            vide = {
                EtatVide(
                    "Aucune évaluation",
                    texte = "L'enseignant n'en a pas encore créé dans cette matière.",
                    icone = R.drawable.ic_notes,
                )
            },
        ) { liste ->
            liste.sortedByDescending { it.date }.groupBy { it.periode.nom }.forEach { (periode, groupe) ->
                item(key = "periode-$periode") { TitreSection(periode) }
                itemsIndexed(groupe, key = { _, evaluation -> evaluation.id }) { index, evaluation ->
                    if (index > 0) Separateur(RETRAIT_PASTILLE)
                    LigneEvaluationSaisie(
                        evaluation,
                        detail = listOfNotNull(
                            Formats.lireDate(evaluation.date)?.let(Formats::dateCourte),
                            publication(evaluation),
                        ).joinToString(" · "),
                    ) { ouvrir(Route.NotesEvaluation(evaluation.id, evaluation.titre)) }
                }
            }
        }
    }
}

@Composable
fun EcranNotesEvaluation(id: String, titre: String, onRetour: () -> Unit) {
    val feuille = lecture("feuille/$id") { it.feuilleNotes(id) }
    val contexte = feuille.etat.valeur?.evaluation?.let { "${it.classe.nom} · ${it.matiere.nom}" }
    Page(titre = titre, contexte = contexte, onRetour = onRetour) { marges ->
        ListeLecture(
            feuille.etat, feuille.actualiser, marges,
            estVide = { it.lignes.isEmpty() },
            vide = { EtatVide("Aucun élève", texte = "Cette classe n'a pas d'inscription active.") },
        ) { contenu ->
            val evaluation = contenu.evaluation
            item(key = "bilan") {
                Explication(
                    "${Formats.compter(evaluation.saisies, "note saisie", "notes saisies")} sur ${evaluation.effectif}" +
                        " · ${publication(evaluation)}",
                    Modifier.padding(horizontal = Espace.l, vertical = Espace.s),
                )
            }
            itemsIndexed(contenu.lignes, key = { _, ligne -> ligne.inscriptionId }) { index, ligne ->
                if (index > 0) Separateur(RETRAIT_PASTILLE)
                Ligne(
                    titre = ligne.eleve.nom,
                    detail = ligne.commentaire,
                    debut = { Initiales(ligne.eleve.nom) },
                    statut = { NoteObtenue(ligne.note, evaluation.maximum, ligne.absent, sinon = "Manquante") },
                )
            }
        }
    }
}

/** Les familles ne lisent que les notes publiées : la direction doit le savoir en les lisant. */
private fun publication(evaluation: Evaluation): String =
    if (evaluation.publiee) "publiées" else "pas encore publiées"
