//! Qui voit quel bulletin.
//!
//! - Préparer (brouillons, contrôles, génération, publication) : permissions
//!   `reportcard.generate` ou `reportcard.publish`, sur les classes couvertes
//!   par leur périmètre.
//! - Consulter : `reportcard.read`, bulletins **publiés** seulement. Un parent
//!   ou un élève passe par ses élèves ; un enseignant par les classes dont il
//!   est titulaire, car un bulletin contient les notes de tous les cours.
//! - Ouvrir le PDF publié de son enfant : le lien vérifié suffit, quel que soit
//!   le rôle ([`de_sa_famille`]).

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

/// L'élève est-il l'enfant de l'acteur, ou l'acteur lui-même ? Le lien actif et
/// vérifié compte, pas le rôle (contrats-modules § 4.12) : un enseignant ou un
/// comptable de l'école est aussi le parent de son enfant.
pub async fn de_sa_famille(op: &mut Operation<'_>, eleve: Uuid) -> Result<bool, ErreurApi> {
    let (tenant_id, user_id) = (op.acteur.tenant_id(), op.acteur.user_id());
    Ok(sqlx::query_scalar(
        "SELECT EXISTS (
             SELECT 1 FROM persons p
             JOIN students s ON s.tenant_id = p.tenant_id AND s.id = $3 AND s.status <> 'archived'
             WHERE p.tenant_id = $1 AND p.user_id = $2
               AND (s.person_id = p.id OR EXISTS (
                    SELECT 1 FROM guardians g
                    JOIN guardian_students gs ON gs.tenant_id = g.tenant_id
                     AND gs.guardian_id = g.id AND gs.student_id = s.id
                     AND gs.status = 'active' AND gs.verified_at IS NOT NULL
                    WHERE g.tenant_id = p.tenant_id AND g.person_id = p.id
                      AND g.status = 'active')))",
    )
    .bind(tenant_id)
    .bind(user_id)
    .bind(eleve)
    .fetch_one(&mut **op)
    .await?)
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
