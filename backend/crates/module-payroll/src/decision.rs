//! Approbation et versement d'un cycle (US-14-04, US-14-05).
//!
//! Le créateur, l'approbateur et le payeur sont trois personnes distinctes
//! (architecture § 11.4) : refus lisible ici, contrainte en base ensuite.

use axum::Json;
use axum::extract::State;
use axum::http::{HeaderMap, StatusCode};
use axum::response::IntoResponse;
use chrono::NaiveDate;
use serde::{Deserialize, Serialize};
use serde_json::json;
use socle::notifier::Notification;
use socle::{Acteur, AppState, CleIdempotence, Corps, ErreurApi, Operation, Resultat};
use uuid::Uuid;

use crate::commun::{
    Controle, Etablissement, Identifiant, exiger_confirmation, regle_champ, separation,
};
use crate::cycles::{Cycle, representer, verrouiller};
use crate::fiches;
use crate::format::libelle_mois;
use crate::preparation::preparer;

#[derive(Debug, Deserialize)]
pub struct Approbation {
    version: i64,
    /// Exigé quand l'approbateur est lui-même payé par le cycle (BR-PAY-05).
    exception_reason: Option<String>,
}

pub async fn approuver(
    acteur: Acteur,
    State(etat): State<AppState>,
    Identifiant(id): Identifiant,
    entetes: HeaderMap,
    Corps(saisie): Corps<Approbation>,
) -> Resultat {
    let mut op = acteur
        .ouvrir_etablissement(&etat, "payroll.approve")
        .await?;
    let cycle = verrouiller(&mut op, id).await?;
    if cycle.status != "calculated" {
        return Err(statut_inattendu(&cycle, "approuver"));
    }
    if cycle.created_by == acteur.user_id() {
        return Err(separation(
            "Vous avez créé ce cycle : une autre personne doit l'approuver.",
        ));
    }
    exiger_confirmation(&mut op, &etat, &entetes).await?;
    if cycle.version != saisie.version {
        return Err(ErreurApi::version_perimee());
    }
    if cycle.anomalies() > 0 {
        return Err(ErreurApi::regle(
            "PAYROLL_HAS_ANOMALIES",
            "Des anomalies bloquent l'approbation. Corrigez-les puis recalculez le cycle.",
        )
        .avec_donnees(json!({ "blocking_count": cycle.anomalies() })));
    }
    let derogation = controler_beneficiaire(&mut op, id, saisie.exception_reason).await?;
    // Ce qui est approuvé doit être ce que donneraient les données d'aujourd'hui.
    let calcul = preparer(&mut op, &cycle, true).await?;
    if Some(&calcul.empreinte) != cycle.calculation_checksum.as_ref() {
        return Err(ErreurApi::conflit(
            "PAYROLL_OUTDATED",
            "Un contrat, une rubrique ou une avance a changé depuis le calcul. Le cycle doit être \
             recalculé avant d'être approuvé.",
        ));
    }
    let lignes: i64 = sqlx::query_scalar(
        "SELECT count(*) FROM payroll_items WHERE tenant_id = $1 AND payroll_run_id = $2",
    )
    .bind(acteur.tenant_id())
    .bind(id)
    .fetch_one(&mut *op)
    .await?;
    if lignes == 0 {
        return Err(ErreurApi::regle(
            "PAYROLL_EMPTY",
            "Ce cycle ne contient aucune paie à approuver.",
        ));
    }
    sqlx::query(
        "UPDATE payroll_runs
         SET status = 'approved', approved_by = $3, approved_at = now(),
             approval_exception_reason = $4, updated_at = now(), version = version + 1
         WHERE tenant_id = $1 AND id = $2",
    )
    .bind(acteur.tenant_id())
    .bind(id)
    .bind(acteur.user_id())
    .bind(&derogation)
    .execute(&mut *op)
    .await?;
    op.auditer(
        "payroll.run_approved",
        "payroll_run",
        Some(id),
        Some(&json!({ "status": "calculated" })),
        Some(&json!({
            "status": "approved",
            "checksum": calcul.empreinte,
            "employee_count": lignes,
            "exception_reason": derogation,
        })),
    )
    .await?;
    op.notifier(
        &[cycle.created_by],
        &Notification {
            type_code: "payroll.run_approved",
            titre: "Paie approuvée",
            corps: &format!(
                "Le cycle « {} » est approuvé et peut être versé.",
                cycle.period_label
            ),
            lien: Some(&format!("/personnel/paie/{id}")),
            donnees: json!({ "run_id": id }),
        },
    )
    .await?;
    let corps = representer(&mut op, id).await?;
    op.valider().await?;
    Ok(Json(corps).into_response())
}

/// BR-PAY-05 : l'approbateur n'est pas payé par le cycle, sauf dérogation
/// motivée et auditée quand l'effectif ne permet pas de faire autrement.
async fn controler_beneficiaire(
    op: &mut Operation<'_>,
    cycle: Uuid,
    motif: Option<String>,
) -> Result<Option<String>, ErreurApi> {
    let (tenant_id, user_id) = (op.acteur.tenant_id(), op.acteur.user_id());
    let beneficiaire: bool = sqlx::query_scalar(
        "SELECT EXISTS (SELECT 1 FROM payroll_items i
           JOIN employees e ON e.tenant_id = i.tenant_id AND e.id = i.employee_id
           JOIN persons p ON p.tenant_id = e.tenant_id AND p.id = e.person_id
          WHERE i.tenant_id = $1 AND i.payroll_run_id = $2 AND p.user_id = $3)",
    )
    .bind(tenant_id)
    .bind(cycle)
    .bind(user_id)
    .fetch_one(&mut **op)
    .await?;
    if !beneficiaire {
        return Ok(None);
    }
    let motif = motif.unwrap_or_default();
    if motif.trim().is_empty() {
        return Err(regle_champ(
            "PAYROLL_APPROVER_BENEFICIARY",
            "exception_reason",
            "Ce cycle contient votre propre paie. Faites-le approuver par une autre personne ou, à \
             défaut, motivez cette exception : elle sera inscrite au journal d'audit.",
        ));
    }
    let mut controle = Controle::default();
    let motif = controle.texte(
        "exception_reason",
        &motif,
        (10, 500),
        "Motivez l'exception en au moins 10 caractères.",
    );
    controle.conclure()?;
    Ok(Some(motif))
}

fn statut_inattendu(cycle: &Cycle, action: &str) -> ErreurApi {
    let message = match cycle.status.as_str() {
        "draft" => format!("Calculez d'abord ce cycle : il n'y a rien à {action}."),
        "calculated" => "Ce cycle n'est pas encore approuvé.".into(),
        "approved" => "Ce cycle est déjà approuvé.".into(),
        "paid" => {
            return ErreurApi::conflit(
                "PAYROLL_ALREADY_PAID",
                "Ce cycle est déjà versé. Aucun second versement n'a été enregistré.",
            );
        }
        _ => "Ce cycle est annulé.".into(),
    };
    ErreurApi::conflit("PAYROLL_RUN_STATUS", message)
}

#[derive(Debug, Deserialize, Serialize)]
pub struct Versement {
    version: i64,
    payment_method_id: Uuid,
    reference: String,
    payment_date: Option<NaiveDate>,
    document_id: Option<Uuid>,
}

const PORTEE: &str = "payroll.pay";

/// `POST /payroll/runs/{id}/pay` : un seul versement par cycle, rejouable avec
/// la même clé. Avances, fiches, trop-perçus et statut changent ensemble ou
/// pas du tout.
pub async fn verser(
    acteur: Acteur,
    State(etat): State<AppState>,
    Identifiant(id): Identifiant,
    cle: CleIdempotence,
    entetes: HeaderMap,
    Corps(saisie): Corps<Versement>,
) -> Resultat {
    let mut op = acteur.ouvrir_etablissement(&etat, "payroll.pay").await?;
    exiger_confirmation(&mut op, &etat, &entetes).await?;
    if let Some(reponse) = op.reprendre(PORTEE, &cle, &(id, &saisie)).await? {
        return Ok(reponse);
    }
    let cycle = verrouiller(&mut op, id).await?;
    if cycle.status != "approved" {
        return Err(statut_inattendu(&cycle, "verser"));
    }
    if cycle.approved_by == Some(acteur.user_id()) {
        return Err(separation(
            "Vous avez approuvé ce cycle : une autre personne doit le verser.",
        ));
    }
    if cycle.created_by == acteur.user_id() {
        return Err(separation(
            "Vous avez créé ce cycle : une autre personne doit le verser.",
        ));
    }
    if cycle.version != saisie.version {
        return Err(ErreurApi::version_perimee());
    }
    let ecole = Etablissement::lire(&mut op).await?;
    let date = saisie.payment_date.unwrap_or(ecole.jour);
    let (mode, reference) = controler_versement(&mut op, &cycle, &saisie, date, ecole.jour).await?;

    imputer_avances(&mut op, id).await?;
    creer_trop_percus(&mut op, &cycle).await?;
    sqlx::query(
        "INSERT INTO payroll_payments
             (id, tenant_id, payroll_run_id, payment_method_id, reference, base_amount_minor,
              paid_by, payment_date, document_id)
         VALUES ($1, $2, $3, $4, $5, $6, $7, $8, $9)",
    )
    .bind(Uuid::now_v7())
    .bind(acteur.tenant_id())
    .bind(id)
    .bind(saisie.payment_method_id)
    .bind(&reference)
    .bind(cycle.total_net_base_minor)
    .bind(acteur.user_id())
    .bind(date)
    .bind(saisie.document_id)
    .execute(&mut *op)
    .await
    .map_err(|err| {
        ErreurApi::contrainte(
            err,
            &[(
                "payroll_payments_run_unique",
                "PAYROLL_ALREADY_PAID",
                "Ce cycle est déjà versé. Aucun second versement n'a été enregistré.",
            )],
        )
    })?;
    sqlx::query(
        "UPDATE payroll_runs SET status = 'paid', paid_by = $3, paid_at = now(),
                updated_at = now(), version = version + 1
         WHERE tenant_id = $1 AND id = $2",
    )
    .bind(acteur.tenant_id())
    .bind(id)
    .bind(acteur.user_id())
    .execute(&mut *op)
    .await?;
    let fiches = fiches::emettre(
        &mut op,
        id,
        &ecole,
        &fiches::Reglement {
            date,
            mode,
            reference: reference.clone(),
        },
    )
    .await?;
    op.auditer(
        "payroll.run_paid",
        "payroll_run",
        Some(id),
        Some(&json!({ "status": "approved" })),
        Some(&json!({
            "status": "paid",
            "payment_date": date,
            "payment_method_id": saisie.payment_method_id,
            "reference": reference,
            "document_id": saisie.document_id,
            "payslip_count": fiches,
        })),
    )
    .await?;
    prevenir_salaries(&mut op, &cycle).await?;
    let corps = representer(&mut op, id).await?;
    let reponse = op.memoriser(PORTEE, &cle, StatusCode::OK, corps).await?;
    op.valider().await?;
    Ok(reponse)
}

async fn controler_versement(
    op: &mut Operation<'_>,
    cycle: &Cycle,
    saisie: &Versement,
    date: NaiveDate,
    aujourd_hui: NaiveDate,
) -> Result<(String, String), ErreurApi> {
    let tenant_id = op.acteur.tenant_id();
    let mut controle = Controle::default();
    let reference = controle.texte(
        "reference",
        &saisie.reference,
        (2, 100),
        "Indiquez la référence du versement (ordre de virement, bordereau, pièce de caisse).",
    );
    if date > aujourd_hui {
        controle.refuser(
            "payment_date",
            "La date de versement ne peut pas être dans le futur.",
        );
    } else if date < cycle.period_start {
        controle.refuser(
            "payment_date",
            "Le versement ne peut pas précéder la période payée.",
        );
    }
    let mode: Option<String> = sqlx::query_scalar(
        "SELECT name FROM payment_methods WHERE tenant_id = $1 AND id = $2 AND active",
    )
    .bind(tenant_id)
    .bind(saisie.payment_method_id)
    .fetch_optional(&mut **op)
    .await?;
    if mode.is_none() {
        controle.refuser("payment_method_id", "Choisissez un mode de paiement actif.");
    }
    if let Some(piece) = saisie.document_id {
        let presente: bool = sqlx::query_scalar(
            "SELECT EXISTS (SELECT 1 FROM documents
              WHERE tenant_id = $1 AND id = $2 AND status IN ('uploaded', 'available'))",
        )
        .bind(tenant_id)
        .bind(piece)
        .fetch_one(&mut **op)
        .await?;
        if !presente {
            controle.refuser("document_id", "Cette pièce justificative est introuvable.");
        }
    }
    controle.conclure()?;
    Ok((mode.unwrap_or_default(), reference))
}

/// Les avances ne diminuent qu'ici. Si une avance ne couvre plus la retenue
/// prévue, le versement entier est refusé.
async fn imputer_avances(op: &mut Operation<'_>, cycle: Uuid) -> Result<(), ErreurApi> {
    let tenant_id = op.acteur.tenant_id();
    let retenues: Vec<(Uuid, i64)> = sqlx::query_as(
        "SELECT d.advance_id, sum(d.amount_minor)::bigint
         FROM payroll_item_details d
         JOIN payroll_items i ON i.tenant_id = d.tenant_id AND i.id = d.payroll_item_id
         WHERE i.tenant_id = $1 AND i.payroll_run_id = $2 AND d.advance_id IS NOT NULL
         GROUP BY d.advance_id ORDER BY d.advance_id",
    )
    .bind(tenant_id)
    .bind(cycle)
    .fetch_all(&mut **op)
    .await?;
    if retenues.is_empty() {
        return Ok(());
    }
    let (avances, montants): (Vec<Uuid>, Vec<i64>) = retenues.into_iter().unzip();
    // Verrou dans un ordre fixe : deux versements ne s'attendent pas l'un l'autre.
    sqlx::query(
        "SELECT 1 FROM employee_advances WHERE tenant_id = $1 AND id = ANY($2)
         ORDER BY id FOR UPDATE",
    )
    .bind(tenant_id)
    .bind(&avances)
    .execute(&mut **op)
    .await?;
    let imputees = sqlx::query(
        "UPDATE employee_advances a
         SET remaining_minor = a.remaining_minor - x.montant,
             status = CASE WHEN a.remaining_minor = x.montant THEN 'repaid' ELSE a.status END,
             updated_at = now()
         FROM unnest($2::uuid[], $3::bigint[]) AS x(id, montant)
         WHERE a.tenant_id = $1 AND a.id = x.id AND a.status = 'approved'
           AND a.remaining_minor >= x.montant",
    )
    .bind(tenant_id)
    .bind(&avances)
    .bind(&montants)
    .execute(&mut **op)
    .await?
    .rows_affected();
    if usize::try_from(imputees).ok() != Some(avances.len()) {
        return Err(ErreurApi::conflit(
            "PAYROLL_ADVANCE_CHANGED",
            "Une avance retenue par ce cycle a changé depuis l'approbation. Annulez le cycle avec \
             un motif, puis recalculez-en un nouveau.",
        ));
    }
    Ok(())
}

/// Trop-perçu d'un cycle correctif : l'employé le doit, il devient une avance
/// retenue sur les cycles suivants. Demandeur et approbateur restent distincts.
async fn creer_trop_percus(op: &mut Operation<'_>, cycle: &Cycle) -> Result<(), ErreurApi> {
    let Some(approbateur) = cycle
        .approved_by
        .filter(|_| cycle.corrects_run_id.is_some())
    else {
        return Ok(());
    };
    let tenant_id = op.acteur.tenant_id();
    sqlx::query(
        "INSERT INTO employee_advances
             (id, tenant_id, employee_id, amount_minor, currency, remaining_minor, reason, status,
              requested_by, approved_by, approved_at, origin_run_id)
         SELECT gen_random_uuid(), i.tenant_id, i.employee_id, i.overpaid_minor, i.currency,
                i.overpaid_minor, $3, 'approved', $4, $5, now(), $2
         FROM payroll_items i
         WHERE i.tenant_id = $1 AND i.payroll_run_id = $2 AND i.overpaid_minor > 0",
    )
    .bind(tenant_id)
    .bind(cycle.id)
    .bind(format!(
        "Trop-perçu de {}",
        libelle_mois(cycle.period_start).to_lowercase()
    ))
    .bind(cycle.created_by)
    .bind(approbateur)
    .execute(&mut **op)
    .await?;
    Ok(())
}

async fn prevenir_salaries(op: &mut Operation<'_>, cycle: &Cycle) -> Result<(), ErreurApi> {
    let tenant_id = op.acteur.tenant_id();
    let comptes: Vec<Uuid> = sqlx::query_scalar(
        "SELECT p.user_id FROM payroll_items i
         JOIN employees e ON e.tenant_id = i.tenant_id AND e.id = i.employee_id
         JOIN persons p ON p.tenant_id = e.tenant_id AND p.id = e.person_id
         WHERE i.tenant_id = $1 AND i.payroll_run_id = $2 AND p.user_id IS NOT NULL",
    )
    .bind(tenant_id)
    .bind(cycle.id)
    .fetch_all(&mut **op)
    .await?;
    op.notifier(
        &comptes,
        &Notification {
            type_code: "payroll.payslip_available",
            titre: "Fiche de paie disponible",
            corps: &format!(
                "Votre fiche de paie « {} » est disponible.",
                cycle.period_label
            ),
            lien: Some("/compte/fiches-de-paie"),
            donnees: json!({ "run_id": cycle.id }),
        },
    )
    .await?;
    Ok(())
}
