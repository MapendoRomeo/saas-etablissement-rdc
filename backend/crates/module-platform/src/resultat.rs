//! Résultat de la plateforme (FR-SAAS-007) : facturé, encaissé, dépensé et résultat,
//! mois par mois et par devise, à l'écran, en CSV et en PDF. Rien n'est converti : des
//! dollars et des francs ne s'additionnent pas.

use axum::Json;
use axum::extract::{Query, State};
use axum::http::header;
use axum::response::IntoResponse;
use chrono::{Datelike, Months, NaiveDate, Utc};
use edition::{Bloc, Cellule, Colonne, Document, Format, Marges, Style, Tableau};
use kernel::Devise;
use serde::Deserialize;
use serde_json::{Value, json};
use socle::{Acteur, AppState, ErreurApi, Resultat};

use crate::acces::OperationPlateforme;
use crate::depenses::CATEGORIES;
use crate::imprimes::{Editeur, date, montant};
use crate::saisie::Anomalies;

const LECTURE: &[&str] = &["saas.expense.manage"];
const EXPORT: &[&str] = &["saas.report.export"];
/// Trois ans : au-delà, le tableau ne se lit plus et la requête s'allonge.
const MOIS_MAX: i32 = 36;

#[derive(Debug, Deserialize)]
pub struct Periode {
    /// Premier et dernier mois, `AAAA-MM` ; sans eux, l'année en cours.
    from: Option<String>,
    to: Option<String>,
}

#[derive(Debug, Deserialize)]
struct Rapport {
    currencies: Vec<ParDevise>,
}

#[derive(Debug, Deserialize)]
struct ParDevise {
    currency: Devise,
    #[serde(flatten)]
    total: Sommes,
    months: Vec<Mois>,
    spent_by_category: Vec<Poste>,
}

#[derive(Debug, Deserialize)]
struct Sommes {
    invoiced_minor: i64,
    collected_minor: i64,
    spent_minor: i64,
    result_minor: i64,
}

#[derive(Debug, Deserialize)]
struct Mois {
    /// `AAAA-MM`.
    month: String,
    #[serde(flatten)]
    sommes: Sommes,
}

#[derive(Debug, Deserialize)]
struct Poste {
    category: String,
    amount_minor: i64,
}

fn premier_du_mois(texte: &str) -> Option<NaiveDate> {
    NaiveDate::parse_from_str(&format!("{}-01", texte.trim()), "%Y-%m-%d").ok()
}

/// Du premier jour du premier mois au dernier jour du dernier.
fn bornes(periode: &Periode, aujourdhui: NaiveDate) -> Result<(NaiveDate, NaiveDate), ErreurApi> {
    let mut anomalies = Anomalies::default();
    let mut lire = |champ: &str, texte: Option<&str>, defaut: u32| match texte {
        Some(texte) => premier_du_mois(texte).unwrap_or_else(|| {
            anomalies.ajouter(champ, "indiquez un mois, par exemple 2026-09.");
            aujourdhui
        }),
        None => NaiveDate::from_ymd_opt(aujourdhui.year(), defaut, 1).unwrap_or(aujourdhui),
    };
    let debut = lire("from", periode.from.as_deref(), 1);
    let dernier = lire("to", periode.to.as_deref(), 12);
    let ecart =
        (dernier.year() - debut.year()) * 12 + dernier.month() as i32 - debut.month() as i32;
    anomalies.exiger(
        (0..MOIS_MAX).contains(&ecart),
        "to",
        &format!("la période va d'un mois à {MOIS_MAX} mois, dans l'ordre."),
    );
    anomalies.verifier()?;
    let fin = dernier
        .checked_add_months(Months::new(1))
        .and_then(|suivant| suivant.pred_opt())
        .unwrap_or(dernier);
    Ok((debut, fin))
}

/// Jour à Kinshasa, comme `saas_aujourdhui`.
fn aujourdhui() -> NaiveDate {
    (Utc::now() + chrono::Duration::hours(1)).date_naive()
}

async fn calculer(
    op: &mut OperationPlateforme<'_>,
    acteur: &Acteur,
    (debut, fin): (NaiveDate, NaiveDate),
) -> Result<Value, ErreurApi> {
    op.appeler(
        sqlx::query_scalar("SELECT saas_resultat($1, $2, $3)")
            .bind(acteur.user_id())
            .bind(debut)
            .bind(fin),
    )
    .await
}

pub async fn lire(
    acteur: Acteur,
    State(etat): State<AppState>,
    Query(periode): Query<Periode>,
) -> Resultat {
    let mut op = OperationPlateforme::ouvrir_espace(&etat, &acteur, LECTURE).await?;
    let periode = bornes(&periode, aujourdhui())?;
    let corps = calculer(&mut op, &acteur, periode).await?;
    op.valider().await?;
    Ok(Json(corps).into_response())
}

/// Calcule et trace un export, puis rend le rapport à mettre en page.
async fn exporter(
    acteur: &Acteur,
    etat: &AppState,
    periode: &Periode,
    format: &str,
) -> Result<(Rapport, Editeur, (NaiveDate, NaiveDate)), ErreurApi> {
    let mut op = OperationPlateforme::ouvrir_espace(etat, acteur, EXPORT).await?;
    let periode = bornes(periode, aujourdhui())?;
    let corps = calculer(&mut op, acteur, periode).await?;
    let editeur = op.parametres().await?;
    op.auditer(
        "saas_report.exported",
        "saas_report",
        None,
        None,
        Some(&json!({ "from": periode.0, "to": periode.1, "format": format })),
    )
    .await?;
    op.valider().await?;
    let illisible = |erreur: serde_json::Error| ErreurApi::interne(&erreur);
    Ok((
        serde_json::from_value(corps).map_err(illisible)?,
        serde_json::from_value(editeur).map_err(illisible)?,
        periode,
    ))
}

fn nom_du_fichier((debut, fin): (NaiveDate, NaiveDate), extension: &str) -> String {
    format!(
        "attachment; filename=\"resultat-{}-{}.{extension}\"",
        debut.format("%Y-%m"),
        fin.format("%Y-%m")
    )
}

/// `2026-09` → `09/2026`.
fn mois_lisible(mois: &str) -> String {
    match mois.split_once('-') {
        Some((annee, mois)) => format!("{mois}/{annee}"),
        None => mois.to_string(),
    }
}

/// Lisible directement par Excel en français : UTF-8 avec BOM, points-virgules, virgule
/// décimale. Un nombre reste un nombre, même négatif.
fn en_csv(rapport: &Rapport) -> String {
    let mut sortie = String::from("\u{FEFF}Mois;Devise;Facturé;Encaissé;Dépensé;Résultat\r\n");
    for devise in &rapport.currencies {
        let nombre = |mineur: i64| {
            let exposant = devise.currency.exposant();
            let unite = 10_u64.pow(exposant);
            let absolu = mineur.unsigned_abs();
            let signe = if mineur < 0 { "-" } else { "" };
            match exposant {
                0 => format!("{signe}{absolu}"),
                _ => format!("{signe}{},{:02}", absolu / unite, absolu % unite),
            }
        };
        for mois in &devise.months {
            let sommes = &mois.sommes;
            sortie.push_str(&format!(
                "{};{};{};{};{};{}\r\n",
                mois_lisible(&mois.month),
                devise.currency,
                nombre(sommes.invoiced_minor),
                nombre(sommes.collected_minor),
                nombre(sommes.spent_minor),
                nombre(sommes.result_minor),
            ));
        }
    }
    sortie
}

pub async fn csv(
    acteur: Acteur,
    State(etat): State<AppState>,
    Query(periode): Query<Periode>,
) -> Resultat {
    let (rapport, _, periode) = exporter(&acteur, &etat, &periode, "csv").await?;
    let entetes = [
        (header::CONTENT_TYPE, "text/csv; charset=utf-8".to_string()),
        (header::CONTENT_DISPOSITION, nom_du_fichier(periode, "csv")),
    ];
    Ok((entetes, en_csv(&rapport)).into_response())
}

fn en_pdf(rapport: &Rapport, editeur: &Editeur, (debut, fin): (NaiveDate, NaiveDate)) -> Vec<u8> {
    let periode = format!("Du {} au {}", date(debut), date(fin));
    let mut doc = Document::nouveau(Format::A4Portrait, Marges::toutes(16.0));
    doc.titre("Résultat de la plateforme")
        .auteur(editeur.nom().to_string());
    doc.pied(format!("Résultat de la plateforme · {periode}"));
    doc.rappel(editeur.nom().to_string(), "Résultat de la plateforme");
    doc.colonnes(
        8.0,
        &[
            editeur.identite(),
            Bloc::nouveau(2.0)
                .ligne("RÉSULTAT", Style::titre().droite())
                .ligne(periode.as_str(), Style::corps().droite()),
        ],
    );
    doc.espace(5.0);
    doc.filet(0.6);
    if rapport.currencies.is_empty() {
        doc.espace(6.0);
        doc.paragraphe("Aucun mouvement sur cette période.", &Style::corps());
    }
    for devise in &rapport.currencies {
        let somme = |mineur: i64| montant(mineur, devise.currency);
        doc.espace(8.0);
        doc.reserver(40.0);
        doc.paragraphe(
            &format!("En {}", devise.currency.code()),
            &Style::sous_titre(),
        );
        doc.espace(1.5);
        let mut tableau = Tableau::nouveau(vec![
            Colonne::part("Mois", 1.0),
            Colonne::fixe("Facturé", 37.0).a_droite(),
            Colonne::fixe("Encaissé", 37.0).a_droite(),
            Colonne::fixe("Dépensé", 37.0).a_droite(),
            Colonne::fixe("Résultat", 37.0).a_droite(),
        ]);
        let cellules = |titre: String, sommes: &Sommes| -> [Cellule; 5] {
            [
                titre.into(),
                somme(sommes.invoiced_minor).into(),
                somme(sommes.collected_minor).into(),
                somme(sommes.spent_minor).into(),
                somme(sommes.result_minor).into(),
            ]
        };
        for mois in &devise.months {
            tableau.ligne(cellules(mois_lisible(&mois.month), &mois.sommes));
        }
        tableau.total(cellules("Total".to_string(), &devise.total));
        doc.tableau(&tableau);
        if !devise.spent_by_category.is_empty() {
            doc.espace(5.0);
            doc.reserver(20.0);
            let mut postes = Tableau::nouveau(vec![
                Colonne::part("Dépenses par catégorie", 1.0),
                Colonne::fixe("Montant", 37.0).a_droite(),
            ]);
            for poste in &devise.spent_by_category {
                let libelle = CATEGORIES
                    .iter()
                    .find(|(code, _)| *code == poste.category)
                    .map_or(poste.category.as_str(), |(_, libelle)| *libelle);
                postes.ligne([libelle.to_string(), somme(poste.amount_minor)]);
            }
            doc.tableau(&postes);
        }
    }
    doc.espace(6.0);
    doc.paragraphe(
        "Facturé : factures émises, moins les avoirs. Encaissé : règlements, dans la devise reçue. \
         Résultat : encaissé moins dépensé.",
        &Style::mention(),
    );
    doc.terminer()
}

pub async fn pdf(
    acteur: Acteur,
    State(etat): State<AppState>,
    Query(periode): Query<Periode>,
) -> Resultat {
    let (rapport, editeur, periode) = exporter(&acteur, &etat, &periode, "pdf").await?;
    let entetes = [
        (header::CONTENT_TYPE, "application/pdf".to_string()),
        (header::CONTENT_DISPOSITION, nom_du_fichier(periode, "pdf")),
    ];
    Ok((entetes, en_pdf(&rapport, &editeur, periode)).into_response())
}

#[cfg(test)]
mod tests {
    use super::*;

    fn jour(texte: &str) -> NaiveDate {
        texte.parse().expect("date")
    }

    #[test]
    fn une_periode_va_du_premier_au_dernier_jour_des_mois_demandes() {
        let lire = |du: Option<&str>, au: Option<&str>| {
            let periode = Periode {
                from: du.map(str::to_string),
                to: au.map(str::to_string),
            };
            bornes(&periode, jour("2026-12-26")).ok()
        };
        assert_eq!(
            lire(None, None),
            Some((jour("2026-01-01"), jour("2026-12-31")))
        );
        assert_eq!(
            lire(Some("2027-02"), Some("2027-02")),
            Some((jour("2027-02-01"), jour("2027-02-28")))
        );
        for (du, au) in [
            ("2026-13", "2026-12"),
            ("septembre", "2026-12"),
            ("2026-05", "2026-04"),
            ("2023-01", "2026-01"),
        ] {
            assert_eq!(lire(Some(du), Some(au)), None, "{du} à {au}");
        }
    }

    #[test]
    fn le_csv_garde_les_devises_separees_et_les_nombres_lisibles_par_excel() {
        let sommes = |facture: i64, encaisse: i64, depense: i64| {
            json!({ "invoiced_minor": facture, "collected_minor": encaisse,
                    "spent_minor": depense, "result_minor": encaisse - depense })
        };
        let mois = |facture, encaisse, depense| {
            let mut mois = sommes(facture, encaisse, depense);
            mois["month"] = "2026-09".into();
            mois
        };
        let devise = |code: &str, facture, encaisse, depense| {
            let mut devise = sommes(facture, encaisse, depense);
            devise["currency"] = code.into();
            devise["months"] = json!([mois(facture, encaisse, depense)]);
            devise["spent_by_category"] = json!([]);
            devise
        };
        let rapport: Rapport = serde_json::from_value(json!({ "currencies": [
            devise("USD", 120_050, 50_000, 75_005),
            devise("CDF", 0, 285_000, 10_000),
        ] }))
        .expect("rapport");
        assert_eq!(
            en_csv(&rapport),
            "\u{FEFF}Mois;Devise;Facturé;Encaissé;Dépensé;Résultat\r\n\
             09/2026;USD;1200,50;500,00;750,05;-250,05\r\n\
             09/2026;CDF;0;285000;10000;275000\r\n"
        );
    }
}
