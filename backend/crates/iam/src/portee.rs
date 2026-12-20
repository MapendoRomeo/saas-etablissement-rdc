//! Portées contextuelles des rôles personnalisés (US-03-03, FR-IAM-008,
//! FR-IAM-014, architecture § 7.3).
//!
//! Module pur (aucune I/O) partagé par l'API et les futures routes métier :
//! il définit les types de portée ciblables (`school`, `campus`,
//! `education_level`, `grade`, `section`, `class`), la cible d'une portée
//! ([`PorteeCible`]), les coordonnées d'une ressource ([`RessourcePortee`]) et
//! la décision d'autorisation [`autoriser`] :
//!
//! 1. l'acteur possède-t-il la permission demandée ?
//! 2. la portée couvre-t-elle la ressource visée ?
//!
//! Une liste de portées vide signifie « Établissement » : le rôle couvre tout
//! le tenant. Dès qu'au moins une portée existe, une ressource n'est couverte
//! que si l'une de ses coordonnées correspond à une cible : même type et,
//! lorsque la cible précise un identifiant, identifiant égal ; une cible sans
//! identifiant couvre toutes les entités de son type.

use uuid::Uuid;

/// Types de portée qu'un rôle personnalisé peut cibler (FR-IAM-008, AC1).
#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Hash)]
pub enum TypePortee {
    School,
    Campus,
    EducationLevel,
    Grade,
    Section,
    Class,
}

impl TypePortee {
    /// Tous les types de portée, dans l'ordre d'affichage des écrans.
    pub const TOUTES: &'static [TypePortee] = &[
        TypePortee::School,
        TypePortee::Campus,
        TypePortee::EducationLevel,
        TypePortee::Grade,
        TypePortee::Section,
        TypePortee::Class,
    ];

    /// Code stable du type, utilisé par l'API et la base.
    pub const fn as_str(self) -> &'static str {
        match self {
            TypePortee::School => "school",
            TypePortee::Campus => "campus",
            TypePortee::EducationLevel => "education_level",
            TypePortee::Grade => "grade",
            TypePortee::Section => "section",
            TypePortee::Class => "class",
        }
    }

    /// Analyse un code de type de portée ; `None` si inconnu.
    pub fn parse(valeur: &str) -> Option<Self> {
        Self::TOUTES
            .iter()
            .copied()
            .find(|type_portee| type_portee.as_str() == valeur)
    }

    /// Libellé français du type de portée.
    pub const fn libelle_fr(self) -> &'static str {
        match self {
            TypePortee::School => "École",
            TypePortee::Campus => "Campus",
            TypePortee::EducationLevel => "Niveau",
            TypePortee::Grade => "Grade",
            TypePortee::Section => "Section",
            TypePortee::Class => "Classe",
        }
    }
}

/// Cible de portée d'un rôle personnalisé : un type et, facultativement,
/// l'identifiant de l'entité visée (`None` = toutes les entités du type dans
/// le tenant).
#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Hash)]
pub struct PorteeCible {
    pub scope_type: TypePortee,
    pub scope_id: Option<Uuid>,
}

impl PorteeCible {
    /// Cible portant sur toutes les entités du type (`scope_id` absent).
    pub const fn du_type(scope_type: TypePortee) -> Self {
        Self {
            scope_type,
            scope_id: None,
        }
    }

    /// Cible portant sur une entité précise du type.
    pub const fn sur_entite(scope_type: TypePortee, scope_id: Uuid) -> Self {
        Self {
            scope_type,
            scope_id: Some(scope_id),
        }
    }
}

/// Coordonnées de portée d'une ressource métier (ex. une classe d'un campus,
/// d'un grade et d'une section).
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub struct RessourcePortee {
    pub school_id: Option<Uuid>,
    pub campus_id: Option<Uuid>,
    pub education_level_id: Option<Uuid>,
    pub grade_id: Option<Uuid>,
    pub section_id: Option<Uuid>,
    pub class_id: Option<Uuid>,
}

impl RessourcePortee {
    /// Coordonnée de la ressource pour le type demandé, si elle est renseignée.
    pub const fn coordonnee(&self, scope_type: TypePortee) -> Option<Uuid> {
        match scope_type {
            TypePortee::School => self.school_id,
            TypePortee::Campus => self.campus_id,
            TypePortee::EducationLevel => self.education_level_id,
            TypePortee::Grade => self.grade_id,
            TypePortee::Section => self.section_id,
            TypePortee::Class => self.class_id,
        }
    }
}

/// Motif de refus de la décision d'autorisation contextuelle.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Refus {
    /// L'acteur ne possède pas la permission demandée.
    PermissionManquante,
    /// La permission est détenue mais la ressource sort de la portée du rôle.
    HorsPortee,
}

/// Indique si une portée couvre une ressource (FR-IAM-014, architecture § 7.3).
///
/// Une portée vide (« Établissement ») couvre toute ressource du tenant. Une
/// portée restreinte couvre la ressource si une de ses cibles partage le type
/// d'une coordonnée renseignée de la ressource et, lorsque la cible porte un
/// identifiant, si cet identifiant est celui de la coordonnée.
pub fn portee_couvre(portees: &[PorteeCible], ressource: &RessourcePortee) -> bool {
    if portees.is_empty() {
        return true;
    }
    portees.iter().any(|portee| {
        ressource
            .coordonnee(portee.scope_type)
            .is_some_and(|identifiant| portee.scope_id.is_none_or(|cible| cible == identifiant))
    })
}

/// Décision d'autorisation contextuelle : permission **et** portée
/// (FR-IAM-014). Une ressource hors portée est refusée même lorsque la
/// permission est détenue ([`Refus::HorsPortee`]).
pub fn autoriser(
    permissions: &[String],
    portees: &[PorteeCible],
    permission: &str,
    ressource: &RessourcePortee,
) -> Result<(), Refus> {
    if !permissions.iter().any(|detenue| detenue == permission) {
        return Err(Refus::PermissionManquante);
    }
    if !portee_couvre(portees, ressource) {
        return Err(Refus::HorsPortee);
    }
    Ok(())
}

/// Filtrage serveur des listes : un rôle est applicable à une cible si sa
/// portée est « Établissement » (liste vide), ou s'il possède une cible du
/// même type correspondant à l'identifiant demandé (ou n'importe quelle entité
/// du type lorsque la cible ou le filtre ne précise pas d'identifiant).
pub fn portee_couvre_cible(portees: &[PorteeCible], cible: &PorteeCible) -> bool {
    if portees.is_empty() {
        return true;
    }
    portees.iter().any(|portee| {
        portee.scope_type == cible.scope_type
            && (portee.scope_id.is_none()
                || cible.scope_id.is_none()
                || portee.scope_id == cible.scope_id)
    })
}

#[cfg(test)]
mod tests {
    use super::*;

    fn uuid_valeur(n: u128) -> Uuid {
        Uuid::from_u128(n)
    }

    #[test]
    fn les_types_de_portee_se_lisent_et_s_affichent() {
        for type_portee in TypePortee::TOUTES {
            assert_eq!(TypePortee::parse(type_portee.as_str()), Some(*type_portee));
            assert!(!type_portee.libelle_fr().is_empty());
        }
        assert_eq!(TypePortee::parse("tenant"), None);
        assert_eq!(TypePortee::parse("subject"), None);
        assert_eq!(TypePortee::parse(""), None);
        assert_eq!(
            TypePortee::TOUTES
                .iter()
                .map(|type_portee| type_portee.as_str())
                .collect::<Vec<_>>(),
            vec![
                "school",
                "campus",
                "education_level",
                "grade",
                "section",
                "class"
            ]
        );
    }

    #[test]
    fn une_portee_vide_couvre_toute_ressource_du_tenant() {
        let ressource = RessourcePortee {
            school_id: Some(uuid_valeur(1)),
            ..RessourcePortee::default()
        };
        assert!(portee_couvre(&[], &ressource));
        assert!(portee_couvre(&[], &RessourcePortee::default()));
    }

    #[test]
    fn une_portee_sans_identifiant_couvre_toutes_les_entites_de_son_type() {
        let portees = [PorteeCible::du_type(TypePortee::Grade)];
        let dans_portee = RessourcePortee {
            grade_id: Some(uuid_valeur(10)),
            ..RessourcePortee::default()
        };
        let hors_portee = RessourcePortee {
            class_id: Some(uuid_valeur(20)),
            ..RessourcePortee::default()
        };
        assert!(portee_couvre(&portees, &dans_portee));
        assert!(!portee_couvre(&portees, &hors_portee));
    }

    #[test]
    fn une_portee_sur_entite_ne_couvre_que_cette_entite() {
        let cible = PorteeCible::sur_entite(TypePortee::Class, uuid_valeur(42));
        let portees = [cible];
        let meme_classe = RessourcePortee {
            class_id: Some(uuid_valeur(42)),
            grade_id: Some(uuid_valeur(7)),
            ..RessourcePortee::default()
        };
        let autre_classe = RessourcePortee {
            class_id: Some(uuid_valeur(43)),
            ..RessourcePortee::default()
        };
        assert!(portee_couvre(&portees, &meme_classe));
        assert!(!portee_couvre(&portees, &autre_classe));
        assert!(!portee_couvre(&portees, &RessourcePortee::default()));
    }

    #[test]
    fn plusieurs_portees_etendues_la_couverture_par_union() {
        let portees = [
            PorteeCible::sur_entite(TypePortee::Campus, uuid_valeur(1)),
            PorteeCible::sur_entite(TypePortee::Section, uuid_valeur(2)),
        ];
        let par_campus = RessourcePortee {
            campus_id: Some(uuid_valeur(1)),
            ..RessourcePortee::default()
        };
        let par_section = RessourcePortee {
            section_id: Some(uuid_valeur(2)),
            ..RessourcePortee::default()
        };
        let aucune = RessourcePortee {
            campus_id: Some(uuid_valeur(9)),
            section_id: Some(uuid_valeur(9)),
            ..RessourcePortee::default()
        };
        assert!(portee_couvre(&portees, &par_campus));
        assert!(portee_couvre(&portees, &par_section));
        assert!(!portee_couvre(&portees, &aucune));
    }

    #[test]
    fn une_ressource_hors_portee_est_refusee_meme_avec_la_permission() {
        let permissions = vec!["grade.publish".to_string(), "student.read".to_string()];
        let portees = [PorteeCible::sur_entite(TypePortee::Grade, uuid_valeur(10))];
        let dans_portee = RessourcePortee {
            grade_id: Some(uuid_valeur(10)),
            ..RessourcePortee::default()
        };
        let hors_portee = RessourcePortee {
            grade_id: Some(uuid_valeur(11)),
            ..RessourcePortee::default()
        };

        // Permission détenue et ressource couverte : autorisé.
        assert_eq!(
            autoriser(&permissions, &portees, "grade.publish", &dans_portee),
            Ok(())
        );
        // Permission détenue mais ressource hors portée : refusée.
        assert_eq!(
            autoriser(&permissions, &portees, "grade.publish", &hors_portee),
            Err(Refus::HorsPortee)
        );
        // Permission non détenue : refusée avant même la portée.
        assert_eq!(
            autoriser(&permissions, &portees, "grade.delete", &dans_portee),
            Err(Refus::PermissionManquante)
        );
        assert_eq!(
            autoriser(&permissions, &portees, "grade.delete", &hors_portee),
            Err(Refus::PermissionManquante)
        );
        // Portée « Établissement » : la permission suffit.
        assert_eq!(
            autoriser(&permissions, &[], "student.read", &hors_portee),
            Ok(())
        );
    }

    #[test]
    fn le_filtrage_des_listes_respecte_la_portee() {
        let tenant = Vec::new();
        let sur_grade = vec![PorteeCible::sur_entite(TypePortee::Grade, uuid_valeur(3))];
        let tous_niveaux = vec![PorteeCible::du_type(TypePortee::EducationLevel)];

        let cible_grade_3 = PorteeCible::sur_entite(TypePortee::Grade, uuid_valeur(3));
        let cible_grade_4 = PorteeCible::sur_entite(TypePortee::Grade, uuid_valeur(4));
        let cible_grade_sans_id = PorteeCible::du_type(TypePortee::Grade);
        let cible_niveau_1 = PorteeCible::sur_entite(TypePortee::EducationLevel, uuid_valeur(1));

        // Portée « Établissement » : toujours listé.
        assert!(portee_couvre_cible(&tenant, &cible_grade_4));
        assert!(portee_couvre_cible(&tenant, &cible_niveau_1));
        // Portée sur un grade précis : seul ce grade (et le type grade) correspond.
        assert!(portee_couvre_cible(&sur_grade, &cible_grade_3));
        assert!(!portee_couvre_cible(&sur_grade, &cible_grade_4));
        assert!(portee_couvre_cible(&sur_grade, &cible_grade_sans_id));
        assert!(!portee_couvre_cible(&sur_grade, &cible_niveau_1));
        // Portée sur le type niveau : couvre tout niveau ciblé.
        assert!(portee_couvre_cible(&tous_niveaux, &cible_niveau_1));
        assert!(!portee_couvre_cible(&tous_niveaux, &cible_grade_3));
    }
}
