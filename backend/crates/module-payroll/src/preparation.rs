//! Préparation d'un cycle : lecture des contrats, révisions, rubriques,
//! absences, quantités et avances de la période, calcul pur (`calcul.rs`), puis
//! enregistrement des lignes et des constats (US-14-02, US-14-03).
//!
//! Le calcul se rejoue à volonté jusqu'à l'approbation, qui le refait et
//! compare les empreintes : un contrat ou une absence modifiés entre-temps se
//! voient.

use std::collections::{BTreeMap, HashMap, HashSet};

use axum::Json;
use axum::extract::State;
use axum::response::IntoResponse;
use chrono::NaiveDate;
use kernel::texte::nom_affiche;
use kernel::{Devise, Taux};
use rust_decimal::Decimal;
use serde::Deserialize;
use serde_json::{Value, json};
use sha2::{Digest, Sha256};
use socle::{Acteur, AppState, ErreurApi, Operation, Resultat};
use uuid::Uuid;

use crate::calcul::{
    Anomalie, Assiette, Avance, Bulletin, Contrat, Employe, EtatContrat, Exceptionnel, Nature,
    NatureLigne, Reglement, Remarque, Revision, Rubrique, Valeur, calculer,
};
use crate::commun::{
    Controle, CorpsFacultatif, Identifiant, devise, exiger_piece, regle_champ, taux_json,
};
use crate::cycles::{Cycle, representer, verrouiller};
use crate::format::{date_lisible, libelle_mois};

/// Employé concerné par la période, avec ce qu'il faut pour le calculer.
struct Dossier {
    id: Uuid,
    nom: String,
    matricule: String,
    statut: String,
    employe: Employe,
}

struct Ligne {
    employe: Uuid,
    bulletin: Bulletin,
    brut_reference: i64,
    net_reference: i64,
}

pub(crate) struct Calcul {
    lignes: Vec<Ligne>,
    constats: Vec<Value>,
    taux: Option<Uuid>,
    pub empreinte: String,
}

#[derive(sqlx::FromRow)]
struct LigneContrat {
    employee_id: Uuid,
    employee_number: String,
    employee_status: String,
    last_name: String,
    middle_name: Option<String>,
    first_name: String,
    contract_id: Option<Uuid>,
    start_date: Option<NaiveDate>,
    end_date: Option<NaiveDate>,
    contract_status: Option<String>,
    currency: Option<String>,
    base_salary_minor: Option<i64>,
}

/// Personnel de la période : tout employé en poste, tout employé parti dont un
/// contrat recoupe le mois, et qui reçoit un versement exceptionnel. Les employés
/// écartés du cycle n'y sont pas.
async fn charger_dossiers(
    op: &mut Operation<'_>,
    cycle: &Cycle,
) -> Result<Vec<Dossier>, ErreurApi> {
    let tenant_id = op.acteur.tenant_id();
    let racine = cycle.corrects_run_id;
    let lignes: Vec<LigneContrat> = sqlx::query_as(
        "SELECT e.id AS employee_id, e.employee_number, e.status AS employee_status,
                p.last_name, p.middle_name, p.first_name, c.id AS contract_id, c.start_date,
                c.end_date, c.status AS contract_status, c.currency, c.base_salary_minor
         FROM employees e
         JOIN persons p ON p.tenant_id = e.tenant_id AND p.id = e.person_id
         LEFT JOIN contracts c ON c.tenant_id = e.tenant_id AND c.employee_id = e.id
              AND c.status IN ('active', 'suspended', 'ended', 'terminated')
              AND c.start_date <= $3 AND (c.end_date IS NULL OR c.end_date >= $2)
         WHERE e.tenant_id = $1
           AND (c.id IS NOT NULL
                OR (e.status IN ('active', 'on_leave', 'suspended') AND e.hire_date <= $3
                    AND (e.end_date IS NULL OR e.end_date >= $2))
                OR EXISTS (SELECT 1 FROM payroll_run_inclusions y
                            WHERE y.tenant_id = e.tenant_id AND y.payroll_run_id = $4
                              AND y.employee_id = e.id)
                OR EXISTS (SELECT 1 FROM payroll_items i
                             JOIN payroll_runs r
                               ON r.tenant_id = i.tenant_id AND r.id = i.payroll_run_id
                            WHERE i.tenant_id = e.tenant_id AND i.employee_id = e.id
                              AND r.status = 'paid' AND $5::uuid IS NOT NULL
                              AND (r.id = $5 OR r.corrects_run_id = $5)))
           AND NOT EXISTS (SELECT 1 FROM payroll_run_exclusions x
                            WHERE x.tenant_id = e.tenant_id AND x.payroll_run_id = $4
                              AND x.employee_id = e.id)
         ORDER BY p.search_name, e.employee_number, c.start_date",
    )
    .bind(tenant_id)
    .bind(cycle.period_start)
    .bind(cycle.period_end)
    .bind(cycle.id)
    .bind(racine)
    .fetch_all(&mut **op)
    .await?;

    let contrats: Vec<Uuid> = lignes
        .iter()
        .filter_map(|ligne| ligne.contract_id)
        .collect();
    let mut revisions = charger_revisions(op, &contrats, cycle.period_end).await?;
    let mut rubriques = charger_rubriques(op, &contrats, cycle).await?;
    let employes: Vec<Uuid> = lignes.iter().map(|ligne| ligne.employee_id).collect();
    let mut avances = charger_avances(op, &employes, cycle).await?;
    let mut reglements = charger_reglements(op, racine).await?;
    let mut variables = charger_variables(op, cycle).await?;
    let mut exceptionnels = charger_exceptionnels(op, cycle.id).await?;

    let mut dossiers: Vec<Dossier> = Vec::new();
    for ligne in lignes {
        if dossiers
            .last()
            .is_none_or(|dossier| dossier.id != ligne.employee_id)
        {
            let (absences, quantites) = variables.remove(&ligne.employee_id).unwrap_or_default();
            dossiers.push(Dossier {
                id: ligne.employee_id,
                nom: nom_affiche(
                    &ligne.last_name,
                    ligne.middle_name.as_deref(),
                    &ligne.first_name,
                ),
                matricule: ligne.employee_number.clone(),
                statut: ligne.employee_status.clone(),
                employe: Employe {
                    contrats: Vec::new(),
                    avances: avances.remove(&ligne.employee_id).unwrap_or_default(),
                    deja_regle: reglements.remove(&ligne.employee_id),
                    absences,
                    quantites,
                    exceptionnel: exceptionnels.remove(&ligne.employee_id),
                },
            });
        }
        let (Some(id), Some(debut), Some(code), Some(salaire)) = (
            ligne.contract_id,
            ligne.start_date,
            ligne.currency,
            ligne.base_salary_minor,
        ) else {
            continue;
        };
        if let Some(dossier) = dossiers.last_mut() {
            dossier.employe.contrats.push(Contrat {
                id,
                debut,
                fin: ligne.end_date,
                etat: match ligne.contract_status.as_deref() {
                    Some("active") => EtatContrat::EnVigueur,
                    Some("suspended") => EtatContrat::Suspendu,
                    _ => EtatContrat::Termine,
                },
                devise: devise(&code)?,
                salaire_mensuel: salaire,
                revisions: revisions.remove(&id).unwrap_or_default(),
                rubriques: rubriques.remove(&id).unwrap_or_default(),
            });
        }
    }
    Ok(dossiers)
}

/// Sommes convenues avec des personnes sans contrat ce mois-là, par employé.
async fn charger_exceptionnels(
    op: &mut Operation<'_>,
    cycle: Uuid,
) -> Result<HashMap<Uuid, Exceptionnel>, ErreurApi> {
    let tenant_id = op.acteur.tenant_id();
    let lignes: Vec<(Uuid, i64, String, String)> = sqlx::query_as(
        "SELECT employee_id, amount_minor, currency, reason FROM payroll_run_inclusions
         WHERE tenant_id = $1 AND payroll_run_id = $2",
    )
    .bind(tenant_id)
    .bind(cycle)
    .fetch_all(&mut **op)
    .await?;
    lignes
        .into_iter()
        .map(|(employe, montant, code, motif)| {
            let devise = devise(&code)?;
            Ok((
                employe,
                Exceptionnel {
                    montant,
                    devise,
                    motif,
                },
            ))
        })
        .collect()
}

async fn charger_revisions(
    op: &mut Operation<'_>,
    contrats: &[Uuid],
    fin: NaiveDate,
) -> Result<HashMap<Uuid, Vec<Revision>>, ErreurApi> {
    let tenant_id = op.acteur.tenant_id();
    let lignes: Vec<(Uuid, NaiveDate, i64, String)> = sqlx::query_as(
        "SELECT contract_id, effective_date, base_salary_minor, currency FROM salary_revisions
         WHERE tenant_id = $1 AND contract_id = ANY($2) AND effective_date <= $3
         ORDER BY contract_id, effective_date, created_at",
    )
    .bind(tenant_id)
    .bind(contrats)
    .bind(fin)
    .fetch_all(&mut **op)
    .await?;
    let mut par_contrat: HashMap<Uuid, Vec<Revision>> = HashMap::new();
    for (contrat, effet, salaire_mensuel, code) in lignes {
        par_contrat.entry(contrat).or_default().push(Revision {
            effet,
            salaire_mensuel,
            devise: devise(&code)?,
        });
    }
    Ok(par_contrat)
}

#[derive(sqlx::FromRow)]
struct LigneRubrique {
    contract_id: Uuid,
    component_id: Uuid,
    name: String,
    kind: String,
    calculation_type: String,
    base: String,
    sequence: i32,
    percentage: Option<Decimal>,
    amount_minor: Option<i64>,
    effective_from: NaiveDate,
    effective_to: Option<NaiveDate>,
    reason: Option<String>,
}

async fn charger_rubriques(
    op: &mut Operation<'_>,
    contrats: &[Uuid],
    cycle: &Cycle,
) -> Result<HashMap<Uuid, Vec<Rubrique>>, ErreurApi> {
    let tenant_id = op.acteur.tenant_id();
    let lignes: Vec<LigneRubrique> = sqlx::query_as(
        "SELECT k.contract_id, k.component_id, s.name, s.kind, s.calculation_type, s.base,
                s.sequence, coalesce(k.percentage, s.default_percentage) AS percentage,
                coalesce(k.amount_minor, CASE WHEN s.currency = c.currency
                                              THEN s.default_amount_minor END) AS amount_minor,
                k.effective_from, k.effective_to, k.reason
         FROM contract_salary_components k
         JOIN salary_components s ON s.tenant_id = k.tenant_id AND s.id = k.component_id
         JOIN contracts c ON c.tenant_id = k.tenant_id AND c.id = k.contract_id
         WHERE k.tenant_id = $1 AND k.contract_id = ANY($2) AND k.effective_from <= $4
           AND (k.effective_to IS NULL OR k.effective_to >= $3)
         ORDER BY k.contract_id, s.sequence, s.code, k.effective_from",
    )
    .bind(tenant_id)
    .bind(contrats)
    .bind(cycle.period_start)
    .bind(cycle.period_end)
    .fetch_all(&mut **op)
    .await?;
    let mut par_contrat: HashMap<Uuid, Vec<Rubrique>> = HashMap::new();
    for ligne in lignes {
        let valeur = if ligne.calculation_type == "percentage" {
            ligne.percentage.map(|taux| Valeur::Pourcentage {
                taux,
                assiette: if ligne.base == "gross" {
                    Assiette::Brut
                } else {
                    Assiette::SalaireBase
                },
            })
        } else {
            ligne.amount_minor.map(Valeur::Fixe)
        };
        par_contrat
            .entry(ligne.contract_id)
            .or_default()
            .push(Rubrique {
                id: ligne.component_id,
                libelle: ligne.name,
                nature: nature(&ligne.kind),
                valeur,
                ordre: ligne.sequence,
                effet_du: ligne.effective_from,
                effet_au: ligne.effective_to,
                motif: ligne.reason,
            });
    }
    Ok(par_contrat)
}

fn nature(code: &str) -> Nature {
    match code {
        "earning" => Nature::Gain,
        "deduction" => Nature::Retenue,
        _ => Nature::Patronale,
    }
}

#[derive(sqlx::FromRow)]
struct LigneVariable {
    employee_id: Uuid,
    quantity: Decimal,
    reason: Option<String>,
    component_id: Option<Uuid>,
    name: Option<String>,
    kind: Option<String>,
    sequence: Option<i32>,
    currency: Option<String>,
    unit_amount_minor: Option<i64>,
}

/// Jours d'absence et rubriques à l'unité saisis pour le mois. Une ligne déjà
/// payée garde son prix : un correctif n'applique pas celui changé depuis.
async fn charger_variables(
    op: &mut Operation<'_>,
    cycle: &Cycle,
) -> Result<HashMap<Uuid, (Vec<Decimal>, Vec<Rubrique>)>, ErreurApi> {
    let tenant_id = op.acteur.tenant_id();
    let lignes: Vec<LigneVariable> = sqlx::query_as(
        "SELECT v.employee_id, v.quantity, v.reason, v.component_id, s.name, s.kind, s.sequence,
                s.currency, coalesce(v.unit_amount_minor, s.default_amount_minor)
                    AS unit_amount_minor
         FROM payroll_variables v
         LEFT JOIN salary_components s ON s.tenant_id = v.tenant_id AND s.id = v.component_id
         WHERE v.tenant_id = $1 AND v.month = $2
         ORDER BY v.created_at, v.id",
    )
    .bind(tenant_id)
    .bind(cycle.period_start)
    .fetch_all(&mut **op)
    .await?;
    let mut par_employe: HashMap<Uuid, (Vec<Decimal>, Vec<Rubrique>)> = HashMap::new();
    for ligne in lignes {
        let (absences, quantites) = par_employe.entry(ligne.employee_id).or_default();
        let Some(id) = ligne.component_id else {
            absences.push(ligne.quantity);
            continue;
        };
        quantites.push(Rubrique {
            id,
            libelle: ligne.name.unwrap_or_default(),
            nature: nature(ligne.kind.as_deref().unwrap_or_default()),
            valeur: match (ligne.unit_amount_minor, ligne.currency) {
                (Some(prix), Some(code)) => Some(Valeur::ParUnite {
                    prix,
                    devise: devise(&code)?,
                    quantite: ligne.quantity,
                }),
                _ => None,
            },
            ordre: ligne.sequence.unwrap_or(1),
            effet_du: cycle.period_start,
            effet_au: None,
            motif: ligne.reason,
        });
    }
    Ok(par_employe)
}

/// Employé, avance, motif, devise, retenue par cycle, date, reste disponible.
type LigneAvance = (Uuid, Uuid, String, String, Option<i64>, NaiveDate, i64);

/// Avances approuvées accordées au plus tard à la fin de la période, moins ce
/// que d'autres paies approuvées ou restées dues vont déjà retenir.
async fn charger_avances(
    op: &mut Operation<'_>,
    employes: &[Uuid],
    cycle: &Cycle,
) -> Result<HashMap<Uuid, Vec<Avance>>, ErreurApi> {
    let tenant_id = op.acteur.tenant_id();
    let lignes: Vec<LigneAvance> = sqlx::query_as(
        "SELECT a.employee_id, a.id, a.reason, a.currency, a.installment_minor, a.request_date,
                a.remaining_minor - coalesce((
                    SELECT sum(r.amount_minor) FROM employee_advance_reservations r
                    WHERE r.tenant_id = a.tenant_id AND r.advance_id = a.id
                      AND r.payroll_run_id <> $4), 0)::bigint
         FROM employee_advances a
         WHERE a.tenant_id = $1 AND a.employee_id = ANY($2) AND a.status = 'approved'
           AND a.remaining_minor > 0 AND a.request_date <= $3
         ORDER BY a.request_date, a.id",
    )
    .bind(tenant_id)
    .bind(employes)
    .bind(cycle.period_end)
    .bind(cycle.id)
    .fetch_all(&mut **op)
    .await?;
    let mut par_employe: HashMap<Uuid, Vec<Avance>> = HashMap::new();
    for (employe, id, motif, code, par_cycle, demandee_le, reste) in lignes {
        par_employe.entry(employe).or_default().push(Avance {
            id,
            motif,
            devise: devise(&code)?,
            reste,
            par_cycle,
            demandee_le,
        });
    }
    Ok(par_employe)
}

/// Net avant avances déjà réglé pour la période : celui du dernier cycle versé
/// de la famille (origine puis correctifs) où l'employé figure.
async fn charger_reglements(
    op: &mut Operation<'_>,
    racine: Option<Uuid>,
) -> Result<HashMap<Uuid, Reglement>, ErreurApi> {
    let Some(racine) = racine else {
        return Ok(HashMap::new());
    };
    let tenant_id = op.acteur.tenant_id();
    let lignes: Vec<(Uuid, Option<Uuid>, String, i64)> = sqlx::query_as(
        "SELECT DISTINCT ON (i.employee_id) i.employee_id, i.contract_id, i.currency,
                i.gross_minor - i.deductions_minor
         FROM payroll_items i
         JOIN payroll_runs r ON r.tenant_id = i.tenant_id AND r.id = i.payroll_run_id
         WHERE i.tenant_id = $1 AND r.status = 'paid' AND (r.id = $2 OR r.corrects_run_id = $2)
         ORDER BY i.employee_id, r.paid_at DESC, r.created_at DESC",
    )
    .bind(tenant_id)
    .bind(racine)
    .fetch_all(&mut **op)
    .await?;
    lignes
        .into_iter()
        .map(|(employe, contrat, code, montant)| {
            Ok((
                employe,
                Reglement {
                    contrat,
                    devise: devise(&code)?,
                    montant,
                },
            ))
        })
        .collect()
}

/// Employés dont le salaire de ce mois attend encore son versement. Un correctif
/// compte ce salaire comme réglé : il en ferait à tort un trop-perçu.
async fn charger_dus(
    op: &mut Operation<'_>,
    racine: Option<Uuid>,
) -> Result<HashSet<Uuid>, ErreurApi> {
    let tenant_id = op.acteur.tenant_id();
    let employes: Vec<Uuid> = sqlx::query_scalar(
        "SELECT p.employee_id FROM payslips_due p
         JOIN payroll_runs r ON r.tenant_id = p.tenant_id AND r.id = p.payroll_run_id
         WHERE p.tenant_id = $1 AND (r.id = $2 OR r.corrects_run_id = $2)",
    )
    .bind(tenant_id)
    .bind(racine)
    .fetch_all(&mut **op)
    .await?;
    Ok(employes.into_iter().collect())
}

struct TauxFige {
    id: Uuid,
    taux: Taux,
}

/// Taux du cycle : celui déjà figé quand l'approbation refait le calcul, celui
/// du cycle d'origine pour un correctif, sinon le dernier taux validé.
async fn choisir_taux(
    op: &mut Operation<'_>,
    cycle: &Cycle,
    verification: bool,
) -> Result<Option<TauxFige>, ErreurApi> {
    let tenant_id = op.acteur.tenant_id();
    let ligne: Option<(Uuid, String, String, Decimal)> = sqlx::query_as(
        "SELECT t.id, t.from_currency, t.to_currency, t.rate FROM exchange_rates t
         WHERE t.tenant_id = $1 AND t.status IN ('validated', 'locked')
           AND CASE WHEN $4 THEN t.id = $2 ELSE t.effective_at <= now() END
         ORDER BY t.id IS NOT DISTINCT FROM (SELECT r.exchange_rate_id FROM payroll_runs r
                                              WHERE r.tenant_id = $1 AND r.id = $3) DESC,
                  (t.from_currency = 'USD') DESC, t.effective_at DESC
         LIMIT 1",
    )
    .bind(tenant_id)
    .bind(cycle.exchange_rate_id)
    .bind(cycle.corrects_run_id)
    .bind(verification)
    .fetch_optional(&mut **op)
    .await?;
    ligne
        .map(|(id, de, vers, valeur)| {
            Ok(TauxFige {
                id,
                taux: Taux {
                    de: devise(&de)?,
                    vers: devise(&vers)?,
                    valeur,
                },
            })
        })
        .transpose()
}

/// Calcule le cycle sans rien écrire. `verification` : refait le calcul avec le
/// taux déjà figé, pour l'approbation.
pub(crate) async fn preparer(
    op: &mut Operation<'_>,
    cycle: &Cycle,
    verification: bool,
) -> Result<Calcul, ErreurApi> {
    let periode = cycle.periode()?;
    let reference = devise(&cycle.base_currency)?;
    let correctif = cycle.corrects_run_id.is_some();
    let dossiers = charger_dossiers(op, cycle).await?;
    let obligatoires = charger_obligatoires(op).await?;
    let dus = charger_dus(op, cycle.corrects_run_id).await?;

    let mut constats = Vec::new();
    let mut bulletins = Vec::new();
    for dossier in &dossiers {
        match calculer(periode, &dossier.employe, correctif) {
            Err(anomalies) => constats.extend(
                anomalies
                    .iter()
                    .map(|anomalie| constat_d_anomalie(dossier, anomalie, cycle)),
            ),
            Ok(bulletin) => {
                if correctif && !bulletin.a_regulariser() {
                    continue;
                }
                if dus.contains(&dossier.id) {
                    constats.push(constat(
                        "PAYSLIP_UNPAID",
                        "blocking",
                        Some(dossier),
                        "Le salaire de ce mois attend encore son versement. Versez d'abord cette \
                         fiche puis recalculez, ou écartez cet employé avec un motif."
                            .into(),
                        Value::Null,
                    ));
                    continue;
                }
                constats.extend(avertissements(dossier, &bulletin, &obligatoires));
                bulletins.push((dossier.id, bulletin));
            }
        }
    }

    let besoin_de_taux = bulletins.iter().any(|(_, b)| b.devise != reference);
    let taux = if besoin_de_taux {
        Some(
            choisir_taux(op, cycle, verification)
                .await?
                .ok_or_else(taux_manquant)?,
        )
    } else {
        None
    };
    let convertir = |montant: i64, origine: Devise| -> Result<i64, ErreurApi> {
        if origine == reference {
            return Ok(montant);
        }
        taux.as_ref()
            .and_then(|fige| fige.taux.convertir(montant, origine))
            .ok_or_else(taux_manquant)
    };
    let mut lignes = Vec::with_capacity(bulletins.len());
    for (employe, bulletin) in bulletins {
        lignes.push(Ligne {
            employe,
            brut_reference: convertir(bulletin.brut, bulletin.devise)?,
            net_reference: convertir(bulletin.net, bulletin.devise)?,
            bulletin,
        });
    }
    if let Some(constat) = constat_general(&lignes, correctif, constats.is_empty()) {
        constats.insert(0, constat);
    }
    constats.extend(variables_sans_paie(op, cycle, &dossiers).await?);
    let taux = taux.map(|fige| fige.id);
    let empreinte = empreinte(&lignes, &constats, taux)?;
    Ok(Calcul {
        lignes,
        constats,
        taux,
        empreinte,
    })
}

/// Employés écartés, ou sans contrat ce mois-là, dont des absences ou des heures
/// sont pourtant saisies : elles ne sont pas reprises. Celles qu'un cycle déjà
/// versé a payées n'attendent plus rien d'un correctif.
async fn variables_sans_paie(
    op: &mut Operation<'_>,
    cycle: &Cycle,
    dossiers: &[Dossier],
) -> Result<Vec<Value>, ErreurApi> {
    let tenant_id = op.acteur.tenant_id();
    let presents: Vec<Uuid> = dossiers.iter().map(|dossier| dossier.id).collect();
    let lignes: Vec<(Uuid, String, Option<String>, String, String)> = sqlx::query_as(
        "SELECT e.id, p.last_name, p.middle_name, p.first_name, e.employee_number
         FROM employees e
         JOIN persons p ON p.tenant_id = e.tenant_id AND p.id = e.person_id
         WHERE e.tenant_id = $1 AND NOT (e.id = ANY($3))
           AND EXISTS (SELECT 1 FROM payroll_variables v
                        WHERE v.tenant_id = e.tenant_id AND v.employee_id = e.id AND v.month = $2
                          AND v.payroll_run_id IS NULL)
         ORDER BY p.search_name, e.employee_number",
    )
    .bind(tenant_id)
    .bind(cycle.period_start)
    .bind(&presents)
    .fetch_all(&mut **op)
    .await?;
    Ok(lignes
        .into_iter()
        .map(|(id, nom, post_nom, prenom, matricule)| {
            let dossier = Dossier {
                id,
                nom: nom_affiche(&nom, post_nom.as_deref(), &prenom),
                matricule,
                statut: String::new(),
                employe: Employe::default(),
            };
            constat(
                "VARIABLE_WITHOUT_PAY",
                "warning",
                Some(&dossier),
                "Des absences ou des heures sont saisies pour cet employé, qui n'est pas dans ce \
                 cycle : elles ne sont pas reprises."
                    .into(),
                Value::Null,
            )
        })
        .collect())
}

fn taux_manquant() -> ErreurApi {
    ErreurApi::regle(
        "EXCHANGE_RATE_REQUIRED",
        "Des contrats sont dans une autre devise que celle de l'école et aucun taux de change \
         validé n'est en vigueur. Faites valider un taux, puis relancez le calcul.",
    )
}

async fn charger_obligatoires(op: &mut Operation<'_>) -> Result<BTreeMap<String, Uuid>, ErreurApi> {
    let tenant_id = op.acteur.tenant_id();
    let lignes: Vec<(String, Uuid)> = sqlx::query_as(
        "SELECT name, id FROM salary_components WHERE tenant_id = $1 AND mandatory AND active",
    )
    .bind(tenant_id)
    .fetch_all(&mut **op)
    .await?;
    Ok(lignes.into_iter().collect())
}

/// Identifiants et montants : corriger un nom ou un libellé ne périme pas un
/// calcul. Le motif d'une quantité compte, lui : la fiche l'imprime.
fn empreinte(
    lignes: &[Ligne],
    constats: &[Value],
    taux: Option<Uuid>,
) -> Result<String, ErreurApi> {
    let contenu = json!({
        "rate": taux,
        "items": lignes.iter().map(|ligne| {
            let b = &ligne.bulletin;
            json!([ligne.employe, b.contrat, b.devise, b.jours_couverts, b.base, b.brut,
                b.retenues, b.avances, b.patronal, b.deja_regle, b.trop_percu, b.net,
                ligne.net_reference,
                b.lignes.iter().map(|l| {
                    let mut ligne = vec![json!(l.nature.code()), json!(l.rubrique),
                        json!(l.avance), json!(l.taux), json!(l.assiette), json!(l.montant)];
                    // Ajoutée seulement si elle existe : un cycle calculé avant
                    // les quantités garde son empreinte.
                    ligne.extend(l.quantite.map(|quantite| json!([quantite.normalize(), l.note])));
                    ligne
                }).collect::<Vec<_>>()])
        }).collect::<Vec<_>>(),
        "findings": constats.iter()
            .map(|c| json!([c["code"], c["severity"], c["employee"]["id"]]))
            .collect::<Vec<_>>(),
    });
    let octets = serde_json::to_vec(&contenu).map_err(|err| ErreurApi::interne(&err))?;
    Ok(hex::encode(Sha256::digest(&octets)))
}

fn constat(
    code: &str,
    severite: &str,
    dossier: Option<&Dossier>,
    message: String,
    montants: Value,
) -> Value {
    json!({
        "code": code,
        "severity": severite,
        "employee": dossier.map(|d| json!({
            "id": d.id, "display_name": d.nom, "employee_number": d.matricule,
        })),
        "message": message,
        "amounts": montants,
    })
}

/// Les messages ne citent aucun montant : ils se lisent sans `salary.read`.
fn constat_d_anomalie(dossier: &Dossier, anomalie: &Anomalie, cycle: &Cycle) -> Value {
    let mois = libelle_mois(cycle.period_start).to_lowercase();
    let mut montants = Value::Null;
    let (code, message) = match anomalie {
        Anomalie::SansContrat => (
            "NO_CONTRACT",
            format!(
                "Aucun contrat en vigueur en {mois}. Activez un contrat, écartez cet employé du \
                 cycle avec un motif, ou versez-lui une somme exceptionnelle motivée."
            ),
        ),
        Anomalie::ExceptionnelAvecContrat => (
            "EXCEPTIONAL_WITH_CONTRACT",
            format!(
                "Un versement exceptionnel est prévu, mais cette personne a un contrat en {mois}. \
                 Retirez-le : elle sera payée selon son contrat."
            ),
        ),
        Anomalie::ContratSuspendu => (
            "CONTRACT_SUSPENDED",
            "Contrat suspendu : l'application ne décide pas si le salaire reste dû. Réactivez le \
             contrat, ou écartez cet employé du cycle avec un motif."
                .into(),
        ),
        Anomalie::ContratSansDateDeFin => (
            "CONTRACT_END_MISSING",
            "Contrat terminé sans date de fin : renseignez-la pour connaître les jours à payer."
                .into(),
        ),
        Anomalie::ContratsChevauchants => (
            "CONTRACTS_OVERLAP",
            "Deux contrats se chevauchent dans le mois : des jours seraient payés deux fois.".into(),
        ),
        Anomalie::DevisesMultiples => (
            "CONTRACT_CURRENCIES",
            "Le contrat a changé de devise pour la même période : une paie se règle dans une seule \
             devise."
                .into(),
        ),
        Anomalie::RevisionAutreDevise { effet } => (
            "REVISION_CURRENCY",
            format!(
                "La révision salariale du {} n'est pas dans la devise du contrat.",
                date_lisible(*effet)
            ),
        ),
        Anomalie::RubriqueSansMontant { libelle } => (
            "COMPONENT_WITHOUT_VALUE",
            format!("La rubrique « {libelle} » n'a pas de valeur dans la devise du contrat."),
        ),
        Anomalie::GainSurBrut { libelle } => (
            "COMPONENT_CIRCULAR",
            format!("Le gain « {libelle} » se calcule sur le brut, dont il fait partie."),
        ),
        Anomalie::JoursDeTravailManquants => (
            "WORKING_DAYS_REQUIRED",
            format!(
                "Absence non payée en {mois}, mais les jours de travail du mois ne sont pas \
                 indiqués : la retenue ne peut pas être calculée."
            ),
        ),
        Anomalie::NetNegatif {
            devise,
            brut,
            retenues,
        } => {
            montants = json!({
                "currency": devise,
                "gross_minor": brut,
                "deductions_minor": retenues,
                "missing_minor": retenues - brut,
            });
            (
                "NET_NEGATIVE",
                "Les retenues dépassent le brut : le net serait négatif. Corrigez les rubriques de \
                 cet employé."
                    .into(),
            )
        }
        Anomalie::MontantHorsLimite => (
            "AMOUNT_OUT_OF_RANGE",
            "Un montant dépasse la limite de calcul : vérifiez le salaire et les rubriques.".into(),
        ),
    };
    constat(code, "blocking", Some(dossier), message, montants)
}

fn avertissements(
    dossier: &Dossier,
    bulletin: &Bulletin,
    obligatoires: &BTreeMap<String, Uuid>,
) -> Vec<Value> {
    let avertir = |code: &str, message: String, montants: Value| {
        constat(code, "warning", Some(dossier), message, montants)
    };
    let mut constats = Vec::new();
    // Sans contrat ce mois-là, son statut ne change rien à la somme convenue.
    let statut = bulletin.contrat.and(Some(dossier.statut.as_str()));
    match statut.unwrap_or_default() {
        "suspended" => constats.push(avertir(
            "EMPLOYEE_SUSPENDED",
            "Employé suspendu mais sous contrat : vérifiez si son salaire reste dû, sinon \
             écartez-le du cycle."
                .into(),
            Value::Null,
        )),
        "on_leave" => constats.push(avertir(
            "EMPLOYEE_ON_LEAVE",
            "Employé en congé : son salaire est calculé en entier, sauf les absences non payées \
             saisies pour ce mois."
                .into(),
            Value::Null,
        )),
        _ => {}
    }
    for remarque in &bulletin.remarques {
        constats.push(match remarque {
            Remarque::VersementExceptionnel { motif } => avertir(
                "EXCEPTIONAL_PAYMENT",
                format!("Versement exceptionnel, sans contrat ce mois-là. Motif : {motif}"),
                Value::Null,
            ),
            Remarque::Prorata { jours, sur } => avertir(
                "PRORATED",
                format!("Salaire de base proratisé : {jours} jours sous contrat sur {sur}."),
                Value::Null,
            ),
            Remarque::SalaireNul => avertir(
                "ZERO_SALARY",
                "La paie calculée est nulle : vérifiez le salaire du contrat et les absences."
                    .into(),
                Value::Null,
            ),
            Remarque::AvancePlafonnee { motif } => avertir(
                "ADVANCE_CAPPED",
                format!(
                    "Avance « {motif} » limitée au net disponible : le reste sera retenu au \
                     prochain cycle."
                ),
                Value::Null,
            ),
            Remarque::AvanceAutreDevise { motif, devise } => avertir(
                "ADVANCE_CURRENCY",
                format!(
                    "Avance « {motif} » en {devise} non retenue : le contrat est dans une autre \
                     devise."
                ),
                Value::Null,
            ),
            Remarque::TropPercu => avertir(
                "OVERPAID",
                "Trop-perçu : il deviendra une avance à retenir sur les prochains cycles.".into(),
                json!({ "currency": bulletin.devise, "overpaid_minor": bulletin.trop_percu }),
            ),
        });
    }
    let presentes: HashSet<Uuid> = bulletin.lignes.iter().filter_map(|l| l.rubrique).collect();
    constats.extend(
        obligatoires
            .iter()
            .filter(|(_, id)| !presentes.contains(id) && bulletin.jours_couverts > 0)
            .map(|(libelle, _)| {
                avertir(
                    "MANDATORY_COMPONENT_MISSING",
                    format!("Rubrique obligatoire absente du contrat : « {libelle} »."),
                    Value::Null,
                )
            }),
    );
    constats
}

/// Q28 n'est pas tranchée : un cycle sans aucune retenue est signalé, jamais
/// complété par un taux supposé.
fn constat_general(lignes: &[Ligne], correctif: bool, sans_constat: bool) -> Option<Value> {
    if lignes.is_empty() {
        return sans_constat.then(|| {
            let message = if correctif {
                "Aucun écart avec ce qui a déjà été versé : ce correctif n'a pas lieu d'être."
            } else {
                "Aucun employé à payer pour cette période."
            };
            constat("EMPTY_RUN", "warning", None, message.into(), Value::Null)
        });
    }
    let avec_retenue = lignes.iter().any(|ligne| {
        ligne
            .bulletin
            .lignes
            .iter()
            .any(|l| l.nature == NatureLigne::Retenue)
    });
    (!avec_retenue).then(|| {
        constat(
            "NO_DEDUCTION",
            "warning",
            None,
            "Aucune retenue n'est configurée : ni cotisation ni impôt n'est déduit de ce cycle. \
             L'application ne fournit aucun taux légal ; saisissez les rubriques validées par \
             votre comptable."
                .into(),
            Value::Null,
        )
    })
}

#[derive(Debug, Default, Deserialize)]
pub struct Saisie {
    version: Option<i64>,
    /// Remplace la liste des employés écartés ; absente, elle est conservée.
    exclusions: Option<Vec<Exclusion>>,
    /// Versements exceptionnels ajoutés, ou remplacés pour la même personne. Jamais la
    /// liste entière : l'écran n'en connaît ni les pièces ni les sommes qu'il masque.
    #[serde(default)]
    inclusions: Vec<Inclusion>,
    /// Personnes dont le versement exceptionnel est retiré.
    #[serde(default)]
    withdrawn_inclusions: Vec<Uuid>,
    /// Jours de travail du mois ; absents, ceux du cycle sont conservés.
    working_days: Option<Decimal>,
}

#[derive(Debug, Deserialize)]
pub(crate) struct Exclusion {
    employee_id: Uuid,
    reason: String,
}

/// Somme versée à une personne sans contrat ce mois-là, avec son motif (BR-PAY-02).
#[derive(Debug, Deserialize)]
struct Inclusion {
    employee_id: Uuid,
    amount_minor: i64,
    currency: Devise,
    reason: String,
    document_id: Option<Uuid>,
}

pub async fn calculer_cycle(
    acteur: Acteur,
    State(etat): State<AppState>,
    Identifiant(id): Identifiant,
    CorpsFacultatif(saisie): CorpsFacultatif<Saisie>,
) -> Resultat {
    let mut op = acteur.ouvrir_etablissement(&etat, "payroll.create").await?;
    let mut cycle = verrouiller(&mut op, id).await?;
    if !matches!(cycle.status.as_str(), "draft" | "calculated") {
        return Err(ErreurApi::conflit(
            "PAYROLL_RUN_STATUS",
            "Ce cycle n'est plus modifiable : il est approuvé, versé ou annulé.",
        ));
    }
    if cycle.reverses_run_id.is_some() {
        return Err(ErreurApi::conflit(
            "PAYROLL_RUN_STATUS",
            "Ce cycle annule une paie : ses montants sont ceux de l'original, en sens inverse.",
        ));
    }
    if saisie
        .version
        .is_some_and(|version| version != cycle.version)
    {
        return Err(ErreurApi::version_perimee());
    }
    if let Some(exclusions) = &saisie.exclusions {
        remplacer_exclusions(&mut op, id, exclusions).await?;
    }
    retirer_inclusions(&mut op, id, &saisie.withdrawn_inclusions).await?;
    inscrire_inclusions(&mut op, &cycle, &saisie.inclusions).await?;
    if let Some(jours) = saisie.working_days {
        let mut controle = Controle::default();
        controle.quantite("working_days", jours, cycle.periode()?.jours());
        controle.conclure()?;
        sqlx::query("UPDATE payroll_runs SET working_days = $3 WHERE tenant_id = $1 AND id = $2")
            .bind(acteur.tenant_id())
            .bind(id)
            .bind(jours)
            .execute(&mut *op)
            .await?;
        cycle.working_days = Some(jours);
    }
    let calcul = preparer(&mut op, &cycle, false).await?;
    if let Some(taux) = calcul.taux {
        // Verrouille le taux : figé au calcul, il ne change plus (DM-INV-016).
        let _: Decimal = sqlx::query_scalar("SELECT finance_utiliser_taux($1, $2)")
            .bind(acteur.tenant_id())
            .bind(taux)
            .fetch_one(&mut *op)
            .await?;
    }
    enregistrer(&mut op, id, &calcul).await?;
    let exclus: Vec<(Uuid, String)> = sqlx::query_as(
        "SELECT employee_id, reason FROM payroll_run_exclusions
         WHERE tenant_id = $1 AND payroll_run_id = $2 ORDER BY created_at, employee_id",
    )
    .bind(acteur.tenant_id())
    .bind(id)
    .fetch_all(&mut *op)
    .await?;
    let exceptionnels: Vec<(Uuid, String)> = sqlx::query_as(
        "SELECT employee_id, reason FROM payroll_run_inclusions
         WHERE tenant_id = $1 AND payroll_run_id = $2 ORDER BY created_at, employee_id",
    )
    .bind(acteur.tenant_id())
    .bind(id)
    .fetch_all(&mut *op)
    .await?;
    let nommer = |lignes: &[(Uuid, String)]| -> Vec<Value> {
        lignes
            .iter()
            .map(|(employe, motif)| json!({ "employee_id": employe, "reason": motif }))
            .collect()
    };
    op.auditer(
        "payroll.run_calculated",
        "payroll_run",
        Some(id),
        Some(&json!({ "status": cycle.status, "checksum": cycle.calculation_checksum })),
        Some(&json!({
            "status": "calculated",
            "checksum": calcul.empreinte,
            "employee_count": calcul.lignes.len(),
            "blocking_count": calcul.constats.iter()
                .filter(|constat| constat["severity"] == "blocking").count(),
            "exchange_rate_id": calcul.taux,
            "working_days": taux_json(cycle.working_days),
            "exclusions": nommer(&exclus),
            "exceptional_payments": nommer(&exceptionnels),
        })),
    )
    .await?;
    let corps = representer(&mut op, id).await?;
    op.valider().await?;
    Ok(Json(corps).into_response())
}

pub(crate) async fn remplacer_exclusions(
    op: &mut Operation<'_>,
    cycle: Uuid,
    exclusions: &[Exclusion],
) -> Result<(), ErreurApi> {
    let (tenant_id, user_id) = (op.acteur.tenant_id(), op.acteur.user_id());
    let mut controle = Controle::default();
    let mut employes = Vec::with_capacity(exclusions.len());
    let mut motifs = Vec::with_capacity(exclusions.len());
    for (rang, exclusion) in exclusions.iter().enumerate() {
        motifs.push(controle.texte(
            &format!("exclusions.{rang}.reason"),
            &exclusion.reason,
            (5, 500),
            "Indiquez pourquoi cet employé n'est pas payé dans ce cycle.",
        ));
        if employes.contains(&exclusion.employee_id) {
            controle.refuser(
                &format!("exclusions.{rang}.employee_id"),
                "Cet employé figure deux fois.",
            );
        }
        employes.push(exclusion.employee_id);
    }
    controle.conclure()?;
    let connus: i64 =
        sqlx::query_scalar("SELECT count(*) FROM employees WHERE tenant_id = $1 AND id = ANY($2)")
            .bind(tenant_id)
            .bind(&employes)
            .fetch_one(&mut **op)
            .await?;
    if usize::try_from(connus).ok() != Some(employes.len()) {
        return Err(ErreurApi::validation(vec![
            "exclusions : un des employés n'appartient pas à l'établissement.".into(),
        ]));
    }
    // Écarter quelqu'un, c'est aussi ne plus lui verser de somme exceptionnelle.
    retirer_inclusions(op, cycle, &employes).await?;
    // Conserve l'auteur et la date d'une exclusion inchangée.
    sqlx::query(
        "DELETE FROM payroll_run_exclusions x
         WHERE x.tenant_id = $1 AND x.payroll_run_id = $2
           AND NOT EXISTS (SELECT 1 FROM unnest($3::uuid[], $4::text[]) AS n(employe, motif)
                            WHERE n.employe = x.employee_id AND n.motif = x.reason)",
    )
    .bind(tenant_id)
    .bind(cycle)
    .bind(&employes)
    .bind(&motifs)
    .execute(&mut **op)
    .await?;
    sqlx::query(
        "INSERT INTO payroll_run_exclusions
             (id, tenant_id, payroll_run_id, employee_id, reason, excluded_by)
         SELECT gen_random_uuid(), $1, $2, n.employe, n.motif, $5
         FROM unnest($3::uuid[], $4::text[]) AS n(employe, motif)
         ON CONFLICT (tenant_id, payroll_run_id, employee_id) DO NOTHING",
    )
    .bind(tenant_id)
    .bind(cycle)
    .bind(&employes)
    .bind(&motifs)
    .bind(user_id)
    .execute(&mut **op)
    .await?;
    Ok(())
}

async fn retirer_inclusions(
    op: &mut Operation<'_>,
    cycle: Uuid,
    employes: &[Uuid],
) -> Result<(), ErreurApi> {
    let tenant_id = op.acteur.tenant_id();
    sqlx::query(
        "DELETE FROM payroll_run_inclusions
         WHERE tenant_id = $1 AND payroll_run_id = $2 AND employee_id = ANY($3)",
    )
    .bind(tenant_id)
    .bind(cycle)
    .bind(employes)
    .execute(&mut **op)
    .await?;
    Ok(())
}

/// Une personne sous contrat ce mois-là reçoit une prime, pas un versement exceptionnel :
/// ses retenues ne s'appliqueraient sinon qu'à moitié.
async fn inscrire_inclusions(
    op: &mut Operation<'_>,
    cycle: &Cycle,
    inclusions: &[Inclusion],
) -> Result<(), ErreurApi> {
    if inclusions.is_empty() {
        return Ok(());
    }
    let (tenant_id, user_id) = (op.acteur.tenant_id(), op.acteur.user_id());
    let mut controle = Controle::default();
    let mut lignes = Vec::with_capacity(inclusions.len());
    let mut employes: Vec<Uuid> = Vec::with_capacity(inclusions.len());
    for (rang, inclusion) in inclusions.iter().enumerate() {
        let champ = |nom: &str| format!("inclusions.{rang}.{nom}");
        controle.montant(&champ("amount_minor"), inclusion.amount_minor, 1);
        let motif = controle.texte(
            &champ("reason"),
            &inclusion.reason,
            (5, 300),
            "Expliquez cette somme en quelques mots.",
        );
        if employes.contains(&inclusion.employee_id) {
            controle.refuser(&champ("employee_id"), "Cette personne figure deux fois.");
        }
        employes.push(inclusion.employee_id);
        lignes.push(json!({
            "employee_id": inclusion.employee_id, "amount_minor": inclusion.amount_minor,
            "currency": inclusion.currency, "reason": motif, "document_id": inclusion.document_id,
        }));
    }
    controle.conclure()?;
    let connus: Vec<(Uuid, bool)> = sqlx::query_as(
        "SELECT e.id, EXISTS (SELECT 1 FROM contracts c
                               WHERE c.tenant_id = e.tenant_id AND c.employee_id = e.id
                                 AND c.status IN ('active', 'suspended', 'ended', 'terminated')
                                 AND c.start_date <= $4
                                 AND (c.end_date IS NULL OR c.end_date >= $3))
         FROM employees e WHERE e.tenant_id = $1 AND e.id = ANY($2)",
    )
    .bind(tenant_id)
    .bind(&employes)
    .bind(cycle.period_start)
    .bind(cycle.period_end)
    .fetch_all(&mut **op)
    .await?;
    for (rang, inclusion) in inclusions.iter().enumerate() {
        let champ = format!("inclusions.{rang}.employee_id");
        match connus.iter().find(|(id, _)| *id == inclusion.employee_id) {
            None => {
                return Err(ErreurApi::validation(vec![format!(
                    "{champ} : Choisissez une personne de l'établissement."
                )]));
            }
            Some((_, true)) => {
                return Err(regle_champ(
                    "PAYROLL_HAS_CONTRACT",
                    &champ,
                    "Cette personne a un contrat ce mois-là : ajoutez plutôt une prime à son \
                     contrat.",
                ));
            }
            Some((_, false)) => {}
        }
        exiger_piece(
            op,
            &format!("inclusions.{rang}.document_id"),
            inclusion.document_id,
        )
        .await?;
    }
    retirer_inclusions(op, cycle.id, &employes).await?;
    sqlx::query(
        "INSERT INTO payroll_run_inclusions
             (id, tenant_id, payroll_run_id, employee_id, amount_minor, currency, reason,
              document_id, included_by)
         SELECT gen_random_uuid(), $1, $2, n.employee_id, n.amount_minor, n.currency, n.reason,
                n.document_id, $4
         FROM jsonb_to_recordset($3) AS n(employee_id uuid, amount_minor bigint, currency text,
              reason text, document_id uuid)",
    )
    .bind(tenant_id)
    .bind(cycle.id)
    .bind(Value::Array(lignes))
    .bind(user_id)
    .execute(&mut **op)
    .await?;
    // Verser une somme à quelqu'un, c'est ne plus l'écarter.
    sqlx::query(
        "DELETE FROM payroll_run_exclusions
         WHERE tenant_id = $1 AND payroll_run_id = $2 AND employee_id = ANY($3)",
    )
    .bind(tenant_id)
    .bind(cycle.id)
    .bind(&employes)
    .execute(&mut **op)
    .await?;
    Ok(())
}

async fn enregistrer(
    op: &mut Operation<'_>,
    cycle: Uuid,
    calcul: &Calcul,
) -> Result<(), ErreurApi> {
    let tenant_id = op.acteur.tenant_id();
    let mut lignes = Vec::with_capacity(calcul.lignes.len());
    let mut details = Vec::new();
    let (mut total_brut, mut total_net) = (0_i64, 0_i64);
    for ligne in &calcul.lignes {
        let (id, b) = (Uuid::now_v7(), &ligne.bulletin);
        total_brut = total_brut.saturating_add(ligne.brut_reference);
        total_net = total_net.saturating_add(ligne.net_reference);
        lignes.push(json!({
            "id": id, "employee_id": ligne.employe, "contract_id": b.contrat,
            "currency": b.devise, "days_covered": b.jours_couverts,
            "days_in_period": b.jours_periode, "base_salary_minor": b.base,
            "gross_minor": b.brut, "deductions_minor": b.retenues,
            "advances_minor": b.avances, "employer_minor": b.patronal,
            "already_settled_minor": b.deja_regle, "overpaid_minor": b.trop_percu,
            "net_minor": b.net, "base_net_minor": ligne.net_reference,
        }));
        details.extend(b.lignes.iter().enumerate().map(|(rang, l)| {
            json!({
                "payroll_item_id": id, "component_id": l.rubrique, "advance_id": l.avance,
                "label": l.libelle, "kind": l.nature.code(), "percentage": l.taux,
                "quantity": l.quantite, "base_amount_minor": l.assiette,
                "amount_minor": l.montant, "note": l.note, "sequence": rang + 1,
            })
        }));
    }
    sqlx::query("DELETE FROM payroll_items WHERE tenant_id = $1 AND payroll_run_id = $2")
        .bind(tenant_id)
        .bind(cycle)
        .execute(&mut **op)
        .await?;
    sqlx::query(
        "INSERT INTO payroll_items
             (id, tenant_id, payroll_run_id, employee_id, contract_id, currency, days_covered,
              days_in_period, base_salary_minor, gross_minor, deductions_minor, advances_minor,
              employer_minor, already_settled_minor, overpaid_minor, net_minor, base_net_minor)
         SELECT x.id, $1, $2, x.employee_id, x.contract_id, x.currency, x.days_covered,
                x.days_in_period, x.base_salary_minor, x.gross_minor, x.deductions_minor,
                x.advances_minor, x.employer_minor, x.already_settled_minor, x.overpaid_minor,
                x.net_minor, x.base_net_minor
         FROM jsonb_to_recordset($3) AS x(
              id uuid, employee_id uuid, contract_id uuid, currency text, days_covered integer,
              days_in_period integer, base_salary_minor bigint, gross_minor bigint,
              deductions_minor bigint, advances_minor bigint, employer_minor bigint,
              already_settled_minor bigint, overpaid_minor bigint, net_minor bigint,
              base_net_minor bigint)",
    )
    .bind(tenant_id)
    .bind(cycle)
    .bind(Value::Array(lignes))
    .execute(&mut **op)
    .await?;
    sqlx::query(
        "INSERT INTO payroll_item_details
             (id, tenant_id, payroll_item_id, component_id, advance_id, label, kind, percentage,
              quantity, base_amount_minor, amount_minor, note, sequence)
         SELECT gen_random_uuid(), $1, x.payroll_item_id, x.component_id, x.advance_id, x.label,
                x.kind, x.percentage, x.quantity, x.base_amount_minor, x.amount_minor, x.note,
                x.sequence
         FROM jsonb_to_recordset($2) AS x(
              payroll_item_id uuid, component_id uuid, advance_id uuid, label text, kind text,
              percentage numeric, quantity numeric, base_amount_minor bigint, amount_minor bigint,
              note text, sequence integer)",
    )
    .bind(tenant_id)
    .bind(Value::Array(details))
    .execute(&mut **op)
    .await?;
    sqlx::query(
        "UPDATE payroll_runs
         SET status = 'calculated', exchange_rate_id = $3, total_gross_base_minor = $4,
             total_net_base_minor = $5, findings = $6, calculation_checksum = $7,
             calculated_at = now(), updated_at = now(), version = version + 1
         WHERE tenant_id = $1 AND id = $2",
    )
    .bind(tenant_id)
    .bind(cycle)
    .bind(calcul.taux)
    .bind(total_brut)
    .bind(total_net)
    .bind(Value::Array(calcul.constats.clone()))
    .bind(&calcul.empreinte)
    .execute(&mut **op)
    .await?;
    Ok(())
}
