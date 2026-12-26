package rdc.saasetablissement.app.domain.navigation

import rdc.saasetablissement.app.domain.modele.ProfilSession

/** Point de vue adopté dans l'application ; un même compte peut en avoir plusieurs. */
enum class Espace(val libelle: String) {
    Enseignant("Enseignant"),
    Parent("Parent"),
    Eleve("Élève"),
    Surveillant("Surveillance"),
    Direction("Direction"),
    Consultation("Consultation"),
}

enum class Onglet(val libelle: String) {
    Accueil("Accueil"),
    Classes("Classes"),
    Presences("Présences"),
    Notes("Notes"),
    Eleves("Élèves"),
    Enfants("Enfants"),
    Paiements("Paiements"),
    Documents("Documents"),
    Notifications("Notifications"),
    Profil("Profil"),
    Plus("Plus"),
}

/**
 * Espaces ouverts au compte, du plus fréquent sur mobile au plus général. Les
 * droits viennent du serveur (`GET /api/v1/me`), qui les revérifie à chaque appel :
 * ce calcul ne décide que de l'affichage.
 */
fun espacesDe(profil: ProfilSession): List<Espace> = buildList {
    val roles = profil.roles.toSet()
    if (profil.enseignantId != null || "ENSEIGNANT" in roles) add(Espace.Enseignant)
    if (profil.proprietaire || roles.any { it in ROLES_DIRECTION }) add(Espace.Direction)
    if (roles.any { it in ROLES_SURVEILLANCE }) add(Espace.Surveillant)
    // Ces deux espaces ne lisent que le module Famille.
    if (profil.souscrit("family")) {
        if (profil.tuteurId != null || "PARENT" in roles) add(Espace.Parent)
        if (profil.eleveId != null || "ELEVE" in roles) add(Espace.Eleve)
    }
    // Un comptable dont l'enfant est inscrit ici garde de quoi travailler, à côté de l'espace des familles.
    val equipe = any { it != Espace.Parent && it != Espace.Eleve }
    if (isEmpty() || (!equipe && profil.estDuPersonnel)) add(Espace.Consultation)
}

/**
 * Onglets d'un espace : cinq au plus, uniquement ceux que l'application sait
 * faire, que les permissions du compte autorisent (ux-design § 5.3) et que
 * l'abonnement de l'école comprend. [modules] nul : abonnement inconnu.
 */
fun ongletsDe(espace: Espace, permissions: Set<String>, modules: Set<String>? = null): List<Onglet> {
    val souhaites = when (espace) {
        Espace.Enseignant ->
            listOf(Onglet.Accueil, Onglet.Classes, Onglet.Presences, Onglet.Notes, Onglet.Plus)
        Espace.Parent ->
            listOf(Onglet.Accueil, Onglet.Enfants, Onglet.Paiements, Onglet.Notifications, Onglet.Profil)
        Espace.Eleve ->
            listOf(Onglet.Accueil, Onglet.Notes, Onglet.Documents, Onglet.Notifications, Onglet.Profil)
        Espace.Surveillant ->
            listOf(Onglet.Presences, Onglet.Classes, Onglet.Notifications, Onglet.Profil)
        Espace.Direction ->
            listOf(Onglet.Presences, Onglet.Classes, Onglet.Eleves, Onglet.Notifications, Onglet.Plus)
        // Ces rôles travaillent sur le site : l'accueil le dit, au lieu de rester vide.
        Espace.Consultation -> listOf(Onglet.Accueil, Onglet.Classes, Onglet.Notifications, Onglet.Profil)
    }
    return souhaites.filter { onglet ->
        // Un élève lit son propre dossier : l'accès y tient à son compte, pas à une permission.
        val permis = espace == Espace.Eleve || PERMISSIONS[onglet]?.let { it in permissions } ?: true
        val souscrit = modules == null || MODULES[onglet]?.let { it in modules } ?: true
        permis && souscrit
    }
}

/** Un rôle propre à l'école peut traiter les justificatifs sans avoir d'onglet Présences : son profil y mène. */
fun justificatifsDepuisLeProfil(profil: ProfilSession): Boolean = profil.traiteJustificatifs &&
    espacesDe(profil).none { Onglet.Presences in ongletsDe(it, profil.permissions, profil.modules) }

/** La semaine d'un enseignant ou d'une salle sert à qui organise l'école, pas à chaque collègue. */
fun consulteHoraires(profil: ProfilSession, espace: Espace): Boolean =
    profil.litHoraires && (espace == Espace.Direction || espace == Espace.Surveillant)

/** L'espace mémorisé reste actif tant que le compte y a droit. */
fun espaceActif(espaces: List<Espace>, memorise: String?): Espace =
    espaces.firstOrNull { it.name == memorise } ?: espaces.first()

private val ROLES_DIRECTION = setOf("PROMOTEUR", "DIRECTEUR", "PREFET_ETUDES", "DIRECTEUR_ETUDES")
private val ROLES_SURVEILLANCE = setOf("SURVEILLANT", "DIRECTEUR_DISCIPLINES")

/**
 * Permission de lecture qui rend l'onglet utile. L'espace Parent n'en exige
 * aucune : l'accès y repose sur le lien vérifié avec l'enfant (contrats § 4.12).
 */
private val PERMISSIONS = mapOf(
    Onglet.Classes to "academic.class.read",
    Onglet.Presences to "attendance.read",
    Onglet.Notes to "grade.read",
    Onglet.Eleves to "student.read",
)

/** Module d'abonnement sans lequel le serveur refuserait l'écran. */
private val MODULES = mapOf(
    Onglet.Presences to "attendance",
    Onglet.Notes to "assessment",
    Onglet.Paiements to "finance",
    Onglet.Documents to "documents",
)
