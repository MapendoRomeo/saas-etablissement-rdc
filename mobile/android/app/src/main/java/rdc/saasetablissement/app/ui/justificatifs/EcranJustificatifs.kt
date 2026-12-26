package rdc.saasetablissement.app.ui.justificatifs

import androidx.activity.compose.BackHandler
import androidx.compose.foundation.layout.Arrangement
import androidx.compose.foundation.layout.Column
import androidx.compose.foundation.layout.PaddingValues
import androidx.compose.foundation.layout.fillMaxSize
import androidx.compose.foundation.layout.fillMaxWidth
import androidx.compose.foundation.layout.padding
import androidx.compose.foundation.layout.widthIn
import androidx.compose.foundation.lazy.itemsIndexed
import androidx.compose.foundation.rememberScrollState
import androidx.compose.foundation.verticalScroll
import androidx.compose.material3.MaterialTheme
import androidx.compose.material3.Text
import androidx.compose.material3.TextButton
import androidx.compose.runtime.Composable
import androidx.compose.runtime.getValue
import androidx.compose.ui.Modifier
import androidx.compose.ui.unit.dp
import androidx.lifecycle.compose.LifecycleStartEffect
import androidx.lifecycle.compose.collectAsStateWithLifecycle
import rdc.saasetablissement.app.R
import rdc.saasetablissement.app.domain.formats.Formats
import rdc.saasetablissement.app.domain.modele.Justificatif
import rdc.saasetablissement.app.ui.composants.Bandeau
import rdc.saasetablissement.app.ui.composants.BoutonPrincipal
import rdc.saasetablissement.app.ui.composants.Champ
import rdc.saasetablissement.app.ui.composants.Definition
import rdc.saasetablissement.app.ui.composants.EtatVide
import rdc.saasetablissement.app.ui.composants.Explication
import rdc.saasetablissement.app.ui.composants.Initiales
import rdc.saasetablissement.app.ui.composants.Ligne
import rdc.saasetablissement.app.ui.composants.ListeLecture
import rdc.saasetablissement.app.ui.composants.MessageFormulaire
import rdc.saasetablissement.app.ui.composants.Page
import rdc.saasetablissement.app.ui.composants.RETRAIT_PASTILLE
import rdc.saasetablissement.app.ui.composants.Separateur
import rdc.saasetablissement.app.ui.composants.Ton
import rdc.saasetablissement.app.ui.composants.etablissementOuvert
import rdc.saasetablissement.app.ui.modele
import rdc.saasetablissement.app.ui.navigation.Route
import rdc.saasetablissement.app.ui.navigation.TypeDocument
import rdc.saasetablissement.app.ui.theme.Aplat
import rdc.saasetablissement.app.ui.theme.Espace
import rdc.saasetablissement.app.ui.theme.Theme

/**
 * Justificatifs d'absence en attente, puis la demande choisie et sa décision (US-10-04). Rien
 * n'en est gardé sur l'appareil : le motif peut toucher à la santé, et la décision demande le réseau.
 */
@Composable
fun EcranJustificatifs(piecesLisibles: Boolean, onRetour: () -> Unit, ouvrir: (Route) -> Unit) {
    val modele = modele("justificatifs") { JustificatifsViewModel(it.scolarite, it.portee) }
    val etat by modele.etat.collectAsStateWithLifecycle()
    LifecycleStartEffect(modele) {
        modele.charger()
        onStopOrDispose { }
    }
    val ouvert = etat.ouvert
    BackHandler(enabled = ouvert != null) { modele.fermer() }
    if (ouvert == null) {
        ListeJustificatifs(etat, modele, onRetour)
    } else {
        val ouvrirPiece = { piece: String -> ouvrir(Route.Document(TypeDocument.Partage, piece, "Pièce du justificatif")) }
        Page(titre = "Justificatif", contexte = ouvert.eleve.nom, onRetour = modele::fermer) { marges ->
            Decision(ouvert, etat, modele, ouvrirPiece.takeIf { piecesLisibles }, Modifier.padding(marges))
        }
    }
}

@Composable
private fun ListeJustificatifs(etat: EtatJustificatifs, modele: JustificatifsViewModel, onRetour: () -> Unit) = Page(
    titre = "Justificatifs d'absence",
    contexte = etablissementOuvert(),
    onRetour = onRetour,
) { marges ->
    Column(Modifier.padding(marges)) {
        etat.resultat?.let {
            Bandeau(it, Ton.Succes, Modifier.padding(horizontal = Espace.l, vertical = Espace.xs))
        }
        etat.echec?.let {
            Bandeau(it, Ton.Danger, Modifier.padding(horizontal = Espace.l, vertical = Espace.xs))
        }
        ListeLecture(
            etat.liste, modele::charger, PaddingValues(),
            estVide = { it.elements.isEmpty() },
            vide = {
                EtatVide(
                    "Aucun justificatif à traiter",
                    texte = "Les demandes des familles apparaissent ici dès que l'école les enregistre.",
                    icone = R.drawable.ic_succes,
                )
            },
            horsLigne = "Les justificatifs ne sont pas gardés sur ce téléphone. Connectez-vous à Internet pour les traiter.",
        ) { page ->
            itemsIndexed(page.elements, key = { _, justificatif -> justificatif.id }) { index, justificatif ->
                if (index > 0) Separateur(RETRAIT_PASTILLE)
                Ligne(
                    titre = justificatif.eleve.nom,
                    debut = { Initiales(justificatif.eleve.nom) },
                    detail = listOf(justificatif.classe.nom, plage(justificatif)).joinToString(" · "),
                    onClick = { modele.ouvrir(justificatif) },
                )
            }
            if (page.total > page.elements.size) {
                item(key = "suite") {
                    Explication(
                        "${page.elements.size} demandes affichées sur ${page.total}. Les suivantes apparaîtront ensuite.",
                        Modifier.padding(Espace.l),
                    )
                }
            }
        }
    }
}

@Composable
private fun Decision(
    justificatif: Justificatif,
    etat: EtatJustificatifs,
    modele: JustificatifsViewModel,
    onPiece: ((String) -> Unit)?,
    modifier: Modifier,
) = Column(
    modifier
        .fillMaxSize()
        .verticalScroll(rememberScrollState())
        .padding(bottom = Espace.xl),
) {
    // Écrit en entier : la barre du haut l'abrège, et deux frères ne diffèrent que par la fin.
    Definition("Élève", justificatif.eleve.nom)
    Definition("Classe", justificatif.classe.nom)
    Definition("Absence", plage(justificatif))
    Definition("Motif", justificatif.motif)
    justificatif.auteur?.takeIf(String::isNotBlank)?.let { auteur ->
        val date = Formats.lireInstant(justificatif.creeA)?.let { ", le ${Formats.dateHeure(it)}" }.orEmpty()
        Definition("Enregistré par", auteur + date)
    }
    Definition("Si vous acceptez", effetAttendu(justificatif))
    justificatif.pieceId?.let { piece ->
        if (onPiece != null) {
            Ligne("Voir la pièce jointe", icone = R.drawable.ic_document, aplat = Aplat.Brume, onClick = { onPiece(piece) })
        } else {
            Explication(
                "Une pièce est jointe. Votre rôle ne permet pas de l'ouvrir.",
                Modifier.padding(horizontal = Espace.l, vertical = Espace.s),
            )
        }
    }
    Column(Modifier.padding(Espace.l), verticalArrangement = Arrangement.spacedBy(Espace.m)) {
        Champ(
            libelle = "Commentaire",
            valeur = etat.note,
            onChange = modele::noter,
            aide = "Obligatoire pour un refus.",
            erreur = "Indiquez pourquoi le justificatif est refusé.".takeIf { etat.noteManquante },
            actif = etat.envoi == null,
            lignes = 2,
        )
        etat.erreur?.let { MessageFormulaire(it.texte) }
        BoutonPrincipal(
            "Accepter le justificatif",
            { modele.decider(accepte = true) },
            enCours = etat.envoi == true,
            texteEnCours = "Enregistrement…",
            actif = etat.envoi != false,
        )
        TextButton(
            onClick = { modele.decider(accepte = false) },
            enabled = etat.envoi == null,
            modifier = Modifier
                .widthIn(max = 400.dp)
                .fillMaxWidth(),
        ) {
            Text(
                if (etat.envoi == false) "Refus en cours…" else "Refuser",
                color = Theme.palette.danger,
                style = MaterialTheme.typography.labelLarge,
            )
        }
    }
}

/** « 12/10/2026 », « 12/10/2026 au 14/10/2026 ». */
internal fun plage(justificatif: Justificatif): String {
    val jours = listOf(justificatif.debut, justificatif.fin).distinct()
    return jours.joinToString(" au ") { jour -> Formats.lireDate(jour)?.let(Formats::dateCourte) ?: jour }
}

private fun effetAttendu(justificatif: Justificatif): String = when (val nombre = justificatif.absencesARegler) {
    0 -> "Aucune absence n'est encore relevée à ces dates. Celles que l'appel relèvera seront justifiées."
    else -> "${Formats.compter(nombre, "jour d'absence sera justifié", "jours d'absence seront justifiés")}."
}
