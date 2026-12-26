package rdc.saasetablissement.app.ui.connexion

import android.content.ActivityNotFoundException
import android.content.Context
import android.content.Intent
import android.net.Uri
import androidx.activity.compose.BackHandler
import androidx.activity.compose.rememberLauncherForActivityResult
import androidx.activity.result.contract.ActivityResultContracts
import androidx.compose.foundation.Canvas
import androidx.compose.foundation.Image
import androidx.compose.foundation.background
import androidx.compose.foundation.layout.Arrangement
import androidx.compose.foundation.layout.Box
import androidx.compose.foundation.layout.Column
import androidx.compose.foundation.layout.ColumnScope
import androidx.compose.foundation.layout.FlowRow
import androidx.compose.foundation.layout.Row
import androidx.compose.foundation.layout.Spacer
import androidx.compose.foundation.layout.fillMaxSize
import androidx.compose.foundation.layout.fillMaxWidth
import androidx.compose.foundation.layout.height
import androidx.compose.foundation.layout.imePadding
import androidx.compose.foundation.layout.padding
import androidx.compose.foundation.layout.safeDrawingPadding
import androidx.compose.foundation.layout.size
import androidx.compose.foundation.layout.widthIn
import androidx.compose.foundation.rememberScrollState
import androidx.compose.foundation.text.selection.SelectionContainer
import androidx.compose.foundation.verticalScroll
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
import androidx.compose.ui.autofill.ContentType
import androidx.compose.ui.draw.clip
import androidx.compose.ui.geometry.CornerRadius
import androidx.compose.ui.geometry.Offset
import androidx.compose.ui.geometry.Size
import androidx.compose.ui.graphics.Color
import androidx.compose.ui.graphics.drawscope.rotate
import androidx.compose.ui.platform.LocalContext
import androidx.compose.ui.platform.LocalDensity
import androidx.compose.ui.platform.LocalFocusManager
import androidx.compose.ui.res.painterResource
import androidx.compose.ui.semantics.LiveRegionMode
import androidx.compose.ui.semantics.contentDescription
import androidx.compose.ui.semantics.heading
import androidx.compose.ui.semantics.liveRegion
import androidx.compose.ui.semantics.semantics
import androidx.compose.ui.text.font.FontFamily
import androidx.compose.ui.text.input.ImeAction
import androidx.compose.ui.text.input.KeyboardType
import androidx.compose.ui.tooling.preview.Preview
import androidx.compose.ui.unit.dp
import androidx.core.net.toUri
import androidx.lifecycle.compose.collectAsStateWithLifecycle
import java.io.IOException
import kotlin.math.floor
import rdc.saasetablissement.app.R
import rdc.saasetablissement.app.domain.CodeQr
import rdc.saasetablissement.app.domain.formats.Formats
import rdc.saasetablissement.app.domain.modele.EtatSession
import rdc.saasetablissement.app.domain.modele.Etablissement
import rdc.saasetablissement.app.ui.LocalConteneur
import rdc.saasetablissement.app.ui.composants.Bandeau
import rdc.saasetablissement.app.ui.composants.BoutonPrincipal
import rdc.saasetablissement.app.ui.composants.Champ
import rdc.saasetablissement.app.ui.composants.Explication
import rdc.saasetablissement.app.ui.composants.Ligne
import rdc.saasetablissement.app.ui.composants.MessageFormulaire
import rdc.saasetablissement.app.ui.composants.Separateur
import rdc.saasetablissement.app.ui.composants.Ton
import rdc.saasetablissement.app.ui.theme.Aplat
import rdc.saasetablissement.app.ui.theme.Espace
import rdc.saasetablissement.app.ui.theme.SaasEtablissementTheme
import rdc.saasetablissement.app.ui.theme.Theme

@Composable
fun ParcoursConnexion(modele: ConnexionViewModel, session: EtatSession.Fermee) {
    val etat by modele.etat.collectAsStateWithLifecycle()
    // L'adresse survit au passage d'une étape à l'autre ; le mot de passe, jamais.
    var courriel by rememberSaveable { mutableStateOf("") }

    BackHandler(enabled = etat.etape != EtapeConnexion.Identifiants) { modele.recommencer() }

    when (val etape = etat.etape) {
        EtapeConnexion.Identifiants -> EcranIdentifiants(
            etat = etat,
            session = session,
            messageEnAttente = LocalConteneur.current.messageTouche.collectAsStateWithLifecycle().value != null,
            courriel = courriel,
            onCourriel = { courriel = it },
            onConnecter = { modele.connecter(courriel, it) },
            onOubli = modele::ouvrirMotDePasseOublie,
        )
        is EtapeConnexion.SecondFacteur -> EcranSecondFacteur(
            etat = etat,
            codeSecours = etape.codeSecours,
            onVerifier = modele::verifierCode,
            onBasculer = modele::basculerCodeSecours,
            onAnnuler = modele::recommencer,
        )
        is EtapeConnexion.ActivationMfa -> EcranActivationMfa(
            etat = etat,
            etape = etape,
            onRecharger = modele::chargerCleMfa,
            onConfirmer = modele::confirmerMfa,
            onAnnuler = modele::recommencer,
        )
        is EtapeConnexion.CodesSecours -> EcranCodesSecours(etat, etape.codes, modele::codesSecoursNotes)
        is EtapeConnexion.ChoixEtablissement -> EcranChoixEtablissement(
            etat = etat,
            etablissements = etape.etablissements,
            onChoisir = modele::choisir,
            onAnnuler = modele::recommencer,
        )
        is EtapeConnexion.MotDePasseOublie -> EcranMotDePasseOublie(
            etat = etat,
            envoye = etape.envoye,
            courriel = courriel,
            onCourriel = { courriel = it },
            onDemander = { modele.demanderReinitialisation(courriel) },
            onRetour = modele::recommencer,
        )
    }
}

/** Une feuille posée sur sa couverture, une seule question à la fois (direction artistique § 8). */
@Composable
private fun ColonneConnexion(
    titre: String,
    explication: String? = null,
    erreur: String? = null,
    largeur: Int = 360,
    contenu: @Composable ColumnScope.() -> Unit,
) = Column(
    Modifier
        .fillMaxSize()
        .background(Theme.couverture.fond)
        .safeDrawingPadding()
        .imePadding(),
    horizontalAlignment = Alignment.CenterHorizontally,
) {
    Row(
        Modifier
            .fillMaxWidth()
            .padding(horizontal = Espace.l, vertical = Espace.l),
        verticalAlignment = Alignment.CenterVertically,
        horizontalArrangement = Arrangement.spacedBy(Espace.m),
    ) {
        Image(
            painterResource(R.drawable.logo),
            contentDescription = null,
            modifier = Modifier.size(40.dp),
        )
        Text(
            "SaaS Établissement",
            style = MaterialTheme.typography.titleMedium,
            color = Theme.couverture.encre,
            modifier = Modifier.weight(1f),
        )
        // Décor : en grand texte, sa place revient au nom, qui se couperait sinon au milieu d'un mot.
        if (LocalDensity.current.fontScale < 1.3f) Cahiers(Modifier.size(width = 88.dp, height = 64.dp))
    }
    Box(
        Modifier
            .weight(1f)
            .widthIn(max = 640.dp)
            .fillMaxWidth()
            .clip(MaterialTheme.shapes.extraLarge)
            .background(MaterialTheme.colorScheme.background)
            .verticalScroll(rememberScrollState())
            .padding(horizontal = Espace.l, vertical = Espace.xxl),
        contentAlignment = Alignment.TopCenter,
    ) {
        Column(Modifier.widthIn(max = largeur.dp).fillMaxWidth()) {
            Text(
                text = titre,
                style = MaterialTheme.typography.headlineSmall,
                modifier = Modifier.semantics { heading() },
            )
            if (explication != null) {
                Spacer(Modifier.height(Espace.s))
                Explication(explication)
            }
            Spacer(Modifier.height(Espace.xl))
            if (erreur != null) {
                MessageFormulaire(erreur)
                Spacer(Modifier.height(Espace.l))
            }
            contenu()
        }
    }
}

/** Trois cahiers sous leurs protège-cahiers, dessinés ici : l'idée de toute l'interface. */
@Composable
private fun Cahiers(modifier: Modifier = Modifier) {
    val palette = Theme.palette
    Canvas(modifier) {
        val taille = Size(size.width * 0.5f, size.height * 0.9f)
        val arrondi = CornerRadius(8.dp.toPx())
        listOf(Aplat.Beurre to -12f, Aplat.Rose to 0f, Aplat.Lilas to 12f).forEachIndexed { rang, (aplat, angle) ->
            val teinte = palette.teinte(aplat)
            val coin = Offset(size.width * 0.25f * rang, size.height * 0.05f)
            rotate(angle, pivot = Offset(coin.x + taille.width / 2, coin.y + taille.height / 2)) {
                drawRoundRect(teinte.fond, coin, taille, arrondi)
                // L'étiquette, avec ses deux lignes d'écriture.
                val etiquette = Offset(coin.x + taille.width * 0.2f, coin.y + taille.height * 0.2f)
                drawRoundRect(palette.fond, etiquette, Size(taille.width * 0.6f, taille.height * 0.28f), CornerRadius(3.dp.toPx()))
                for (ligne in 1..2) {
                    val y = etiquette.y + taille.height * 0.28f * ligne / 3
                    drawLine(
                        teinte.encre,
                        Offset(etiquette.x + taille.width * 0.08f, y),
                        Offset(etiquette.x + taille.width * (if (ligne == 1) 0.52f else 0.36f), y),
                        strokeWidth = 1.5.dp.toPx(),
                    )
                }
            }
        }
    }
}

@Composable
private fun EcranIdentifiants(
    etat: EtatConnexion,
    session: EtatSession.Fermee,
    messageEnAttente: Boolean,
    courriel: String,
    onCourriel: (String) -> Unit,
    onConnecter: (String) -> Unit,
    onOubli: () -> Unit,
) {
    var motDePasse by remember { mutableStateOf("") }
    val focus = LocalFocusManager.current
    val valider = {
        focus.clearFocus()
        onConnecter(motDePasse)
    }
    ColonneConnexion(titre = "Se connecter", erreur = etat.erreur?.texte) {
        if (session.interrompue && etat.erreur == null) {
            Bandeau("Votre session n'est plus valide. Connectez-vous à nouveau.", Ton.Alerte)
            Spacer(Modifier.height(Espace.l))
        }
        if (messageEnAttente && etat.erreur == null) {
            Bandeau("Votre message s'ouvrira après la connexion.", Ton.Info, icone = R.drawable.ic_notifications)
            Spacer(Modifier.height(Espace.l))
        }
        session.saisies?.let {
            Bandeau(
                "${Formats.compter(it.nombre, "saisie")} de ${it.courrielMasque} " +
                    "à envoyer. Reconnectez-vous avec ce compte : un autre compte les effacerait.",
                Ton.Info,
            )
            Spacer(Modifier.height(Espace.l))
        }
        Champ(
            libelle = "Adresse e-mail",
            valeur = courriel,
            onChange = onCourriel,
            clavier = KeyboardType.Email,
            remplissage = ContentType.Username + ContentType.EmailAddress,
            actif = !etat.enCours,
        )
        Spacer(Modifier.height(Espace.s))
        Champ(
            libelle = "Mot de passe",
            valeur = motDePasse,
            onChange = { motDePasse = it },
            secret = true,
            action = ImeAction.Done,
            onAction = valider,
            remplissage = ContentType.Password,
            actif = !etat.enCours,
        )
        Spacer(Modifier.height(Espace.l))
        BoutonPrincipal("Se connecter", valider, enCours = etat.enCours, texteEnCours = "Connexion…")
        Spacer(Modifier.height(Espace.s))
        TextButton(onClick = onOubli, enabled = !etat.enCours) { Text("Mot de passe oublié ?") }
        Spacer(Modifier.height(Espace.xl))
        Explication("Parent d'élève : demandez votre invitation à l'école.")
    }
}

@Composable
private fun EcranSecondFacteur(
    etat: EtatConnexion,
    codeSecours: Boolean,
    onVerifier: (String) -> Unit,
    onBasculer: () -> Unit,
    onAnnuler: () -> Unit,
) {
    var code by remember(codeSecours) { mutableStateOf("") }
    ColonneConnexion(
        titre = "Vérification en deux étapes",
        explication = if (codeSecours) {
            "Saisissez l'un de vos codes de secours. Chaque code ne sert qu'une fois."
        } else {
            "Saisissez le code à 6 chiffres affiché par votre application d'authentification."
        },
        erreur = etat.erreur?.texte,
    ) {
        Champ(
            libelle = if (codeSecours) "Code de secours" else "Code à 6 chiffres",
            valeur = code,
            onChange = { code = if (codeSecours) it.take(16) else it.filter(Char::isDigit).take(6) },
            clavier = if (codeSecours) KeyboardType.Ascii else KeyboardType.NumberPassword,
            action = ImeAction.Done,
            onAction = { onVerifier(code) },
            remplissage = if (codeSecours) null else ContentType.SmsOtpCode,
            actif = !etat.enCours,
        )
        Spacer(Modifier.height(Espace.l))
        BoutonPrincipal(
            texte = "Vérifier le code",
            onClick = { onVerifier(code) },
            enCours = etat.enCours,
            texteEnCours = "Vérification…",
        )
        Spacer(Modifier.height(Espace.s))
        TextButton(onClick = onBasculer, enabled = !etat.enCours) {
            Text(if (codeSecours) "Utiliser l'application d'authentification" else "Utiliser un code de secours")
        }
        TextButton(onClick = onAnnuler, enabled = !etat.enCours) { Text("Changer de compte") }
    }
}

@Composable
internal fun EcranActivationMfa(
    etat: EtatConnexion,
    etape: EtapeConnexion.ActivationMfa,
    onRecharger: () -> Unit,
    onConfirmer: (String) -> Unit,
    onAnnuler: () -> Unit,
) {
    val contexte = LocalContext.current
    var code by remember { mutableStateOf("") }
    var sansApplication by remember { mutableStateOf(false) }
    ColonneConnexion(
        titre = "Protéger votre compte",
        explication = "Votre rôle exige une vérification en deux étapes. Ajoutez ce compte à une " +
            "application d'authentification, puis saisissez le code qu'elle affiche.",
        erreur = etat.erreur?.texte,
    ) {
        val cle = etape.cle
        if (cle == null) {
            if (!etat.enCours) BoutonPrincipal("Obtenir la clé", onRecharger)
        } else {
            TextButton(
                onClick = {
                    sansApplication = try {
                        contexte.startActivity(Intent(Intent.ACTION_VIEW, cle.uri.toUri()))
                        false
                    } catch (_: ActivityNotFoundException) {
                        true
                    }
                },
            ) { Text("Ouvrir l'application d'authentification") }
            if (sansApplication) {
                Explication(
                    "Aucune application d'authentification n'est installée. Installez-en une, " +
                        "puis saisissez-y la clé ci-dessous.",
                )
            }
            AutreTelephone(cle.uri)
            Spacer(Modifier.height(Espace.l))
            Text("Clé à saisir manuellement", style = MaterialTheme.typography.labelLarge)
            SelectionContainer {
                Text(
                    text = cle.cleManuelle.chunked(4).joinToString(" "),
                    style = MaterialTheme.typography.bodyLarge,
                    fontFamily = FontFamily.Monospace,
                )
            }
            Spacer(Modifier.height(Espace.l))
            Champ(
                libelle = "Code à 6 chiffres",
                valeur = code,
                onChange = { code = it.filter(Char::isDigit).take(6) },
                clavier = KeyboardType.NumberPassword,
                action = ImeAction.Done,
                onAction = { onConfirmer(code) },
                actif = !etat.enCours,
            )
            Spacer(Modifier.height(Espace.l))
            BoutonPrincipal(
                texte = "Activer la vérification",
                onClick = { onConfirmer(code) },
                enCours = etat.enCours,
                texteEnCours = "Activation…",
            )
        }
        Spacer(Modifier.height(Espace.s))
        TextButton(onClick = onAnnuler, enabled = !etat.enCours) { Text("Annuler la connexion") }
    }
}

/** Code à scanner, pour qui a son application d'authentification sur un autre téléphone. */
@Composable
private fun AutreTelephone(uri: String) {
    val code = remember(uri) { CodeQr.de(uri) } ?: return
    var affiche by rememberSaveable { mutableStateOf(false) }
    TextButton(onClick = { affiche = !affiche }) {
        Text(if (affiche) "Masquer le code QR" else "Utiliser un autre téléphone")
    }
    if (!affiche) return
    Explication("Scannez ce code avec l'application d'authentification de l'autre téléphone.")
    Canvas(
        Modifier
            .padding(vertical = Espace.s)
            .size(232.dp)
            .background(Color.White)
            .semantics { contentDescription = "Code QR d'activation" },
    ) {
        // Quatre modules blancs autour, et des modules en pixels entiers : sans quoi un lecteur hésite.
        val module = floor(size.minDimension / (code.taille + 8))
        val marge = (size.minDimension - module * code.taille) / 2
        for (y in 0 until code.taille) {
            for (x in 0 until code.taille) {
                if (code.noir(x, y)) drawRect(Color.Black, Offset(marge + x * module, marge + y * module), Size(module, module))
            }
        }
    }
}

@Composable
internal fun EcranCodesSecours(etat: EtatConnexion, codes: List<String>, onContinuer: () -> Unit) {
    val contexte = LocalContext.current
    var suite by remember { mutableStateOf<Pair<String, Ton>?>(null) }
    // La personne choisit où ranger ce fichier : l'application n'en garde aucune copie.
    val enregistrer = rememberLauncherForActivityResult(ActivityResultContracts.CreateDocument("text/plain")) { adresse ->
        if (adresse != null) {
            suite = if (ecrire(contexte, adresse, texteCodesSecours(codes))) {
                "Vos codes sont enregistrés dans le fichier choisi." to Ton.Succes
            } else {
                "Le fichier n'a pas pu être écrit. Notez vos codes, ou partagez-les." to Ton.Danger
            }
        }
    }
    ColonneConnexion(
        titre = "Vos codes de secours",
        explication = "Notez-les maintenant et gardez-les en lieu sûr : ils ne seront plus affichés. " +
            "Chacun permet de vous connecter une fois si vous perdez votre téléphone.",
        erreur = etat.erreur?.texte,
    ) {
        SelectionContainer {
            Column(verticalArrangement = Arrangement.spacedBy(Espace.s)) {
                codes.forEach {
                    Text(it, style = MaterialTheme.typography.bodyLarge, fontFamily = FontFamily.Monospace)
                }
            }
        }
        Spacer(Modifier.height(Espace.l))
        suite?.let { (texte, ton) -> Bandeau(texte, ton) }
        FlowRow(horizontalArrangement = Arrangement.spacedBy(Espace.s)) {
            TextButton(
                onClick = {
                    try {
                        enregistrer.launch("codes-de-secours.txt")
                    } catch (_: ActivityNotFoundException) {
                        suite = "Ce téléphone ne permet pas de choisir un fichier. Partagez vos codes, ou notez-les." to Ton.Alerte
                    }
                },
            ) { Text("Enregistrer dans un fichier") }
            TextButton(
                onClick = {
                    val envoi = Intent(Intent.ACTION_SEND)
                        .setType("text/plain")
                        .putExtra(Intent.EXTRA_TEXT, texteCodesSecours(codes))
                    contexte.startActivity(Intent.createChooser(envoi, null))
                },
            ) { Text("Partager") }
        }
        Spacer(Modifier.height(Espace.l))
        BoutonPrincipal(
            texte = "J'ai noté mes codes",
            onClick = onContinuer,
            enCours = etat.enCours,
            texteEnCours = "Ouverture…",
        )
    }
}

internal fun texteCodesSecours(codes: List<String>): String =
    "Codes de secours SaaS Établissement. Chacun ne sert qu'une fois.\n\n" + codes.joinToString("\n")

private fun ecrire(contexte: Context, adresse: Uri, texte: String): Boolean = try {
    contexte.contentResolver.openOutputStream(adresse)?.use { it.write(texte.toByteArray()) } != null
} catch (_: IOException) {
    false
} catch (_: SecurityException) {
    false
}

@Composable
private fun EcranChoixEtablissement(
    etat: EtatConnexion,
    etablissements: List<Etablissement>,
    onChoisir: (Etablissement) -> Unit,
    onAnnuler: () -> Unit,
) = ColonneConnexion(
    titre = "Choisissez votre établissement",
    erreur = etat.erreur?.texte,
    largeur = 440,
) {
    etablissements.forEachIndexed { index, etablissement ->
        if (index > 0) Separateur()
        Ligne(
            titre = etablissement.nom,
            icone = R.drawable.ic_etablissement,
            onClick = if (etat.enCours) null else ({ onChoisir(etablissement) }),
        )
    }
    if (etat.enCours) {
        Explication(
            "Ouverture de l'établissement…",
            Modifier
                .padding(Espace.l)
                .semantics { liveRegion = LiveRegionMode.Polite },
        )
    }
    Spacer(Modifier.height(Espace.l))
    TextButton(onClick = onAnnuler, enabled = !etat.enCours) { Text("Se déconnecter") }
}

@Composable
private fun EcranMotDePasseOublie(
    etat: EtatConnexion,
    envoye: Boolean,
    courriel: String,
    onCourriel: (String) -> Unit,
    onDemander: () -> Unit,
    onRetour: () -> Unit,
) = ColonneConnexion(
    titre = "Mot de passe oublié",
    explication = if (envoye) {
        "Si un compte correspond à cette adresse, un e-mail vient d'être envoyé. Ouvrez le lien " +
            "qu'il contient pour choisir un nouveau mot de passe. Il est valable une heure."
    } else {
        "Indiquez l'adresse e-mail de votre compte. Vous recevrez un lien pour choisir un nouveau mot de passe."
    },
    erreur = etat.erreur?.texte,
) {
    if (envoye) {
        BoutonPrincipal("Revenir à la connexion", onRetour)
    } else {
        Champ(
            libelle = "Adresse e-mail",
            valeur = courriel,
            onChange = onCourriel,
            clavier = KeyboardType.Email,
            action = ImeAction.Done,
            onAction = onDemander,
            remplissage = ContentType.EmailAddress,
            actif = !etat.enCours,
        )
        Spacer(Modifier.height(Espace.l))
        BoutonPrincipal("Envoyer le lien", onDemander, enCours = etat.enCours, texteEnCours = "Envoi…")
        Spacer(Modifier.height(Espace.s))
        TextButton(onClick = onRetour, enabled = !etat.enCours) { Text("Revenir à la connexion") }
    }
}

@Preview(showBackground = true, widthDp = 360, heightDp = 720)
@Composable
private fun ApercuIdentifiants() = SaasEtablissementTheme(sombre = false) {
    EcranIdentifiants(EtatConnexion(), EtatSession.Fermee(), false, "", {}, {}, {})
}
