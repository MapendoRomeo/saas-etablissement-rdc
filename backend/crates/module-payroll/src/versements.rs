//! Versement d'une fiche à la fois (US-14-05). Un virement peut échouer pour un
//! seul salarié : sa fiche reste due, se signale, et se verse plus tard.
//!
//! `payslip_payments` garde une ligne par tentative, une seule en vigueur. Une
//! avance n'est imputée qu'au versement réel de la fiche qui la retient, et
//! rétablie si le virement revient.

use std::collections::HashMap;

use axum::extract::State;
use axum::http::{HeaderMap, StatusCode};
use chrono::NaiveDate;
use serde::{Deserialize, Serialize};
use serde_json::{Value, json};
use socle::mfa::exiger_confirmation;
use socle::notifier::{Notification, comptes_habilites};
use socle::{Acteur, AppState, CleIdempotence, Corps, ErreurApi, Operation, Resultat};
use uuid::Uuid;

use crate::annulation;
use crate::commun::{Controle, Etablissement, Identifiant, introuvable, separation};
use crate::cycles::{Cycle, verrouiller};

/// Ce que l'on sait d'un versement, pour tout un cycle ou pour une fiche.
#[derive(Debug, Deserialize, Serialize)]
pub struct Paiement {
    pub payment_method_id: Uuid,
    pub reference: String,
    pub payment_date: Option<NaiveDate>,
    pub document_id: Option<Uuid>,
}

/// Virement refusé au moment où le cycle est versé.
#[derive(Debug, Deserialize, Serialize)]
pub struct Echec {
    item_id: Uuid,
    reason: String,
}

/// Versement contrôlé, prêt à être inscrit.
pub(crate) struct Reglement {
    pub mode: Uuid,
    pub nom_du_mode: String,
    pub reference: String,
    pub date: NaiveDate,
    pub piece: Option<Uuid>,
}

pub(crate) async fn controler(
    op: &mut Operation<'_>,
    cycle: &Cycle,
    saisie: &Paiement,
) -> Result<Reglement, ErreurApi> {
    let tenant_id = op.acteur.tenant_id();
    let aujourd_hui = Etablissement::lire(op).await?.jour;
    let date = saisie.payment_date.unwrap_or(aujourd_hui);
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
    let nom_du_mode: Option<String> = sqlx::query_scalar(
        "SELECT name FROM payment_methods WHERE tenant_id = $1 AND id = $2 AND active",
    )
    .bind(tenant_id)
    .bind(saisie.payment_method_id)
    .fetch_optional(&mut **op)
    .await?;
    if nom_du_mode.is_none() {
        controle.refuser("payment_method_id", "Choisissez un mode de paiement actif.");
    }
    if let Some(piece) = saisie.document_id
        && !module_document::acces::est_lisible(op, piece).await?
    {
        controle.refuser("document_id", "Cette pièce justificative est introuvable.");
    }
    controle.conclure()?;
    Ok(Reglement {
        mode: saisie.payment_method_id,
        nom_du_mode: nom_du_mode.unwrap_or_default(),
        reference,
        date,
        piece: saisie.document_id,
    })
}

/// Fiches d'un cycle que la banque a refusées, avec leur motif.
pub(crate) fn controler_echecs(
    echecs: &[Echec],
    nets: &HashMap<Uuid, i64>,
) -> Result<HashMap<Uuid, String>, ErreurApi> {
    let mut controle = Controle::default();
    let mut motifs = HashMap::with_capacity(echecs.len());
    for (rang, echec) in echecs.iter().enumerate() {
        let motif = controler_motif(
            &mut controle,
            &format!("failures.{rang}.reason"),
            &echec.reason,
        );
        let champ = format!("failures.{rang}.item_id");
        match nets.get(&echec.item_id) {
            None => controle.refuser(&champ, "Cette paie n'est pas dans ce cycle."),
            Some(0) => controle.refuser(&champ, "Cette paie n'a rien à verser."),
            Some(_) => {}
        }
        if motifs.insert(echec.item_id, motif).is_some() {
            controle.refuser(&champ, "Cette paie figure deux fois.");
        }
    }
    controle.conclure()?;
    Ok(motifs)
}

fn controler_motif(controle: &mut Controle, champ: &str, motif: &str) -> String {
    controle.texte(
        champ,
        motif,
        (3, 300),
        "Indiquez pourquoi ce virement n'a pas abouti.",
    )
}

/// Séparation des tâches, et rien à verser tant qu'une annulation est demandée.
pub(crate) async fn exiger_payeur(op: &mut Operation<'_>, cycle: &Cycle) -> Result<(), ErreurApi> {
    if let Some(raison) = cycle.obstacle_au_versement(op.acteur.user_id()) {
        return Err(separation(raison));
    }
    annulation::exiger_aucune_demande(op, cycle).await
}

/// Une tentative par paie : versée, ou échouée si `echecs` donne son motif.
pub(crate) async fn inscrire(
    op: &mut Operation<'_>,
    paies: &[Uuid],
    reglement: &Reglement,
    echecs: &HashMap<Uuid, String>,
) -> Result<(), ErreurApi> {
    let (tenant_id, user_id) = (op.acteur.tenant_id(), op.acteur.user_id());
    let motifs: Vec<Option<&str>> = paies
        .iter()
        .map(|paie| echecs.get(paie).map(String::as_str))
        .collect();
    sqlx::query(
        "INSERT INTO payslip_payments
             (id, tenant_id, payslip_id, status, payment_method_id, payment_method_name, reference,
              payment_date, document_id, recorded_by, failure_reason, failed_by, failed_at)
         SELECT gen_random_uuid(), f.tenant_id, f.id,
                CASE WHEN x.motif IS NULL THEN 'paid' ELSE 'failed' END, $4, $5, $6, $7, $8, $9,
                x.motif, CASE WHEN x.motif IS NOT NULL THEN $9 END,
                CASE WHEN x.motif IS NOT NULL THEN now() END
         FROM unnest($2::uuid[], $3::text[]) AS x(paie, motif)
         JOIN payslips f ON f.tenant_id = $1 AND f.payroll_item_id = x.paie",
    )
    .bind(tenant_id)
    .bind(paies)
    .bind(&motifs)
    .bind(reglement.mode)
    .bind(&reglement.nom_du_mode)
    .bind(&reglement.reference)
    .bind(reglement.date)
    .bind(reglement.piece)
    .bind(user_id)
    .execute(&mut **op)
    .await
    .map_err(|err| {
        ErreurApi::contrainte(
            err,
            &[(
                "payslip_payments_verse_unique",
                "PAYSLIP_ALREADY_PAID",
                DEJA_VERSEE,
            )],
        )
    })?;
    Ok(())
}

const DEJA_VERSEE: &str = "Cette fiche est déjà versée. Aucun second versement n'a été enregistré.";

/// Retenues d'avances de ces paies, par avance.
async fn retenues(op: &mut Operation<'_>, paies: &[Uuid]) -> Result<Vec<(Uuid, i64)>, ErreurApi> {
    let tenant_id = op.acteur.tenant_id();
    let retenues: Vec<(Uuid, i64)> = sqlx::query_as(
        "SELECT d.advance_id, sum(d.amount_minor)::bigint
         FROM payroll_item_details d
         WHERE d.tenant_id = $1 AND d.payroll_item_id = ANY($2) AND d.advance_id IS NOT NULL
         GROUP BY d.advance_id ORDER BY d.advance_id",
    )
    .bind(tenant_id)
    .bind(paies)
    .fetch_all(&mut **op)
    .await?;
    let avances: Vec<Uuid> = retenues.iter().map(|(avance, _)| *avance).collect();
    // Verrou dans un ordre fixe : deux versements ne s'attendent pas l'un l'autre.
    sqlx::query(
        "SELECT 1 FROM employee_advances WHERE tenant_id = $1 AND id = ANY($2)
         ORDER BY id FOR UPDATE",
    )
    .bind(tenant_id)
    .bind(&avances)
    .execute(&mut **op)
    .await?;
    Ok(retenues)
}

/// Une retenue ne s'impute qu'au versement réel. Si une avance ne couvre plus
/// celle qui est prévue, le versement entier est refusé.
pub(crate) async fn imputer_avances(
    op: &mut Operation<'_>,
    paies: &[Uuid],
) -> Result<(), ErreurApi> {
    let tenant_id = op.acteur.tenant_id();
    let (avances, montants): (Vec<Uuid>, Vec<i64>) = retenues(op, paies).await?.into_iter().unzip();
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

/// L'argent n'est pas arrivé, ou la paie est annulée : ce qu'elle retenait
/// redevient dû.
pub(crate) async fn retablir_avances(
    op: &mut Operation<'_>,
    paies: &[Uuid],
) -> Result<(), ErreurApi> {
    let tenant_id = op.acteur.tenant_id();
    let (avances, montants): (Vec<Uuid>, Vec<i64>) = retenues(op, paies).await?.into_iter().unzip();
    sqlx::query(
        "UPDATE employee_advances a
         SET remaining_minor = a.remaining_minor + x.montant, status = 'approved',
             updated_at = now()
         FROM unnest($2::uuid[], $3::bigint[]) AS x(id, montant)
         WHERE a.tenant_id = $1 AND a.id = x.id",
    )
    .bind(tenant_id)
    .bind(&avances)
    .bind(&montants)
    .execute(&mut **op)
    .await?;
    Ok(())
}

/// Prévient ceux qui versent la paie. Ni nom, ni montant, ni motif : le détail
/// se lit sur le cycle, après contrôle des droits.
pub(crate) async fn alerter(
    op: &mut Operation<'_>,
    cycle: &Cycle,
    nombre: usize,
) -> Result<(), ErreurApi> {
    let tenant_id = op.acteur.tenant_id();
    let payeurs = comptes_habilites(op, tenant_id, "payroll.pay", None).await?;
    let corps = if nombre == 1 {
        format!(
            "« {} » : un virement n'a pas abouti. Ce salaire reste à verser.",
            cycle.period_label
        )
    } else {
        format!(
            "« {} » : {nombre} virements n'ont pas abouti. Ces salaires restent à verser.",
            cycle.period_label
        )
    };
    op.notifier(
        &payeurs,
        &Notification {
            type_code: "payroll.payment_failed",
            titre: "Salaire à verser de nouveau",
            corps: &corps,
            lien: Some(&format!("/personnel/paie/{}", cycle.id)),
            donnees: json!({ "run_id": cycle.id }),
        },
    )
    .await?;
    Ok(())
}

#[derive(sqlx::FromRow)]
struct Fiche {
    paie: Uuid,
    cycle: Uuid,
    employe: Uuid,
    numero: String,
    net: i64,
    /// Versement en vigueur ; absent, la fiche attend le sien.
    versement: Option<Uuid>,
}

async fn lire_fiche(op: &mut Operation<'_>, id: Uuid) -> Result<Fiche, ErreurApi> {
    let tenant_id = op.acteur.tenant_id();
    sqlx::query_as(
        "SELECT i.id AS paie, i.payroll_run_id AS cycle, i.employee_id AS employe,
                f.number AS numero, i.net_minor AS net, v.id AS versement
         FROM payslips f
         JOIN payroll_items i ON i.tenant_id = f.tenant_id AND i.id = f.payroll_item_id
         LEFT JOIN payslip_payments v ON v.tenant_id = f.tenant_id AND v.payslip_id = f.id
              AND v.status = 'paid'
         WHERE f.tenant_id = $1 AND f.id = $2",
    )
    .bind(tenant_id)
    .bind(id)
    .fetch_optional(&mut **op)
    .await?
    .ok_or_else(introuvable)
}

/// Verrouille le cycle, puis lit la fiche : deux versements simultanés de la
/// même fiche passent l'un après l'autre.
async fn verrouiller_fiche(op: &mut Operation<'_>, id: Uuid) -> Result<(Cycle, Fiche), ErreurApi> {
    let cycle = lire_fiche(op, id).await?.cycle;
    let cycle = verrouiller(op, cycle).await?;
    if !cycle.verse() {
        return Err(ErreurApi::conflit(
            "PAYSLIP_CANCELLED",
            "La paie de cette fiche est annulée : elle ne se verse plus. Une somme déjà versée se \
             récupère sur les paies suivantes, ou se note remboursée.",
        ));
    }
    Ok((cycle, lire_fiche(op, id).await?))
}

/// Tentatives de versement d'une fiche, de la plus récente à la plus ancienne.
async fn representer(op: &mut Operation<'_>, id: Uuid) -> Result<Value, ErreurApi> {
    let tenant_id = op.acteur.tenant_id();
    Ok(sqlx::query_scalar(concat!(
        "SELECT jsonb_build_object('id', f.id, 'number', f.number,
                    'payment_status', ",
        crate::etat_de_fiche!(),
        ", 'payments', ",
        crate::tentatives!(),
        ") FROM payslips f
           JOIN payroll_items i ON i.tenant_id = f.tenant_id AND i.id = f.payroll_item_id
           JOIN payroll_runs r ON r.tenant_id = i.tenant_id AND r.id = i.payroll_run_id
          WHERE f.tenant_id = $1 AND f.id = $2"
    ))
    .bind(tenant_id)
    .bind(id)
    .fetch_one(&mut **op)
    .await?)
}

/// Tentatives de versement de la fiche `f`, en JSON.
#[macro_export]
#[doc(hidden)]
macro_rules! tentatives {
    () => {
        "coalesce((SELECT jsonb_agg(jsonb_build_object(
              'id', v.id, 'status', v.status, 'payment_date', v.payment_date,
              'method', v.payment_method_name, 'reference', v.reference,
              'document_id', v.document_id, 'recorded_at', v.recorded_at,
              'failure_reason', v.failure_reason, 'failed_at', v.failed_at)
              ORDER BY v.recorded_at DESC, v.id DESC)
            FROM payslip_payments v
           WHERE v.tenant_id = f.tenant_id AND v.payslip_id = f.id), '[]'::jsonb)"
    };
}

/// État de versement de la fiche `f` du cycle `r` : `NULL` tant qu'aucune fiche
/// n'est émise.
#[macro_export]
#[doc(hidden)]
macro_rules! etat_de_fiche {
    () => {
        "CASE WHEN f.id IS NULL THEN NULL WHEN r.status = 'cancelled' THEN 'cancelled'
              WHEN EXISTS (SELECT 1 FROM payslips_due x
                            WHERE x.tenant_id = f.tenant_id AND x.payslip_id = f.id)
              THEN 'pending' ELSE 'paid' END"
    };
}

const PORTEE_VERSEMENT: &str = "payroll.payslip_payment";
const PORTEE_ECHEC: &str = "payroll.payslip_payment_failure";

/// `POST /payroll/payslips/{id}/payment` : verse une fiche restée due.
pub async fn verser(
    acteur: Acteur,
    State(etat): State<AppState>,
    Identifiant(id): Identifiant,
    cle: CleIdempotence,
    entetes: HeaderMap,
    Corps(saisie): Corps<Paiement>,
) -> Resultat {
    let mut op = acteur.ouvrir_etablissement(&etat, "payroll.pay").await?;
    exiger_confirmation(&op, &etat, &entetes)?;
    if let Some(reponse) = op.reprendre(PORTEE_VERSEMENT, &cle, &(id, &saisie)).await? {
        return Ok(reponse);
    }
    let (cycle, fiche) = verrouiller_fiche(&mut op, id).await?;
    exiger_payeur(&mut op, &cycle).await?;
    if fiche.versement.is_some() {
        return Err(ErreurApi::conflit("PAYSLIP_ALREADY_PAID", DEJA_VERSEE));
    }
    let reglement = controler(&mut op, &cycle, &saisie).await?;
    imputer_avances(&mut op, &[fiche.paie]).await?;
    inscrire(&mut op, &[fiche.paie], &reglement, &HashMap::new()).await?;
    op.auditer(
        "payroll.payslip_paid",
        "payslip",
        Some(id),
        Some(&json!({ "status": "pending" })),
        Some(&json!({
            "status": "paid",
            "number": fiche.numero,
            "employee_id": fiche.employe,
            "run_id": cycle.id,
            "payment_date": reglement.date,
            "payment_method_id": reglement.mode,
            "reference": reglement.reference,
            "document_id": reglement.piece,
        })),
    )
    .await?;
    let corps = representer(&mut op, id).await?;
    let reponse = op
        .memoriser(PORTEE_VERSEMENT, &cle, StatusCode::CREATED, corps)
        .await?;
    op.valider().await?;
    Ok(reponse)
}

#[derive(Debug, Deserialize, Serialize)]
pub struct Retour {
    reason: String,
}

/// `POST /payroll/payslips/{id}/payment/fail` : la banque a renvoyé le virement.
pub async fn signaler_retour(
    acteur: Acteur,
    State(etat): State<AppState>,
    Identifiant(id): Identifiant,
    cle: CleIdempotence,
    entetes: HeaderMap,
    Corps(saisie): Corps<Retour>,
) -> Resultat {
    let mut op = acteur.ouvrir_etablissement(&etat, "payroll.pay").await?;
    exiger_confirmation(&op, &etat, &entetes)?;
    if let Some(reponse) = op.reprendre(PORTEE_ECHEC, &cle, &(id, &saisie)).await? {
        return Ok(reponse);
    }
    let (cycle, fiche) = verrouiller_fiche(&mut op, id).await?;
    if let Some(raison) = cycle.obstacle_au_versement(acteur.user_id()) {
        return Err(separation(raison));
    }
    let mut controle = Controle::default();
    let motif = controler_motif(&mut controle, "reason", &saisie.reason);
    controle.conclure()?;
    let Some(versement) = fiche.versement else {
        return Err(ErreurApi::conflit(
            "PAYSLIP_NOT_PAID",
            "Cette fiche attend déjà son versement.",
        ));
    };
    if fiche.net == 0 {
        return Err(ErreurApi::regle(
            "PAYSLIP_NOTHING_TO_PAY",
            "Cette fiche n'avait rien à verser : aucun virement ne peut être revenu.",
        ));
    }
    sqlx::query(
        "UPDATE payslip_payments
         SET status = 'failed', failure_reason = $3, failed_by = $4, failed_at = now()
         WHERE tenant_id = $1 AND id = $2",
    )
    .bind(acteur.tenant_id())
    .bind(versement)
    .bind(&motif)
    .bind(acteur.user_id())
    .execute(&mut *op)
    .await?;
    retablir_avances(&mut op, &[fiche.paie]).await?;
    auditer_echec(&mut op, &cycle, (id, &fiche.numero, fiche.employe), &motif).await?;
    alerter(&mut op, &cycle, 1).await?;
    let corps = representer(&mut op, id).await?;
    let reponse = op
        .memoriser(PORTEE_ECHEC, &cle, StatusCode::OK, corps)
        .await?;
    op.valider().await?;
    Ok(reponse)
}

/// `fiche` : identifiant, numéro, employé.
pub(crate) async fn auditer_echec(
    op: &mut Operation<'_>,
    cycle: &Cycle,
    (fiche, numero, employe): (Uuid, &str, Uuid),
    motif: &str,
) -> Result<(), ErreurApi> {
    op.auditer(
        "payroll.payslip_payment_failed",
        "payslip",
        Some(fiche),
        None,
        Some(&json!({
            "status": "pending",
            "number": numero,
            "employee_id": employe,
            "run_id": cycle.id,
            "reason": motif,
        })),
    )
    .await
}
