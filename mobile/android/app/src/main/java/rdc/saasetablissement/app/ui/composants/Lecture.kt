package rdc.saasetablissement.app.ui.composants

import androidx.compose.runtime.Composable
import androidx.compose.runtime.getValue
import androidx.compose.runtime.mutableStateOf
import androidx.compose.runtime.remember
import androidx.compose.runtime.setValue
import androidx.lifecycle.ViewModel
import androidx.lifecycle.compose.LifecycleStartEffect
import androidx.lifecycle.compose.collectAsStateWithLifecycle
import androidx.lifecycle.viewModelScope
import java.time.ZonedDateTime
import kotlinx.coroutines.Job
import kotlinx.coroutines.flow.Flow
import kotlinx.coroutines.flow.MutableStateFlow
import kotlinx.coroutines.flow.StateFlow
import kotlinx.coroutines.flow.asStateFlow
import kotlinx.coroutines.launch
import rdc.saasetablissement.app.data.depots.DepotScolarite
import rdc.saasetablissement.app.domain.formats.Formats
import rdc.saasetablissement.app.domain.modele.EtatLecture
import rdc.saasetablissement.app.ui.LocalConteneur
import rdc.saasetablissement.app.ui.modele

/** View model des écrans de consultation : la valeur affichée reste pendant une actualisation. */
class LectureViewModel<T : Any>(private val source: () -> Flow<EtatLecture<T>>) : ViewModel() {
    private val _etat = MutableStateFlow(EtatLecture<T>(enCours = true))
    val etat: StateFlow<EtatLecture<T>> = _etat.asStateFlow()
    private var travail: Job? = null

    fun actualiser() {
        travail?.cancel()
        travail = viewModelScope.launch {
            source().collect { recu ->
                _etat.value = if (recu.enCours && recu.valeur == null) {
                    _etat.value.copy(enCours = true)
                } else {
                    recu
                }
            }
        }
    }
}

class Lecture<T : Any>(val etat: EtatLecture<T>, val actualiser: () -> Unit)

/** Lit [source] à l'ouverture de l'écran et à chaque retour au premier plan. */
@Composable
fun <T : Any> lecture(cle: String, source: (DepotScolarite) -> Flow<EtatLecture<T>>): Lecture<T> {
    val modele = modele(cle) { LectureViewModel { source(it.scolarite) } }
    val etat by modele.etat.collectAsStateWithLifecycle()
    LifecycleStartEffect(modele) {
        modele.actualiser()
        onStopOrDispose { }
    }
    return Lecture(etat, modele::actualiser)
}

/** Date et heure de l'école, relues à chaque retour au premier plan : un écran laissé ouvert la veille change de jour. */
@Composable
fun maintenant(): ZonedDateTime {
    val horloge = LocalConteneur.current.horloge
    var instant by remember { mutableStateOf(horloge.maintenant()) }
    LifecycleStartEffect(horloge) {
        instant = horloge.maintenant()
        onStopOrDispose { }
    }
    return instant.atZone(Formats.FUSEAU)
}
