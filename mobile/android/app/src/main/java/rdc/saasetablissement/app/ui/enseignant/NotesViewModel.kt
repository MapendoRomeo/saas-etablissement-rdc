package rdc.saasetablissement.app.ui.enseignant

import androidx.lifecycle.SavedStateHandle
import androidx.lifecycle.ViewModel
import androidx.lifecycle.viewModelScope
import java.time.Instant
import kotlinx.coroutines.flow.MutableStateFlow
import kotlinx.coroutines.flow.SharingStarted
import kotlinx.coroutines.flow.StateFlow
import kotlinx.coroutines.flow.combine
import kotlinx.coroutines.flow.map
import kotlinx.coroutines.flow.stateIn
import kotlinx.coroutines.launch
import kotlinx.serialization.Serializable
import kotlinx.serialization.builtins.MapSerializer
import kotlinx.serialization.builtins.serializer
import rdc.saasetablissement.app.data.depots.DepotScolarite
import rdc.saasetablissement.app.data.reseau.ErreurApi
import rdc.saasetablissement.app.data.reseau.JsonApi
import rdc.saasetablissement.app.data.synchro.FileSaisies
import rdc.saasetablissement.app.domain.Horloge
import rdc.saasetablissement.app.domain.formats.Formats
import rdc.saasetablissement.app.domain.modele.ContenuSaisie
import rdc.saasetablissement.app.domain.modele.EtatLecture
import rdc.saasetablissement.app.domain.modele.Evaluation
import rdc.saasetablissement.app.domain.modele.FeuilleNotes
import rdc.saasetablissement.app.domain.modele.ProfilSession
import rdc.saasetablissement.app.domain.saisie.LigneEvaluation
import rdc.saasetablissement.app.domain.saisie.NoteSaisie
import rdc.saasetablissement.app.domain.saisie.lignesEvaluation
import rdc.saasetablissement.app.domain.saisie.lireNote

/** Texte tel que saisi : une note hors barème reste affichée pour être corrigée. */
@Serializable
data class SaisieNote(val texte: String = "", val absent: Boolean = false)

data class EtatNotes(
    val evaluation: Evaluation? = null,
    val modifiable: Boolean = false,
    val lignes: List<LigneEvaluation> = emptyList(),
    val brouillon: Map<String, SaisieNote> = emptyMap(),
    val chargement: Boolean = true,
    val erreur: ErreurApi? = null,
    val copieDu: Instant? = null,
    val message: String? = null,
    val enregistreA: Instant? = null,
) {
    fun saisie(ligne: LigneEvaluation): SaisieNote = brouillon[ligne.inscriptionId]
        ?: SaisieNote(ligne.note?.let(Formats::nombre).orEmpty(), ligne.absent)

    fun erreur(ligne: LigneEvaluation): String? {
        val maximum = evaluation?.maximum ?: return null
        val saisie = saisie(ligne)
        if (saisie.absent) return null
        return (lireNote(saisie.texte, maximum) as? NoteSaisie.Invalide)?.message
    }

    val renseignees: Int get() = lignes.count { saisie(it).run { absent || texte.isNotBlank() } }
    val manquantes: Int get() = lignes.size - renseignees
    val invalides: Int get() = lignes.count { erreur(it) != null }
    val modifie: Boolean get() = brouillon.isNotEmpty()
}

/** Saisie des notes d'une évaluation, enregistrée d'abord sur l'appareil. */
class NotesViewModel(
    private val profil: ProfilSession,
    private val evaluationId: String,
    private val scolarite: DepotScolarite,
    private val file: FileSaisies,
    private val horloge: Horloge,
    private val sauvegarde: SavedStateHandle,
    private val demanderSynchro: () -> Unit,
) : ViewModel() {
    private val feuille = MutableStateFlow(EtatLecture<FeuilleNotes>(enCours = true))
    private val brouillon = MutableStateFlow(relireBrouillon())
    private val message = MutableStateFlow<String?>(null)
    private val enregistreA = MutableStateFlow<Instant?>(null)
    private val groupe = ContenuSaisie.Note.groupeDe(evaluationId)

    val etat: StateFlow<EtatNotes> = combine(
        feuille,
        file.observer(profil).map { saisies -> saisies.filter { it.contenu.groupe == groupe } },
        brouillon,
        message,
        enregistreA,
    ) { feuille, saisies, brouillon, message, enregistreA ->
        val valeur = feuille.valeur
        EtatNotes(
            evaluation = valeur?.evaluation,
            modifiable = valeur?.modifiable ?: false,
            lignes = valeur?.let { lignesEvaluation(it, feuille.recuA, saisies) }.orEmpty(),
            brouillon = brouillon,
            chargement = feuille.enCours && valeur == null,
            erreur = feuille.erreur.takeIf { valeur == null },
            copieDu = feuille.recuA.takeIf { feuille.copieAncienne },
            message = message,
            enregistreA = enregistreA,
        )
    }.stateIn(viewModelScope, SharingStarted.WhileSubscribed(5_000), EtatNotes(brouillon = brouillon.value))

    init {
        actualiser()
    }

    fun actualiser() {
        viewModelScope.launch { scolarite.feuilleNotes(evaluationId).collect { feuille.value = it } }
    }

    fun saisir(inscriptionId: String, texte: String) =
        modifier(inscriptionId, SaisieNote(texte = texte.take(LONGUEUR_NOTE)))

    fun basculerAbsent(inscriptionId: String) {
        val ligne = etat.value.lignes.firstOrNull { it.inscriptionId == inscriptionId } ?: return
        modifier(inscriptionId, SaisieNote(absent = !etat.value.saisie(ligne).absent))
    }

    fun enregistrer() {
        val courant = etat.value
        val maximum = courant.evaluation?.maximum ?: return
        if (courant.invalides > 0) {
            message.value = "Corrigez ${Formats.compter(courant.invalides, "note")} avant d'enregistrer."
            return
        }
        viewModelScope.launch {
            val contenus = courant.lignes.mapNotNull { ligne ->
                val saisie = courant.brouillon[ligne.inscriptionId] ?: return@mapNotNull null
                val note = (lireNote(saisie.texte, maximum) as? NoteSaisie.Valide)?.valeur
                    .takeUnless { saisie.absent }
                val inchangee = saisie.absent == ligne.absent && memeNote(note, ligne.note)
                if (inchangee) return@mapNotNull null
                ContenuSaisie.Note(
                    evaluationId = evaluationId,
                    evaluation = courant.evaluation.titre,
                    inscriptionId = ligne.inscriptionId,
                    eleve = ligne.eleve.nom,
                    note = note,
                    absent = saisie.absent,
                    commentaire = ligne.commentaire,
                    versionBase = ligne.version,
                )
            }
            if (contenus.isNotEmpty()) {
                file.ajouter(profil, contenus)
                demanderSynchro()
            }
            brouillon.value = emptyMap()
            sauvegarde.remove<String>(BROUILLON)
            enregistreA.value = horloge.maintenant()
        }
    }

    private fun memeNote(a: java.math.BigDecimal?, b: java.math.BigDecimal?): Boolean =
        if (a == null || b == null) a == b else a.compareTo(b) == 0

    private fun modifier(inscriptionId: String, saisie: SaisieNote) {
        brouillon.value += inscriptionId to saisie
        message.value = null
        sauvegarde[BROUILLON] = JsonApi.encodeToString(SERIALISEUR, brouillon.value)
    }

    private fun relireBrouillon(): Map<String, SaisieNote> =
        sauvegarde.get<String>(BROUILLON)?.let { JsonApi.decodeFromString(SERIALISEUR, it) }.orEmpty()

    private companion object {
        const val BROUILLON = "brouillon"
        const val LONGUEUR_NOTE = 7
        val SERIALISEUR = MapSerializer(String.serializer(), SaisieNote.serializer())
    }
}
