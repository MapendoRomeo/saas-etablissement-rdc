package rdc.saasetablissement.app.ui

import androidx.compose.material3.MaterialTheme
import androidx.compose.material3.Surface
import androidx.compose.runtime.Composable
import androidx.compose.runtime.CompositionLocalProvider
import androidx.compose.runtime.getValue
import androidx.compose.runtime.key
import androidx.compose.runtime.remember
import androidx.compose.runtime.staticCompositionLocalOf
import androidx.lifecycle.ViewModel
import androidx.lifecycle.ViewModelStore
import androidx.lifecycle.ViewModelStoreOwner
import androidx.lifecycle.compose.collectAsStateWithLifecycle
import androidx.lifecycle.viewmodel.CreationExtras
import androidx.lifecycle.viewmodel.compose.LocalViewModelStoreOwner
import androidx.lifecycle.viewmodel.compose.viewModel
import androidx.lifecycle.viewmodel.initializer
import androidx.lifecycle.viewmodel.viewModelFactory
import kotlinx.coroutines.launch
import rdc.saasetablissement.app.Conteneur
import rdc.saasetablissement.app.domain.modele.EtatSession
import rdc.saasetablissement.app.ui.composants.EcranOuverture
import rdc.saasetablissement.app.ui.connexion.ConnexionViewModel
import rdc.saasetablissement.app.ui.connexion.ParcoursConnexion
import rdc.saasetablissement.app.ui.navigation.Coque
import rdc.saasetablissement.app.ui.verrou.EcranVerrouille

val LocalConteneur = staticCompositionLocalOf<Conteneur> { error("Conteneur absent") }

/** Crée un view model avec ses dépendances ; sa portée est celle de l'écran courant. */
@Composable
inline fun <reified M : ViewModel> modele(
    cle: String? = null,
    crossinline creer: CreationExtras.(Conteneur) -> M,
): M {
    val conteneur = LocalConteneur.current
    return viewModel(key = cle, factory = viewModelFactory { initializer { creer(conteneur) } })
}

@Composable
fun Racine() {
    val conteneur = LocalConteneur.current
    val session by conteneur.session.etat.collectAsStateWithLifecycle()
    val verrouille by conteneur.verrou.verrouille.collectAsStateWithLifecycle()

    Surface(color = MaterialTheme.colorScheme.background) {
        when (val etat = session) {
            EtatSession.Chargement -> EcranOuverture()
            is EtatSession.Fermee -> PorteeSession("connexion") {
                ParcoursConnexion(modele { ConnexionViewModel(it.session) }, etat)
            }
            is EtatSession.Ouverte -> {
                val profil = etat.profil
                PorteeSession("${profil.utilisateurId}/${profil.etablissement.id}") {
                    if (verrouille) {
                        EcranVerrouille(
                            etablissement = profil.etablissement.nom,
                            onDeverrouille = conteneur.verrou::deverrouiller,
                            onDeconnecter = {
                                conteneur.verrou.deverrouiller()
                                conteneur.portee.launch { conteneur.session.deconnecter() }
                            },
                        )
                    } else {
                        Coque(profil)
                    }
                }
            }
        }
    }
}

/**
 * Isole les view models d'une session : ceux d'un compte ou d'un établissement
 * précédent sont détruits dès que [cle] change, avec les données qu'ils portent.
 */
@Composable
private fun PorteeSession(cle: String, contenu: @Composable () -> Unit) {
    val magasins = viewModel<MagasinsDeSession>()
    key(cle) {
        val proprietaire = remember {
            val magasin = magasins.pour(cle)
            object : ViewModelStoreOwner {
                override val viewModelStore = magasin
            }
        }
        CompositionLocalProvider(LocalViewModelStoreOwner provides proprietaire, content = contenu)
    }
}

/** Survit aux rotations de l'écran, contrairement à un simple `remember`. */
class MagasinsDeSession : ViewModel() {
    private var cleCourante: String? = null
    private var magasin = ViewModelStore()

    fun pour(cle: String): ViewModelStore {
        if (cle != cleCourante) {
            magasin.clear()
            magasin = ViewModelStore()
            cleCourante = cle
        }
        return magasin
    }

    override fun onCleared() = magasin.clear()
}
