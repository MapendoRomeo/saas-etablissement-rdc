//! Lecture et export des rapports. Un export est limité aux droits de l'acteur,
//! plafonné, inscrit dans `export_jobs` et audité (US-17-04). Au-delà du plafond,
//! le même fichier se prépare en arrière-plan ([`crate::arriere_plan`]).

use std::collections::HashMap;

use axum::Json;
use axum::extract::{Path, Query, State};
use axum::http::header;
use axum::response::IntoResponse;
use edition::{Image, TYPE_CLASSEUR};
use kernel::texte::normaliser;
use serde_json::{Value, json};
use sha2::{Digest, Sha256};
use socle::{Acteur, AppState, ErreurApi, Operation, Pagination, PaginationLarge, Resultat};
use uuid::Uuid;

use crate::contexte::{self, Contexte, Filtres};
use crate::rapport::{Etendue, Rapport, milliers};
use crate::{assiduite, csv, effectifs, excel, finances, options, paie, pdf, personnel, resultats};

/// Plafonds d'un export remis aussitôt, annoncés à l'utilisateur. Un tableur
/// (Excel, CSV) ouvre sans peine ce qui ferait un PDF illisible.
const LIGNES_MAX_TABLEUR: usize = 20_000;
const LIGNES_MAX_PDF: usize = 2_000;
/// Plafonds d'un export préparé par le worker : un CSV de quelques dizaines de
/// mégaoctets, un PDF de quelques centaines de pages.
const LIGNES_MAX_TABLEUR_DIFFERE: usize = 200_000;
const LIGNES_MAX_PDF_DIFFERE: usize = 20_000;

/// Les listes s'arrêtent à une ligne de plus en SQL, ce qui suffit à constater
/// le dépassement.
fn limite_sql(plafond: usize) -> i64 {
    i64::try_from(plafond + 1).unwrap_or(i64::MAX)
}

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
    pub fn lire(code: &str) -> Result<Self, ErreurApi> {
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

    /// Autres permissions qui changent le contenu, sans être exigées.
    const fn permissions_facultatives(self) -> &'static [&'static str] {
        match self {
            Self::Effectifs => &["student.read"],
            Self::Finances => &["expense.read"],
            Self::Personnel => &["contract.read", "teacher.read", "assignment.manage"],
            Self::Assiduite | Self::Resultats | Self::Paie => &[],
        }
    }

    pub fn exiger(self, op: &Operation<'_>) -> Result<(), ErreurApi> {
        op.exiger("report.read")?;
        self.permissions()
            .iter()
            .try_for_each(|permission| op.exiger(permission))
    }

    /// Empreinte de ce que l'acteur peut voir dans ce rapport : elle change si
    /// une permission, une classe ou un cours lui est donné ou retiré.
    pub async fn empreinte_des_droits(self, op: &mut Operation<'_>) -> Result<String, ErreurApi> {
        let mut hachage = Sha256::new();
        for permission in self
            .permissions()
            .iter()
            .chain(self.permissions_facultatives())
        {
            let perimetre = op.perimetre(permission).await?;
            hachage.update(format!("{permission} {perimetre:?}\n"));
        }
        Ok(hex::encode(hachage.finalize()))
    }

    /// `tableau` : celui que demande un export. À l'écran, `None` : les listes
    /// nominatives ne sont pas calculées.
    async fn construire(
        self,
        op: &mut Operation<'_>,
        contexte: &Contexte,
        filtres: &Filtres,
        tableau: Option<&str>,
        plafond: usize,
        ecran: Option<Ecran>,
    ) -> Result<Rapport, ErreurApi> {
        let limite = limite_sql(plafond);
        let etendue = |page: fn(Ecran) -> Pagination| {
            ecran.map_or(Etendue::Jusqua(limite), |ecran| Etendue::Page(page(ecran)))
        };
        let listes = tableau.is_some();
        match self {
            Self::Effectifs => effectifs::construire(op, contexte, filtres, listes, limite).await,
            Self::Assiduite => assiduite::construire(op, contexte, filtres, listes, limite).await,
            Self::Resultats => resultats::construire(op, contexte, filtres, listes, limite).await,
            Self::Finances => finances::construire(op, contexte, filtres, tableau, limite).await,
            Self::Personnel => {
                let etendues = personnel::Etendues {
                    charge: etendue(|ecran| ecran.page),
                    echeances: etendue(|ecran| ecran.echeances),
                };
                personnel::construire(op, contexte, listes, etendues).await
            }
            Self::Paie => {
                let etendue = etendue(|ecran| ecran.page);
                paie::construire(op, contexte, filtres, listes, etendue).await
            }
        }
    }
}

/// Pages lues à l'écran. Le rapport du personnel a deux longues listes ; chaque
/// tableau dit dans `page.parameter` le paramètre qui tourne la sienne.
#[derive(Debug, Clone, Copy)]
struct Ecran {
    page: Pagination,
    echeances: Pagination,
}

impl Ecran {
    fn lire(pagination: PaginationLarge, parametres: &HashMap<String, String>) -> Self {
        let page = Pagination::from(pagination);
        let lue = parametres
            .get("expiring_page")
            .and_then(|page| page.parse().ok());
        Self {
            page,
            echeances: Pagination {
                page: lue.unwrap_or(1),
                ..page
            },
        }
    }
}

fn trop_long(plafond: usize) -> ErreurApi {
    let limite = milliers(u64::try_from(plafond).unwrap_or(u64::MAX));
    ErreurApi::regle(
        "EXPORT_TOO_LARGE",
        format!(
            "Cet export dépasse {limite} lignes. Réduisez l'intervalle de dates ou choisissez \
             une classe."
        ),
    )
    .avec_donnees(json!({ "max_rows": plafond }))
}

/// `GET /reports/{report}`. `page` et `page_size` ne valent que pour un tableau
/// qui annonce sa `page` : paies par employé, charge des enseignants, contrats
/// qui se terminent.
pub async fn lire(
    acteur: Acteur,
    State(etat): State<AppState>,
    Path(code): Path<String>,
    Query(parametres): Query<HashMap<String, String>>,
    Query(pagination): Query<PaginationLarge>,
) -> Resultat {
    let filtres = Filtres::lire(&parametres)?;
    let mut op = acteur.ouvrir(&etat, "report.read").await?;
    let rapport = TypeRapport::lire(&code)?;
    rapport.exiger(&op)?;
    let contexte = Contexte::charger(&mut op, filtres.annee).await?;
    let contenu = rapport
        .construire(
            &mut op,
            &contexte,
            &filtres,
            None,
            LIGNES_MAX_TABLEUR,
            Some(Ecran::lire(pagination, &parametres)),
        )
        .await?;
    let mut corps = contenu.en_json(&contexte);
    corps["options"] = options::charger(&mut op, &contexte, rapport).await?;
    corps["export"] = json!({
        "allowed": op.peut("report.export"),
        "max_rows": {
            "csv": LIGNES_MAX_TABLEUR, "xlsx": LIGNES_MAX_TABLEUR, "pdf": LIGNES_MAX_PDF,
        },
    });
    op.valider().await?;
    Ok(Json(corps).into_response())
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum FormatExport {
    Csv,
    Excel,
    Pdf,
}

impl FormatExport {
    pub fn lire(code: &str) -> Result<Self, ErreurApi> {
        match code {
            "csv" => Ok(Self::Csv),
            "xlsx" => Ok(Self::Excel),
            "pdf" => Ok(Self::Pdf),
            _ => Err(ErreurApi::validation(vec![
                "format : choisissez pdf, xlsx ou csv.".to_string(),
            ])),
        }
    }

    pub const fn code(self) -> &'static str {
        match self {
            Self::Csv => "csv",
            Self::Excel => "xlsx",
            Self::Pdf => "pdf",
        }
    }

    const fn plafond(self) -> usize {
        match self {
            Self::Csv | Self::Excel => LIGNES_MAX_TABLEUR,
            Self::Pdf => LIGNES_MAX_PDF,
        }
    }

    pub const fn plafond_differe(self) -> usize {
        match self {
            Self::Csv | Self::Excel => LIGNES_MAX_TABLEUR_DIFFERE,
            Self::Pdf => LIGNES_MAX_PDF_DIFFERE,
        }
    }

    pub const fn type_mime(self) -> &'static str {
        match self {
            Self::Csv => "text/csv; charset=utf-8",
            Self::Excel => TYPE_CLASSEUR,
            Self::Pdf => "application/pdf",
        }
    }
}

/// Ce qui est demandé : un CSV contient un seul tableau ; un PDF ou un classeur
/// Excel, tout le rapport ou le tableau demandé.
#[derive(Debug, Clone)]
pub struct Commande {
    pub rapport: TypeRapport,
    pub format: FormatExport,
    pub tableau: Option<String>,
    pub filtres: Filtres,
}

pub struct Fichier {
    pub rapport: &'static str,
    pub titre: &'static str,
    pub nom: String,
    pub lignes: usize,
    pub tableaux: Vec<&'static str>,
    pub octets: Vec<u8>,
}

impl Commande {
    /// Construit le fichier avec les droits que `op` vient de relire.
    pub async fn produire(
        &self,
        op: &mut Operation<'_>,
        plafond: usize,
    ) -> Result<Fichier, ErreurApi> {
        self.rapport.exiger(op)?;
        let contexte = Contexte::charger(op, self.filtres.annee).await?;
        let mut contenu = self
            .rapport
            .construire(
                op,
                &contexte,
                &self.filtres,
                self.tableau.as_deref(),
                plafond,
                None,
            )
            .await?;
        match &self.tableau {
            Some(code) => contenu.tableaux.retain(|tableau| tableau.code == code),
            None if self.format == FormatExport::Csv => contenu.tableaux.truncate(1),
            None => {}
        }
        if contenu.tableaux.is_empty() {
            return Err(ErreurApi::regle(
                "REPORT_EMPTY",
                "Il n'y a rien à exporter avec ces filtres.",
            ));
        }
        let lignes = contenu.tableaux.iter().map(|t| t.lignes.len()).sum();
        if lignes > plafond {
            return Err(trop_long(plafond));
        }
        Ok(Fichier {
            rapport: contenu.code,
            titre: contenu.titre,
            nom: self.nom(&contenu, &contexte),
            lignes,
            tableaux: contenu.tableaux.iter().map(|t| t.code).collect(),
            octets: match self.format {
                FormatExport::Csv => csv::rendre(contenu.tableaux.swap_remove(0)).into_bytes(),
                FormatExport::Excel => {
                    let tableaux = std::mem::take(&mut contenu.tableaux);
                    excel::rendre(&contenu, tableaux, &contexte)
                }
                FormatExport::Pdf => {
                    let logo = contexte::logo(op).await?;
                    let logo = logo.and_then(|fichier| Image::lire(&fichier).ok());
                    let tableaux: Vec<_> = contenu.tableaux.iter().collect();
                    pdf::rendre(&contenu, &tableaux, &contexte, logo)
                }
            },
        })
    }

    /// Trace d'un fichier remis ou rangé, pour le journal d'audit.
    pub fn trace(&self, fichier: &Fichier) -> Value {
        json!({
            "report": fichier.rapport, "format": self.format.code(), "rows": fichier.lignes,
            "filters": self.filtres.en_json(), "tables": fichier.tableaux,
        })
    }

    /// « rapport-finances-par-classe-2026-2027.csv », sans accent ni espace.
    fn nom(&self, rapport: &Rapport, contexte: &Contexte) -> String {
        let tableau = self.tableau.as_ref().and(rapport.tableaux.first());
        let brut = format!(
            "rapport {} {} {}",
            rapport.titre,
            tableau
                .map(|tableau| tableau.titre.as_str())
                .unwrap_or_default(),
            contexte.annee_nom
        );
        let nom = normaliser(&brut)
            .chars()
            .map(|c| if c.is_ascii_alphanumeric() { c } else { '-' })
            .collect::<String>()
            .split('-')
            .filter(|partie| !partie.is_empty())
            .collect::<Vec<_>>()
            .join("-");
        format!("{nom}.{}", self.format.code())
    }
}

/// `GET /reports/{report}/export?format=csv|xlsx|pdf&table=…`.
pub async fn exporter(
    acteur: Acteur,
    State(etat): State<AppState>,
    Path(code): Path<String>,
    Query(parametres): Query<HashMap<String, String>>,
) -> Resultat {
    let format = FormatExport::lire(parametres.get("format").map_or("csv", String::as_str))?;
    let filtres = Filtres::lire(&parametres)?;
    let tableau = parametres.get("table").filter(|table| !table.is_empty());
    let mut op = acteur.ouvrir(&etat, "report.export").await?;
    let commande = Commande {
        rapport: TypeRapport::lire(&code)?,
        format,
        tableau: tableau.cloned(),
        filtres,
    };
    let fichier = commande.produire(&mut op, format.plafond()).await?;
    let id = Uuid::now_v7();
    sqlx::query(
        "INSERT INTO export_jobs
             (id, tenant_id, requested_by, report_type, format, table_code, filters, row_count,
              status, completed_at)
         VALUES ($1, $2, $3, $4, $5, $6, $7, $8, 'completed', now())",
    )
    .bind(id)
    .bind(acteur.tenant_id())
    .bind(acteur.user_id())
    .bind(fichier.rapport)
    .bind(format.code())
    .bind(&commande.tableau)
    .bind(commande.filtres.en_json())
    .bind(i32::try_from(fichier.lignes).unwrap_or(i32::MAX))
    .execute(&mut *op)
    .await?;
    let trace = commande.trace(&fichier);
    op.auditer("report.exported", "report", Some(id), None, Some(&trace))
        .await?;
    op.valider().await?;
    Ok((
        [
            (header::CONTENT_TYPE, format.type_mime().to_string()),
            (
                header::CONTENT_DISPOSITION,
                format!("attachment; filename=\"{}\"", fichier.nom),
            ),
            (header::CACHE_CONTROL, "no-store".to_string()),
        ],
        fichier.octets,
    )
        .into_response())
}
