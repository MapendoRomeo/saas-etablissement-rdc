import Foundation

/// Messages français attachés aux codes stables de l'API (architecture § 12.4) :
/// le texte renvoyé par le serveur n'est jamais affiché tel quel.
public enum MessagesErreur {
    /// Une notification désigne un écran que le compte n'ouvre plus.
    public static let accesPerdu =
        "Votre compte n’a plus accès à ce que montre cette notification. Si c’est une erreur, contactez l’école."

    public static func texte(_ erreur: Error) -> String {
        let api = ErreurApi.depuis(erreur)
        switch api {
        case .horsLigne:
            return "Vous êtes hors ligne. Vérifiez votre connexion puis réessayez."
        case .delaiDepasse:
            return "Le service met trop de temps à répondre. Réessayez dans un instant."
        case .annulee:
            return "L’action a été interrompue."
        case .sessionExpiree:
            return "Votre session a expiré. Connectez-vous à nouveau."
        case .reseau:
            return "La connexion au service a échoué. Vérifiez votre réseau puis réessayez."
        case .illisible(_, let reference):
            return inattendue(reference)
        case .refus(let refus):
            return texte(refus)
        }
    }

    public static func texte(_ refus: RefusApi) -> String {
        if refus.code == .tropDeTentatives {
            return "Trop de tentatives. Réessayez \(delai(refus.reessayerApres))."
        }
        if refus.code == .tropDeRequetes {
            return "Trop de demandes en peu de temps. Réessayez \(delai(refus.reessayerApres))."
        }
        // Ouvrir un appel se refuse pour les mêmes raisons que l'envoyer.
        if let message = parCode[refus.code] ?? MessagesSynchronisation.parCode[refus.code] { return message }
        switch refus.statut {
        case 403: return "Votre rôle ne permet pas cette action. Contactez la direction de l’établissement."
        case 404: return "Cette information est introuvable. Elle a peut-être été retirée."
        case 409: return "Cette information a été modifiée entre-temps. Actualisez puis réessayez."
        case 422: return "Certaines informations sont invalides. Vérifiez votre saisie."
        case 429: return "Trop de demandes en peu de temps. Réessayez \(delai(refus.reessayerApres))."
        case 503: return "Le service est momentanément indisponible. Réessayez dans quelques minutes."
        default: return inattendue(refus.reference)
        }
    }

    /// Détails de validation « champ : explication », débarrassés du nom technique du champ.
    public static func details(_ refus: RefusApi) -> [String] {
        refus.details.map { detail in
            guard let separateur = detail.range(of: " : ") else { return detail }
            let champ = detail[..<separateur.lowerBound]
            let estTechnique = champ.allSatisfy { $0.isASCII && ($0.isLetter || $0.isNumber || "_.[]".contains($0)) }
            return estTechnique ? String(detail[separateur.upperBound...]) : detail
        }
    }

    private static func inattendue(_ reference: String?) -> String {
        guard let reference, !reference.isEmpty else {
            return "L’action n’a pas pu aboutir. Réessayez dans un instant."
        }
        return "L’action n’a pas pu aboutir. Réessayez. Si le problème persiste, communiquez la référence \(reference)."
    }

    static func delai(_ secondes: Int?) -> String {
        guard let secondes, secondes > 0 else { return "dans quelques instants" }
        if secondes < 60 { return "dans " + Pluriel.texte(secondes, "seconde") }
        let minutes = Int((Double(secondes) / 60).rounded(.up))
        return "dans " + Pluriel.texte(minutes, "minute")
    }

    public static let parCode: [CodeErreur: String] = [
        "SESSION_INVALID": "Votre session a expiré. Connectez-vous à nouveau.",
        "INVALID_CREDENTIALS": "Adresse e-mail ou mot de passe incorrect.",
        "ACCOUNT_DISABLED": "Ce compte est désactivé. Contactez votre établissement pour réactiver votre accès.",
        "TENANT_INACTIVE": "Cet établissement n’est pas actif. Contactez-le pour connaître les modalités d’accès.",
        "NO_ACTIVE_MEMBERSHIP": "Aucun établissement actif n’est associé à ce compte. Contactez votre établissement.",
        "TENANT_NOT_AUTHORIZED": "Vous n’êtes pas autorisé à accéder à cet établissement.",
        "SELECTION_TICKET_INVALID": "Le choix de l’établissement a expiré. Connectez-vous à nouveau.",
        "MFA_TICKET_INVALID": "La vérification a expiré. Recommencez la connexion.",
        "MFA_CODE_INVALID": "Code de vérification invalide ou expiré.",
        "MFA_ENROLLMENT_TICKET_INVALID": "La configuration a expiré. Recommencez la connexion.",
        "MFA_ENROLLMENT_NOT_FOUND": "La configuration n’a pas été commencée. Reprenez depuis le début.",
        "MFA_ENROLLMENT_FAILED": "La configuration n’a pas pu être confirmée. Reprenez depuis le début.",
        "MFA_ALREADY_ENABLED": "La vérification en deux étapes est déjà active sur ce compte.",
        "MFA_NOT_ENABLED": "La vérification en deux étapes n’est pas active sur ce compte.",
        "MFA_FIRST_LOGIN_REQUIRED": "Reconnectez-vous d’abord avec un code de votre application d’authentification, puis réessayez.",
        "MFA_UNAVAILABLE": "La vérification en deux étapes est momentanément indisponible. Contactez votre établissement.",
        "STEP_UP_REQUIRED": "Cette action nécessite de confirmer votre identité.",
        "STEP_UP_FAILED": "Votre identité n’a pas pu être confirmée.",
        "SESSION_NOT_FOUND": "Cette session est introuvable. Elle a peut-être déjà été fermée.",
        "PASSWORD_RESET_TOKEN_INVALID": "Ce lien de réinitialisation est invalide ou a déjà été utilisé.",
        "PASSWORD_RESET_TOKEN_EXPIRED": "Ce lien de réinitialisation a expiré. Demandez un nouveau lien.",
        "PASSWORD_POLICY_VIOLATION": "Ce mot de passe ne respecte pas les règles de sécurité.",
        "PASSWORD_UNCHANGED": "Choisissez un mot de passe différent de l’actuel.",
        "CURRENT_PASSWORD_INVALID": "Ce n’est pas votre mot de passe actuel.",
        "VALIDATION_ERROR": "Certaines informations sont invalides. Vérifiez votre saisie.",
        "FORBIDDEN": "Votre rôle ne permet pas cette action. Contactez la direction de l’établissement.",
        "NOT_FOUND": "Cette information est introuvable. Elle a peut-être été retirée.",
        "NO_ACTIVE_YEAR": "Aucune année scolaire n’est active dans l’établissement.",
        "VERSION_CONFLICT": "Cette information a été modifiée entre-temps. Actualisez puis réessayez.",
        "SYNC_BUSY": "Le service est occupé. La synchronisation reprendra d’elle-même.",
        "STORAGE_UNAVAILABLE": "Les documents sont momentanément indisponibles. Réessayez plus tard.",
        "MODULE_NOT_SUBSCRIBED": "L’abonnement de l’école ne comprend pas cette rubrique. Contactez la direction.",
        "DOWNLOAD_LINK_EXPIRED": "Le document n’a pas pu être téléchargé à temps. Réessayez.",
        "DOCUMENT_NOT_UPLOADED": "L’école n’a pas terminé l’envoi de ce document.",
        "DOCUMENT_SCAN_PENDING": "Ce document est en cours d’analyse. Réessayez dans quelques minutes.",
        "DOCUMENT_SCAN_UNAVAILABLE": "Ce document n’a pas encore pu être analysé. Réessayez plus tard.",
        "DOCUMENT_QUARANTINED": "L’analyse de ce document l’a jugé dangereux. Signalez-le à l’école.",
        "DOCUMENT_SCAN_NOT_FAILED": "L’analyse de ce document a déjà repris. Actualisez la liste.",
        "SCANNER_UNAVAILABLE": "L’analyse des documents n’est pas en service. Le document reste bloqué.",
        "UPLOAD_MISSING": "Le fichier n’est pas arrivé jusqu’à l’école. Reprenez l’envoi.",
        "FILE_SIZE_MISMATCH": "Fichier refusé : il est arrivé incomplet. Choisissez-le à nouveau.",
        "FILE_TYPE_MISMATCH": "Fichier refusé : ce n’est ni un PDF, ni une image. Choisissez-en un autre.",
        "TOO_MANY_UPLOADS": "Trop d’envois sont restés en cours. Réessayez dans un quart d’heure.",
        "REPORTCARD_ALTERED": "Ce bulletin ne correspond plus à l’original. Prévenez l’administration de l’école.",
        "PAYSLIP_INTEGRITY": "Cette fiche ne correspond plus à l’original. Prévenez l’administration de l’école.",
        "JUSTIFICATION_ALREADY_REVIEWED": "Une décision est déjà enregistrée pour ce justificatif.",
        "NOTIFICATION_MANDATORY": "Cette information est obligatoire : elle ne se désactive pas.",
        "NOTIFICATION_OTHER_SCHOOL": "Cette notification vient d’un autre de vos établissements.",
        "REQUEST_TIMEOUT": "Le service met trop de temps à répondre. Réessayez dans un instant.",
        "PAYLOAD_TOO_LARGE": "L’envoi est trop volumineux.",
    ]
}

/// Raisons d'un refus de synchronisation, dites avec la suite à donner (ux-design § 12.2).
public enum MessagesSynchronisation {
    /// Seuls l'enseignant du cours, le titulaire de la classe et qui couvre toute la classe en font l'appel.
    public static let coursDUnCollegue = "Ce cours ne vous est pas affecté : vous pouvez lire son appel, pas le faire."

    /// - Parameter seance: appel concerné ; un cours se refuse pour une raison à lui.
    public static func refus(_ code: CodeErreur?, _ seance: SeanceAppel? = nil) -> String {
        guard let code else { return "Le serveur a refusé cette saisie." }
        if code == .interdit, seance?.moment == .cours { return coursDUnCollegue }
        if let message = parCode[code] { return message }
        return "Le serveur a refusé cette saisie (référence \(code.rawValue))."
    }

    static let parCode: [CodeErreur: String] = [
        "GRADE_PERIOD_LOCKED": "Cette période est clôturée. Demandez une réouverture à la direction.",
        "YEAR_CLOSED": "L’année scolaire est clôturée. Contactez la direction.",
        "ACADEMIC_YEAR_NOT_ACTIVE": "L’année scolaire n’est pas active. Contactez la direction.",
        "NO_ACTIVE_YEAR": "Aucune année scolaire n’est active dans l’établissement.",
        "MARK_OUT_OF_RANGE": "La note dépasse le maximum de l’évaluation.",
        "MARK_ALREADY_PUBLISHED": "Cette note est déjà publiée. Une correction motivée se fait depuis le site web.",
        "COURSE_INACTIVE": "Ce cours n’est plus actif.",
        "ATTENDANCE_SESSION_LOCKED": "Cet appel est verrouillé. Demandez une correction à la direction.",
        "ATTENDANCE_PERIOD_CLOSED": "La période de cet appel est clôturée. Contactez la direction.",
        "ATTENDANCE_DATE_FUTURE": "Un appel ne peut pas porter sur une date à venir. Vérifiez la date de l’appareil.",
        "ATTENDANCE_DATE_OUT_OF_YEAR": "Cette date est en dehors de l’année scolaire.",
        "ATTENDANCE_EMPTY_CLASS": "Aucun élève n’est inscrit dans cette classe à cette date.",
        "ATTENDANCE_INCOMPLETE": "Des élèves n’ont pas encore de statut dans cet appel.",
        .motifManquant: "L’appel venait d’être validé : dites pourquoi cette présence change, puis renvoyez-la.",
        "CLASS_ARCHIVED": "Cette classe est archivée.",
        "ENROLLMENT_NOT_IN_CLASS": "Cet élève n’est plus dans cette classe.",
        "VERSION_CONFLICT": "Cette valeur a été modifiée sur un autre appareil.",
        "FORBIDDEN": "Votre rôle ne permet pas cette saisie. Contactez la direction.",
        "NOT_FOUND": "Cet élève, cette classe ou cette évaluation ne vous est plus accessible.",
        "VALIDATION_ERROR": "Le serveur juge cette saisie invalide. Vérifiez la valeur.",
        "UNKNOWN_MUTATION": "Le serveur ne reconnaît pas ce type de saisie. Mettez l’application à jour.",
    ]
}
