package rdc.saasetablissement.app.ui.enseignant

import androidx.lifecycle.SavedStateHandle
import androidx.lifecycle.ViewModel
import androidx.lifecycle.viewModelScope
import java.time.Instant
import java.time.LocalDate
import kotlinx.coroutines.flow.MutableStateFlow
import kotlinx.coroutines.flow.SharingStarted
import kotlinx.coroutines.flow.StateFlow
import kotlinx.coroutines.flow.combine
import kotlinx.coroutines.flow.last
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
import rdc.saasetablissement.app.domain.formats.Formats
import rdc.saasetablissement.app.domain.modele.CleAppel
import rdc.saasetablissement.app.domain.modele.ContenuSaisie
import rdc.saasetablissement.app.domain.modele.EtatLecture
import rdc.saasetablissement.app.domain.modele.FeuillePresence
import rdc.saasetablissement.app.domain.modele.Inscrit
import rdc.saasetablissement.app.domain.modele.ProfilSession
import rdc.saasetablissement.app.domain.modele.StatutPresence
import rdc.saasetablissement.app.domain.saisie.LigneAppel
import rdc.saasetablissement.app.domain.saisie.lignesAppel

@Serializable
data class ChoixPresence(
    val statut: StatutPresence,
    val minutesRetard: Int? = null,
    val note: String? = null,
)

data class EtatAppel(
    val lignes: List<LigneAppel> = emptyList(),
    /** Choix de l'écran, pas encore enregistrés. */
    val brouillon: Map<String, ChoixPresence> = emptyMap(),
    val chargement: Boolean = true,
    val erreur: ErreurApi? = null,
    val copieDu: Instant? = null,
    val verrouillee: Boolean = false,
    val message: String? = null,
) {
    fun choix(ligne: LigneAppel): ChoixPresence? = brouillon[ligne.inscriptionId]
        ?: ligne.statut?.let { ChoixPresence(it, ligne.minutesRetard, ligne.note) }

    val comptes: Map<StatutPresence, Int>
        get() = lignes.mapNotNull { choix(it)?.statut }.groupingBy { it }.eachCount()

    val sansStatut: Int get() = lignes.count { choix(it) == null }

    val modifie: Boolean get() = brouillon.isNotEmpty()
}

/**
 * Appel d'une classe. Tout fonctionne sans réseau : la liste vient de la copie
 * locale et l'enregistrement passe toujours par la file de saisies.
 */
class AppelViewModel(
    private val profil: ProfilSession,
    private val cle: CleAppel,
    private val classe: String,
    private val seanceId: String?,
    private val scolarite: DepotScolarite,
    private val file: FileSaisies,
    private val sauvegarde: SavedStateHandle,
    private val demanderSynchro: () -> Unit,
) : ViewModel() {
    private val inscrits = MutableStateFlow(EtatLecture<List<Inscrit>>(enCours = true))
    private val feuille = MutableStateFlow(EtatLecture<FeuillePresence>(enCours = true))
    private val brouillon = MutableStateFlow(relireBrouillon())
    private val message = MutableStateFlow<String?>(null)
    private var avantToutPresent: Map<String, ChoixPresence>? = null

    val etat: StateFlow<EtatAppel> = combine(
        inscrits,
        feuille,
        file.observer(profil).map { saisies -> saisies.filter { it.contenu.groupe == cle.cle } },
        brouillon,
        message,
    ) { inscrits, feuille, saisies, brouillon, message ->
        val deLaFeuille = feuille.valeur?.lignes.orEmpty().map { it.inscriptionId to it.eleve }
        val deLaClasse = inscrits.valeur.orEmpty().map { it.inscriptionId to it.eleve }
        EtatAppel(
            lignes = lignesAppel(
                // La feuille du serveur fait foi ; la liste de classe suffit pour un nouvel appel.
                deLaFeuille.ifEmpty { deLaClasse },
                feuille.valeur,
                feuille.recuA,
                saisies,
            ),
            brouillon = brouillon,
            chargement = inscrits.enCours || feuille.enCours,
            erreur = inscrits.erreur.takeIf { inscrits.valeur == null && feuille.valeur == null },
            copieDu = inscrits.recuA.takeIf { inscrits.copieAncienne },
            verrouillee = feuille.valeur?.verrouillee ?: false,
            message = message,
        )
    }.stateIn(viewModelScope, SharingStarted.WhileSubscribed(5_000), EtatAppel(brouillon = brouillon.value))

    init {
        actualiser()
    }

    fun actualiser() {
        viewModelScope.launch { scolarite.inscrits(cle.classeId).collect { inscrits.value = it } }
        viewModelScope.launch {
            val id = seanceId ?: seanceExistante()
            if (id == null) {
                feuille.value = EtatLecture()
            } else {
                scolarite.feuillePresence(id).collect { feuille.value = it }
            }
        }
    }

    /** Un collègue a pu commencer cet appel : ses statuts doivent apparaître avant toute saisie. */
    private suspend fun seanceExistante(): String? =
        scolarite.presencesDuJour(LocalDate.parse(cle.date)).last().valeur
            ?.classes?.firstOrNull { it.classe.id == cle.classeId }?.seance?.id

    fun choisir(inscriptionId: String, statut: StatutPresence) {
        val actuel = etat.value.lignes.firstOrNull { it.inscriptionId == inscriptionId } ?: return
        val precedent = etat.value.choix(actuel)
        avantToutPresent = null
        modifier(
            brouillon.value + (
                inscriptionId to ChoixPresence(
                    statut = statut,
                    minutesRetard = precedent?.minutesRetard.takeIf { statut == StatutPresence.Retard },
                    note = precedent?.note.takeIf { statut != StatutPresence.Present },
                )
                ),
        )
    }

    fun preciser(inscriptionId: String, minutesRetard: Int?, note: String?) {
        val ligne = etat.value.lignes.firstOrNull { it.inscriptionId == inscriptionId } ?: return
        val choix = etat.value.choix(ligne) ?: return
        modifier(
            brouillon.value + (
                inscriptionId to choix.copy(
                    minutesRetard = minutesRetard,
                    note = note?.trim()?.takeIf(String::isNotEmpty),
                )
                ),
        )
    }

    /** Ne touche que les élèves sans statut ; un second appui annule le premier. */
    fun basculerToutPresent() {
        val avant = avantToutPresent
        if (avant != null) {
            avantToutPresent = null
            modifier(avant)
            return
        }
        val absents = etat.value.lignes.filter { etat.value.choix(it) == null }
        if (absents.isEmpty()) return
        avantToutPresent = brouillon.value
        modifier(brouillon.value + absents.associate { it.inscriptionId to ChoixPresence(StatutPresence.Present) })
    }

    val toutPresentAnnulable: Boolean get() = avantToutPresent != null

    fun enregistrer(apres: () -> Unit) {
        val courant = etat.value
        if (courant.sansStatut > 0) {
            message.value = "${Formats.compter(courant.sansStatut, "élève")} sans statut. " +
                "Complétez l'appel avant de l'enregistrer."
            return
        }
        viewModelScope.launch {
            val presences = courant.lignes.mapNotNull { ligne ->
                val choix = brouillon.value[ligne.inscriptionId] ?: return@mapNotNull null
                ContenuSaisie.Presence(
                    appel = cle,
                    classe = classe,
                    inscriptionId = ligne.inscriptionId,
                    eleve = ligne.eleve.nom,
                    statut = choix.statut,
                    minutesRetard = choix.minutesRetard,
                    note = choix.note,
                    versionBase = ligne.version,
                )
            }
            file.ajouter(profil, presences + ContenuSaisie.ValidationAppel(cle, classe))
            avantToutPresent = null
            modifier(emptyMap())
            demanderSynchro()
            apres()
        }
    }

    fun effacerMessage() {
        message.value = null
    }

    private fun modifier(nouveau: Map<String, ChoixPresence>) {
        brouillon.value = nouveau
        message.value = null
        sauvegarde[BROUILLON] = JsonApi.encodeToString(SERIALISEUR, nouveau)
    }

    private fun relireBrouillon(): Map<String, ChoixPresence> =
        sauvegarde.get<String>(BROUILLON)?.let { JsonApi.decodeFromString(SERIALISEUR, it) }.orEmpty()

    private companion object {
        const val BROUILLON = "brouillon"
        val SERIALISEUR = MapSerializer(String.serializer(), ChoixPresence.serializer())
    }
}
