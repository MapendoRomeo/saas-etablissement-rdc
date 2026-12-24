//! Qui voit quel bulletin.
//!
//! - Préparer (brouillons, contrôles, génération, publication) : permissions
//!   `reportcard.generate` ou `reportcard.publish`, sur les classes couvertes
//!   par leur périmètre.
//! - Consulter : `reportcard.read`, bulletins **publiés** seulement. Un parent
//!   ou un élève passe par ses élèves ; un enseignant par les classes dont il
//!   est titulaire, car un bulletin contient les notes de tous les cours.

use socle::{ErreurApi, Operation, Perimetre};
use uuid::Uuid;

pub struct Acces {
    pub lecture: Perimetre,
    pub preparation: Perimetre,
}

/// Le module Présences montre une classe à qui y enseigne ; un bulletin exige
/// la classe entière.
fn couvre(perimetre: &Perimetre, classe: Uuid) -> bool {
    perimetre.complet || perimetre.classes.contains(&classe)
}

impl Acces {
    pub async fn charger(op: &mut Operation<'_>) -> Result<Self, ErreurApi> {
        let lecture = op.perimetre("reportcard.read").await?;
        let generation = op.perimetre("reportcard.generate").await?;
        let publication = op.perimetre("reportcard.publish").await?;
        let mut classes = generation.classes;
        classes.extend(publication.classes);
        Ok(Self {
            lecture,
            preparation: Perimetre {
                complet: generation.complet || publication.complet,
                classes,
                ..Perimetre::default()
            },
        })
    }

    pub fn prepare(&self, classe: Uuid) -> bool {
        couvre(&self.preparation, classe)
    }

    pub fn voit(&self, statut: &str, classe: Uuid, eleve: Uuid) -> bool {
        self.prepare(classe)
            || (statut == "published"
                && (couvre(&self.lecture, classe) || self.lecture.eleves.contains(&eleve)))
    }
}

pub fn bulletin_introuvable() -> ErreurApi {
    ErreurApi::introuvable("Bulletin introuvable.")
}

pub fn classe_introuvable() -> ErreurApi {
    ErreurApi::introuvable("Classe introuvable.")
}

/// Exige que `permission` couvre la classe entière ; sinon elle « n'existe
/// pas » pour l'acteur.
pub async fn exiger_classe(
    op: &mut Operation<'_>,
    permission: &str,
    classe: Uuid,
) -> Result<(), ErreurApi> {
    let perimetre = op.perimetre(permission).await?;
    if couvre(&perimetre, classe) {
        Ok(())
    } else {
        Err(classe_introuvable())
    }
}
