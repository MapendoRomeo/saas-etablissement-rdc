//! Anti-escalade de privilèges (US-03-04, FR-IAM-006, architecture § 7.3).
//!
//! Module pur (aucune I/O) partagé par l'API : il décide si un acteur peut
//! attribuer à un rôle un ensemble de permissions dans une portée donnée.
//! L'architecture § 7.3 impose : « on ne peut attribuer un rôle ou une
//! permission que si on possède soi-même les permissions concernées, dans une
//! portée au moins égale ».
//!
//! Règles vérifiées par [`verifier_attribution`] :
//! 1. chaque permission attribuée doit être détenue par l'acteur ;
//! 2. chaque cible de portée attribuée doit être couverte par la portée de
//!    l'acteur ; une portée vide (« Établissement ») demande une portée acteur
//!    vide — un acteur restreint ne peut pas attribuer la portée Établissement ;
//! 3. une cible de l'acteur sans identifiant couvre toutes les entités de son
//!    type ; une cible avec identifiant ne couvre que cette entité.

use std::collections::BTreeSet;

use crate::portee::PorteeCible;

/// Droits effectifs d'un acteur dans l'établissement courant : permissions
/// détenues et portée (`portees` vide = portée « Établissement »).
#[derive(Debug, Clone, PartialEq, Eq, Default)]
pub struct DroitsActeur {
    pub permissions: BTreeSet<String>,
    pub portees: Vec<PorteeCible>,
}

/// Écart entre ce que l'acteur peut attribuer et ce qui est demandé.
/// Vide ([`EcartEscalade::est_vide`]) lorsque l'attribution est autorisée.
#[derive(Debug, Clone, PartialEq, Eq, Default)]
pub struct EcartEscalade {
    /// Permissions demandées que l'acteur ne détient pas (triées, sans
    /// doublon).
    pub permissions_manquantes: Vec<String>,
    /// `true` si la portée demandée dépasse la portée de l'acteur.
    pub portee_depassee: bool,
}

impl EcartEscalade {
    /// Aucun écart : l'attribution est autorisée.
    pub fn est_vide(&self) -> bool {
        self.permissions_manquantes.is_empty() && !self.portee_depassee
    }
}

/// Indique si la portée de l'acteur couvre une cible qu'il attribue.
///
/// Une portée acteur vide (« Établissement ») couvre toute cible. Une portée
/// restreinte couvre la cible si une de ses cibles partage le même type et
/// soit ne précise aucun identifiant (tout le type est couvert), soit porte
/// exactement l'identifiant de la cible attribuée ; une cible acteur sur une
/// entité précise ne couvre jamais tout le type.
pub fn portee_acteur_couvre_cible(portees_acteur: &[PorteeCible], cible: &PorteeCible) -> bool {
    if portees_acteur.is_empty() {
        return true;
    }
    portees_acteur.iter().any(|portee| {
        portee.scope_type == cible.scope_type
            && (portee.scope_id.is_none() || portee.scope_id == cible.scope_id)
    })
}

/// Indique si la portée de l'acteur couvre intégralement la portée attribuée.
///
/// Une portée attribuée vide (« Établissement ») n'est couverte que par une
/// portée acteur vide ; sinon chaque cible attribuée doit être couverte.
pub fn portee_couvre_attribution(
    portees_acteur: &[PorteeCible],
    portees_demandees: &[PorteeCible],
) -> bool {
    if portees_demandees.is_empty() {
        return portees_acteur.is_empty();
    }
    portees_demandees
        .iter()
        .all(|cible| portee_acteur_couvre_cible(portees_acteur, cible))
}

/// Vérifie que l'acteur peut attribuer les permissions et la portée demandées
/// à un rôle (FR-IAM-006) : permissions détenues et portée couverte.
pub fn verifier_attribution(
    droits: &DroitsActeur,
    permissions_demandees: &[String],
    portees_demandees: &[PorteeCible],
) -> Result<(), EcartEscalade> {
    let permissions_manquantes: Vec<String> = permissions_demandees
        .iter()
        .filter(|permission| !droits.permissions.contains(*permission))
        .cloned()
        .collect::<BTreeSet<String>>()
        .into_iter()
        .collect();
    let portee_depassee = !portee_couvre_attribution(&droits.portees, portees_demandees);
    let ecart = EcartEscalade {
        permissions_manquantes,
        portee_depassee,
    };
    if ecart.est_vide() { Ok(()) } else { Err(ecart) }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::portee::TypePortee;
    use uuid::Uuid;

    fn uuid_valeur(n: u128) -> Uuid {
        Uuid::from_u128(n)
    }

    fn droits(permissions: &[&str], portees: Vec<PorteeCible>) -> DroitsActeur {
        DroitsActeur {
            permissions: permissions.iter().map(|p| (*p).to_string()).collect(),
            portees,
        }
    }

    fn demandees(permissions: &[&str]) -> Vec<String> {
        permissions.iter().map(|p| (*p).to_string()).collect()
    }

    #[test]
    fn un_acteur_ne_peut_attribuer_que_des_permissions_qu_il_detient() {
        let acteur = droits(&["attendance.read", "student.read"], Vec::new());

        assert_eq!(
            verifier_attribution(&acteur, &demandees(&["student.read"]), &[]),
            Ok(())
        );
        assert_eq!(
            verifier_attribution(
                &acteur,
                &demandees(&["student.read", "attendance.read"]),
                &[]
            ),
            Ok(())
        );

        // Une permission non détenue suffit à refuser ; l'écart est trié et
        // dédoublonné.
        assert_eq!(
            verifier_attribution(
                &acteur,
                &demandees(&["student.read", "grade.delete", "audit.read", "grade.delete"]),
                &[]
            ),
            Err(EcartEscalade {
                permissions_manquantes: vec!["audit.read".to_string(), "grade.delete".to_string()],
                portee_depassee: false,
            })
        );
    }

    #[test]
    fn une_portee_etablissement_ne_peut_etre_attribuee_que_par_un_acteur_etablissement() {
        let etablissement = droits(&["student.read"], Vec::new());
        let restreint = droits(
            &["student.read"],
            vec![PorteeCible::sur_entite(TypePortee::Grade, uuid_valeur(10))],
        );

        // Acteur « Établissement » : toute portée est couverte.
        assert_eq!(
            verifier_attribution(&etablissement, &demandees(&["student.read"]), &[]),
            Ok(())
        );
        assert_eq!(
            verifier_attribution(
                &etablissement,
                &demandees(&["student.read"]),
                &[
                    PorteeCible::du_type(TypePortee::Grade),
                    PorteeCible::sur_entite(TypePortee::Campus, uuid_valeur(1)),
                ]
            ),
            Ok(())
        );

        // Acteur restreint : la portée Établissement dépasse sa portée.
        assert_eq!(
            verifier_attribution(&restreint, &demandees(&["student.read"]), &[]),
            Err(EcartEscalade {
                permissions_manquantes: Vec::new(),
                portee_depassee: true,
            })
        );
    }

    #[test]
    fn la_portee_attribuee_ne_peut_pas_depasser_celle_de_l_acteur() {
        let sur_grade_10 = droits(
            &["student.read"],
            vec![PorteeCible::sur_entite(TypePortee::Grade, uuid_valeur(10))],
        );

        // Même entité précise : autorisée.
        assert_eq!(
            verifier_attribution(
                &sur_grade_10,
                &demandees(&["student.read"]),
                &[PorteeCible::sur_entite(TypePortee::Grade, uuid_valeur(10))]
            ),
            Ok(())
        );
        // Autre entité, tout le type ou autre type : refusés.
        for cible in [
            PorteeCible::sur_entite(TypePortee::Grade, uuid_valeur(11)),
            PorteeCible::du_type(TypePortee::Grade),
            PorteeCible::sur_entite(TypePortee::Campus, uuid_valeur(10)),
            PorteeCible::du_type(TypePortee::Class),
        ] {
            assert_eq!(
                verifier_attribution(&sur_grade_10, &demandees(&["student.read"]), &[cible]),
                Err(EcartEscalade {
                    permissions_manquantes: Vec::new(),
                    portee_depassee: true,
                }),
                "cible {cible:?} acceptée à tort"
            );
        }
        // Une seule cible hors portée suffit à refuser l'ensemble.
        assert_eq!(
            verifier_attribution(
                &sur_grade_10,
                &demandees(&["student.read"]),
                &[
                    PorteeCible::sur_entite(TypePortee::Grade, uuid_valeur(10)),
                    PorteeCible::sur_entite(TypePortee::Class, uuid_valeur(20)),
                ]
            ),
            Err(EcartEscalade {
                permissions_manquantes: Vec::new(),
                portee_depassee: true,
            })
        );

        // Acteur sur tout un type : couvre toutes les entités de ce type,
        // jamais un autre type.
        let tout_grade = droits(
            &["student.read"],
            vec![PorteeCible::du_type(TypePortee::Grade)],
        );
        assert_eq!(
            verifier_attribution(
                &tout_grade,
                &demandees(&["student.read"]),
                &[
                    PorteeCible::du_type(TypePortee::Grade),
                    PorteeCible::sur_entite(TypePortee::Grade, uuid_valeur(11)),
                ]
            ),
            Ok(())
        );
        assert_eq!(
            verifier_attribution(
                &tout_grade,
                &demandees(&["student.read"]),
                &[PorteeCible::du_type(TypePortee::Class)]
            ),
            Err(EcartEscalade {
                permissions_manquantes: Vec::new(),
                portee_depassee: true,
            })
        );
        // Deux portées acteur restreintes : la couverture se fait par union.
        let deux_cibles = droits(
            &["student.read"],
            vec![
                PorteeCible::sur_entite(TypePortee::Campus, uuid_valeur(1)),
                PorteeCible::du_type(TypePortee::Section),
            ],
        );
        assert_eq!(
            verifier_attribution(
                &deux_cibles,
                &demandees(&["student.read"]),
                &[
                    PorteeCible::sur_entite(TypePortee::Campus, uuid_valeur(1)),
                    PorteeCible::sur_entite(TypePortee::Section, uuid_valeur(2)),
                ]
            ),
            Ok(())
        );
    }

    #[test]
    fn le_refus_peut_cumuler_permissions_manquantes_et_portee_depassee() {
        let acteur = droits(
            &["student.read"],
            vec![PorteeCible::sur_entite(TypePortee::Campus, uuid_valeur(1))],
        );
        assert_eq!(
            verifier_attribution(
                &acteur,
                &demandees(&["student.read", "student.delete"]),
                &[PorteeCible::du_type(TypePortee::Grade)]
            ),
            Err(EcartEscalade {
                permissions_manquantes: vec!["student.delete".to_string()],
                portee_depassee: true,
            })
        );
    }

    #[test]
    fn un_acteur_sans_permission_ne_peut_rien_attribuer() {
        let aucun = DroitsActeur::default();
        assert_eq!(
            verifier_attribution(&aucun, &demandees(&["student.read"]), &[]),
            Err(EcartEscalade {
                permissions_manquantes: vec!["student.read".to_string()],
                portee_depassee: false,
            })
        );
        assert_eq!(
            verifier_attribution(&aucun, &[], &[]),
            Ok(()),
            "aucune permission ni portée demandée n'est pas une escalade"
        );
    }
}
