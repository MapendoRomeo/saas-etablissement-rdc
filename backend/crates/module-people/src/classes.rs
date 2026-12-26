//! Classe d'accueil d'une inscription : ouverture, année et capacité.

use chrono::NaiveDate;
use serde_json::json;
use socle::{ErreurApi, Operation, Perimetre};
use sqlx::FromRow;
use uuid::Uuid;

use crate::commun::classe_ref;

/// Classe d'accueil, verrouillée jusqu'à la fin de la transaction pour que
/// deux inscriptions simultanées ne dépassent pas la capacité ensemble.
#[derive(FromRow)]
pub struct Classe {
    pub id: Uuid,
    pub display_name: String,
    pub academic_year_id: Uuid,
    pub year_name: String,
    pub year_end: NaiveDate,
    capacity: Option<i32>,
    status: String,
    year_status: String,
}

pub async fn verrouiller_classe(
    op: &mut Operation<'_>,
    classe: Uuid,
    perimetre: &Perimetre,
) -> Result<Classe, ErreurApi> {
    let absente = || ErreurApi::introuvable("Classe introuvable.");
    if !perimetre.couvre_classe(classe) {
        return Err(absente());
    }
    let tenant = op.acteur.tenant_id();
    // Année puis classe, comme les écritures de la structure pédagogique : pas
    // d'interblocage, et l'année ne se clôture pas pendant l'inscription.
    sqlx::query(
        "SELECT 1 FROM academic_years y
         WHERE y.tenant_id = $1 AND y.id = (
             SELECT academic_year_id FROM classes WHERE tenant_id = $1 AND id = $2)
         FOR SHARE",
    )
    .bind(tenant)
    .bind(classe)
    .execute(&mut **op)
    .await?;
    let classe: Classe = sqlx::query_as(
        "SELECT c.id, c.display_name, c.capacity, c.status, c.academic_year_id,
                y.name AS year_name, y.status AS year_status, y.end_date AS year_end
         FROM classes c
         JOIN academic_years y ON y.tenant_id = c.tenant_id AND y.id = c.academic_year_id
         WHERE c.tenant_id = $1 AND c.id = $2 FOR UPDATE OF c",
    )
    .bind(tenant)
    .bind(classe)
    .fetch_optional(&mut **op)
    .await?
    .ok_or_else(absente)?;
    if classe.status != "active" {
        return Err(ErreurApi::conflit(
            "CLASS_NOT_OPEN",
            format!(
                "La classe {} n'accepte pas d'inscription : elle n'est pas ouverte.",
                classe.display_name
            ),
        ));
    }
    if !matches!(classe.year_status.as_str(), "active" | "planned") {
        return Err(ErreurApi::conflit(
            "YEAR_CLOSED",
            format!(
                "L'année {} est clôturée : aucune inscription n'est possible.",
                classe.year_name
            ),
        ));
    }
    Ok(classe)
}

impl Classe {
    /// Dépasser la capacité se confirme, ou se refuse : c'est l'école qui choisit
    /// (FR-ACD-008).
    pub async fn controler_places(
        &self,
        op: &mut Operation<'_>,
        places: usize,
        confirme: bool,
    ) -> Result<(), ErreurApi> {
        let Some(capacite) = self.capacity else {
            return Ok(());
        };
        let bloque: bool = sqlx::query_scalar(
            "SELECT EXISTS (SELECT 1 FROM class_settings
                             WHERE tenant_id = $1 AND capacity_policy = 'block')",
        )
        .bind(op.acteur.tenant_id())
        .fetch_one(&mut **op)
        .await?;
        if confirme && !bloque {
            return Ok(());
        }
        let effectif: i64 = sqlx::query_scalar(
            "SELECT count(*) FROM enrollments
             WHERE tenant_id = $1 AND class_id = $2 AND status = 'active'",
        )
        .bind(op.acteur.tenant_id())
        .bind(self.id)
        .fetch_one(&mut **op)
        .await?;
        let demandees = i64::try_from(places).unwrap_or(i64::MAX);
        if effectif.saturating_add(demandees) <= i64::from(capacite) {
            return Ok(());
        }
        let libres = (i64::from(capacite) - effectif).max(0);
        let constat = format!(
            "{} compte {effectif} élèves pour {capacite} places.",
            self.display_name
        );
        let refus = if bloque {
            // Un autre code : les écrans déjà installés proposent de confirmer `CLASS_FULL`.
            ErreurApi::conflit(
                "CLASS_CAPACITY_REACHED",
                format!(
                    "{constat} L'école ne dépasse pas la capacité d'une classe : choisissez-en une autre, ou augmentez ses places."
                ),
            )
        } else {
            ErreurApi::conflit(
                "CLASS_FULL",
                format!("{constat} Confirmez pour dépasser la capacité."),
            )
        };
        Err(refus.avec_donnees(json!({
            "class": classe_ref(Some(self.id), Some(&self.display_name)),
            "capacity": capacite,
            "student_count": effectif,
            "available": libres,
            "requested": places,
        })))
    }
}
