//! Fiches de paie (US-14-06) : émises au versement, numérotées, figées dans un
//! instantané dont l'empreinte est revérifiée à chaque consultation.
//!
//! Le versement et l'annulation n'y figurent pas : ils arrivent après, et se
//! lisent à côté sans jamais toucher à ce qui est figé.
//!
//! Un employé lit ses propres fiches sans permission ; celles des autres
//! exigent `payroll.read` et `salary.read`. Hors de ces cas : `404`.

use std::collections::BTreeMap;

use axum::Json;
use axum::extract::State;
use axum::http::header;
use axum::response::IntoResponse;
use chrono::{DateTime, Datelike, NaiveDate, Utc};
use edition::Image;
use kernel::texte::nom_affiche;
use serde_json::{Map, Value, json};
use sha2::{Digest, Sha256};
use socle::{Acteur, AppState, ErreurApi, Operation, Resultat};
use uuid::Uuid;

use crate::commun::{Auteurs, Etablissement, Identifiant, taux_json};
use crate::cycles::{Cycle, lire_cycle};
use crate::fiche_pdf;

#[derive(sqlx::FromRow)]
struct LigneAFiger {
    item_id: Uuid,
    employee_id: Uuid,
    employee_number: String,
    function_title: String,
    hire_date: NaiveDate,
    last_name: String,
    middle_name: Option<String>,
    first_name: String,
    contract_type: String,
    contract_start: NaiveDate,
    contract_end: Option<NaiveDate>,
    currency: String,
    days_covered: Option<i32>,
    days_in_period: Option<i32>,
    base_salary_minor: i64,
    gross_minor: i64,
    deductions_minor: i64,
    advances_minor: i64,
    employer_minor: i64,
    already_settled_minor: i64,
    overpaid_minor: i64,
    net_minor: i64,
    base_net_minor: i64,
    lines: Value,
}

/// Émet une fiche par employé du cycle, dans la transaction du versement.
pub(crate) async fn emettre(
    op: &mut Operation<'_>,
    cycle: Uuid,
    ecole: &Etablissement,
) -> Result<usize, ErreurApi> {
    let tenant_id = op.acteur.tenant_id();
    let cycle = lire_cycle(op, cycle).await?;
    let lignes: Vec<LigneAFiger> = sqlx::query_as(
        "SELECT i.id AS item_id, e.id AS employee_id, e.employee_number, e.function_title,
                e.hire_date, p.last_name, p.middle_name, p.first_name, y.name AS contract_type,
                c.start_date AS contract_start, c.end_date AS contract_end, i.currency,
                i.days_covered, i.days_in_period, i.base_salary_minor, i.gross_minor,
                i.deductions_minor, i.advances_minor, i.employer_minor, i.already_settled_minor,
                i.overpaid_minor, i.net_minor, i.base_net_minor,
                (SELECT jsonb_agg(jsonb_build_object(
                            'kind', d.kind, 'label', d.label,
                            'percentage', trim_scale(d.percentage)::text,
                            'quantity', trim_scale(d.quantity)::text,
                            'base_amount_minor', d.base_amount_minor,
                            'amount_minor', d.amount_minor, 'note', d.note) ORDER BY d.sequence)
                   FROM payroll_item_details d
                  WHERE d.tenant_id = i.tenant_id AND d.payroll_item_id = i.id) AS lines
         FROM payroll_items i
         JOIN employees e ON e.tenant_id = i.tenant_id AND e.id = i.employee_id
         JOIN persons p ON p.tenant_id = e.tenant_id AND p.id = e.person_id
         JOIN contracts c ON c.tenant_id = i.tenant_id AND c.id = i.contract_id
         JOIN contract_types y ON y.tenant_id = c.tenant_id AND y.id = c.contract_type_id
         WHERE i.tenant_id = $1 AND i.payroll_run_id = $2
         ORDER BY p.search_name, e.employee_number",
    )
    .bind(tenant_id)
    .bind(cycle.id)
    .fetch_all(&mut **op)
    .await?;
    let numeros: Vec<String> =
        sqlx::query_scalar("SELECT prochain_numero($1, 'payslip', $2) FROM generate_series(1, $3)")
            .bind(tenant_id)
            .bind(cycle.period_start.year())
            .bind(i32::try_from(lignes.len()).unwrap_or(i32::MAX))
            .fetch_all(&mut **op)
            .await?;
    let commun = contexte_commun(op, &cycle, ecole).await?;
    let fiches: Vec<Value> = lignes
        .iter()
        .zip(&numeros)
        .map(|(ligne, numero)| {
            let instantane = ligne.instantane(&commun, &cycle, numero);
            json!({
                "payroll_item_id": ligne.item_id,
                "number": numero,
                "checksum": empreinte(&instantane),
                "snapshot": instantane,
            })
        })
        .collect();
    sqlx::query(
        "INSERT INTO payslips (id, tenant_id, payroll_item_id, number, snapshot, checksum)
         SELECT gen_random_uuid(), $1, x.payroll_item_id, x.number, x.snapshot, x.checksum
         FROM jsonb_to_recordset($2)
              AS x(payroll_item_id uuid, number text, snapshot jsonb, checksum text)",
    )
    .bind(tenant_id)
    .bind(Value::Array(fiches))
    .execute(&mut **op)
    .await?;
    Ok(lignes.len())
}

type Ecole = (
    String,
    Option<String>,
    Option<String>,
    Option<String>,
    Option<String>,
    Option<String>,
    Option<String>,
    Option<Uuid>,
);

/// Partie identique de toutes les fiches du cycle : école, période, taux et
/// approbation.
async fn contexte_commun(
    op: &mut Operation<'_>,
    cycle: &Cycle,
    ecole: &Etablissement,
) -> Result<Map<String, Value>, ErreurApi> {
    let tenant_id = op.acteur.tenant_id();
    let identite: Option<Ecole> = sqlx::query_as(
        "SELECT name, legal_name, approval_number, address, commune, phone, email, logo_image_id
         FROM schools WHERE tenant_id = $1",
    )
    .bind(tenant_id)
    .fetch_optional(&mut **op)
    .await?;
    let (nom, raison, agrement, adresse, commune, telephone, courriel, logo) =
        identite.unwrap_or_else(|| (ecole.nom.clone(), None, None, None, None, None, None, None));
    let taux: Option<(String, String, rust_decimal::Decimal, DateTime<Utc>)> = sqlx::query_as(
        "SELECT from_currency, to_currency, rate, effective_at FROM exchange_rates
         WHERE tenant_id = $1 AND id = $2",
    )
    .bind(tenant_id)
    .bind(cycle.exchange_rate_id)
    .fetch_optional(&mut **op)
    .await?;
    let origine: Option<String> = sqlx::query_scalar(
        "SELECT period_label FROM payroll_runs WHERE tenant_id = $1 AND id = $2",
    )
    .bind(tenant_id)
    .bind(cycle.corrects_run_id)
    .fetch_optional(&mut **op)
    .await?;
    let auteurs = Auteurs::lire(op, [cycle.approved_by]).await?;
    let mut commun = Map::new();
    // FDP-1 figeait aussi le versement ; il se lit désormais dans son état réel.
    commun.insert("format".into(), json!("FDP-2"));
    commun.insert(
        "school".into(),
        json!({
            "name": nom, "legal_name": raison, "approval_number": agrement, "address": adresse,
            "commune": commune, "phone": telephone, "email": courriel, "logo_image_id": logo,
        }),
    );
    commun.insert(
        "run".into(),
        json!({
            "id": cycle.id,
            "period_label": cycle.period_label,
            "period_start": cycle.period_start,
            "period_end": cycle.period_end,
            "corrects_period_label": origine,
            "correction_reason": cycle.correction_reason,
            "approved_by": cycle.approved_by.map(|compte| auteurs.nom(compte)),
            "approved_at": cycle.approved_at,
        }),
    );
    commun.insert(
        "exchange_rate".into(),
        taux.map_or(Value::Null, |(de, vers, valeur, effet)| {
            json!({
                "from_currency": de, "to_currency": vers, "rate": taux_json(Some(valeur)),
                "effective_at": effet,
            })
        }),
    );
    Ok(commun)
}

impl LigneAFiger {
    fn instantane(&self, commun: &Map<String, Value>, cycle: &Cycle, numero: &str) -> Value {
        let mut fiche = commun.clone();
        fiche.insert("number".into(), json!(numero));
        fiche.insert(
            "employee".into(),
            json!({
                "id": self.employee_id,
                "display_name":
                    nom_affiche(&self.last_name, self.middle_name.as_deref(), &self.first_name),
                "employee_number": self.employee_number,
                "function_title": self.function_title,
                "hire_date": self.hire_date,
            }),
        );
        fiche.insert(
            "contract".into(),
            json!({
                "type": self.contract_type,
                "start_date": self.contract_start,
                "end_date": self.contract_end,
            }),
        );
        fiche.insert("currency".into(), json!(self.currency));
        fiche.insert("base_currency".into(), json!(cycle.base_currency));
        fiche.insert("days_covered".into(), json!(self.days_covered));
        fiche.insert("days_in_period".into(), json!(self.days_in_period));
        fiche.insert("lines".into(), self.lines.clone());
        fiche.insert(
            "totals".into(),
            json!({
                "base_salary_minor": self.base_salary_minor,
                "gross_minor": self.gross_minor,
                "deductions_minor": self.deductions_minor,
                "advances_minor": self.advances_minor,
                "employer_minor": self.employer_minor,
                "already_settled_minor": self.already_settled_minor,
                "overpaid_minor": self.overpaid_minor,
                "net_minor": self.net_minor,
                "base_net_minor": self.base_net_minor,
            }),
        );
        Value::Object(fiche)
    }
}

/// SHA-256 du JSON aux clés triées : indépendant de l'ordre dans lequel la
/// base ou serde rendent les champs.
pub(crate) fn empreinte(instantane: &Value) -> String {
    fn ecrire(valeur: &Value, sortie: &mut String) {
        match valeur {
            Value::Object(champs) => {
                let tries: BTreeMap<_, _> = champs.iter().collect();
                sortie.push('{');
                for (rang, (cle, contenu)) in tries.into_iter().enumerate() {
                    if rang > 0 {
                        sortie.push(',');
                    }
                    sortie.push_str(&Value::String(cle.clone()).to_string());
                    sortie.push(':');
                    ecrire(contenu, sortie);
                }
                sortie.push('}');
            }
            Value::Array(elements) => {
                sortie.push('[');
                for (rang, element) in elements.iter().enumerate() {
                    if rang > 0 {
                        sortie.push(',');
                    }
                    ecrire(element, sortie);
                }
                sortie.push(']');
            }
            autre => sortie.push_str(&autre.to_string()),
        }
    }
    let mut texte = String::new();
    ecrire(instantane, &mut texte);
    hex::encode(Sha256::digest(texte.as_bytes()))
}

struct Fiche {
    id: Uuid,
    instantane: Value,
    empreinte: String,
    emise_le: DateTime<Utc>,
    personnelle: bool,
    reglement: Reglement,
}

/// Ce que devient la fiche après son émission.
#[derive(sqlx::FromRow)]
pub(crate) struct Reglement {
    /// `paid`, `pending` ou `cancelled`.
    statut: String,
    pub versee_le: Option<NaiveDate>,
    pub mode: Option<String>,
    pub reference: Option<String>,
    pub annulee_le: Option<NaiveDate>,
}

impl Reglement {
    /// Un virement refusé ne laisse voir que l'attente : son motif, bancaire,
    /// reste à ceux qui versent la paie.
    async fn lire(op: &mut Operation<'_>, fiche: Uuid) -> Result<Self, ErreurApi> {
        let tenant_id = op.acteur.tenant_id();
        Ok(sqlx::query_as(concat!(
            "SELECT ",
            crate::etat_de_fiche!(),
            " AS statut, v.payment_date AS versee_le, v.payment_method_name AS mode, v.reference,
                    CASE WHEN r.status = 'cancelled' THEN
                        (r.cancelled_at AT TIME ZONE (SELECT timezone FROM tenant_courant()))::date
                    END AS annulee_le
             FROM payslips f
             JOIN payroll_items i ON i.tenant_id = f.tenant_id AND i.id = f.payroll_item_id
             JOIN payroll_runs r ON r.tenant_id = i.tenant_id AND r.id = i.payroll_run_id
             LEFT JOIN payslip_payments v ON v.tenant_id = f.tenant_id AND v.payslip_id = f.id
                  AND v.status = 'paid'
             WHERE f.tenant_id = $1 AND f.id = $2"
        ))
        .bind(tenant_id)
        .bind(fiche)
        .fetch_one(&mut **op)
        .await?)
    }
}

async fn charger(op: &mut Operation<'_>, id: Uuid) -> Result<Fiche, ErreurApi> {
    let (tenant_id, user_id) = (op.acteur.tenant_id(), op.acteur.user_id());
    let ligne: Option<(Value, String, DateTime<Utc>, bool)> = sqlx::query_as(
        "SELECT f.snapshot, f.checksum, f.generated_at, coalesce(p.user_id = $3, false)
         FROM payslips f
         JOIN payroll_items i ON i.tenant_id = f.tenant_id AND i.id = f.payroll_item_id
         JOIN employees e ON e.tenant_id = i.tenant_id AND e.id = i.employee_id
         JOIN persons p ON p.tenant_id = e.tenant_id AND p.id = e.person_id
         WHERE f.tenant_id = $1 AND f.id = $2",
    )
    .bind(tenant_id)
    .bind(id)
    .bind(user_id)
    .fetch_optional(&mut **op)
    .await?;
    let gestion =
        op.perimetre("payroll.read").await?.complet && op.perimetre("salary.read").await?.complet;
    let (instantane, checksum, emise_le, personnelle) = ligne
        .filter(|(.., personnelle)| *personnelle || gestion)
        .ok_or_else(|| ErreurApi::introuvable("Fiche de paie introuvable."))?;
    if empreinte(&instantane) != checksum {
        tracing::error!(payslip_id = %id, "payslip_checksum_mismatch");
        return Err(ErreurApi::conflit(
            "PAYSLIP_INTEGRITY",
            "Cette fiche ne correspond plus à son empreinte : elle n'est pas délivrée. Prévenez \
             l'administrateur de l'établissement.",
        ));
    }
    Ok(Fiche {
        id,
        instantane,
        empreinte: checksum,
        emise_le,
        personnelle,
        reglement: Reglement::lire(op, id).await?,
    })
}

/// Logo cité par la fiche ; `None` si elle a été émise sans.
async fn logo(op: &mut Operation<'_>, fiche: &Fiche) -> Result<Option<Image>, ErreurApi> {
    let cite = fiche.instantane["school"]["logo_image_id"].as_str();
    let Some(id) = cite.and_then(|id| Uuid::parse_str(id).ok()) else {
        return Ok(None);
    };
    let contenu: Vec<u8> =
        sqlx::query_scalar("SELECT content FROM school_images WHERE tenant_id = $1 AND id = $2")
            .bind(op.acteur.tenant_id())
            .bind(id)
            .fetch_one(&mut **op)
            .await?;
    let image = Image::lire(&contenu).map_err(|err| ErreurApi::interne(&err))?;
    Ok(Some(image))
}

/// Chaque accès est tracé (US-14-06), sans montant.
async fn auditer_acces(
    op: &mut Operation<'_>,
    fiche: &Fiche,
    format: &str,
) -> Result<(), ErreurApi> {
    op.auditer(
        "payslip.downloaded",
        "payslip",
        Some(fiche.id),
        None,
        Some(&json!({
            "number": fiche.instantane["number"],
            "employee_id": fiche.instantane["employee"]["id"],
            "format": format,
            "own": fiche.personnelle,
        })),
    )
    .await
}

pub async fn lire(
    acteur: Acteur,
    State(etat): State<AppState>,
    Identifiant(id): Identifiant,
) -> Resultat {
    let mut op = acteur.ouvrir_membre(&etat).await?;
    let fiche = charger(&mut op, id).await?;
    auditer_acces(&mut op, &fiche, "json").await?;
    op.valider().await?;
    let mut corps = fiche.instantane;
    corps["id"] = json!(fiche.id);
    corps["checksum"] = json!(fiche.empreinte);
    corps["generated_at"] = json!(fiche.emise_le);
    corps["own"] = json!(fiche.personnelle);
    let reglement = fiche.reglement;
    corps["payment_status"] = json!(reglement.statut);
    corps["payment"] = json!(reglement.versee_le.map(|date| json!({
        "date": date, "method": reglement.mode, "reference": reglement.reference,
    })));
    corps["cancelled_on"] = json!(reglement.annulee_le);
    Ok(([(header::CACHE_CONTROL, "no-store")], Json(corps)).into_response())
}

pub async fn pdf(
    acteur: Acteur,
    State(etat): State<AppState>,
    Identifiant(id): Identifiant,
) -> Resultat {
    let mut op = acteur.ouvrir_membre(&etat).await?;
    let fiche = charger(&mut op, id).await?;
    let logo = logo(&mut op, &fiche).await?;
    let octets = fiche_pdf::composer(
        &fiche.instantane,
        &fiche.reglement,
        &fiche.empreinte,
        fiche.emise_le,
        logo,
    )
    .ok_or_else(|| ErreurApi::interne(&"fiche de paie illisible"))?;
    auditer_acces(&mut op, &fiche, "pdf").await?;
    op.valider().await?;
    let numero = fiche.instantane["number"].as_str().unwrap_or("fiche");
    Ok((
        [
            (header::CONTENT_TYPE, "application/pdf".to_string()),
            (
                header::CONTENT_DISPOSITION,
                format!("inline; filename=\"{numero}.pdf\""),
            ),
            (header::CACHE_CONTROL, "private, no-store".to_string()),
        ],
        octets,
    )
        .into_response())
}

#[derive(sqlx::FromRow)]
struct MaFiche {
    id: Uuid,
    number: String,
    period_label: String,
    period_start: NaiveDate,
    period_end: NaiveDate,
    currency: String,
    gross_minor: i64,
    net_minor: i64,
    payment_status: String,
    payment_date: Option<NaiveDate>,
    correction: bool,
    generated_at: DateTime<Utc>,
}

/// `GET /payroll/me/payslips` : les fiches de l'utilisateur connecté, sans
/// permission particulière.
pub async fn miennes(acteur: Acteur, State(etat): State<AppState>) -> Resultat {
    let mut op = acteur.ouvrir_membre(&etat).await?;
    let fiches: Vec<MaFiche> = sqlx::query_as(concat!(
        "SELECT f.id, f.number, r.period_label, r.period_start, r.period_end, i.currency,
                i.gross_minor, i.net_minor, v.payment_date, ",
        crate::etat_de_fiche!(),
        " AS payment_status, r.corrects_run_id IS NOT NULL AS correction, f.generated_at
         FROM persons p
         JOIN employees e ON e.tenant_id = p.tenant_id AND e.person_id = p.id
         JOIN payroll_items i ON i.tenant_id = e.tenant_id AND i.employee_id = e.id
         JOIN payslips f ON f.tenant_id = i.tenant_id AND f.payroll_item_id = i.id
         JOIN payroll_runs r ON r.tenant_id = i.tenant_id AND r.id = i.payroll_run_id
         LEFT JOIN payslip_payments v ON v.tenant_id = f.tenant_id AND v.payslip_id = f.id
              AND v.status = 'paid'
         WHERE p.tenant_id = $1 AND p.user_id = $2
         ORDER BY r.period_start DESC, f.generated_at DESC"
    ))
    .bind(acteur.tenant_id())
    .bind(acteur.user_id())
    .fetch_all(&mut *op)
    .await?;
    op.valider().await?;
    let items: Vec<Value> = fiches
        .iter()
        .map(|f| {
            json!({
                "id": f.id,
                "number": f.number,
                "period_label": f.period_label,
                "period_start": f.period_start,
                "period_end": f.period_end,
                "currency": f.currency,
                "gross_minor": f.gross_minor,
                "net_minor": f.net_minor,
                "payment_status": f.payment_status,
                "payment_date": f.payment_date,
                "correction": f.correction,
                "generated_at": f.generated_at,
            })
        })
        .collect();
    Ok(Json(json!({ "items": items })).into_response())
}
