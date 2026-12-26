package rdc.saasetablissement.app.ui.notifications

import androidx.compose.foundation.layout.Column
import androidx.compose.foundation.layout.PaddingValues
import androidx.compose.foundation.layout.padding
import androidx.compose.foundation.lazy.itemsIndexed
import androidx.compose.foundation.selection.toggleable
import androidx.compose.material3.Switch
import androidx.compose.runtime.Composable
import androidx.compose.runtime.getValue
import androidx.compose.runtime.mutableStateOf
import androidx.compose.runtime.saveable.rememberSaveable
import androidx.compose.runtime.setValue
import androidx.compose.ui.Modifier
import androidx.compose.ui.semantics.Role
import androidx.lifecycle.ViewModel
import androidx.lifecycle.compose.LifecycleStartEffect
import androidx.lifecycle.compose.collectAsStateWithLifecycle
import androidx.lifecycle.viewModelScope
import kotlinx.coroutines.CoroutineScope
import kotlinx.coroutines.Job
import kotlinx.coroutines.flow.MutableStateFlow
import kotlinx.coroutines.flow.StateFlow
import kotlinx.coroutines.flow.asStateFlow
import kotlinx.coroutines.flow.update
import kotlinx.coroutines.launch
import rdc.saasetablissement.app.data.depots.DepotScolarite
import rdc.saasetablissement.app.data.reseau.ErreurApi
import rdc.saasetablissement.app.data.reseau.MessageErreur
import rdc.saasetablissement.app.data.reseau.enMessage
import rdc.saasetablissement.app.domain.modele.CanalNotification
import rdc.saasetablissement.app.domain.modele.EtatLecture
import rdc.saasetablissement.app.domain.modele.PreferenceType
import rdc.saasetablissement.app.domain.modele.PreferencesNotifications
import rdc.saasetablissement.app.ui.LocalConteneur
import rdc.saasetablissement.app.ui.composants.Bandeau
import rdc.saasetablissement.app.ui.composants.Explication
import rdc.saasetablissement.app.ui.composants.Filtres
import rdc.saasetablissement.app.ui.composants.Ligne
import rdc.saasetablissement.app.ui.composants.ListeLecture
import rdc.saasetablissement.app.ui.composants.Page
import rdc.saasetablissement.app.ui.composants.Separateur
import rdc.saasetablissement.app.ui.composants.Statut
import rdc.saasetablissement.app.ui.composants.TitreSection
import rdc.saasetablissement.app.ui.composants.Ton
import rdc.saasetablissement.app.ui.modele
import rdc.saasetablissement.app.ui.theme.Espace

/** Réglage demandé, montré tel quel jusqu'à la réponse du serveur. */
data class ReglageDemande(val canal: CanalNotification, val actif: Boolean)

data class EtatPreferences(
    val lecture: EtatLecture<PreferencesNotifications> = EtatLecture(enCours = true),
    /** Un envoi au plus par type de notification. */
    val envois: Map<String, ReglageDemande> = emptyMap(),
    val erreur: MessageErreur? = null,
)

/** Chaque réglage part aussitôt ; [portee] le mène à son terme même si l'écran se ferme. */
class PreferencesViewModel(
    private val scolarite: DepotScolarite,
    private val portee: CoroutineScope,
) : ViewModel() {
    private val _etat = MutableStateFlow(EtatPreferences())
    val etat: StateFlow<EtatPreferences> = _etat.asStateFlow()
    private var travail: Job? = null

    fun charger() {
        travail?.cancel()
        travail = viewModelScope.launch {
            scolarite.preferencesNotifications().collect { recu ->
                _etat.update { it.copy(lecture = if (recu.enCours) it.lecture.copy(enCours = true) else recu) }
            }
        }
    }

    fun regler(type: String, canal: CanalNotification, actif: Boolean) {
        if (type in _etat.value.envois) return
        _etat.update { it.copy(envois = it.envois + (type to ReglageDemande(canal, actif)), erreur = null) }
        portee.launch {
            try {
                // Une réponse en retard ne doit pas défaire un autre réglage : seul ce type est repris.
                val retenu = scolarite.reglerNotification(type, canal, actif).types.firstOrNull { it.type == type }
                _etat.update { etat ->
                    val valeur = etat.lecture.valeur
                    val aJour = if (retenu == null) valeur else valeur?.avec(retenu)
                    etat.copy(lecture = etat.lecture.copy(valeur = aJour), envois = etat.envois - type)
                }
            } catch (erreur: ErreurApi) {
                _etat.update { it.copy(envois = it.envois - type, erreur = erreur.enMessage()) }
            }
        }
    }

    fun effacerErreur() = _etat.update { it.copy(erreur = null) }
}

/** Ce que le compte veut recevoir, un canal à la fois, enregistré dès qu'on le change (US-16-03). */
@Composable
fun EcranPreferences(onRetour: () -> Unit) {
    val modele = modele("preferences") { PreferencesViewModel(it.scolarite, it.portee) }
    val etat by modele.etat.collectAsStateWithLifecycle()
    LifecycleStartEffect(modele) {
        modele.charger()
        onStopOrDispose { }
    }
    var canal by rememberSaveable { mutableStateOf(CanalNotification.Application) }
    val canaux = etat.lecture.valeur?.enService.orEmpty()
    val surCeTelephone = LocalConteneur.current.push.disponible && CanalNotification.Telephone in canaux
    Page(titre = "Ce que je reçois", onRetour = onRetour) { marges ->
        Column(Modifier.padding(marges)) {
            etat.erreur?.let {
                Bandeau(
                    "Le réglage n'a pas été enregistré. ${it.texte}", Ton.Danger,
                    Modifier.padding(horizontal = Espace.l, vertical = Espace.xs),
                    action = "Fermer", onAction = modele::effacerErreur,
                )
            }
            if (canaux.size > 1) {
                Filtres(choix = canaux.map { it to it.libelle }, choisi = canal, onChoisir = { canal = it })
            }
            ListeLecture(
                etat.lecture, modele::charger, PaddingValues(),
                horsLigne = "Vos réglages se lisent et se changent avec une connexion Internet.",
            ) { preferences ->
                val portee = when {
                    canaux.size == 1 -> "Pour l'instant, seule l'application vous prévient."
                    canal == CanalNotification.Application -> "Un message coupé ici n'est plus envoyé du tout, par aucun moyen."
                    else -> null
                }
                item(key = "telephone") {
                    if (surCeTelephone) {
                        EtatTelephone()
                    } else {
                        Explication(
                            "Ce téléphone n'affiche encore rien quand l'application est fermée : ouvrez-la pour " +
                                "lire vos messages.",
                            Modifier.padding(horizontal = Espace.l, vertical = Espace.s),
                        )
                    }
                }
                if (portee != null) {
                    item(key = "canal") {
                        Explication(portee, Modifier.padding(horizontal = Espace.l, vertical = Espace.s))
                    }
                }
                preferences.categories.forEach { categorie ->
                    val types = preferences.types.filter { it.categorie == categorie.code }
                    if (types.isEmpty()) return@forEach
                    item(key = "categorie-${categorie.code}") { TitreSection(categorie.libelle) }
                    itemsIndexed(types, key = { _, type -> type.type }) { index, type ->
                        if (index > 0) Separateur()
                        LigneReglage(type, canal, etat.envois[type.type]) { modele.regler(type.type, canal, it) }
                    }
                }
            }
        }
    }
}

@Composable
private fun LigneReglage(
    type: PreferenceType,
    canal: CanalNotification,
    envoi: ReglageDemande?,
    onChange: (Boolean) -> Unit,
) {
    if (canal.code in type.imposes) {
        Ligne(type.libelle, detail = type.description, statut = { Statut("Toujours", Ton.Neutre) })
        return
    }
    val muet = type.muet(canal)
    val actif = !muet && (envoi?.takeIf { it.canal == canal }?.actif ?: type.recoit(canal))
    Ligne(
        titre = type.libelle,
        detail = if (muet) "Rien n'est envoyé : ce message est coupé dans l'application." else type.description,
        fin = { Switch(checked = actif, onCheckedChange = null, enabled = envoi == null && !muet) },
        modifier = Modifier.toggleable(
            value = actif,
            enabled = envoi == null && !muet,
            role = Role.Switch,
            onValueChange = onChange,
        ),
    )
}
