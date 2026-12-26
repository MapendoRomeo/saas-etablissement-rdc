package rdc.saasetablissement.app.ui.profil

import androidx.activity.compose.LocalActivity
import androidx.compose.foundation.layout.Arrangement
import androidx.compose.foundation.layout.Column
import androidx.compose.foundation.layout.Row
import androidx.compose.foundation.layout.Spacer
import androidx.compose.foundation.layout.fillMaxSize
import androidx.compose.foundation.layout.fillMaxWidth
import androidx.compose.foundation.layout.height
import androidx.compose.foundation.layout.padding
import androidx.compose.foundation.lazy.LazyColumn
import androidx.compose.foundation.lazy.itemsIndexed
import androidx.compose.foundation.rememberScrollState
import androidx.compose.foundation.selection.toggleable
import androidx.compose.foundation.verticalScroll
import androidx.compose.material3.MaterialTheme
import androidx.compose.material3.Switch
import androidx.compose.material3.Text
import androidx.compose.material3.TextButton
import androidx.compose.runtime.Composable
import androidx.compose.runtime.LaunchedEffect
import androidx.compose.runtime.getValue
import androidx.compose.runtime.mutableStateOf
import androidx.compose.runtime.produceState
import androidx.compose.runtime.remember
import androidx.compose.runtime.setValue
import androidx.compose.ui.Alignment
import androidx.compose.ui.Modifier
import androidx.compose.ui.platform.LocalContext
import androidx.compose.ui.semantics.Role
import androidx.compose.ui.semantics.semantics
import androidx.compose.ui.text.font.FontFamily
import androidx.compose.ui.unit.dp
import androidx.fragment.app.FragmentActivity
import androidx.lifecycle.compose.collectAsStateWithLifecycle
import kotlinx.coroutines.Dispatchers
import kotlinx.coroutines.withContext
import rdc.saasetablissement.app.BuildConfig
import rdc.saasetablissement.app.R
import rdc.saasetablissement.app.domain.formats.Formats
import rdc.saasetablissement.app.domain.modele.AppareilConnecte
import rdc.saasetablissement.app.domain.modele.Etablissement
import rdc.saasetablissement.app.domain.modele.ProfilSession
import rdc.saasetablissement.app.domain.modele.StatutSaisie
import rdc.saasetablissement.app.domain.navigation.Espace as EspaceNavigation
import rdc.saasetablissement.app.domain.navigation.justificatifsDepuisLeProfil
import rdc.saasetablissement.app.ui.LocalConteneur
import rdc.saasetablissement.app.ui.composants.Bandeau
import rdc.saasetablissement.app.ui.composants.Confirmation
import rdc.saasetablissement.app.ui.composants.Explication
import rdc.saasetablissement.app.ui.composants.Groupe
import rdc.saasetablissement.app.ui.composants.Initiales
import rdc.saasetablissement.app.ui.composants.Ligne
import rdc.saasetablissement.app.ui.composants.LigneChoix
import rdc.saasetablissement.app.ui.composants.ListeLecture
import rdc.saasetablissement.app.ui.composants.Page
import rdc.saasetablissement.app.ui.composants.Separateur
import rdc.saasetablissement.app.ui.composants.Statut
import rdc.saasetablissement.app.ui.composants.TitreSection
import rdc.saasetablissement.app.ui.composants.Ton
import rdc.saasetablissement.app.ui.modele
import rdc.saasetablissement.app.ui.navigation.Route
import rdc.saasetablissement.app.ui.theme.Espace
import rdc.saasetablissement.app.ui.verrou.demanderIdentite
import rdc.saasetablissement.app.ui.verrou.verrouDisponible

/** Saisies que la déconnexion ou un changement d'établissement effacerait. */
@Composable
private fun saisiesEnJeu(profil: ProfilSession): Int {
    val conteneur = LocalConteneur.current
    val saisies by remember(profil) { conteneur.saisies.observer(profil) }
        .collectAsStateWithLifecycle(emptyList())
    return saisies.count { it.statut != StatutSaisie.Envoyee }
}

@Composable
private fun modeleProfil(): ProfilViewModel = modele("profil") { ProfilViewModel(it.session, it.portee) }

@Composable
fun EcranProfil(
    profil: ProfilSession,
    espace: EspaceNavigation,
    espaces: List<EspaceNavigation>,
    complet: Boolean,
    ouvrir: (Route) -> Unit,
) {
    val conteneur = LocalConteneur.current
    val enJeu = saisiesEnJeu(profil)
    var deconnexion by remember { mutableStateOf(false) }
    if (deconnexion) {
        Confirmation(
            titre = "Se déconnecter ?",
            texte = if (enJeu > 0) {
                "${Formats.compter(enJeu, "saisie")} non envoyée${if (enJeu > 1) "s" else ""} seront " +
                    "effacées de ce téléphone. Connectez-vous à Internet et synchronisez pour les garder."
            } else {
                "Les données de l'établissement seront effacées de ce téléphone."
            },
            action = if (enJeu > 0) "Effacer et se déconnecter" else "Se déconnecter",
            onConfirmer = conteneur::deconnecter,
            onAnnuler = { deconnexion = false },
        )
    }
    val saisit = profil.permissions.any { it == "attendance.create" || it == "grade.create" }
    Page(titre = if (complet) "Plus" else "Profil") { marges ->
        Column(
            Modifier
                .padding(marges)
                .fillMaxSize()
                .verticalScroll(rememberScrollState()),
        ) {
            Identite(profil)

            TitreSection("Établissement")
            Groupe {
                Ligne(
                    titre = profil.etablissement.nom,
                    detail = profil.annee?.let { "Année scolaire $it" },
                    icone = R.drawable.ic_etablissement,
                    statut = if (profil.peutChangerEtablissement) ({ TexteAction("Changer") }) else null,
                    onClick = if (profil.peutChangerEtablissement) ({ ouvrir(Route.Etablissements) }) else null,
                )
            }

            if (espaces.size > 1) {
                TitreSection("Espace affiché")
                Groupe {
                    espaces.forEachIndexed { index, choix ->
                        if (index > 0) Separateur()
                        LigneChoix(choix.libelle, choix == espace) { conteneur.choixEspace.retenir(choix.name) }
                    }
                }
            }

            val justificatifs = justificatifsDepuisLeProfil(profil)
            // Qui est aussi parent lit les documents de son enfant dans l'espace des familles, et rien d'autre.
            val documents = profil.litDocuments && espace != EspaceNavigation.Parent && espace != EspaceNavigation.Eleve
            if (saisit || justificatifs || documents || profil.litSesFichesDePaie) {
                TitreSection("Activité")
                Groupe {
                    if (documents) {
                        Ligne(
                            "Documents de l'école",
                            icone = R.drawable.ic_document,
                            onClick = { ouvrir(Route.DocumentsEcole()) },
                        )
                    }
                    if (saisit) {
                        if (documents) Separateur()
                        Ligne(
                            "Synchronisation",
                            icone = R.drawable.ic_synchro,
                            statut = if (enJeu > 0) {
                                { Statut("$enJeu à envoyer", Ton.Info, icone = R.drawable.ic_nuage_attente) }
                            } else {
                                { Statut("À jour", Ton.Neutre) }
                            },
                            onClick = { ouvrir(Route.Synchronisation) },
                        )
                    }
                    if (justificatifs) {
                        if (saisit || documents) Separateur()
                        Ligne(
                            "Justificatifs d'absence",
                            icone = R.drawable.ic_presences,
                            onClick = { ouvrir(Route.Justificatifs) },
                        )
                    }
                    if (profil.litSesFichesDePaie) {
                        if (saisit || justificatifs || documents) Separateur()
                        Ligne(
                            "Mes fiches de paie",
                            icone = R.drawable.ic_paiements,
                            onClick = { ouvrir(Route.FichesDePaie) },
                        )
                    }
                }
            }

            TitreSection("Notifications")
            Groupe {
                if (complet) {
                    Ligne(
                        "Notifications reçues",
                        icone = R.drawable.ic_notifications,
                        onClick = { ouvrir(Route.Notifications) },
                    )
                    Separateur()
                }
                Ligne(
                    "Choisir ce que je reçois",
                    icone = R.drawable.ic_reglages,
                    onClick = { ouvrir(Route.Preferences) },
                )
            }

            TitreSection("Sécurité")
            Groupe {
                LigneVerrou()
                Ligne("Changer mon mot de passe", icone = R.drawable.ic_cle, onClick = { ouvrir(Route.MotDePasse) })
                Separateur()
                Ligne("Appareils connectés", icone = R.drawable.ic_appareil, onClick = { ouvrir(Route.Appareils) })
            }

            TitreSection("Application")
            Groupe {
                Ligne("Licences", icone = R.drawable.ic_document, onClick = { ouvrir(Route.Licences) })
                Separateur()
                Ligne("Version ${BuildConfig.VERSION_NAME}", icone = R.drawable.ic_info)
                Separateur()
                Ligne(
                    "Se déconnecter",
                    icone = R.drawable.ic_deconnexion,
                    danger = true,
                    chevron = false,
                    onClick = { deconnexion = true },
                )
            }
            Spacer(Modifier.height(Espace.xxl))
        }
    }
}

/** La personne connectée : ses initiales, son nom, son adresse et ses rôles. */
@Composable
private fun Identite(profil: ProfilSession) = Row(
    Modifier
        .fillMaxWidth()
        .padding(horizontal = Espace.l, vertical = Espace.s)
        .semantics(mergeDescendants = true) {},
    verticalAlignment = Alignment.CenterVertically,
    horizontalArrangement = Arrangement.spacedBy(Espace.l),
) {
    Initiales(profil.nomAffiche ?: profil.courriel, taille = 64.dp)
    Column(Modifier.weight(1f)) {
        Text(profil.nomAffiche ?: "Compte", style = MaterialTheme.typography.titleLarge)
        Explication(profil.courriel)
        if (profil.nomsRoles.isNotEmpty()) Explication(profil.nomsRoles.joinToString(", "))
    }
}

@Composable
private fun TexteAction(texte: String) =
    Text(texte, color = MaterialTheme.colorScheme.primary, style = MaterialTheme.typography.labelLarge)

/** Le verrou s'active et se retire après confirmation de l'identité. */
@Composable
private fun LigneVerrou() {
    val conteneur = LocalConteneur.current
    val activite = LocalActivity.current as? FragmentActivity ?: return
    val actif by conteneur.verrou.active.collectAsStateWithLifecycle()
    var erreur by remember { mutableStateOf<String?>(null) }
    val disponible = remember { verrouDisponible(activite) }
    val changer = {
        demanderIdentite(
            activite,
            if (actif) "Désactiver le verrouillage" else "Activer le verrouillage",
            onReussite = {
                erreur = null
                conteneur.verrou.activer(!actif)
            },
            onEchec = { erreur = it },
        )
    }
    Ligne(
        titre = "Verrouiller l'application",
        detail = erreur ?: if (disponible) {
            "Empreinte, visage ou code du téléphone après une minute d'absence."
        } else {
            "Ajoutez d'abord un code ou une empreinte dans les réglages du téléphone."
        },
        icone = R.drawable.ic_cadenas,
        fin = { Switch(checked = actif, onCheckedChange = null, enabled = disponible) },
        modifier = Modifier.toggleable(
            value = actif,
            enabled = disponible,
            role = Role.Switch,
            onValueChange = { changer() },
        ),
    )
    Separateur()
}

@Composable
fun EcranAppareils(onRetour: () -> Unit) {
    val modele = modeleProfil()
    val etat by modele.etat.collectAsStateWithLifecycle()
    LaunchedEffect(Unit) { modele.chargerAppareils() }
    var aRevoquer by remember { mutableStateOf<AppareilConnecte?>(null) }
    aRevoquer?.let { appareil ->
        Confirmation(
            titre = "Déconnecter cet appareil ?",
            texte = "${appareil.libelle} · ${appareil.etablissement}. Il devra se reconnecter immédiatement.",
            action = "Déconnecter l'appareil",
            onConfirmer = {
                modele.revoquer(appareil)
                aRevoquer = null
            },
            onAnnuler = { aRevoquer = null },
        )
    }
    val autres = etat.appareils.valeur.orEmpty().count { !it.actuel }
    Page(titre = "Appareils connectés", onRetour = onRetour) { marges ->
        Column(Modifier.padding(marges)) {
            etat.erreur?.let {
                Bandeau(
                    it.texte, Ton.Danger, Modifier.padding(horizontal = Espace.l),
                    action = "Fermer", onAction = modele::effacerErreur,
                )
            }
            ListeLecture(
                etat.appareils, modele::chargerAppareils,
                androidx.compose.foundation.layout.PaddingValues(),
            ) { appareils ->
                itemsIndexed(appareils, key = { _, appareil -> appareil.id }) { index, appareil ->
                    if (index > 0) Separateur()
                    Ligne(
                        titre = appareil.libelle,
                        detail = listOfNotNull(
                            appareil.etablissement.takeIf(String::isNotBlank),
                            Formats.lireInstant(appareil.derniereActivite)?.let { "actif le ${Formats.dateHeure(it)}" },
                            appareil.adresseIp,
                        ).joinToString(" · "),
                        icone = R.drawable.ic_appareil,
                        statut = {
                            when {
                                appareil.actuel -> Statut("Cet appareil", Ton.Neutre)
                                etat.enCours == appareil.id -> Statut("En cours…", Ton.Neutre)
                                else -> TextButton(onClick = { aRevoquer = appareil }) { Text("Déconnecter") }
                            }
                        },
                    )
                }
                if (autres > 1) {
                    item(key = "autres") {
                        TextButton(
                            onClick = modele::revoquerAutres,
                            enabled = etat.enCours == null,
                            modifier = Modifier.padding(Espace.s),
                        ) { Text("Déconnecter les $autres autres appareils", color = MaterialTheme.colorScheme.error) }
                    }
                }
            }
        }
    }
}

/** Ce que perd ce téléphone en ouvrant un autre établissement ; [raison] dit pourquoi on le propose. */
@Composable
fun ConfirmationEtablissement(
    profil: ProfilSession,
    etablissement: Etablissement,
    onConfirmer: () -> Unit,
    onAnnuler: () -> Unit,
    raison: String? = null,
) {
    val enJeu = saisiesEnJeu(profil)
    val effet = if (enJeu > 0) {
        "${Formats.compter(enJeu, "saisie")} de ${profil.etablissement.nom} n'ont pas été envoyées " +
            "et seront effacées. Synchronisez d'abord pour les garder."
    } else {
        "Les données de ${profil.etablissement.nom} seront effacées de ce téléphone puis rechargées à votre retour."
    }
    Confirmation(
        titre = "Ouvrir ${etablissement.nom} ?",
        texte = listOfNotNull(raison, effet).joinToString(" "),
        action = if (enJeu > 0) "Effacer et ouvrir" else "Ouvrir l'établissement",
        destructif = enJeu > 0,
        onConfirmer = onConfirmer,
        onAnnuler = onAnnuler,
    )
}

@Composable
fun EcranEtablissements(profil: ProfilSession, onRetour: () -> Unit) {
    val modele = modeleProfil()
    val etat by modele.etat.collectAsStateWithLifecycle()
    var cible by remember { mutableStateOf<Etablissement?>(null) }
    cible?.let { etablissement ->
        ConfirmationEtablissement(
            profil = profil,
            etablissement = etablissement,
            onConfirmer = {
                modele.changerEtablissement(etablissement.id)
                cible = null
            },
            onAnnuler = { cible = null },
        )
    }
    Page(titre = "Changer d'établissement", onRetour = onRetour) { marges ->
        Column(Modifier.padding(marges)) {
            etat.erreur?.let {
                Bandeau(
                    it.texte, Ton.Danger, Modifier.padding(horizontal = Espace.l),
                    action = "Fermer", onAction = modele::effacerErreur,
                )
            }
            LazyColumn {
                itemsIndexed(profil.appartenances, key = { _, choix -> choix.id }) { index, choix ->
                    if (index > 0) Separateur()
                    val actuel = choix.id == profil.etablissement.id
                    Ligne(
                        titre = choix.nom,
                        icone = R.drawable.ic_etablissement,
                        statut = when {
                            actuel -> ({ Statut("Ouvert", Ton.Neutre) })
                            etat.enCours == choix.id -> ({ Statut("Ouverture…", Ton.Neutre) })
                            else -> null
                        },
                        onClick = if (actuel || etat.enCours != null) null else ({ cible = choix }),
                    )
                }
            }
        }
    }
}

@Composable
fun EcranLicences(onRetour: () -> Unit) {
    val contexte = LocalContext.current
    val texte by produceState("") {
        value = withContext(Dispatchers.IO) {
            contexte.assets.open("licences/lucide.txt").bufferedReader().use { it.readText() }
        }
    }
    Page(titre = "Licences", onRetour = onRetour) { marges ->
        LazyColumn(Modifier.padding(marges)) {
            item {
                Explication(
                    "Kotlin, kotlinx, Ktor, OkHttp, Firebase et les bibliothèques AndroidX sont distribués sous " +
                        "licence Apache 2.0. Les services Google Play suivent la licence du SDK Android. Les " +
                        "icônes proviennent de Lucide.",
                    Modifier.padding(Espace.l),
                )
            }
            item {
                Text(
                    texte,
                    style = MaterialTheme.typography.bodySmall,
                    fontFamily = FontFamily.Monospace,
                    modifier = Modifier.padding(Espace.l),
                )
            }
        }
    }
}
