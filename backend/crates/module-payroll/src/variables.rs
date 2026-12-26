//! Absences non payées et quantités du mois : heures supplémentaires,
//! vacations, jours de prime (US-14-02). Le cycle du mois les reprend au calcul
//! (`preparation.rs`) ; approuvé, il les fige, annulé, il les libère.
//!
//! Aucun montant ne passe ici : le prix de l'unité est celui de la rubrique.

use axum::Json;
use axum::extract::State;
use axum::http::StatusCode;
use axum::response::IntoResponse;
use chrono::{Months, NaiveDate};
use kernel::texte::nom_affiche;
use rust_decimal::Decimal;
use serde::{Deserialize, Serialize};
use serde_json::{Value, json};
use socle::{
    Acteur, AppState, CleIdempotence, Corps, ErreurApi, Operation, Pagination, PaginationLarge,
    Resultat, contient_les_mots, mots_recherche, page,
};
use uuid::Uuid;

use crate::commun::{
    Controle, Etablissement, Filtres, Identifiant, exiger_piece, introuvable, pieces_lisibles,
    regle_champ, taux_json,
};
use crate::cycles::Cycle;
use crate::format::libelle_mois;

/// Au-delà, une faute de frappe plutôt que des heures.
const QUANTITE_MAX: i64 = 10_000;

#[derive(sqlx::FromRow)]
struct Variable {
    id: Uuid,
    employee_id: Uuid,
    employee_number: String,
    last_name: String,
    middle_name: Option<String>,
    first_name: String,
    month: NaiveDate,
    kind: String,
    component_id: Option<Uuid>,
    component_code: Option<String>,
    component_name: Option<String>,
    unit_label: Option<String>,
    quantity: Decimal,
    reason: Option<String>,
    document_id: Option<Uuid>,
    payroll_run_id: Option<Uuid>,
    version: i64,
}

impl Variable {
    fn json(&self) -> Value {
        json!({
            "id": self.id,
            "employee": {
                "id": self.employee_id,
                "last_name": self.last_name,
                "middle_name": self.middle_name,
                "first_name": self.first_name,
                "display_name":
                    nom_affiche(&self.last_name, self.middle_name.as_deref(), &self.first_name),
                "employee_number": self.employee_number,
            },
            "month": self.month.format("%Y-%m").to_string(),
            "kind": self.kind,
            "component": self.component_id.map(|id| json!({
                "id": id,
                "name": self.component_name,
                "unit_label": self.unit_label,
            })),
            "quantity": taux_json(Some(self.quantity)),
            "reason": self.reason,
            "document_id": self.document_id,
            "locked": self.payroll_run_id.is_some(),
            "version": self.version,
        })
    }

    fn trace(&self) -> Value {
        json!({
            "employee_id": self.employee_id,
            "month": self.month,
            "kind": self.kind,
            "component_code": self.component_code,
            "quantity": taux_json(Some(self.quantity)),
            "reason": self.reason,
            "document_id": self.document_id,
        })
    }

    /// Refuse un changement sur une ligne payée, ou lue avant celui d'un autre.
    fn exiger_modifiable(&self, version: i64) -> Result<(), ErreurApi> {
        if self.payroll_run_id.is_some() {
            return Err(ErreurApi::conflit(
                "PAYROLL_VARIABLE_LOCKED",
                "Une paie approuvée ou versée a déjà repris cette ligne : elle ne change plus.",
            ));
        }
        if self.version != version {
            return Err(ErreurApi::version_perimee());
        }
        Ok(())
    }
}

macro_rules! source {
    () => {
        " FROM payroll_variables v
          JOIN employees e ON e.tenant_id = v.tenant_id AND e.id = v.employee_id
          JOIN persons p ON p.tenant_id = e.tenant_id AND p.id = e.person_id
          LEFT JOIN salary_components s ON s.tenant_id = v.tenant_id AND s.id = v.component_id "
    };
}

macro_rules! selection {
    ($suite:expr) => {
        concat!(
            "SELECT v.id, v.employee_id, e.employee_number, p.last_name, p.middle_name,
                    p.first_name, v.month, v.kind, v.component_id, s.code AS component_code,
                    s.name AS component_name, s.unit_label, v.quantity, v.reason, v.document_id,
                    v.payroll_run_id, v.version",
            source!(),
            $suite
        )
    };
}

/// Lignes du mois `$2`, sans les employés que le cycle `$3` écarte.
macro_rules! du_mois {
    () => {
        " WHERE v.tenant_id = $1 AND v.month = $2
            AND NOT EXISTS (SELECT 1 FROM payroll_run_exclusions x
                             WHERE x.tenant_id = v.tenant_id AND x.payroll_run_id = $3
                               AND x.employee_id = v.employee_id) "
    };
}

/// L'employé porte chaque mot de `$4`, dans son nom ou son matricule.
macro_rules! cherchee {
    () => {
        contient_les_mots!(
            "concat_ws(' ', p.last_name, p.middle_name, p.first_name, e.employee_number)",
            "$4"
        )
    };
}

async fn une(op: &mut Operation<'_>, id: Uuid) -> Result<Variable, ErreurApi> {
    let tenant_id = op.acteur.tenant_id();
    sqlx::query_as(selection!(" WHERE v.tenant_id = $1 AND v.id = $2"))
        .bind(tenant_id)
        .bind(id)
        .fetch_optional(&mut **op)
        .await?
        .ok_or_else(introuvable)
}

/// « 2027-01 » : premier jour de ce mois.
pub(crate) fn premier_jour(mois: &str) -> Result<NaiveDate, ErreurApi> {
    format!("{mois}-01")
        .parse()
        .map_err(|_| ErreurApi::validation(vec!["month : Indiquez un mois (AAAA-MM).".into()]))
}

/// Dernier jour du mois qui commence à cette date.
pub(crate) fn dernier_jour(debut: NaiveDate) -> NaiveDate {
    debut
        .checked_add_months(Months::new(1))
        .and_then(|suivant| suivant.pred_opt())
        .unwrap_or(debut)
}

#[derive(Debug, Deserialize)]
pub struct FiltresDuMois {
    month: String,
    /// Cherche l'employé, par son nom ou son matricule.
    q: Option<String>,
    /// Seulement ce que ce cycle reprend : ses employés écartés n'y sont pas.
    run_id: Option<Uuid>,
}

/// Page des lignes d'un mois. `summary` compte tout le mois, quelles que soient
/// la page et la recherche. `run` : paie du mois, pour que l'écran dise ce que
/// devient une saisie quand ce mois est déjà approuvé ou versé.
pub async fn lister(
    acteur: Acteur,
    State(etat): State<AppState>,
    Filtres(filtre): Filtres<FiltresDuMois>,
    Filtres(pagination): Filtres<PaginationLarge>,
) -> Resultat {
    let mut op = acteur.ouvrir_etablissement(&etat, "payroll.create").await?;
    let mois = premier_jour(&filtre.month)?;
    let pagination = Pagination::from(pagination);
    let mots = mots_recherche(filtre.q.as_deref());
    let (total, absences, quantites, en_heures): (i64, i64, i64, i64) = sqlx::query_as(concat!(
        "SELECT count(*) FILTER (WHERE ",
        cherchee!(),
        "), count(*) FILTER (WHERE v.kind = 'absence'),
            count(*) FILTER (WHERE v.kind = 'quantity'),
            count(*) FILTER (WHERE lower(s.unit_label) LIKE 'heure%')",
        source!(),
        du_mois!(),
    ))
    .bind(acteur.tenant_id())
    .bind(mois)
    .bind(filtre.run_id)
    .bind(&mots)
    .fetch_one(&mut *op)
    .await?;
    let mut variables: Vec<Variable> = sqlx::query_as(selection!(concat!(
        du_mois!(),
        " AND ",
        cherchee!(),
        " ORDER BY p.search_name, e.employee_number, v.kind, s.sequence, v.created_at, v.id
          LIMIT $5 OFFSET $6"
    )))
    .bind(acteur.tenant_id())
    .bind(mois)
    .bind(filtre.run_id)
    .bind(&mots)
    .bind(pagination.limite())
    .bind(pagination.decalage())
    .fetch_all(&mut *op)
    .await?;
    let pieces = variables.iter().filter_map(|variable| variable.document_id);
    let lisibles = pieces_lisibles(&mut op, pieces.collect()).await?;
    for variable in &mut variables {
        variable.document_id = variable
            .document_id
            .filter(|piece| lisibles.contains(piece));
    }
    let cycle: Option<(Uuid, String)> = sqlx::query_as(
        "SELECT id, status FROM payroll_runs
         WHERE tenant_id = $1 AND period_start = $2 AND status <> 'cancelled'
           AND corrects_run_id IS NULL AND reverses_run_id IS NULL",
    )
    .bind(acteur.tenant_id())
    .bind(mois)
    .fetch_optional(&mut *op)
    .await?;
    op.valider().await?;
    let items = variables.iter().map(Variable::json).collect();
    let mut corps = page(items, total, &pagination);
    corps["summary"] = json!({
        "absences": absences,
        "quantities": quantites,
        // Parmi les quantités : une vacation ou un jour de prime n'en est pas une.
        "hours": en_heures,
    });
    corps["run"] = json!(cycle.map(|(id, statut)| json!({ "id": id, "status": statut })));
    Ok(Json(corps).into_response())
}

/// Retient les cycles du mois le temps d'une écriture : une approbation menée
/// au même moment attend, et voit la saisie, ou passe avant, et la saisie le voit.
async fn retenir_cycles(op: &mut Operation<'_>, mois: NaiveDate) -> Result<Vec<String>, ErreurApi> {
    let tenant_id = op.acteur.tenant_id();
    Ok(sqlx::query_scalar(
        "SELECT status FROM payroll_runs
         WHERE tenant_id = $1 AND period_start = $2 ORDER BY id FOR SHARE",
    )
    .bind(tenant_id)
    .bind(mois)
    .fetch_all(&mut **op)
    .await?)
}

#[derive(Debug, Deserialize, Serialize)]
pub struct Saisie {
    employee_id: Uuid,
    month: String,
    kind: String,
    component_id: Option<Uuid>,
    quantity: Decimal,
    reason: Option<String>,
    #[serde(skip_serializing_if = "Option::is_none")]
    document_id: Option<Uuid>,
}

fn controler_quantite(controle: &mut Controle, nature: &str, mois: NaiveDate, quantite: Decimal) {
    let maximum = if nature == "absence" {
        (dernier_jour(mois) - mois).num_days() + 1
    } else {
        QUANTITE_MAX
    };
    controle.quantite("quantity", quantite, maximum);
}

fn controler_motif(controle: &mut Controle, motif: Option<&str>) -> Option<String> {
    motif
        .map(|motif| controle.texte("reason", motif, (0, 300), ""))
        .filter(|motif| !motif.is_empty())
}

const PORTEE: &str = "payroll.variable";

/// Rejouable avec la même clé : deux absences pareilles sont permises, et une
/// réponse perdue ferait sinon retenir la même deux fois.
pub async fn creer(
    acteur: Acteur,
    State(etat): State<AppState>,
    cle: CleIdempotence,
    Corps(saisie): Corps<Saisie>,
) -> Resultat {
    let mut op = acteur.ouvrir_etablissement(&etat, "payroll.create").await?;
    if let Some(reponse) = op.reprendre(PORTEE, &cle, &saisie).await? {
        return Ok(reponse);
    }
    let mois = premier_jour(&saisie.month)?;
    let mut controle = Controle::default();
    let jour = Etablissement::lire(&mut op).await?.jour;
    if mois > jour + Months::new(1) {
        controle.refuser("month", "Un mois se saisit au plus tôt le mois précédent.");
    }
    match (saisie.kind.as_str(), saisie.component_id) {
        ("absence", None) | ("quantity", Some(_)) => {}
        ("absence", Some(_)) => {
            controle.refuser("component_id", "Une absence n'a pas de rubrique.");
        }
        ("quantity", None) => {
            controle.refuser("component_id", "Choisissez une rubrique à l'unité.");
        }
        _ => controle.refuser("kind", "Choisissez une absence ou une quantité."),
    }
    controler_quantite(&mut controle, &saisie.kind, mois, saisie.quantity);
    let motif = controler_motif(&mut controle, saisie.reason.as_deref());
    controle.conclure()?;
    if retenir_cycles(&mut op, mois)
        .await?
        .iter()
        .any(|statut| statut == "approved")
    {
        return Err(ErreurApi::conflit(
            "PAYROLL_RUN_STATUS",
            "La paie de ce mois est approuvée et attend son versement : elle ne reçoit plus rien. \
             Annulez-la, ou attendez qu'elle soit versée pour la corriger.",
        ));
    }
    controler_contrat(&mut op, &saisie, mois).await?;
    exiger_piece(&mut op, "document_id", saisie.document_id).await?;
    let id = Uuid::now_v7();
    sqlx::query(
        "INSERT INTO payroll_variables
             (id, tenant_id, employee_id, month, kind, component_id, quantity, reason, created_by,
              document_id)
         VALUES ($1, $2, $3, $4, $5, $6, $7, $8, $9, $10)",
    )
    .bind(id)
    .bind(acteur.tenant_id())
    .bind(saisie.employee_id)
    .bind(mois)
    .bind(&saisie.kind)
    .bind(saisie.component_id)
    .bind(saisie.quantity)
    .bind(&motif)
    .bind(acteur.user_id())
    .bind(saisie.document_id)
    .execute(&mut *op)
    .await
    .map_err(|err| {
        ErreurApi::contrainte(
            err,
            &[(
                "payroll_variables_quantite_unique",
                "PAYROLL_VARIABLE_EXISTS",
                "Cette rubrique est déjà saisie pour cet employé ce mois-là : modifiez sa quantité.",
            )],
        )
    })?;
    let variable = une(&mut op, id).await?;
    op.auditer(
        "payroll.variable_saved",
        "payroll_variable",
        Some(id),
        None,
        Some(&variable.trace()),
    )
    .await?;
    let reponse = op
        .memoriser(PORTEE, &cle, StatusCode::CREATED, variable.json())
        .await?;
    op.valider().await?;
    Ok(reponse)
}

/// Sans contrat ce mois-là, ou avec un prix dans une autre devise, la ligne ne
/// pourrait pas être payée : mieux vaut le dire à la saisie qu'au calcul.
async fn controler_contrat(
    op: &mut Operation<'_>,
    saisie: &Saisie,
    mois: NaiveDate,
) -> Result<(), ErreurApi> {
    let tenant_id = op.acteur.tenant_id();
    let contrat: Option<Option<String>> = sqlx::query_scalar(
        "SELECT (SELECT c.currency FROM contracts c
                  WHERE c.tenant_id = e.tenant_id AND c.employee_id = e.id
                    AND c.status IN ('active', 'suspended', 'ended', 'terminated')
                    AND c.start_date <= $4 AND (c.end_date IS NULL OR c.end_date >= $3)
                  ORDER BY c.start_date DESC LIMIT 1)
         FROM employees e WHERE e.tenant_id = $1 AND e.id = $2",
    )
    .bind(tenant_id)
    .bind(saisie.employee_id)
    .bind(mois)
    .bind(dernier_jour(mois))
    .fetch_optional(&mut **op)
    .await?;
    let Some(contrat) = contrat else {
        return Err(ErreurApi::validation(vec![
            "employee_id : Choisissez un employé de l'établissement.".into(),
        ]));
    };
    let Some(devise) = contrat else {
        return Err(regle_champ(
            "NO_ACTIVE_CONTRACT",
            "employee_id",
            &format!(
                "Cet employé n'a pas de contrat en {} : rien ne pourrait être payé ni retenu.",
                libelle_mois(mois).to_lowercase()
            ),
        ));
    };
    let Some(rubrique) = saisie.component_id else {
        return Ok(());
    };
    let prix: Option<Option<String>> = sqlx::query_scalar(
        "SELECT currency FROM salary_components
         WHERE tenant_id = $1 AND id = $2 AND calculation_type = 'per_unit' AND active",
    )
    .bind(tenant_id)
    .bind(rubrique)
    .fetch_optional(&mut **op)
    .await?;
    match prix {
        None => Err(ErreurApi::validation(vec![
            "component_id : Choisissez une rubrique à l'unité active.".into(),
        ])),
        Some(prix) if prix.as_ref() != Some(&devise) => Err(regle_champ(
            "PAYROLL_CURRENCY_MISMATCH",
            "component_id",
            &format!(
                "Le contrat de cet employé est en {devise} : le prix de l'unité doit l'être aussi."
            ),
        )),
        Some(_) => Ok(()),
    }
}

/// Verrouille les cycles du mois puis la ligne, dans l'ordre d'une approbation.
async fn verrouiller(op: &mut Operation<'_>, id: Uuid) -> Result<Variable, ErreurApi> {
    let tenant_id = op.acteur.tenant_id();
    let mois = une(op, id).await?.month;
    retenir_cycles(op, mois).await?;
    sqlx::query("SELECT 1 FROM payroll_variables WHERE tenant_id = $1 AND id = $2 FOR UPDATE")
        .bind(tenant_id)
        .bind(id)
        .execute(&mut **op)
        .await?;
    une(op, id).await
}

/// L'employé, le mois et la rubrique d'une ligne ne changent pas : on la retire
/// et on en saisit une autre.
#[derive(Debug, Deserialize)]
pub struct Modification {
    quantity: Decimal,
    reason: Option<String>,
    version: i64,
}

pub async fn modifier(
    acteur: Acteur,
    State(etat): State<AppState>,
    Identifiant(id): Identifiant,
    Corps(saisie): Corps<Modification>,
) -> Resultat {
    let mut op = acteur.ouvrir_etablissement(&etat, "payroll.create").await?;
    let avant = verrouiller(&mut op, id).await?;
    avant.exiger_modifiable(saisie.version)?;
    let mut controle = Controle::default();
    controler_quantite(&mut controle, &avant.kind, avant.month, saisie.quantity);
    let motif = controler_motif(&mut controle, saisie.reason.as_deref());
    controle.conclure()?;
    sqlx::query(
        "UPDATE payroll_variables
         SET quantity = $3, reason = $4, updated_at = now(), version = version + 1
         WHERE tenant_id = $1 AND id = $2",
    )
    .bind(acteur.tenant_id())
    .bind(id)
    .bind(saisie.quantity)
    .bind(&motif)
    .execute(&mut *op)
    .await?;
    let apres = une(&mut op, id).await?;
    op.auditer(
        "payroll.variable_saved",
        "payroll_variable",
        Some(id),
        Some(&avant.trace()),
        Some(&apres.trace()),
    )
    .await?;
    op.valider().await?;
    Ok(Json(apres.json()).into_response())
}

#[derive(Debug, Deserialize)]
pub struct VersionLue {
    version: i64,
}

pub async fn supprimer(
    acteur: Acteur,
    State(etat): State<AppState>,
    Identifiant(id): Identifiant,
    Filtres(lue): Filtres<VersionLue>,
) -> Resultat {
    let mut op = acteur.ouvrir_etablissement(&etat, "payroll.create").await?;
    let avant = verrouiller(&mut op, id).await?;
    avant.exiger_modifiable(lue.version)?;
    sqlx::query("DELETE FROM payroll_variables WHERE tenant_id = $1 AND id = $2")
        .bind(acteur.tenant_id())
        .bind(id)
        .execute(&mut *op)
        .await?;
    op.auditer(
        "payroll.variable_deleted",
        "payroll_variable",
        Some(id),
        Some(&avant.trace()),
        None,
    )
    .await?;
    op.valider().await?;
    Ok(StatusCode::NO_CONTENT.into_response())
}

/// Avant de vérifier le calcul à approuver : le prix vérifié est aussi celui que
/// [`figer`] gardera. Personne ne le change entre les deux.
pub(crate) async fn verrouiller_prix(
    op: &mut Operation<'_>,
    cycle: &Cycle,
) -> Result<(), ErreurApi> {
    let tenant_id = op.acteur.tenant_id();
    sqlx::query(
        "SELECT 1 FROM salary_components s
         WHERE s.tenant_id = $1
           AND EXISTS (SELECT 1 FROM payroll_variables v
                        WHERE v.tenant_id = s.tenant_id AND v.component_id = s.id
                          AND v.month = $2)
         ORDER BY s.id FOR SHARE",
    )
    .bind(tenant_id)
    .bind(cycle.period_start)
    .execute(&mut **op)
    .await?;
    Ok(())
}

/// À l'approbation : les lignes des employés payés par le cycle ne changent
/// plus, et gardent le prix de l'unité qu'il a appliqué.
pub(crate) async fn figer(op: &mut Operation<'_>, cycle: &Cycle) -> Result<(), ErreurApi> {
    let tenant_id = op.acteur.tenant_id();
    sqlx::query(
        "UPDATE payroll_variables v
         SET payroll_run_id = $2, updated_at = now(), version = version + 1,
             unit_amount_minor = (SELECT s.default_amount_minor FROM salary_components s
                                   WHERE s.tenant_id = v.tenant_id AND s.id = v.component_id)
         WHERE v.tenant_id = $1 AND v.month = $3 AND v.payroll_run_id IS NULL
           AND EXISTS (SELECT 1 FROM payroll_items i
                        WHERE i.tenant_id = v.tenant_id AND i.payroll_run_id = $2
                          AND i.employee_id = v.employee_id)",
    )
    .bind(tenant_id)
    .bind(cycle.id)
    .bind(cycle.period_start)
    .execute(&mut **op)
    .await?;
    Ok(())
}

/// Un cycle annulé rend ses lignes au suivant, au prix du catalogue. Une rubrique
/// n'a qu'une ligne libre par mois : des heures saisies depuis le versement
/// reçoivent celles qui reviennent.
pub(crate) async fn liberer(op: &mut Operation<'_>, cycle: &Cycle) -> Result<(), ErreurApi> {
    let tenant_id = op.acteur.tenant_id();
    let jointes: Vec<Uuid> = sqlx::query_scalar(
        "WITH rendue AS (
             DELETE FROM payroll_variables r
             USING payroll_variables l
             WHERE r.tenant_id = $1 AND r.payroll_run_id = $2 AND r.month = $3
               AND r.kind = 'quantity' AND l.tenant_id = r.tenant_id
               AND l.employee_id = r.employee_id AND l.month = r.month
               AND l.component_id = r.component_id AND l.payroll_run_id IS NULL
             RETURNING l.id, r.quantity, r.reason)
         UPDATE payroll_variables l
         SET quantity = l.quantity + r.quantity, updated_at = now(), version = l.version + 1,
             reason = nullif(left(concat_ws(' ; ', r.reason, l.reason), 300), '')
         FROM rendue r WHERE l.tenant_id = $1 AND l.id = r.id
         RETURNING l.id",
    )
    .bind(tenant_id)
    .bind(cycle.id)
    .bind(cycle.period_start)
    .fetch_all(&mut **op)
    .await?;
    for id in jointes {
        let trace = une(op, id).await?.trace();
        op.auditer(
            "payroll.variable_saved",
            "payroll_variable",
            Some(id),
            None,
            Some(&trace),
        )
        .await?;
    }
    sqlx::query(
        "UPDATE payroll_variables
         SET payroll_run_id = NULL, unit_amount_minor = NULL, updated_at = now(),
             version = version + 1
         WHERE tenant_id = $1 AND month = $3 AND payroll_run_id = $2",
    )
    .bind(tenant_id)
    .bind(cycle.id)
    .bind(cycle.period_start)
    .execute(&mut **op)
    .await?;
    Ok(())
}
