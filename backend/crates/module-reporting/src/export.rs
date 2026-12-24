//! Lecture et export des rapports. Un export est limité aux droits de l'acteur,
//! plafonné, inscrit dans `export_jobs` et audité (US-17-04).

use std::collections::HashMap;

use axum::Json;
use axum::extract::{Path, Query, State};
use axum::http::header;
use axum::response::IntoResponse;
use chrono::{DateTime, Utc};
use kernel::texte::normaliser;
use serde_json::{Value, json};
use socle::{Acteur, AppState, ErreurApi, Operation, Resultat};
use uuid::Uuid;

use crate::contexte::{Contexte, Filtres};
use crate::rapport::{Rapport, Tableau};
use crate::{assiduite, csv, effectifs, finances, options, paie, pdf, personnel, resultats};

/// Plafonds annoncés à l'utilisateur. Les listes nominatives s'arrêtent à une
/// ligne de plus en SQL, ce qui suffit à constater le dépassement.
const LIGNES_MAX_CSV: usize = 20_000;
const LIGNES_MAX_PDF: usize = 2_000;

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum TypeRapport {
    Effectifs,
    Assiduite,
    Resultats,
    Finances,
    Personnel,
    Paie,
}

impl TypeRapport {
    fn lire(code: &str) -> Result<Self, ErreurApi> {
        Ok(match code {
            "enrollments" => Self::Effectifs,
            "attendance" => Self::Assiduite,
            "results" => Self::Resultats,
            "finance" => Self::Finances,
            "staff" => Self::Personnel,
            "payroll" => Self::Paie,
            _ => return Err(ErreurApi::introuvable("Rapport introuvable.")),
        })
    }

    /// `report.read` ouvre les rapports ; chaque domaine garde sa permission.
    fn permissions(self) -> &'static [&'static str] {
        match self {
            Self::Effectifs => &["enrollment.read"],
            Self::Assiduite => &["attendance.read"],
            Self::Resultats => &["grade.read"],
            Self::Finances => &["invoice.read", "payment.read"],
            Self::Personnel => &["employee.read"],
            Self::Paie => &["payroll.read", "salary.read"],
        }
    }

    fn exiger(self, op: &Operation<'_>) -> Result<(), ErreurApi> {
        self.permissions()
            .iter()
            .try_for_each(|permission| op.exiger(permission))
    }

    async fn construire(
        self,
        op: &mut Operation<'_>,
        contexte: &Contexte,
        filtres: &Filtres,
        listes: bool,
    ) -> Result<Rapport, ErreurApi> {
        match self {
            Self::Effectifs => effectifs::construire(op, contexte, filtres, listes).await,
            Self::Assiduite => assiduite::construire(op, contexte, filtres, listes).await,
            Self::Resultats => resultats::construire(op, contexte, filtres, listes).await,
            Self::Finances => finances::construire(op, contexte, filtres, listes).await,
            Self::Personnel => personnel::construire(op, contexte, filtres, listes).await,
            Self::Paie => paie::construire(op, contexte, filtres, listes).await,
        }
    }
}

/// `GET /reports/{report}`.
pub async fn lire(
    acteur: Acteur,
    State(etat): State<AppState>,
    Path(code): Path<String>,
    Query(parametres): Query<HashMap<String, String>>,
) -> Resultat {
    let filtres = Filtres::lire(&parametres)?;
    let mut op = acteur.ouvrir(&etat, "report.read").await?;
    let rapport = TypeRapport::lire(&code)?;
    rapport.exiger(&op)?;
    let contexte = Contexte::charger(&mut op, filtres.annee).await?;
    let contenu = rapport
        .construire(&mut op, &contexte, &filtres, false)
        .await?;
    let mut corps = contenu.en_json(&contexte);
    corps["options"] = options::charger(&mut op, &contexte, rapport).await?;
    corps["export"] = json!({
        "allowed": op.peut("report.export"),
        "max_rows": { "csv": LIGNES_MAX_CSV, "pdf": LIGNES_MAX_PDF },
    });
    op.valider().await?;
    Ok(Json(corps).into_response())
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum FormatExport {
    Csv,
    Pdf,
}

impl FormatExport {
    const fn code(self) -> &'static str {
        match self {
            Self::Csv => "csv",
            Self::Pdf => "pdf",
        }
    }

    const fn plafond(self) -> usize {
        match self {
            Self::Csv => LIGNES_MAX_CSV,
            Self::Pdf => LIGNES_MAX_PDF,
        }
    }

    const fn type_mime(self) -> &'static str {
        match self {
            Self::Csv => "text/csv; charset=utf-8",
            Self::Pdf => "application/pdf",
        }
    }
}

/// `GET /reports/{report}/export?format=csv|pdf&table=…`. Un CSV contient un
/// seul tableau ; un PDF, tout le rapport ou le tableau demandé.
pub async fn exporter(
    acteur: Acteur,
    State(etat): State<AppState>,
    Path(code): Path<String>,
    Query(parametres): Query<HashMap<String, String>>,
) -> Resultat {
    let format = match parametres.get("format").map(String::as_str) {
        None | Some("csv") => FormatExport::Csv,
        Some("pdf") => FormatExport::Pdf,
        Some(_) => {
            return Err(ErreurApi::validation(vec![
                "format : choisissez csv ou pdf.".to_string(),
            ]));
        }
    };
    let filtres = Filtres::lire(&parametres)?;
    let demande = parametres.get("table").filter(|table| !table.is_empty());
    let mut op = acteur.ouvrir(&etat, "report.export").await?;
    op.exiger("report.read")?;
    let rapport = TypeRapport::lire(&code)?;
    rapport.exiger(&op)?;
    let contexte = Contexte::charger(&mut op, filtres.annee).await?;
    let contenu = rapport
        .construire(&mut op, &contexte, &filtres, demande.is_some())
        .await?;

    let tableaux: Vec<&Tableau> = match demande {
        Some(table) => contenu
            .tableaux
            .iter()
            .filter(|tableau| tableau.code == table)
            .collect(),
        None if format == FormatExport::Csv => contenu.tableaux.iter().take(1).collect(),
        None => contenu.tableaux.iter().collect(),
    };
    if tableaux.is_empty() {
        return Err(ErreurApi::regle(
            "REPORT_EMPTY",
            "Il n'y a rien à exporter avec ces filtres.",
        ));
    }
    let lignes: usize = tableaux.iter().map(|tableau| tableau.lignes.len()).sum();
    if lignes > format.plafond() {
        return Err(ErreurApi::regle(
            "EXPORT_TOO_LARGE",
            format!(
                "Cet export dépasse {} lignes. Réduisez l'intervalle de dates ou choisissez \
                 une classe.",
                format.plafond()
            ),
        )
        .avec_donnees(json!({ "max_rows": format.plafond() })));
    }

    let fichier = nom_de_fichier(&contenu, demande.and(tableaux.first().copied()), &contexte);
    let octets = match format {
        FormatExport::Csv => csv::rendre(tableaux[0]).into_bytes(),
        FormatExport::Pdf => pdf::rendre(&contenu, &tableaux, &contexte),
    };
    let id = Uuid::now_v7();
    let trace = filtres.en_json();
    sqlx::query(
        "INSERT INTO export_jobs
             (id, tenant_id, requested_by, report_type, format, filters, row_count, status,
              completed_at)
         VALUES ($1, $2, $3, $4, $5, $6, $7, 'completed', now())",
    )
    .bind(id)
    .bind(acteur.tenant_id())
    .bind(acteur.user_id())
    .bind(contenu.code)
    .bind(format.code())
    .bind(&trace)
    .bind(i32::try_from(lignes).unwrap_or(i32::MAX))
    .execute(&mut *op)
    .await?;
    op.auditer(
        "report.exported",
        "report",
        Some(id),
        None,
        Some(&json!({
            "report": contenu.code, "format": format.code(), "rows": lignes, "filters": trace,
            "tables": tableaux.iter().map(|tableau| tableau.code).collect::<Vec<_>>(),
        })),
    )
    .await?;
    op.valider().await?;
    Ok((
        [
            (header::CONTENT_TYPE, format.type_mime().to_string()),
            (
                header::CONTENT_DISPOSITION,
                format!("attachment; filename=\"{fichier}.{}\"", format.code()),
            ),
            (header::CACHE_CONTROL, "no-store".to_string()),
        ],
        octets,
    )
        .into_response())
}

/// « rapport-finances-par-classe-2026-2027 », sans accent ni espace.
fn nom_de_fichier(rapport: &Rapport, tableau: Option<&Tableau>, contexte: &Contexte) -> String {
    let brut = format!(
        "rapport {} {} {}",
        rapport.titre,
        tableau
            .map(|tableau| tableau.titre.as_str())
            .unwrap_or_default(),
        contexte.annee_nom
    );
    normaliser(&brut)
        .chars()
        .map(|c| if c.is_ascii_alphanumeric() { c } else { '-' })
        .collect::<String>()
        .split('-')
        .filter(|partie| !partie.is_empty())
        .collect::<Vec<_>>()
        .join("-")
}

type LigneExport = (Uuid, String, String, Option<i32>, Value, DateTime<Utc>);

/// `GET /reports/exports` : mes cinquante derniers exports.
pub async fn historique(acteur: Acteur, State(etat): State<AppState>) -> Resultat {
    let mut op = acteur.ouvrir(&etat, "report.export").await?;
    let exports: Vec<LigneExport> = sqlx::query_as(
        "SELECT id, report_type, format, row_count, filters, requested_at FROM export_jobs
         WHERE tenant_id = $1 AND requested_by = $2
         ORDER BY requested_at DESC LIMIT 50",
    )
    .bind(acteur.tenant_id())
    .bind(acteur.user_id())
    .fetch_all(&mut *op)
    .await?;
    op.valider().await?;
    let items: Vec<Value> = exports
        .into_iter()
        .map(|(id, rapport, format, lignes, filtres, date)| {
            json!({
                "id": id, "report": rapport, "format": format, "row_count": lignes,
                "filters": filtres, "requested_at": date,
            })
        })
        .collect();
    Ok(Json(json!({ "items": items })).into_response())
}
