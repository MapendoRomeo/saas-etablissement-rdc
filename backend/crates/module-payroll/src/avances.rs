//! Avances sur salaire : demande, accord d'une autre personne, annulation.
//! Le reste dû ne diminue qu'au versement d'une fiche (voir `versements.rs`), ou
//! quand l'employé rend l'argent lui-même.

use axum::Json;
use axum::extract::State;
use axum::http::{HeaderMap, StatusCode};
use axum::response::IntoResponse;
use chrono::{DateTime, NaiveDate, Utc};
use kernel::texte::{nom_affiche, normaliser};
use serde::{Deserialize, Serialize};
use serde_json::{Value, json};
use socle::mfa::exiger_confirmation;
use socle::notifier::Notification;
use socle::{
    Acteur, AppState, CleIdempotence, Corps, ErreurApi, Operation, Pagination, Resultat, page,
};
use uuid::Uuid;

use crate::commun::{
    Auteurs, Controle, Etablissement, Filtres, Identifiant, Montants, exiger_partout, exiger_piece,
    introuvable, ouvrir_avec_une, pieces_lisibles, regle_champ, separation,
};
use crate::cycles::masquer;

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
    document_id: Option<Uuid>,
    /// Montant retenu par une paie approuvée ou restée due.
    reserved_minor: i64,
    /// Rendu par l'employé lui-même : `[{amount_minor, reference, repaid_on}]`
    repayments: Value,
    total: i64,
}

impl Avance {
    fn json(&self, montants: Montants, auteurs: &Auteurs, op: &Operation<'_>) -> Value {
        let moi = op.acteur.user_id();
        let mut remboursements = self.repayments.clone();
        if !montants.visibles {
            masquer(&mut remboursements);
        }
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
            "document_id": self.document_id,
            "repayments": remboursements,
            "can_repay": op.peut("payroll.pay") && self.status == "approved"
                && self.remboursable() > 0 && self.employee_user_id != Some(moi),
            "can_approve": op.peut("payroll.approve") && self.status == "requested"
                && self.requested_by != moi && self.employee_user_id != Some(moi),
            "can_cancel": self.annulable()
                && (op.peut("payroll.approve")
                    || (self.status == "requested" && op.peut("salary.manage"))),
        })
    }

    /// Ce qu'aucune paie en attente ne va déjà retenir.
    fn remboursable(&self) -> i64 {
        self.remaining_minor - self.reserved_minor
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
    /// Cycle qui a constaté la dette : correctif ou cycle inverse.
    origin_run_id: Option<Uuid>,
    /// `employee`, `request_date`, `amount`, `remaining` ; `-` devant pour l'inverse.
    sort: Option<String>,
}

async fn charger(
    op: &mut Operation<'_>,
    id: Option<Uuid>,
    filtres: &Recherche,
    montants: Montants,
    (limite, decalage): (i64, i64),
) -> Result<Vec<Avance>, ErreurApi> {
    let tenant_id = op.acteur.tenant_id();
    // Un classement par montant dirait qui doit le plus à qui ne voit pas les sommes.
    let tri = match filtres.sort.as_deref() {
        Some(tri) if tri.ends_with("amount") || tri.ends_with("remaining") => {
            Some(tri).filter(|_| montants.visibles)
        }
        tri => tri,
    };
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
                a.document_id,
                coalesce((SELECT sum(r.amount_minor) FROM employee_advance_reservations r
                           WHERE r.tenant_id = a.tenant_id AND r.advance_id = a.id), 0)::bigint
                    AS reserved_minor,
                coalesce((SELECT jsonb_agg(jsonb_build_object('amount_minor', q.amount_minor,
                                     'reference', q.reference, 'repaid_on', q.repaid_on)
                                     ORDER BY q.repaid_on, q.recorded_at)
                            FROM employee_advance_repayments q
                           WHERE q.tenant_id = a.tenant_id AND q.advance_id = a.id),
                         '[]'::jsonb) AS repayments,
                count(*) OVER () AS total
         FROM employee_advances a
         JOIN employees e ON e.tenant_id = a.tenant_id AND e.id = a.employee_id
         JOIN persons p ON p.tenant_id = e.tenant_id AND p.id = e.person_id
         WHERE a.tenant_id = $1 AND ($2::uuid IS NULL OR a.id = $2)
           AND ($3::text IS NULL OR strpos(p.search_name, $3) > 0
                OR strpos(lower(e.employee_number), $3) > 0)
           AND ($4::text IS NULL OR a.status = $4)
           AND ($5::uuid IS NULL OR a.employee_id = $5)
           AND ($8::uuid IS NULL OR a.origin_run_id = $8)
         ORDER BY CASE WHEN $9 = 'employee' THEN p.search_name END,
                  CASE WHEN $9 = '-employee' THEN p.search_name END DESC,
                  CASE WHEN $9 = 'request_date' THEN a.request_date END,
                  CASE WHEN $9 = '-request_date' THEN a.request_date END DESC,
                  CASE WHEN $9 IN ('amount', '-amount', 'remaining', '-remaining')
                       THEN a.currency END,
                  CASE WHEN $9 = 'amount' THEN a.amount_minor
                       WHEN $9 = 'remaining' THEN a.remaining_minor END,
                  CASE WHEN $9 = '-amount' THEN a.amount_minor
                       WHEN $9 = '-remaining' THEN a.remaining_minor END DESC,
                  (a.status = 'requested') DESC, a.request_date DESC, a.id DESC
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
    .bind(filtres.origin_run_id)
    .bind(tri)
    .fetch_all(&mut **op)
    .await?)
}

async fn une(op: &mut Operation<'_>, id: Uuid) -> Result<Avance, ErreurApi> {
    let montants = Montants::de(op).await?;
    charger(op, Some(id), &Recherche::default(), montants, (1, 0))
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
    let pieces = avances.iter().filter_map(|avance| avance.document_id);
    let lisibles = pieces_lisibles(op, pieces.collect()).await?;
    Ok(avances
        .iter()
        .map(|avance| {
            let mut corps = avance.json(montants, &auteurs, op);
            if avance
                .document_id
                .is_some_and(|piece| !lisibles.contains(&piece))
            {
                corps["document_id"] = Value::Null;
            }
            corps
        })
        .collect())
}

pub async fn lister(
    acteur: Acteur,
    State(etat): State<AppState>,
    Filtres(pagination): Filtres<Pagination>,
    Filtres(filtres): Filtres<Recherche>,
) -> Resultat {
    let mut op = acteur.ouvrir_etablissement(&etat, "payroll.read").await?;
    let montants = Montants::de(&mut op).await?;
    let bornes = (pagination.limite(), pagination.decalage());
    let avances = charger(&mut op, None, &filtres, montants, bornes).await?;
    let items = representer(&mut op, &avances).await?;
    let premiere = match avances.first() {
        None if bornes.1 > 0 => charger(&mut op, None, &filtres, montants, (1, 0)).await?,
        _ => Vec::new(),
    };
    op.valider().await?;
    let total = avances.first().or(premiere.first());
    let mut corps = page(items, total.map_or(0, |avance| avance.total), &pagination);
    corps["amounts_visible"] = json!(montants.visibles);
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
    document_id: Option<Uuid>,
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
    exiger_piece(&mut op, "document_id", saisie.document_id).await?;
    let id = Uuid::now_v7();
    sqlx::query(
        "INSERT INTO employee_advances
             (id, tenant_id, employee_id, amount_minor, currency, remaining_minor, request_date,
              reason, installment_minor, requested_by, document_id)
         VALUES ($1, $2, $3, $4, $5, $4, $6, $7, $8, $9, $10)",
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
    .bind(saisie.document_id)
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
            "document_id": saisie.document_id,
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

#[derive(Debug, Deserialize, Serialize)]
pub struct Remboursement {
    amount_minor: i64,
    reference: String,
    repaid_on: Option<NaiveDate>,
}

const PORTEE: &str = "payroll.advance_repayment";

/// `POST /payroll/advances/{id}/repay` : l'employé a rendu l'argent, en caisse ou
/// par virement. Ce qui reste continue d'être retenu sur ses paies.
pub async fn rembourser(
    acteur: Acteur,
    State(etat): State<AppState>,
    Identifiant(id): Identifiant,
    cle: CleIdempotence,
    entetes: HeaderMap,
    Corps(saisie): Corps<Remboursement>,
) -> Resultat {
    let mut op = acteur.ouvrir_etablissement(&etat, "payroll.pay").await?;
    exiger_confirmation(&op, &etat, &entetes)?;
    if let Some(reponse) = op.reprendre(PORTEE, &cle, &(id, &saisie)).await? {
        return Ok(reponse);
    }
    verrouiller(&mut op, id).await?;
    let avance = une(&mut op, id).await?;
    if avance.employee_user_id == Some(acteur.user_id()) {
        return Err(separation(
            "Vous ne pouvez pas noter le remboursement de votre propre avance.",
        ));
    }
    if avance.status != "approved" {
        return Err(ErreurApi::conflit(
            "ADVANCE_NOT_DUE",
            "Rien n'est à rendre sur cette avance.",
        ));
    }
    let jour = Etablissement::lire(&mut op).await?.jour;
    let date = saisie.repaid_on.unwrap_or(jour);
    let mut controle = Controle::default();
    controle.montant("amount_minor", saisie.amount_minor, 1);
    let reference = controle.texte(
        "reference",
        &saisie.reference,
        (2, 100),
        "Indiquez la référence du remboursement (reçu de caisse, virement).",
    );
    if date > jour {
        controle.refuser("repaid_on", "La date ne peut pas être dans le futur.");
    } else if date < avance.request_date {
        controle.refuser("repaid_on", "Cette date précède la somme à rendre.");
    }
    controle.conclure()?;
    if saisie.amount_minor > avance.remboursable() {
        let montants = Montants::de(&mut op).await?;
        return Err(regle_champ(
            "ADVANCE_REPAYMENT_TOO_HIGH",
            "amount_minor",
            "Ce montant dépasse ce qui reste à rendre, hors retenue déjà prévue par une paie.",
        )
        .avec_donnees(json!({
            "repayable_minor": montants.json(avance.remboursable()), "currency": avance.currency,
        })));
    }
    sqlx::query(
        "INSERT INTO employee_advance_repayments
             (id, tenant_id, advance_id, amount_minor, reference, repaid_on, recorded_by)
         VALUES ($1, $2, $3, $4, $5, $6, $7)",
    )
    .bind(Uuid::now_v7())
    .bind(acteur.tenant_id())
    .bind(id)
    .bind(saisie.amount_minor)
    .bind(&reference)
    .bind(date)
    .bind(acteur.user_id())
    .execute(&mut *op)
    .await?;
    sqlx::query(
        "UPDATE employee_advances
         SET remaining_minor = remaining_minor - $3, updated_at = now(),
             status = CASE WHEN remaining_minor = $3 THEN 'repaid' ELSE status END
         WHERE tenant_id = $1 AND id = $2",
    )
    .bind(acteur.tenant_id())
    .bind(id)
    .bind(saisie.amount_minor)
    .execute(&mut *op)
    .await?;
    let apres = une(&mut op, id).await?;
    op.auditer(
        "payroll.advance_repaid",
        "employee_advance",
        Some(id),
        Some(&json!({ "status": avance.status })),
        Some(&json!({
            "status": apres.status,
            "employee_id": avance.employee_id,
            "reference": reference,
            "repaid_on": date,
        })),
    )
    .await?;
    let corps = representer(&mut op, &[apres]).await?.pop();
    let reponse = op
        .memoriser(PORTEE, &cle, StatusCode::CREATED, json!(corps))
        .await?;
    op.valider().await?;
    Ok(reponse)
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
