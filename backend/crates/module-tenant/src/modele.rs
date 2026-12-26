//! Modèles de calendrier (US-06-03) : deux semestres ou trois trimestres, de deux
//! périodes chacun.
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

/// En deçà, une période ne laisserait pas le temps d'évaluer.
const SEMAINES_PAR_PERIODE: i64 = 2;
/// Périodes proposées dans chaque semestre ou trimestre.
const PERIODES: i64 = 2;

/// Grandes parties d'une année.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
struct Decoupage {
    /// `period_type` des parties.
    code: &'static str,
    nom: &'static str,
    parties: i64,
    /// Refus d'une année trop courte.
    trop_courte: &'static str,
}

const SEMESTRES: Decoupage = Decoupage {
    code: "semester",
    nom: "semestre",
    parties: 2,
    trop_courte: "Cette année est trop courte pour deux semestres de deux périodes.",
};

const TRIMESTRES: Decoupage = Decoupage {
    code: "trimester",
    nom: "trimestre",
    parties: 3,
    trop_courte: "Cette année est trop courte pour trois trimestres de deux périodes.",
};

#[derive(Debug, Serialize, PartialEq, Eq)]
struct PeriodeProposee {
    name: String,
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

/// Découpe l'année en périodes d'un nombre voisin de semaines entières, sans jour
/// orphelin : chacune commence un lundi, sauf la première.
fn decouper(
    debut: NaiveDate,
    fin: NaiveDate,
    decoupage: Decoupage,
) -> Option<Vec<PeriodeProposee>> {
    let total = decoupage.parties * PERIODES;
    let origine = lundi(debut);
    let semaines = ((fin - origine).num_days() + 7) / 7;
    if semaines < total * SEMAINES_PAR_PERIODE {
        return None;
    }
    let debut_de = |rang: i64| {
        if rang == 0 {
            debut
        } else {
            origine + chrono::Duration::weeks((semaines * rang + total - 1) / total)
        }
    };
    let fin_de = |rang: i64| {
        if rang + 1 == total {
            fin
        } else {
            let suivante = debut_de(rang + 1);
            suivante.checked_sub_days(Days::new(1)).unwrap_or(suivante)
        }
    };
    let parties = (0..decoupage.parties)
        .map(|partie| {
            let premiere = partie * PERIODES;
            PeriodeProposee {
                name: format!(
                    "{}{} {}",
                    partie + 1,
                    if partie == 0 { "er" } else { "e" },
                    decoupage.nom
                ),
                period_type: decoupage.code,
                start_date: debut_de(premiere),
                end_date: fin_de(premiere + PERIODES - 1),
                periods: (premiere..premiere + PERIODES)
                    .map(|rang| PeriodeProposee {
                        name: format!("{}{} période", rang + 1, if rang == 0 { "re" } else { "e" }),
                        period_type: "term",
                        start_date: debut_de(rang),
                        end_date: fin_de(rang),
                        periods: Vec::new(),
                    })
                    .collect(),
            }
        })
        .collect();
    Some(parties)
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
    /// `semester` ou `trimester` ; à défaut, comme la dernière année.
    division: Option<String>,
}

pub async fn proposer(
    acteur: Acteur,
    State(etat): State<AppState>,
    Query(parametres): Query<Parametres>,
) -> Resultat {
    let mut op = acteur.ouvrir(&etat, "academic.year.manage").await?;
    let decoupage = match parametres.division.as_deref() {
        Some("semester") => SEMESTRES,
        Some("trimester") => TRIMESTRES,
        // L'école garde le découpage de sa dernière année.
        None | Some("") => {
            let dernier: Option<String> = sqlx::query_scalar(
                "SELECT p.period_type FROM academic_periods p
                 JOIN academic_years y ON y.tenant_id = p.tenant_id AND y.id = p.academic_year_id
                 WHERE p.tenant_id = $1 AND p.parent_period_id IS NULL
                 ORDER BY y.start_date DESC, p.start_date LIMIT 1",
            )
            .bind(acteur.tenant_id())
            .fetch_optional(&mut *op)
            .await?;
            match dernier.as_deref() {
                Some("trimester") => TRIMESTRES,
                _ => SEMESTRES,
            }
        }
        Some(_) => {
            return Err(ErreurApi::validation(vec![
                "division : Choisissez semestre ou trimestre.".to_string(),
            ]));
        }
    };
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
    let Some(periods) = decouper(debut, fin, decoupage) else {
        return Err(ErreurApi::regle("YEAR_TOO_SHORT", decoupage.trop_courte));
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
            (jour(2026, 9, 7), jour(2026, 12, 4)),
        ] {
            for decoupage in [SEMESTRES, TRIMESTRES] {
                let parties = decouper(debut, fin, decoupage).expect("modèle");
                assert_eq!(parties.len() as i64, decoupage.parties);
                let mut attendu = debut;
                for partie in &parties {
                    assert_eq!(partie.period_type, decoupage.code);
                    assert_eq!(partie.start_date, attendu);
                    for periode in &partie.periods {
                        assert_eq!(periode.start_date, attendu, "{debut} → {fin}");
                        assert!(periode.start_date < periode.end_date);
                        attendu = periode.end_date.succ_opt().expect("lendemain");
                    }
                    assert_eq!(
                        partie.periods.last().expect("période").end_date,
                        partie.end_date
                    );
                }
                assert_eq!(parties.last().expect("partie").end_date, fin);
            }
        }
    }

    #[test]
    fn les_periodes_commencent_un_lundi_et_durent_presque_autant() {
        for (decoupage, attendues) in [
            (SEMESTRES, vec![11, 11, 11, 10]),
            (TRIMESTRES, vec![8, 7, 7, 7, 7, 7]),
        ] {
            let parties = decouper(jour(2026, 9, 7), jour(2027, 7, 2), decoupage).expect("modèle");
            let periodes: Vec<_> = parties.iter().flat_map(|partie| &partie.periods).collect();
            for periode in &periodes {
                assert_eq!(periode.start_date.weekday(), Weekday::Mon);
            }
            let semaines: Vec<i64> = periodes
                .iter()
                .map(|p| ((p.end_date - p.start_date).num_days() + 7) / 7)
                .collect();
            assert_eq!(semaines, attendues);
        }
    }

    #[test]
    fn les_trimestres_se_nomment_et_se_numerotent() {
        let trimestres = decouper(jour(2026, 9, 7), jour(2027, 7, 2), TRIMESTRES).expect("modèle");
        let noms: Vec<&str> = trimestres.iter().map(|t| t.name.as_str()).collect();
        assert_eq!(noms, ["1er trimestre", "2e trimestre", "3e trimestre"]);
        assert_eq!(trimestres[0].periods[0].name, "1re période");
        assert_eq!(trimestres[2].periods[1].name, "6e période");
    }

    #[test]
    fn une_annee_trop_courte_n_a_pas_de_modele() {
        let (debut, fin) = (jour(2026, 9, 7), jour(2026, 10, 18));
        assert!(decouper(debut, fin, SEMESTRES).is_none());
        // Dix semaines : assez pour quatre périodes, pas pour six.
        let fin = jour(2026, 11, 13);
        assert!(decouper(debut, fin, SEMESTRES).is_some());
        assert!(decouper(debut, fin, TRIMESTRES).is_none());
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
