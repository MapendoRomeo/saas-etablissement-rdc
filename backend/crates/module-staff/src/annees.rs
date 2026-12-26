//! Année scolaire de travail des affectations.

use chrono::NaiveDate;
use serde_json::{Value, json};
use socle::{ErreurApi, Operation};
use uuid::Uuid;

#[derive(Debug, Clone, sqlx::FromRow)]
pub struct Annee {
    pub id: Uuid,
    pub name: String,
    pub status: String,
    pub start_date: NaiveDate,
    pub end_date: NaiveDate,
}

impl Annee {
    pub fn en_json(&self) -> Value {
        json!({ "id": self.id, "name": self.name, "status": self.status })
    }

    /// Une année clôturée garde ses affectations telles quelles.
    pub fn exiger_ouverte(&self) -> Result<(), ErreurApi> {
        if matches!(self.status.as_str(), "planned" | "active") {
            return Ok(());
        }
        Err(ErreurApi::conflit(
            "YEAR_CLOSED",
            format!(
                "L'année {} est clôturée : ses affectations ne changent plus.",
                self.name
            ),
        ))
    }

    /// Date proposée quand aucune n'est saisie : aujourd'hui, ramené dans
    /// les bornes de l'année (affectations préparées avant la rentrée).
    pub fn date_par_defaut(&self, aujourd_hui: NaiveDate) -> NaiveDate {
        aujourd_hui.clamp(self.start_date, self.end_date)
    }
}

/// Année demandée, sinon l'année active.
pub async fn charger(op: &mut Operation<'_>, demandee: Option<Uuid>) -> Result<Annee, ErreurApi> {
    let tenant_id = op.acteur.tenant_id();
    let annee: Option<Annee> = sqlx::query_as(
        "SELECT id, name, status, start_date, end_date FROM academic_years
         WHERE tenant_id = $1 AND (id = $2 OR ($2 IS NULL AND status = 'active'))",
    )
    .bind(tenant_id)
    .bind(demandee)
    .fetch_optional(&mut **op)
    .await?;
    annee.ok_or_else(|| match demandee {
        Some(_) => ErreurApi::introuvable("Année scolaire introuvable."),
        None => ErreurApi::conflit("NO_ACTIVE_YEAR", "Aucune année scolaire n'est active."),
    })
}

/// Ce que vise une écriture d'affectation.
#[derive(Debug, Clone, Copy)]
pub enum Visee {
    Classe(Uuid),
    Cours(Uuid),
}

/// Année de la classe visée, tenue en partage : elle ne peut pas être clôturée
/// pendant l'écriture. Toujours prise avant la classe, dans l'ordre que suit
/// la structure pédagogique, pour ne pas s'attendre mutuellement.
pub async fn tenir(op: &mut Operation<'_>, visee: Visee) -> Result<Annee, ErreurApi> {
    let tenant_id = op.acteur.tenant_id();
    let (classe, cours) = match visee {
        Visee::Classe(id) => (Some(id), None),
        Visee::Cours(id) => (None, Some(id)),
    };
    let annee: Option<Annee> = sqlx::query_as(
        "SELECT y.id, y.name, y.status, y.start_date, y.end_date
         FROM academic_years y
         JOIN classes c ON c.tenant_id = y.tenant_id AND c.academic_year_id = y.id
         WHERE y.tenant_id = $1
           AND c.id = coalesce($2, (SELECT k.class_id FROM class_subjects k
                                     WHERE k.tenant_id = $1 AND k.id = $3))
         FOR SHARE OF y",
    )
    .bind(tenant_id)
    .bind(classe)
    .bind(cours)
    .fetch_optional(&mut **op)
    .await?;
    annee.ok_or_else(|| match visee {
        Visee::Classe(_) => ErreurApi::introuvable("Classe introuvable."),
        Visee::Cours(_) => ErreurApi::introuvable("Cours introuvable."),
    })
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn la_date_par_defaut_reste_dans_l_annee() {
        let date = |texte: &str| texte.parse::<NaiveDate>().expect("date");
        let annee = Annee {
            id: Uuid::nil(),
            name: "2026-2027".into(),
            status: "planned".into(),
            start_date: date("2026-09-07"),
            end_date: date("2027-07-02"),
        };
        assert_eq!(annee.date_par_defaut(date("2026-08-01")), annee.start_date);
        assert_eq!(
            annee.date_par_defaut(date("2026-12-24")),
            date("2026-12-24")
        );
        assert_eq!(annee.date_par_defaut(date("2028-01-01")), annee.end_date);
        assert!(annee.exiger_ouverte().is_ok());
    }
}
