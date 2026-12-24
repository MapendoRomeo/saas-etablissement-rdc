//! Modèle de calendrier « deux semestres de deux périodes » (US-06-03).
//!
//! `GET /academics/years/template` propose un nom, des dates et un découpage.
//! C'est une aide à la saisie, jamais une règle : rien n'est enregistré, et la
//! réponse a la forme attendue par `POST /academics/years`.

use axum::Json;
use axum::extract::{Query, State};
use axum::response::IntoResponse;
use chrono::{Datelike, Days, NaiveDate, Weekday};
use serde::{Deserialize, Serialize};
use socle::{Acteur, AppState, ErreurApi, Resultat};

use crate::saisie::Saisie;

/// En deçà, quatre périodes n'auraient pas une semaine pleine chacune.
const SEMAINES_MIN: i64 = 8;

#[derive(Debug, Serialize, PartialEq, Eq)]
struct PeriodeProposee {
    name: &'static str,
    period_type: &'static str,
    start_date: NaiveDate,
    end_date: NaiveDate,
    #[serde(skip_serializing_if = "Vec::is_empty")]
    periods: Vec<PeriodeProposee>,
}

#[derive(Debug, Serialize)]
struct Proposition {
    name: String,
    start_date: NaiveDate,
    end_date: NaiveDate,
    periods: Vec<PeriodeProposee>,
}

fn lundi(date: NaiveDate) -> NaiveDate {
    date.week(Weekday::Mon).first_day()
}

/// Découpe l'année en quatre périodes d'un nombre voisin de semaines
/// entières, sans jour orphelin : chacune commence un lundi, sauf la première.
fn decouper(debut: NaiveDate, fin: NaiveDate) -> Option<Vec<PeriodeProposee>> {
    let origine = lundi(debut);
    let semaines = ((fin - origine).num_days() + 7) / 7;
    if semaines < SEMAINES_MIN {
        return None;
    }
    let borne = |quart: i64| {
        let ecoulees = (semaines * quart + 3) / 4;
        origine + chrono::Duration::weeks(ecoulees)
    };
    let debuts = [debut, borne(1), borne(2), borne(3)];
    let veille = |date: NaiveDate| date.checked_sub_days(Days::new(1)).unwrap_or(date);
    let fins = [veille(debuts[1]), veille(debuts[2]), veille(debuts[3]), fin];
    let periode = |rang: usize, name| PeriodeProposee {
        name,
        period_type: "term",
        start_date: debuts[rang],
        end_date: fins[rang],
        periods: Vec::new(),
    };
    Some(vec![
        PeriodeProposee {
            name: "1er semestre",
            period_type: "semester",
            start_date: debuts[0],
            end_date: fins[1],
            periods: vec![periode(0, "1re période"), periode(1, "2e période")],
        },
        PeriodeProposee {
            name: "2e semestre",
            period_type: "semester",
            start_date: debuts[2],
            end_date: fins[3],
            periods: vec![periode(2, "3e période"), periode(3, "4e période")],
        },
    ])
}

/// Dates proposées pour l'année qui commence en `annee` : du premier lundi de
/// septembre au 2 juillet, à ajuster selon le calendrier officiel.
fn dates_usuelles(annee: i32) -> Option<(NaiveDate, NaiveDate)> {
    Some((
        NaiveDate::from_weekday_of_month_opt(annee, 9, Weekday::Mon, 1)?,
        NaiveDate::from_ymd_opt(annee + 1, 7, 2)?,
    ))
}

#[derive(Debug, Deserialize)]
pub struct Parametres {
    start_date: Option<String>,
    end_date: Option<String>,
}

pub async fn proposer(
    acteur: Acteur,
    State(etat): State<AppState>,
    Query(parametres): Query<Parametres>,
) -> Resultat {
    let mut op = acteur.ouvrir(&etat, "academic.year.manage").await?;
    let (debut, fin) = match (&parametres.start_date, &parametres.end_date) {
        (Some(debut), Some(fin)) => {
            let mut saisie = Saisie::default();
            let intervalle = saisie.intervalle("", debut, fin);
            saisie.conclure()?;
            intervalle.ok_or_else(|| ErreurApi::validation(Vec::new()))?
        }
        _ => {
            // Année suivant la dernière connue ; à défaut, l'année en cours
            // (dès août, on prépare la rentrée).
            let annee: i32 = sqlx::query_scalar(
                "SELECT coalesce(
                     (SELECT max(extract(year FROM start_date))::int + 1
                        FROM academic_years WHERE tenant_id = $1),
                     extract(year FROM (now() AT TIME ZONE t.timezone) - interval '7 months')::int)
                 FROM tenant_courant() t",
            )
            .bind(acteur.tenant_id())
            .fetch_one(&mut *op)
            .await?;
            dates_usuelles(annee).ok_or_else(|| ErreurApi::validation(Vec::new()))?
        }
    };
    op.valider().await?;
    let Some(periods) = decouper(debut, fin) else {
        return Err(ErreurApi::regle(
            "YEAR_TOO_SHORT",
            "Cette année est trop courte pour deux semestres de deux périodes.",
        ));
    };
    let name = if debut.year() == fin.year() {
        debut.year().to_string()
    } else {
        format!("{}-{}", debut.year(), fin.year())
    };
    Ok(Json(Proposition {
        name,
        start_date: debut,
        end_date: fin,
        periods,
    })
    .into_response())
}

#[cfg(test)]
mod tests {
    use super::*;

    fn jour(annee: i32, mois: u32, jour: u32) -> NaiveDate {
        NaiveDate::from_ymd_opt(annee, mois, jour).expect("date")
    }

    #[test]
    fn le_modele_couvre_l_annee_sans_trou_ni_chevauchement() {
        for (debut, fin) in [
            (jour(2026, 9, 7), jour(2027, 7, 2)),
            (jour(2026, 9, 9), jour(2027, 6, 30)),
            (jour(2025, 9, 1), jour(2026, 7, 3)),
            (jour(2026, 9, 7), jour(2026, 11, 6)),
        ] {
            let semestres = decouper(debut, fin).expect("modèle");
            assert_eq!(semestres.len(), 2);
            let mut attendu = debut;
            for semestre in &semestres {
                assert_eq!(semestre.start_date, attendu);
                for periode in &semestre.periods {
                    assert_eq!(periode.start_date, attendu, "{debut} → {fin}");
                    assert!(periode.start_date < periode.end_date);
                    attendu = periode.end_date.succ_opt().expect("lendemain");
                }
                assert_eq!(
                    semestre.periods.last().expect("période").end_date,
                    semestre.end_date
                );
            }
            assert_eq!(semestres[1].end_date, fin);
        }
    }

    #[test]
    fn les_periodes_commencent_un_lundi_et_durent_presque_autant() {
        let semestres = decouper(jour(2026, 9, 7), jour(2027, 7, 2)).expect("modèle");
        let periodes: Vec<_> = semestres.iter().flat_map(|s| &s.periods).collect();
        assert_eq!(periodes.len(), 4);
        for periode in &periodes {
            assert_eq!(periode.start_date.weekday(), Weekday::Mon);
        }
        let semaines: Vec<i64> = periodes
            .iter()
            .map(|p| ((p.end_date - p.start_date).num_days() + 7) / 7)
            .collect();
        assert_eq!(semaines, [11, 11, 11, 10]);
    }

    #[test]
    fn une_annee_trop_courte_n_a_pas_de_modele() {
        assert!(decouper(jour(2026, 9, 7), jour(2026, 10, 18)).is_none());
    }

    #[test]
    fn les_dates_proposees_suivent_la_rentree_de_septembre() {
        assert_eq!(
            dates_usuelles(2026),
            Some((jour(2026, 9, 7), jour(2027, 7, 2)))
        );
        assert_eq!(
            dates_usuelles(2025),
            Some((jour(2025, 9, 1), jour(2026, 7, 2)))
        );
    }
}
