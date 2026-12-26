package rdc.saasetablissement.app.data.reseau

/** Message prêt à afficher : ce qui s'est passé, quoi faire, et la référence de support. */
data class MessageErreur(
    val titre: String,
    val texte: String,
    val reference: String? = null,
    val horsLigne: Boolean = false,
)

/**
 * Traduit les codes stables de l'API en messages français (architecture § 12.4).
 * Le champ `message` du serveur n'est jamais affiché tel quel.
 */
fun ErreurApi.enMessage(): MessageErreur = when (this) {
    is ErreurApi.Injoignable -> MessageErreur(
        titre = "Connexion impossible",
        texte = "Le serveur est injoignable. Vérifiez votre connexion Internet, puis réessayez.",
        horsLigne = true,
    )
    is ErreurApi.ServeurEnPanne -> MessageErreur(
        titre = "Service momentanément indisponible",
        texte = "L'action n'a pas pu aboutir. Réessayez dans quelques instants.",
        reference = reference,
    )
    is ErreurApi.ReponseIllisible -> MessageErreur(
        titre = "Réponse inattendue",
        texte = "Cette version de l'application ne comprend pas la réponse du serveur. " +
            "Mettez l'application à jour.",
    )
    is ErreurApi.SessionTerminee -> MessageErreur(
        titre = "Session terminée",
        texte = "Votre session n'est plus valide. Connectez-vous à nouveau.",
    )
    is ErreurApi.Refus -> enMessageDeRefus()
}

private fun ErreurApi.Refus.enMessageDeRefus(): MessageErreur {
    val (titre, texte) = MESSAGES[code] ?: messageParStatut(statut)
    val complet = when {
        statut == 429 -> attendreSecondes?.let { "Trop de tentatives. Réessayez dans ${dureeLisible(it)}." } ?: texte
        details.isNotEmpty() && code in CODES_DETAILLES -> details.joinToString("\n") { libelleDetail(it) }
        else -> texte
    }
    // La référence n'aide le support que sur un refus que l'utilisateur ne peut pas corriger.
    val utile = code !in MESSAGES || statut == 403
    return MessageErreur(titre, complet, reference.takeIf { utile })
}

/** Les détails de validation arrivent sous la forme « champ : explication ». */
internal fun libelleDetail(detail: String): String {
    val separateur = detail.indexOf(" : ")
    val champ = if (separateur > 0) detail.substring(0, separateur) else return detail
    return if (champ.all { it.isLowerCase() || it.isDigit() || it in "_.[]" }) {
        detail.substring(separateur + 3)
    } else {
        detail
    }
}

internal fun dureeLisible(secondes: Int): String = when {
    secondes <= 1 -> "une seconde"
    secondes < 60 -> "$secondes secondes"
    secondes < 120 -> "une minute"
    else -> "${(secondes + 59) / 60} minutes"
}

private val CODES_DETAILLES = setOf("VALIDATION_ERROR", "PASSWORD_POLICY_VIOLATION")

private fun messageParStatut(statut: Int): Pair<String, String> = when (statut) {
    400, 422 -> "Saisie refusée" to "Certaines informations sont incorrectes. Vérifiez-les puis réessayez."
    401 -> "Session terminée" to "Votre session n'est plus valide. Connectez-vous à nouveau."
    403 -> "Accès refusé" to "Votre rôle ne permet pas cette action. Contactez la direction."
    404 -> "Introuvable" to "Cet élément n'existe pas ou n'est plus accessible."
    409 -> "Modification concurrente" to "Cet élément a changé entre-temps. Actualisez puis réessayez."
    410 -> "Lien expiré" to "Ce lien n'est plus valable. Demandez-en un nouveau."
    413 -> "Envoi trop volumineux" to "Le contenu envoyé dépasse la taille autorisée."
    429 -> "Trop de tentatives" to "Patientez quelques instants avant de réessayer."
    else -> "Action impossible" to "L'action n'a pas pu aboutir. Réessayez."
}

private val MESSAGES: Map<String, Pair<String, String>> = mapOf(
    "INVALID_CREDENTIALS" to ("Connexion refusée" to "Adresse e-mail ou mot de passe incorrect."),
    "ACCOUNT_DISABLED" to ("Compte désactivé" to "Ce compte est désactivé. Contactez votre établissement."),
    "NO_ACTIVE_MEMBERSHIP" to
        ("Aucun établissement" to "Aucun établissement actif n'est associé à ce compte. Contactez votre établissement."),
    "TENANT_INACTIVE" to
        ("Établissement suspendu" to "Cet établissement n'est pas actif. Contactez sa direction."),
    "TENANT_NOT_AUTHORIZED" to
        ("Accès refusé" to "Vous n'êtes pas autorisé à accéder à cet établissement."),
    "TOO_MANY_ATTEMPTS" to ("Trop de tentatives" to "Patientez quelques instants avant de réessayer."),
    "TOO_MANY_REQUESTS" to ("Trop de demandes" to "Patientez quelques instants avant de réessayer."),
    "SELECTION_TICKET_INVALID" to ("Sélection expirée" to "Votre sélection a expiré. Reconnectez-vous."),
    "SESSION_INVALID" to ("Session terminée" to "Votre session n'est plus valide. Connectez-vous à nouveau."),
    "SESSION_NOT_FOUND" to ("Session introuvable" to "Cette session n'existe plus."),
    "MFA_CODE_INVALID" to ("Code refusé" to "Le code est invalide ou expiré. Vérifiez l'heure de votre téléphone et réessayez."),
    "MFA_TICKET_INVALID" to ("Vérification expirée" to "Votre vérification a expiré. Recommencez la connexion."),
    "MFA_ENROLLMENT_TICKET_INVALID" to
        ("Vérification expirée" to "Le délai de configuration est dépassé. Recommencez la connexion."),
    "MFA_ENROLLMENT_NOT_FOUND" to
        ("Configuration introuvable" to "Recommencez la configuration de la double authentification."),
    "MFA_ENROLLMENT_FAILED" to
        ("Configuration impossible" to "La double authentification n'a pas pu être activée. Réessayez."),
    "MFA_ALREADY_ENABLED" to
        ("Déjà active" to "La double authentification est déjà active sur ce compte. Reconnectez-vous."),
    "MFA_NOT_ENABLED" to
        ("Double authentification inactive" to "Confirmez votre identité avec votre mot de passe."),
    "MFA_UNAVAILABLE" to
        ("Double authentification indisponible" to "Le service de vérification est indisponible. Contactez votre établissement."),
    "STEP_UP_FAILED" to ("Confirmation refusée" to "Votre identité n'a pas pu être confirmée."),
    "STEP_UP_REQUIRED" to ("Confirmation requise" to "Cette action nécessite une confirmation de votre identité."),
    "CURRENT_PASSWORD_INVALID" to
        ("Mot de passe refusé" to "Ce n'est pas votre mot de passe actuel."),
    "PASSWORD_UNCHANGED" to
        ("Mot de passe refusé" to "Choisissez un mot de passe différent de l'actuel."),
    "PASSWORD_POLICY_VIOLATION" to ("Mot de passe refusé" to "Le mot de passe ne respecte pas les règles de sécurité."),
    "PASSWORD_RESET_TOKEN_INVALID" to
        ("Lien invalide" to "Ce lien de réinitialisation est invalide ou a déjà été utilisé."),
    "PASSWORD_RESET_TOKEN_EXPIRED" to
        ("Lien expiré" to "Ce lien de réinitialisation a expiré. Demandez-en un nouveau."),
    "VALIDATION_ERROR" to ("Saisie refusée" to "Certaines informations sont incorrectes. Vérifiez-les puis réessayez."),
    "FORBIDDEN" to ("Accès refusé" to "Votre rôle ne permet pas cette action. Contactez la direction."),
    // Présences, notes et synchronisation.
    "NO_ACTIVE_YEAR" to
        ("Aucune année active" to "Aucune année scolaire n'est active. Contactez la direction."),
    "ACADEMIC_YEAR_NOT_ACTIVE" to
        ("Année clôturée" to "L'année scolaire de cette classe n'est plus active."),
    "CLASS_ARCHIVED" to ("Classe archivée" to "Cette classe est archivée et ne se modifie plus."),
    "ATTENDANCE_DATE_FUTURE" to
        ("Date refusée" to "L'appel ne peut pas être fait pour une date future."),
    "ATTENDANCE_DATE_OUT_OF_YEAR" to
        ("Date refusée" to "Cette date est en dehors de l'année scolaire."),
    "ATTENDANCE_PERIOD_CLOSED" to
        ("Période clôturée" to "La période est clôturée. Demandez la correction à la direction."),
    "ATTENDANCE_SESSION_LOCKED" to
        ("Appel verrouillé" to "Cet appel est verrouillé. Demandez la correction à la direction."),
    "ATTENDANCE_INCOMPLETE" to
        ("Appel incomplet" to "Des élèves n'ont pas de statut. Rouvrez l'appel pour le compléter."),
    "ENROLLMENT_NOT_IN_CLASS" to
        ("Élève absent de la classe" to "Cet élève n'est plus inscrit dans cette classe."),
    "GRADE_PERIOD_LOCKED" to
        ("Période clôturée" to "Cette période est clôturée. Demandez une réouverture à la direction."),
    "MARK_OUT_OF_RANGE" to ("Note refusée" to "La note dépasse le maximum de l'évaluation."),
    "MARK_ALREADY_PUBLISHED" to
        ("Note publiée" to "La note est déjà publiée. Demandez une correction à la direction."),
    "MUTATION_ID_REUSED" to
        ("Envoi déjà traité" to "Cet envoi a déjà été traité avec une autre valeur. Saisissez-la à nouveau."),
    "UNKNOWN_MUTATION" to
        ("Saisie non reconnue" to "Le serveur ne reconnaît pas cette saisie. Mettez l'application à jour."),
    "JUSTIFICATION_ALREADY_REVIEWED" to
        ("Déjà traité" to "Une décision est déjà enregistrée pour ce justificatif."),
    "NOTIFICATION_MANDATORY" to
        ("Réglage imposé" to "Cette information est obligatoire : elle ne se désactive pas."),
    "NOTIFICATION_OTHER_SCHOOL" to
        ("Autre établissement" to "Ce message vient d'un autre de vos établissements. Ouvrez-le pour le lire."),
    "MODULE_NOT_SUBSCRIBED" to
        ("Rubrique fermée" to "L'abonnement de l'école ne comprend pas cette rubrique. Contactez la direction."),
    "REPORTCARD_ALTERED" to
        ("Bulletin non délivré" to "Ce bulletin ne correspond plus à l'original. Prévenez l'administration de l'école."),
    "PAYSLIP_INTEGRITY" to
        ("Fiche non délivrée" to "Cette fiche ne correspond plus à l'original. Prévenez l'administration de l'école."),
    "DOWNLOAD_LINK_EXPIRED" to
        ("Lien expiré" to "Le document n'a pas pu être téléchargé à temps. Réessayez."),
    // Documents partagés. Le code DOCUMENT_LINK_REFUSED vient de l'application : le stockage refuse l'adresse.
    "DOCUMENT_LINK_REFUSED" to
        ("Document indisponible" to "Le lien de téléchargement n'est plus valable. Réessayez pour en obtenir un nouveau."),
    "DOCUMENT_NOT_UPLOADED" to
        ("Document incomplet" to "L'école n'a pas terminé l'envoi de ce document."),
    "DOCUMENT_SCAN_PENDING" to
        ("Contrôle en cours" to "Ce document est en cours d'analyse. Réessayez dans quelques minutes."),
    "DOCUMENT_SCAN_UNAVAILABLE" to
        ("Contrôle indisponible" to "Ce document n'a pas encore pu être analysé. Réessayez plus tard."),
    "DOCUMENT_QUARANTINED" to
        ("Document bloqué" to "L'analyse de ce document l'a jugé dangereux. Signalez-le à l'école."),
    // Document déposé depuis le téléphone.
    "UPLOAD_MISSING" to
        ("Envoi incomplet" to "Le fichier n'est pas arrivé en entier. Reprenez l'envoi."),
    "FILE_SIZE_MISMATCH" to
        ("Fichier refusé" to "Le fichier est arrivé incomplet. Choisissez-le de nouveau, puis renvoyez-le."),
    "FILE_TYPE_MISMATCH" to
        ("Fichier refusé" to "Le contenu de ce fichier n'est ni un PDF, ni une image. Choisissez-en un autre."),
    "TOO_MANY_UPLOADS" to
        ("Trop d'envois" to "Trop d'envois sont en cours sur votre compte. Réessayez dans quelques minutes."),
    "DOCUMENT_SCAN_NOT_FAILED" to
        ("Analyse déjà relancée" to "L'analyse de ce document est déjà en cours."),
    "NOT_FOUND" to ("Introuvable" to "Cet élément n'existe pas ou n'est plus accessible."),
    "VERSION_CONFLICT" to
        ("Modification concurrente" to "Cet élément a été modifié entre-temps. Actualisez avant de réessayer."),
    "ALREADY_EXISTS" to ("Déjà enregistré" to "Cet élément existe déjà."),
    "REFERENCE_CONFLICT" to
        ("Action impossible" to "Cet élément est lié à d'autres données, ou l'une d'elles n'existe plus."),
    "RULE_VIOLATION" to
        ("Saisie refusée" to "Ces informations ne respectent pas une règle de l'établissement."),
    "OVERLAP" to ("Chevauchement" to "Cette période ou ce créneau en chevauche un autre."),
    "CONCURRENT_UPDATE" to
        ("Opération en cours" to "Une autre opération est en cours sur ces données. Réessayez."),
    "IDEMPOTENCY_KEY_REUSED" to
        ("Envoi déjà traité" to "Cet envoi a déjà été traité avec un autre contenu."),
    "PAYLOAD_TOO_LARGE" to ("Envoi trop volumineux" to "Le contenu envoyé dépasse la taille autorisée."),
    "REQUEST_TIMEOUT" to ("Délai dépassé" to "Le serveur a mis trop de temps à répondre. Réessayez."),
)
