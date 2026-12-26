//! Employés en paie et rubriques de leurs contrats : primes, retenues et
//! éléments ponctuels d'un mois, toujours datés (FR-HR-007, FR-PAY-007).

use axum::Json;
use axum::extract::State;
use axum::http::StatusCode;
use axum::response::IntoResponse;
use chrono::NaiveDate;
use kernel::texte::{nom_affiche, normaliser};
use rust_decimal::Decimal;
use serde::Deserialize;
use serde_json::{Value, json};
use socle::{Acteur, AppState, Corps, ErreurApi, Operation, Pagination, Resultat, page};
use uuid::Uuid;

use crate::commun::{
    Controle, Filtres, Identifiant, Identifiants, Montants, exiger_piece, introuvable,
    pieces_lisibles, taux_json,
};
use crate::rubriques::{refuser_a_l_unite, valeur_du_contrat};
use crate::variables::{dernier_jour, premier_jour};

#[derive(Debug, Deserialize)]
pub struct Recherche {
    q: Option<String>,
    /// « 2027-01 » : ajoute qui est parti, mais avait un contrat ce mois-là. Sa
    /// dernière paie a aussi des absences et des heures.
    month: Option<String>,
    /// Ajoute qui a quitté l'école : une somme exceptionnelle peut encore lui revenir.
    #[serde(default)]
    include_left: bool,
    /// `name`, `function`, `salary` ; `-` devant pour l'inverse.
    sort: Option<String>,
}

#[derive(sqlx::FromRow)]
struct EmployePaye {
    id: Uuid,
    employee_number: String,
    function_title: String,
    status: String,
    last_name: String,
    middle_name: Option<String>,
    first_name: String,
    contract_id: Option<Uuid>,
    contract_status: Option<String>,
    start_date: Option<NaiveDate>,
    end_date: Option<NaiveDate>,
    currency: Option<String>,
    salary_minor: Option<i64>,
    components_count: i64,
    advances_minor: Option<i64>,
    total: i64,
}

/// `GET /payroll/employees` : personnel avec son contrat du moment et le
/// salaire en vigueur aujourd'hui.
pub async fn employes(
    acteur: Acteur,
    State(etat): State<AppState>,
    Filtres(pagination): Filtres<Pagination>,
    Filtres(filtres): Filtres<Recherche>,
) -> Resultat {
    let mut op = acteur.ouvrir_etablissement(&etat, "payroll.read").await?;
    let montants = Montants::de(&mut op).await?;
    let recherche = filtres
        .q
        .as_deref()
        .map(normaliser)
        .filter(|q| !q.is_empty());
    let mois = filtres.month.as_deref().map(premier_jour).transpose()?;
    // Un classement par salaire dirait qui gagne le plus à qui ne voit pas les sommes.
    let tri = filtres
        .sort
        .as_deref()
        .filter(|tri| montants.visibles || !tri.ends_with("salary"));
    let lire = |limite: i64, decalage: i64| {
        sqlx::query_as(EMPLOYES)
            .bind(acteur.tenant_id())
            .bind(&recherche)
            .bind(limite)
            .bind(decalage)
            .bind(mois)
            .bind(mois.map(dernier_jour))
            .bind(tri)
            .bind(filtres.include_left)
    };
    let employes: Vec<EmployePaye> = lire(pagination.limite(), pagination.decalage())
        .fetch_all(&mut *op)
        .await?;
    let total = match employes.first() {
        Some(employe) => employe.total,
        None if pagination.decalage() > 0 => {
            let premiere: Option<EmployePaye> = lire(1, 0).fetch_optional(&mut *op).await?;
            premiere.map_or(0, |employe| employe.total)
        }
        None => 0,
    };
    op.valider().await?;
    let items: Vec<Value> = employes
        .into_iter()
        .map(|e| {
            json!({
                "id": e.id,
                "employee_number": e.employee_number,
                "function_title": e.function_title,
                "status": e.status,
                "display_name": nom_affiche(&e.last_name, e.middle_name.as_deref(), &e.first_name),
                "contract": e.contract_id.map(|id| json!({
                    "id": id,
                    "status": e.contract_status,
                    "start_date": e.start_date,
                    "end_date": e.end_date,
                    "currency": e.currency,
                    "salary_minor": montants.json(e.salary_minor),
                })),
                "components_count": e.components_count,
                "advances_remaining_minor": montants.json(e.advances_minor),
            })
        })
        .collect();
    let mut corps = page(items, total, &pagination);
    corps["amounts_visible"] = json!(montants.visibles);
    Ok(Json(corps).into_response())
}

const EMPLOYES: &str = "SELECT e.id, e.employee_number, e.function_title, e.status,
                p.last_name, p.middle_name, p.first_name,
                c.id AS contract_id, c.status AS contract_status, c.start_date, c.end_date,
                c.currency, coalesce(s.base_salary_minor, c.base_salary_minor) AS salary_minor,
                (SELECT count(*) FROM contract_salary_components k
                  WHERE k.tenant_id = e.tenant_id AND k.contract_id = c.id
                    AND k.effective_from <= current_date
                    AND (k.effective_to IS NULL OR k.effective_to >= current_date))
                    AS components_count,
                (SELECT sum(a.remaining_minor)::bigint FROM employee_advances a
                  WHERE a.tenant_id = e.tenant_id AND a.employee_id = e.id
                    AND a.status = 'approved' AND a.currency = c.currency) AS advances_minor,
                count(*) OVER () AS total
         FROM employees e
         JOIN persons p ON p.tenant_id = e.tenant_id AND p.id = e.person_id
         LEFT JOIN LATERAL (
             SELECT c.* FROM contracts c
             WHERE c.tenant_id = e.tenant_id AND c.employee_id = e.id
               AND c.status IN ('active', 'suspended')
             ORDER BY c.start_date DESC LIMIT 1) c ON true
         LEFT JOIN LATERAL (
             SELECT r.base_salary_minor FROM salary_revisions r
             WHERE r.tenant_id = c.tenant_id AND r.contract_id = c.id
               AND r.effective_date <= current_date
             ORDER BY r.effective_date DESC, r.created_at DESC LIMIT 1) s ON true
         WHERE e.tenant_id = $1
           AND (e.status NOT IN ('terminated', 'archived')
                OR ($8 AND e.status = 'terminated')
                OR EXISTS (SELECT 1 FROM contracts k
                            WHERE k.tenant_id = e.tenant_id AND k.employee_id = e.id
                              AND k.status IN ('active', 'suspended', 'ended', 'terminated')
                              AND k.start_date <= $6
                              AND (k.end_date IS NULL OR k.end_date >= $5)))
           AND ($2::text IS NULL OR strpos(p.search_name, $2) > 0
                OR strpos(lower(e.employee_number), $2) > 0)
         ORDER BY CASE WHEN $7 = '-name' THEN p.search_name END DESC,
                  CASE WHEN $7 = 'function' THEN e.function_title END,
                  CASE WHEN $7 = '-function' THEN e.function_title END DESC,
                  CASE WHEN $7 IN ('salary', '-salary') THEN c.currency END,
                  CASE WHEN $7 = 'salary'
                       THEN coalesce(s.base_salary_minor, c.base_salary_minor) END,
                  CASE WHEN $7 = '-salary'
                       THEN coalesce(s.base_salary_minor, c.base_salary_minor) END DESC NULLS LAST,
                  p.search_name, e.employee_number
         LIMIT $3 OFFSET $4";

struct Contrat {
    id: Uuid,
    employe: Uuid,
    nom: String,
    matricule: String,
    devise: String,
    debut: NaiveDate,
    fin: Option<NaiveDate>,
    statut: String,
}

type LigneContrat = (
    Uuid,
    String,
    Option<String>,
    String,
    String,
    String,
    NaiveDate,
    Option<NaiveDate>,
    String,
);

async fn contrat(op: &mut Operation<'_>, id: Uuid) -> Result<Contrat, ErreurApi> {
    let tenant_id = op.acteur.tenant_id();
    let ligne: Option<LigneContrat> = sqlx::query_as(
        "SELECT c.employee_id, p.last_name, p.middle_name, p.first_name, e.employee_number,
                c.currency, c.start_date, c.end_date, c.status
         FROM contracts c
         JOIN employees e ON e.tenant_id = c.tenant_id AND e.id = c.employee_id
         JOIN persons p ON p.tenant_id = e.tenant_id AND p.id = e.person_id
         WHERE c.tenant_id = $1 AND c.id = $2",
    )
    .bind(tenant_id)
    .bind(id)
    .fetch_optional(&mut **op)
    .await?;
    let (employe, nom, post_nom, prenom, matricule, devise, debut, fin, statut) =
        ligne.ok_or_else(introuvable)?;
    Ok(Contrat {
        id,
        employe,
        nom: nom_affiche(&nom, post_nom.as_deref(), &prenom),
        matricule,
        devise,
        debut,
        fin,
        statut,
    })
}

#[derive(sqlx::FromRow)]
struct Rattachement {
    id: Uuid,
    component_id: Uuid,
    code: String,
    name: String,
    kind: String,
    calculation_type: String,
    base: String,
    percentage: Option<Decimal>,
    amount_minor: Option<i64>,
    reason: Option<String>,
    document_id: Option<Uuid>,
    effective_from: NaiveDate,
    effective_to: Option<NaiveDate>,
    current: bool,
    used: bool,
}

impl Rattachement {
    fn json(&self, devise: &str) -> Value {
        json!({
            "id": self.id,
            "component": {
                "id": self.component_id,
                "code": self.code,
                "name": self.name,
                "kind": self.kind,
                "calculation_type": self.calculation_type,
                "base": self.base,
            },
            "percentage": taux_json(self.percentage),
            "amount_minor": self.amount_minor,
            "currency": devise,
            "reason": self.reason,
            "document_id": self.document_id,
            "effective_from": self.effective_from,
            "effective_to": self.effective_to,
            "current": self.current,
            "used": self.used,
        })
    }
}

/// `used` : la rubrique figure sur une paie approuvée ou versée qui recoupe la
/// durée du rattachement ; il se termine alors, il ne se supprime plus.
async fn rattachements(
    op: &mut Operation<'_>,
    contrat: Uuid,
    id: Option<Uuid>,
) -> Result<Vec<Rattachement>, ErreurApi> {
    let tenant_id = op.acteur.tenant_id();
    let mut lignes: Vec<Rattachement> = sqlx::query_as(
        "SELECT k.id, k.component_id, s.code, s.name, s.kind, s.calculation_type, s.base,
                coalesce(k.percentage, s.default_percentage) AS percentage,
                coalesce(k.amount_minor, CASE WHEN s.currency = c.currency
                                              THEN s.default_amount_minor END) AS amount_minor,
                k.reason, k.document_id, k.effective_from, k.effective_to,
                (k.effective_from <= current_date
                 AND (k.effective_to IS NULL OR k.effective_to >= current_date)) AS current,
                EXISTS (SELECT 1 FROM payroll_item_details d
                          JOIN payroll_items i
                            ON i.tenant_id = d.tenant_id AND i.id = d.payroll_item_id
                          JOIN payroll_runs r
                            ON r.tenant_id = i.tenant_id AND r.id = i.payroll_run_id
                         WHERE d.tenant_id = k.tenant_id AND d.component_id = k.component_id
                           AND i.employee_id = c.employee_id AND r.status IN ('approved', 'paid')
                           AND r.period_end >= k.effective_from
                           AND (k.effective_to IS NULL OR r.period_start <= k.effective_to)) AS used
         FROM contract_salary_components k
         JOIN salary_components s ON s.tenant_id = k.tenant_id AND s.id = k.component_id
         JOIN contracts c ON c.tenant_id = k.tenant_id AND c.id = k.contract_id
         WHERE k.tenant_id = $1 AND k.contract_id = $2 AND ($3::uuid IS NULL OR k.id = $3)
         ORDER BY CASE s.kind WHEN 'earning' THEN 1 WHEN 'deduction' THEN 2 ELSE 3 END,
                  s.sequence, s.name, k.effective_from DESC",
    )
    .bind(tenant_id)
    .bind(contrat)
    .bind(id)
    .fetch_all(&mut **op)
    .await?;
    let pieces = lignes.iter().filter_map(|ligne| ligne.document_id);
    let lisibles = pieces_lisibles(op, pieces.collect()).await?;
    for ligne in &mut lignes {
        ligne.document_id = ligne.document_id.filter(|piece| lisibles.contains(piece));
    }
    Ok(lignes)
}

/// `GET /payroll/contracts/{id}/components` : réservé à `salary.read`, car
/// même un pourcentage révèle la situation d'un employé.
pub async fn rubriques(
    acteur: Acteur,
    State(etat): State<AppState>,
    Identifiant(id): Identifiant,
) -> Resultat {
    let mut op = acteur.ouvrir_etablissement(&etat, "salary.read").await?;
    let contrat = contrat(&mut op, id).await?;
    let lignes = rattachements(&mut op, id, None).await?;
    op.valider().await?;
    Ok(Json(json!({
        "contract": {
            "id": contrat.id,
            "employee": {
                "id": contrat.employe,
                "display_name": contrat.nom,
                "employee_number": contrat.matricule,
            },
            "currency": contrat.devise,
            "start_date": contrat.debut,
            "end_date": contrat.fin,
            "status": contrat.statut,
        },
        "items": lignes.iter().map(|ligne| ligne.json(&contrat.devise)).collect::<Vec<_>>(),
    }))
    .into_response())
}

#[derive(Debug, Deserialize)]
pub struct SaisieRattachement {
    component_id: Uuid,
    percentage: Option<Decimal>,
    amount_minor: Option<i64>,
    effective_from: NaiveDate,
    effective_to: Option<NaiveDate>,
    /// Exigé d'une prime ou d'une retenue (FR-HR-007) : la fiche de paie l'imprime.
    reason: Option<String>,
    document_id: Option<Uuid>,
    /// Termine la veille la valeur en cours de la même rubrique.
    #[serde(default)]
    replace_current: bool,
}

type ValeursCatalogue = (
    String,
    String,
    String,
    Option<Decimal>,
    Option<i64>,
    Option<String>,
    bool,
);

pub async fn rattacher(
    acteur: Acteur,
    State(etat): State<AppState>,
    Identifiant(id): Identifiant,
    Corps(saisie): Corps<SaisieRattachement>,
) -> Resultat {
    let mut op = acteur.ouvrir_etablissement(&etat, "salary.manage").await?;
    let tenant_id = acteur.tenant_id();
    let contrat = contrat(&mut op, id).await?;
    let catalogue: Option<ValeursCatalogue> = sqlx::query_as(
        "SELECT code, kind, calculation_type, default_percentage, default_amount_minor, currency,
                active
         FROM salary_components WHERE tenant_id = $1 AND id = $2",
    )
    .bind(tenant_id)
    .bind(saisie.component_id)
    .fetch_optional(&mut *op)
    .await?;
    if let Some((_, _, calcul, ..)) = &catalogue {
        refuser_a_l_unite(calcul)?;
    }
    let mut controle = Controle::default();
    let nature = catalogue
        .as_ref()
        .map_or("", |(_, nature, ..)| nature.as_str());
    let motif = controler_motif(&mut controle, nature, saisie.reason.as_deref());
    if saisie
        .effective_to
        .is_some_and(|fin| fin < saisie.effective_from)
    {
        controle.refuser("effective_to", "La fin ne peut pas précéder le début.");
    }
    if saisie.effective_to.is_some_and(|fin| fin < contrat.debut)
        || contrat.fin.is_some_and(|fin| saisie.effective_from > fin)
    {
        controle.refuser(
            "effective_from",
            "Ces dates sont hors de la durée du contrat.",
        );
    }
    if catalogue.as_ref().is_none_or(|(.., active)| !active) {
        controle.refuser("component_id", "Choisissez une rubrique active.");
    }
    controle.conclure()?;
    let Some((code, _, calcul, taux, montant, devise, _)) = catalogue else {
        return Err(introuvable());
    };
    exiger_piece(&mut op, "document_id", saisie.document_id).await?;
    let (taux, montant) = valeur_du_contrat(
        &calcul,
        &contrat.devise,
        (taux, montant, devise.as_deref()),
        (saisie.percentage, saisie.amount_minor),
    )?;
    if saisie.replace_current {
        sqlx::query(
            "UPDATE contract_salary_components SET effective_to = $4 - 1
             WHERE tenant_id = $1 AND contract_id = $2 AND component_id = $3
               AND effective_from < $4 AND (effective_to IS NULL OR effective_to >= $4)",
        )
        .bind(tenant_id)
        .bind(id)
        .bind(saisie.component_id)
        .bind(saisie.effective_from)
        .execute(&mut *op)
        .await?;
    }
    let rattachement = Uuid::now_v7();
    sqlx::query(
        "INSERT INTO contract_salary_components
             (id, tenant_id, contract_id, component_id, percentage, amount_minor, effective_from,
              effective_to, reason, created_by, document_id)
         VALUES ($1, $2, $3, $4, $5, $6, $7, $8, $9, $10, $11)",
    )
    .bind(rattachement)
    .bind(tenant_id)
    .bind(id)
    .bind(saisie.component_id)
    .bind(taux)
    .bind(montant)
    .bind(saisie.effective_from)
    .bind(saisie.effective_to)
    .bind(&motif)
    .bind(acteur.user_id())
    .bind(saisie.document_id)
    .execute(&mut *op)
    .await
    .map_err(|err| {
        ErreurApi::contrainte(
            err,
            &[(
                "contract_salary_components_sans_chevauchement",
                "PAYROLL_COMPONENT_OVERLAP",
                "Cette rubrique s'applique déjà à ce contrat sur ces dates. Remplacez la valeur en \
                 cours ou terminez-la d'abord.",
            )],
        )
    })?;
    op.auditer(
        "payroll.contract_component_saved",
        "contract",
        Some(id),
        None,
        Some(&json!({
            "component_code": code,
            "employee_id": contrat.employe,
            "effective_from": saisie.effective_from,
            "effective_to": saisie.effective_to,
            "replaced_current": saisie.replace_current,
            "reason": motif,
            "document_id": saisie.document_id,
        })),
    )
    .await?;
    let corps = rattachements(&mut op, id, Some(rattachement))
        .await?
        .pop()
        .ok_or_else(introuvable)?
        .json(&contrat.devise);
    op.valider().await?;
    Ok((StatusCode::CREATED, Json(corps)).into_response())
}

/// Une prime et une retenue disent pourquoi ; une contribution de l'employeur ne touche
/// pas le net, son libellé suffit.
pub(crate) fn controler_motif(
    controle: &mut Controle,
    nature: &str,
    motif: Option<&str>,
) -> Option<String> {
    let (minimum, manquant) = match nature {
        "earning" => (3, "Indiquez pourquoi cette prime est versée."),
        "deduction" => (3, "Indiquez pourquoi cette retenue est faite."),
        _ => (0, ""),
    };
    let motif = controle.texte(
        "reason",
        motif.unwrap_or_default(),
        (minimum, 300),
        manquant,
    );
    Some(motif).filter(|motif| !motif.is_empty())
}

#[derive(Debug, Deserialize)]
pub struct Fin {
    effective_to: NaiveDate,
}

pub async fn terminer(
    acteur: Acteur,
    State(etat): State<AppState>,
    Identifiants(contrat_id, id): Identifiants,
    Corps(saisie): Corps<Fin>,
) -> Resultat {
    let mut op = acteur.ouvrir_etablissement(&etat, "salary.manage").await?;
    let contrat = contrat(&mut op, contrat_id).await?;
    let avant = rattachements(&mut op, contrat_id, Some(id))
        .await?
        .pop()
        .ok_or_else(introuvable)?;
    let mut controle = Controle::default();
    if saisie.effective_to < avant.effective_from {
        controle.refuser("effective_to", "La fin ne peut pas précéder le début.");
    } else if avant
        .effective_to
        .is_some_and(|fin| saisie.effective_to > fin)
    {
        controle.refuser(
            "effective_to",
            "Une fin déjà fixée ne se prolonge pas : ajoutez une nouvelle valeur.",
        );
    }
    controle.conclure()?;
    sqlx::query(
        "UPDATE contract_salary_components SET effective_to = $3 WHERE tenant_id = $1 AND id = $2",
    )
    .bind(acteur.tenant_id())
    .bind(id)
    .bind(saisie.effective_to)
    .execute(&mut *op)
    .await?;
    op.auditer(
        "payroll.contract_component_saved",
        "contract",
        Some(contrat_id),
        Some(&json!({ "component_code": avant.code, "effective_to": avant.effective_to })),
        Some(&json!({ "component_code": avant.code, "effective_to": saisie.effective_to })),
    )
    .await?;
    let corps = rattachements(&mut op, contrat_id, Some(id))
        .await?
        .pop()
        .ok_or_else(introuvable)?
        .json(&contrat.devise);
    op.valider().await?;
    Ok(Json(corps).into_response())
}

pub async fn detacher(
    acteur: Acteur,
    State(etat): State<AppState>,
    Identifiants(contrat_id, id): Identifiants,
) -> Resultat {
    let mut op = acteur.ouvrir_etablissement(&etat, "salary.manage").await?;
    let avant = rattachements(&mut op, contrat_id, Some(id))
        .await?
        .pop()
        .ok_or_else(introuvable)?;
    if avant.used {
        return Err(ErreurApi::conflit(
            "PAYROLL_COMPONENT_USED",
            "Cette rubrique figure sur une paie approuvée : terminez-la à une date au lieu de la \
             supprimer.",
        ));
    }
    sqlx::query("DELETE FROM contract_salary_components WHERE tenant_id = $1 AND id = $2")
        .bind(acteur.tenant_id())
        .bind(id)
        .execute(&mut *op)
        .await?;
    op.auditer(
        "payroll.contract_component_saved",
        "contract",
        Some(contrat_id),
        Some(&json!({
            "component_code": avant.code,
            "effective_from": avant.effective_from,
            "effective_to": avant.effective_to,
        })),
        Some(&json!({ "component_code": avant.code, "removed": true })),
    )
    .await?;
    op.valider().await?;
    Ok(StatusCode::NO_CONTENT.into_response())
}
