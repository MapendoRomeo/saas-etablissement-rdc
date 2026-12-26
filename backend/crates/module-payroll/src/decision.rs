//! Approbation, versement et clôture d'un cycle (US-14-04, US-14-05, FR-HR-008). Une
//! fiche se verse ou échoue ensuite à part : voir `versements.rs`.
//!
//! Le créateur, l'approbateur et le payeur sont trois personnes distinctes
//! (architecture § 11.4) : refus lisible ici, contrainte en base ensuite. Une école qui
//! n'en a pas trois laisse l'auteur verser, avec un motif ; jamais approuver.

use std::collections::HashMap;

use axum::Json;
use axum::extract::State;
use axum::http::{HeaderMap, StatusCode};
use axum::response::IntoResponse;
use serde::{Deserialize, Serialize};
use serde_json::json;
use socle::mfa::exiger_confirmation;
use socle::notifier::Notification;
use socle::{Acteur, AppState, CleIdempotence, Corps, ErreurApi, Operation, Resultat};
use uuid::Uuid;

use crate::annulation;
use crate::commun::{
    Controle, Etablissement, Identifiant, devise, ouvrir_avec_une, regle_champ, separation,
};
use crate::cycles::{Cycle, SOMME_AJOUTEE, a_ajoute_une_somme, representer, verrouiller};
use crate::fiches;
use crate::format::libelle_mois;
use crate::preparation::preparer;
use crate::remise::Net;
use crate::variables;
use crate::versements::{self, Echec, Paiement, Suite};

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
    if let Some(raison) = cycle.obstacle_a_l_approbation(acteur.user_id()) {
        return Err(separation(raison));
    }
    if a_ajoute_une_somme(&mut op, id).await? {
        return Err(separation(SOMME_AJOUTEE));
    }
    if versements::a_garder_pour_verser(&mut op, &cycle).await? {
        return Err(separation(versements::A_GARDER));
    }
    exiger_confirmation(&op, &etat, &entetes)?;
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
    if let Some(origine) = cycle.reverses_run_id {
        annulation::appliquer(&mut op, &cycle, origine, derogation).await?;
        let corps = representer(&mut op, id).await?;
        op.valider().await?;
        return Ok(Json(corps).into_response());
    }
    // Ce qui est approuvé doit être ce que donneraient les données d'aujourd'hui.
    variables::verrouiller_prix(&mut op, &cycle).await?;
    let calcul = preparer(&mut op, &cycle, true).await?;
    if Some(&calcul.empreinte) != cycle.calculation_checksum.as_ref() {
        return Err(ErreurApi::conflit(
            "PAYROLL_OUTDATED",
            "Un contrat, une rubrique, une absence, des heures ou une avance ont changé depuis le \
             calcul. Le cycle doit être recalculé avant d'être approuvé.",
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
    variables::figer(&mut op, &cycle).await?;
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
        "paid" => return ErreurApi::conflit("PAYROLL_ALREADY_PAID", DEJA_VERSE),
        "partially_paid" => {
            return ErreurApi::conflit(
                "PAYROLL_ALREADY_PAID",
                "Ce cycle est déjà versé, sauf quelques fiches : versez-les une par une.",
            );
        }
        "closed" => return ErreurApi::conflit("PAYROLL_CLOSED", versements::CLOTUREE),
        "applied" => "Cette annulation est déjà approuvée : il n'y a rien à verser.".into(),
        _ => "Ce cycle est annulé.".into(),
    };
    ErreurApi::conflit("PAYROLL_RUN_STATUS", message)
}

const DEJA_VERSE: &str = "Ce cycle est déjà versé. Aucun second versement n'a été enregistré.";

#[derive(Debug, Deserialize, Serialize)]
pub struct Versement {
    version: i64,
    #[serde(flatten)]
    paiement: Paiement,
    /// Virements refusés : ces fiches restent dues.
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    failures: Vec<Echec>,
}

const PORTEE: &str = "payroll.pay";

/// `POST /payroll/runs/{id}/pay` : un seul versement par cycle, rejouable avec
/// la même clé. Avances, fiches, trop-perçus et statut changent ensemble ou
/// pas du tout. Une paie dont le virement est refusé reste due, avances
/// comprises.
pub async fn verser(
    acteur: Acteur,
    State(etat): State<AppState>,
    Identifiant(id): Identifiant,
    cle: CleIdempotence,
    entetes: HeaderMap,
    Corps(saisie): Corps<Versement>,
) -> Resultat {
    let mut op = acteur.ouvrir_etablissement(&etat, "payroll.pay").await?;
    exiger_confirmation(&op, &etat, &entetes)?;
    if let Some(reponse) = op.reprendre(PORTEE, &cle, &(id, &saisie)).await? {
        return Ok(reponse);
    }
    let cycle = verrouiller(&mut op, id).await?;
    if cycle.status != "approved" {
        return Err(statut_inattendu(&cycle, "verser"));
    }
    let motif = saisie.paiement.exception_reason.as_deref();
    let exception = versements::exiger_payeur(&mut op, &cycle, motif).await?;
    if cycle.version != saisie.version {
        return Err(ErreurApi::version_perimee());
    }
    let paies = lire_paies(&mut op, id).await?;
    let nets = paies
        .iter()
        .map(|paie| {
            Ok(Net {
                paie: paie.id,
                montant: paie.net_minor,
                devise: devise(&paie.currency)?,
            })
        })
        .collect::<Result<Vec<Net>, ErreurApi>>()?;
    let reglement = versements::controler(&mut op, &cycle, &saisie.paiement, &nets).await?;
    let montants: HashMap<Uuid, i64> = nets.iter().map(|net| (net.paie, net.montant)).collect();
    let echecs = versements::controler_echecs(&saisie.failures, &montants)?;
    let versees: Vec<&Paie> = paies
        .iter()
        .filter(|paie| !echecs.contains_key(&paie.id))
        .collect();
    let total: i64 = versees.iter().map(|paie| paie.base_net_minor).sum();
    let versees: Vec<Uuid> = versees.iter().map(|paie| paie.id).collect();

    versements::imputer_avances(&mut op, &versees).await?;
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
    .bind(reglement.mode)
    .bind(&reglement.reference)
    .bind(total)
    .bind(acteur.user_id())
    .bind(reglement.date)
    .bind(reglement.piece)
    .execute(&mut *op)
    .await
    .map_err(|err| {
        ErreurApi::contrainte(
            err,
            &[(
                "payroll_payments_run_unique",
                "PAYROLL_ALREADY_PAID",
                DEJA_VERSE,
            )],
        )
    })?;
    sqlx::query(
        "UPDATE payroll_runs SET status = 'paid', paid_by = $3, paid_at = now(),
                payment_exception_reason = $4, updated_at = now(), version = version + 1
         WHERE tenant_id = $1 AND id = $2",
    )
    .bind(acteur.tenant_id())
    .bind(id)
    .bind(acteur.user_id())
    .bind(&exception)
    .execute(&mut *op)
    .await?;
    let ecole = Etablissement::lire(&mut op).await?;
    let fiches = fiches::emettre(&mut op, id, &ecole).await?;
    versements::inscrire(&mut op, &nets, &reglement, &echecs, exception.as_deref()).await?;
    let mut trace = reglement.trace();
    trace["status"] = json!(if echecs.is_empty() {
        "paid"
    } else {
        "partially_paid"
    });
    trace["payslip_count"] = json!(fiches);
    trace["failed_count"] = json!(echecs.len());
    trace["exception_reason"] = json!(exception);
    op.auditer(
        "payroll.run_paid",
        "payroll_run",
        Some(id),
        Some(&json!({ "status": "approved" })),
        Some(&trace),
    )
    .await?;
    if exception.is_some() {
        versements::signaler_exception(&mut op, &cycle).await?;
    }
    auditer_echecs(&mut op, &cycle, &echecs).await?;
    prevenir_salaries(&mut op, &cycle, &versees).await?;
    if !echecs.is_empty() {
        versements::alerter(&mut op, &cycle, echecs.len()).await?;
        // « Fiche disponible » leur ferait croire que l'argent est parti.
        let refusees: Vec<Uuid> = echecs.keys().copied().collect();
        versements::prevenir_employes(&mut op, &cycle, &refusees, Suite::Attente).await?;
    }
    let corps = representer(&mut op, id).await?;
    let reponse = op.memoriser(PORTEE, &cle, StatusCode::OK, corps).await?;
    op.valider().await?;
    Ok(reponse)
}

#[derive(sqlx::FromRow)]
struct Paie {
    id: Uuid,
    net_minor: i64,
    currency: String,
    base_net_minor: i64,
}

async fn lire_paies(op: &mut Operation<'_>, cycle: Uuid) -> Result<Vec<Paie>, ErreurApi> {
    let tenant_id = op.acteur.tenant_id();
    Ok(sqlx::query_as(
        "SELECT id, net_minor, currency, base_net_minor FROM payroll_items
         WHERE tenant_id = $1 AND payroll_run_id = $2 ORDER BY id",
    )
    .bind(tenant_id)
    .bind(cycle)
    .fetch_all(&mut **op)
    .await?)
}

#[derive(Debug, Deserialize)]
pub struct Cloture {
    version: i64,
}

/// `POST /payroll/runs/{id}/close` : plus aucun versement ni échec après elle, et rien
/// ne la rouvre. Un cycle correctif ou inverse reste possible : il s'écrit à côté.
pub async fn cloturer(
    acteur: Acteur,
    State(etat): State<AppState>,
    Identifiant(id): Identifiant,
    Corps(saisie): Corps<Cloture>,
) -> Resultat {
    let mut op = ouvrir_avec_une(&acteur, &etat, &["payroll.pay", "payroll.approve"]).await?;
    let cycle = verrouiller(&mut op, id).await?;
    match cycle.status.as_str() {
        "paid" => {}
        "partially_paid" => {
            return Err(ErreurApi::conflit(
                "PAYROLL_HAS_UNPAID",
                "Des salaires restent dus : versez-les avant de clôturer cette paie.",
            ));
        }
        "closed" => {
            return Err(ErreurApi::conflit(
                "PAYROLL_CLOSED",
                "Cette paie est déjà clôturée.",
            ));
        }
        _ => {
            return Err(ErreurApi::conflit(
                "PAYROLL_RUN_STATUS",
                "Seule une paie versée se clôture.",
            ));
        }
    }
    if cycle.version != saisie.version {
        return Err(ErreurApi::version_perimee());
    }
    annulation::exiger_aucune_demande(&mut op, &cycle).await?;
    sqlx::query(
        "UPDATE payroll_runs SET closed_by = $3, closed_at = now(), updated_at = now(),
                version = version + 1
         WHERE tenant_id = $1 AND id = $2",
    )
    .bind(acteur.tenant_id())
    .bind(id)
    .bind(acteur.user_id())
    .execute(&mut *op)
    .await?;
    op.auditer(
        "payroll.run_closed",
        "payroll_run",
        Some(id),
        Some(&json!({ "status": "paid" })),
        Some(&json!({ "status": "closed" })),
    )
    .await?;
    let corps = representer(&mut op, id).await?;
    op.valider().await?;
    Ok(Json(corps).into_response())
}

async fn auditer_echecs(
    op: &mut Operation<'_>,
    cycle: &Cycle,
    echecs: &HashMap<Uuid, String>,
) -> Result<(), ErreurApi> {
    let tenant_id = op.acteur.tenant_id();
    let paies: Vec<Uuid> = echecs.keys().copied().collect();
    let fiches: Vec<(Uuid, Uuid, String, Uuid)> = sqlx::query_as(
        "SELECT i.id, f.id, f.number, i.employee_id
         FROM payroll_items i
         JOIN payslips f ON f.tenant_id = i.tenant_id AND f.payroll_item_id = i.id
         WHERE i.tenant_id = $1 AND i.id = ANY($2) ORDER BY f.number",
    )
    .bind(tenant_id)
    .bind(&paies)
    .fetch_all(&mut **op)
    .await?;
    for (paie, fiche, numero, employe) in fiches {
        versements::auditer_echec(op, cycle, (fiche, &numero, employe), &echecs[&paie]).await?;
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

async fn prevenir_salaries(
    op: &mut Operation<'_>,
    cycle: &Cycle,
    versees: &[Uuid],
) -> Result<(), ErreurApi> {
    let comptes = versements::comptes_des_employes(op, versees).await?;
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
