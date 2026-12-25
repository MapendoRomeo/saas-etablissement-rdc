//! Avances sur salaire : demande, accord d'une autre personne, annulation.
//! Le reste dû ne diminue qu'au versement d'un cycle (voir `decision.rs`).

use axum::Json;
use axum::extract::State;
use axum::http::StatusCode;
use axum::response::IntoResponse;
use chrono::{DateTime, NaiveDate, Utc};
use kernel::texte::{nom_affiche, normaliser};
use serde::Deserialize;
use serde_json::{Value, json};
use socle::notifier::Notification;
use socle::{Acteur, AppState, Corps, ErreurApi, Operation, Pagination, Resultat, page};
use uuid::Uuid;

use crate::commun::{
    Auteurs, Controle, Etablissement, Filtres, Identifiant, Montants, exiger_partout, introuvable,
    ouvrir_avec_une, regle_champ, separation,
};

#[derive(sqlx::FromRow)]
struct Avance {
    id: Uuid,
    employee_id: Uuid,
    employee_user_id: Option<Uuid>,
    employee_number: String,
    last_name: String,
    middle_name: Option<String>,
    first_name: String,
    amount_minor: i64,
    remaining_minor: i64,
    installment_minor: Option<i64>,
    currency: String,
    request_date: NaiveDate,
    reason: String,
    status: String,
    requested_by: Uuid,
    approved_by: Option<Uuid>,
    approved_at: Option<DateTime<Utc>>,
    cancel_reason: Option<String>,
    origin_run_id: Option<Uuid>,
    /// Montant retenu par un cycle approuvé mais pas encore versé.
    reserved_minor: i64,
    total: i64,
}

impl Avance {
    fn json(&self, montants: Montants, auteurs: &Auteurs, op: &Operation<'_>) -> Value {
        let moi = op.acteur.user_id();
        json!({
            "id": self.id,
            "employee": {
                "id": self.employee_id,
                "display_name":
                    nom_affiche(&self.last_name, self.middle_name.as_deref(), &self.first_name),
                "employee_number": self.employee_number,
            },
            "amount_minor": montants.json(self.amount_minor),
            "remaining_minor": montants.json(self.remaining_minor),
            "reserved_minor": montants.json(self.reserved_minor),
            "installment_minor": montants.json(self.installment_minor),
            "currency": self.currency,
            "request_date": self.request_date,
            "reason": self.reason,
            "status": self.status,
            "requested_by": auteurs.json(Some(self.requested_by)),
            "approved_by": auteurs.json(self.approved_by),
            "approved_at": self.approved_at,
            "cancel_reason": self.cancel_reason,
            "origin_run_id": self.origin_run_id,
            "can_approve": op.peut("payroll.approve") && self.status == "requested"
                && self.requested_by != moi && self.employee_user_id != Some(moi),
            "can_cancel": self.annulable()
                && (op.peut("payroll.approve")
                    || (self.status == "requested" && op.peut("salary.manage"))),
        })
    }

    fn annulable(&self) -> bool {
        self.status == "requested"
            || (self.status == "approved"
                && self.remaining_minor == self.amount_minor
                && self.reserved_minor == 0
                && self.origin_run_id.is_none())
    }
}

#[derive(Debug, Default, Deserialize)]
pub struct Recherche {
    q: Option<String>,
    status: Option<String>,
    employee_id: Option<Uuid>,
}

async fn charger(
    op: &mut Operation<'_>,
    id: Option<Uuid>,
    filtres: &Recherche,
    (limite, decalage): (i64, i64),
) -> Result<Vec<Avance>, ErreurApi> {
    let tenant_id = op.acteur.tenant_id();
    let recherche = filtres
        .q
        .as_deref()
        .map(normaliser)
        .filter(|q| !q.is_empty());
    Ok(sqlx::query_as(
        "SELECT a.id, a.employee_id, p.user_id AS employee_user_id, e.employee_number,
                p.last_name, p.middle_name, p.first_name, a.amount_minor, a.remaining_minor,
                a.installment_minor, a.currency, a.request_date, a.reason, a.status,
                a.requested_by, a.approved_by, a.approved_at, a.cancel_reason, a.origin_run_id,
                coalesce((SELECT sum(d.amount_minor) FROM payroll_item_details d
                            JOIN payroll_items i
                              ON i.tenant_id = d.tenant_id AND i.id = d.payroll_item_id
                            JOIN payroll_runs r
                              ON r.tenant_id = i.tenant_id AND r.id = i.payroll_run_id
                           WHERE d.tenant_id = a.tenant_id AND d.advance_id = a.id
                             AND r.status = 'approved'), 0)::bigint AS reserved_minor,
                count(*) OVER () AS total
         FROM employee_advances a
         JOIN employees e ON e.tenant_id = a.tenant_id AND e.id = a.employee_id
         JOIN persons p ON p.tenant_id = e.tenant_id AND p.id = e.person_id
         WHERE a.tenant_id = $1 AND ($2::uuid IS NULL OR a.id = $2)
           AND ($3::text IS NULL OR strpos(p.search_name, $3) > 0
                OR strpos(lower(e.employee_number), $3) > 0)
           AND ($4::text IS NULL OR a.status = $4)
           AND ($5::uuid IS NULL OR a.employee_id = $5)
         ORDER BY (a.status = 'requested') DESC, a.request_date DESC, a.id DESC
         LIMIT $6 OFFSET $7",
    )
    .bind(tenant_id)
    .bind(id)
    .bind(recherche)
    .bind(
        filtres
            .status
            .as_deref()
            .filter(|statut| !statut.is_empty()),
    )
    .bind(filtres.employee_id)
    .bind(limite)
    .bind(decalage)
    .fetch_all(&mut **op)
    .await?)
}

async fn une(op: &mut Operation<'_>, id: Uuid) -> Result<Avance, ErreurApi> {
    charger(op, Some(id), &Recherche::default(), (1, 0))
        .await?
        .pop()
        .ok_or_else(introuvable)
}

async fn representer(op: &mut Operation<'_>, avances: &[Avance]) -> Result<Vec<Value>, ErreurApi> {
    let comptes = avances
        .iter()
        .flat_map(|avance| [Some(avance.requested_by), avance.approved_by]);
    let auteurs = Auteurs::lire(op, comptes).await?;
    let montants = Montants::de(op).await?;
    Ok(avances
        .iter()
        .map(|avance| avance.json(montants, &auteurs, op))
        .collect())
}

pub async fn lister(
    acteur: Acteur,
    State(etat): State<AppState>,
    Filtres(pagination): Filtres<Pagination>,
    Filtres(filtres): Filtres<Recherche>,
) -> Resultat {
    let mut op = acteur.ouvrir_etablissement(&etat, "payroll.read").await?;
    let bornes = (pagination.limite(), pagination.decalage());
    let avances = charger(&mut op, None, &filtres, bornes).await?;
    let items = representer(&mut op, &avances).await?;
    let visibles = Montants::de(&mut op).await?.visibles;
    op.valider().await?;
    let total = avances.first().map_or(0, |avance| avance.total);
    let mut corps = page(items, total, &pagination);
    corps["amounts_visible"] = json!(visibles);
    Ok(Json(corps).into_response())
}

#[derive(Debug, Deserialize)]
pub struct Demande {
    employee_id: Uuid,
    amount_minor: i64,
    currency: String,
    request_date: Option<NaiveDate>,
    installment_minor: Option<i64>,
    reason: String,
}

pub async fn demander(
    acteur: Acteur,
    State(etat): State<AppState>,
    Corps(saisie): Corps<Demande>,
) -> Resultat {
    let mut op = acteur.ouvrir_etablissement(&etat, "salary.manage").await?;
    let tenant_id = acteur.tenant_id();
    let jour = Etablissement::lire(&mut op).await?.jour;
    let date = saisie.request_date.unwrap_or(jour);
    let mut controle = Controle::default();
    controle.montant("amount_minor", saisie.amount_minor, 1);
    if !matches!(saisie.currency.as_str(), "USD" | "CDF") {
        controle.refuser("currency", "Choisissez la devise.");
    }
    if saisie
        .installment_minor
        .is_some_and(|part| part < 1 || part > saisie.amount_minor)
    {
        controle.refuser(
            "installment_minor",
            "La retenue par cycle ne dépasse pas le montant de l'avance.",
        );
    }
    if date > jour {
        controle.refuser("request_date", "La date ne peut pas être dans le futur.");
    }
    let motif = controle.texte("reason", &saisie.reason, (3, 300), "Indiquez le motif.");
    controle.conclure()?;
    // La retenue se fait dans la devise du contrat : une avance dans une autre
    // devise ne serait jamais récupérée.
    let contrat: Option<Option<String>> = sqlx::query_scalar(
        "SELECT (SELECT c.currency FROM contracts c
                  WHERE c.tenant_id = e.tenant_id AND c.employee_id = e.id AND c.status = 'active'
                  ORDER BY c.start_date DESC LIMIT 1)
         FROM employees e WHERE e.tenant_id = $1 AND e.id = $2",
    )
    .bind(tenant_id)
    .bind(saisie.employee_id)
    .fetch_optional(&mut *op)
    .await?;
    match contrat {
        None => {
            return Err(ErreurApi::validation(vec![
                "employee_id : Choisissez un employé de l'établissement.".into(),
            ]));
        }
        Some(None) => {
            return Err(regle_champ(
                "NO_ACTIVE_CONTRACT",
                "employee_id",
                "Cet employé n'a pas de contrat actif : une avance ne pourrait pas être retenue.",
            ));
        }
        Some(Some(devise)) if devise != saisie.currency => {
            return Err(regle_champ(
                "PAYROLL_CURRENCY_MISMATCH",
                "currency",
                &format!("Le contrat de cet employé est en {devise} : l'avance doit l'être aussi."),
            ));
        }
        Some(Some(_)) => {}
    }
    let id = Uuid::now_v7();
    sqlx::query(
        "INSERT INTO employee_advances
             (id, tenant_id, employee_id, amount_minor, currency, remaining_minor, request_date,
              reason, installment_minor, requested_by)
         VALUES ($1, $2, $3, $4, $5, $4, $6, $7, $8, $9)",
    )
    .bind(id)
    .bind(tenant_id)
    .bind(saisie.employee_id)
    .bind(saisie.amount_minor)
    .bind(&saisie.currency)
    .bind(date)
    .bind(&motif)
    .bind(saisie.installment_minor)
    .bind(acteur.user_id())
    .execute(&mut *op)
    .await?;
    op.auditer(
        "payroll.advance_requested",
        "employee_advance",
        Some(id),
        None,
        Some(&json!({
            "employee_id": saisie.employee_id,
            "currency": saisie.currency,
            "request_date": date,
            "reason": motif,
        })),
    )
    .await?;
    let avance = une(&mut op, id).await?;
    let corps = representer(&mut op, &[avance]).await?.pop();
    op.valider().await?;
    Ok((StatusCode::CREATED, Json(corps)).into_response())
}

pub async fn approuver(
    acteur: Acteur,
    State(etat): State<AppState>,
    Identifiant(id): Identifiant,
) -> Resultat {
    let mut op = acteur
        .ouvrir_etablissement(&etat, "payroll.approve")
        .await?;
    verrouiller(&mut op, id).await?;
    let avance = une(&mut op, id).await?;
    if avance.status != "requested" {
        return Err(deja_traitee());
    }
    if avance.requested_by == acteur.user_id() {
        return Err(separation(
            "Vous avez demandé cette avance : une autre personne autorisée doit l'approuver.",
        ));
    }
    if avance.employee_user_id == Some(acteur.user_id()) {
        return Err(separation(
            "Vous ne pouvez pas approuver votre propre avance.",
        ));
    }
    sqlx::query(
        "UPDATE employee_advances
         SET status = 'approved', approved_by = $3, approved_at = now(), updated_at = now()
         WHERE tenant_id = $1 AND id = $2",
    )
    .bind(acteur.tenant_id())
    .bind(id)
    .bind(acteur.user_id())
    .execute(&mut *op)
    .await?;
    op.auditer(
        "payroll.advance_approved",
        "employee_advance",
        Some(id),
        Some(&json!({ "status": "requested" })),
        Some(&json!({ "status": "approved" })),
    )
    .await?;
    op.notifier(
        &[avance.requested_by],
        &Notification {
            type_code: "payroll.advance_approved",
            titre: "Avance approuvée",
            corps: "Une avance sur salaire que vous avez enregistrée est approuvée.",
            lien: Some("/personnel/paie/rubriques"),
            donnees: json!({ "advance_id": id }),
        },
    )
    .await?;
    let avance = une(&mut op, id).await?;
    let corps = representer(&mut op, &[avance]).await?.pop();
    op.valider().await?;
    Ok(Json(corps).into_response())
}

#[derive(Debug, Deserialize)]
pub struct Motif {
    reason: String,
}

pub async fn annuler(
    acteur: Acteur,
    State(etat): State<AppState>,
    Identifiant(id): Identifiant,
    Corps(saisie): Corps<Motif>,
) -> Resultat {
    let mut op = ouvrir_avec_une(&acteur, &etat, &["salary.manage", "payroll.approve"]).await?;
    let mut controle = Controle::default();
    let motif = controle.texte(
        "reason",
        &saisie.reason,
        (5, 300),
        "Expliquez l'annulation.",
    );
    controle.conclure()?;
    verrouiller(&mut op, id).await?;
    let avance = une(&mut op, id).await?;
    if !matches!(avance.status.as_str(), "requested" | "approved") {
        return Err(deja_traitee());
    }
    if avance.status == "approved" {
        exiger_partout(&mut op, "payroll.approve").await?;
    }
    if !avance.annulable() {
        return Err(ErreurApi::conflit(
            "ADVANCE_ALREADY_USED",
            "Cette avance est déjà retenue sur une paie approuvée, en partie remboursée ou issue \
             d'un trop-perçu : elle ne s'annule plus.",
        ));
    }
    sqlx::query(
        "UPDATE employee_advances SET status = 'cancelled', cancel_reason = $3, updated_at = now()
         WHERE tenant_id = $1 AND id = $2",
    )
    .bind(acteur.tenant_id())
    .bind(id)
    .bind(&motif)
    .execute(&mut *op)
    .await?;
    op.auditer(
        "payroll.advance_cancelled",
        "employee_advance",
        Some(id),
        Some(&json!({ "status": avance.status })),
        Some(&json!({ "status": "cancelled", "reason": motif })),
    )
    .await?;
    let avance = une(&mut op, id).await?;
    let corps = representer(&mut op, &[avance]).await?.pop();
    op.valider().await?;
    Ok(Json(corps).into_response())
}

async fn verrouiller(op: &mut Operation<'_>, id: Uuid) -> Result<(), ErreurApi> {
    let tenant_id = op.acteur.tenant_id();
    sqlx::query_scalar::<_, Uuid>(
        "SELECT id FROM employee_advances WHERE tenant_id = $1 AND id = $2 FOR UPDATE",
    )
    .bind(tenant_id)
    .bind(id)
    .fetch_optional(&mut **op)
    .await?
    .map(|_| ())
    .ok_or_else(introuvable)
}

fn deja_traitee() -> ErreurApi {
    ErreurApi::conflit(
        "ADVANCE_ALREADY_PROCESSED",
        "Cette avance a déjà été traitée.",
    )
}
