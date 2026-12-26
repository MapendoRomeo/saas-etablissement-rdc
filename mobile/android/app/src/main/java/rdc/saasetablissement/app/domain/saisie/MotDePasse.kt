package rdc.saasetablissement.app.domain.saisie

/** Règles d'un mot de passe, les mêmes que sur le site ; le serveur reste seul juge. */
object PolitiqueMotDePasse {
    const val REGLE = "Au moins 12 caractères, avec au moins une lettre et un chiffre."

    /** Première règle non suivie ; nul si le mot de passe convient. */
    fun defaut(motDePasse: String): String? {
        // Même compte que le serveur : un caractère hors du plan de base n'y vaut qu'un.
        val longueur = motDePasse.codePointCount(0, motDePasse.length)
        return when {
            longueur < 12 -> "Il doit contenir au moins 12 caractères."
            longueur > 128 -> "Il ne doit pas dépasser 128 caractères."
            motDePasse.none(Char::isLetter) -> "Il doit contenir au moins une lettre."
            motDePasse.none { it in '0'..'9' } -> "Il doit contenir au moins un chiffre."
            else -> null
        }
    }
}
