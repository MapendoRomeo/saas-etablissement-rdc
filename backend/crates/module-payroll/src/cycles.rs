//! Cycles de paie : liste, fiche, création, correction et annulation
//! (US-14-02, US-14-07). Le calcul est dans `preparation.rs`, l'approbation et
//! le versement dans `decision.rs`, le cycle inverse dans `annulation.rs`.

use axum::Json;
use axum::extract::State;
use axum::http::StatusCode;
use axum::response::IntoResponse;
use chrono::{DateTime, Months, NaiveDate, Utc};
use kernel::texte::{nom_affiche, normaliser};
use rust_decimal::Decimal;
use serde::Deserialize;
use serde_json::{Value, json};
use socle::{Acteur, AppState, Corps, ErreurApi, Operation, Pagination, Resultat, page};
use uuid::Uuid;

use crate::annulation;
use crate::calcul::Periode;
use crate::commun::{
    Auteurs, Controle, Etablissement, Filtres, Identifiant, Montants, introuvable, ouvrir_avec_une,
    pieces_lisibles, taux_json,
};
use crate::format::libelle_mois;
use crate::preparation::{Exclusion, remplacer_exclusions};
use crate::remise;
use crate::variables;
use crate::versements;

#[derive(sqlx::FromRow)]
pub(crate) struct Cycle {
    pub id: Uuid,
    pub period_label: String,
    pub period_start: NaiveDate,
    pub period_end: NaiveDate,
    pub payment_date: Option<NaiveDate>,
    pub base_currency: String,
    pub exchange_rate_id: Option<Uuid>,
    pub working_days: Option<Decimal>,
    /// `partially_paid` : versé, sauf des fiches restées dues (voir `unpaid`).
    /// `closed` : versé en entier puis clôturé. En base, les deux restent `paid`.
    pub status: String,
    pub total_gross_base_minor: i64,
    pub total_net_base_minor: i64,
    pub corrects_run_id: Option<Uuid>,
    /// Cycle inverse : celui qu'il annule.
    pub reverses_run_id: Option<Uuid>,
    /// Motif du correctif, ou de l'annulation pour un cycle inverse.
    pub correction_reason: Option<String>,
    pub cancel_reason: Option<String>,
    pub approval_exception_reason: Option<String>,
    /// Motif de l'auteur qui a versé lui-même, faute d'une troisième personne.
    pub payment_exception_reason: Option<String>,
    pub calculation_checksum: Option<String>,
    pub findings: Value,
    pub created_by: Uuid,
    pub approved_by: Option<Uuid>,
    pub paid_by: Option<Uuid>,
    pub closed_by: Option<Uuid>,
    pub cancelled_by: Option<Uuid>,
    pub created_at: DateTime<Utc>,
    pub calculated_at: Option<DateTime<Utc>>,
    pub approved_at: Option<DateTime<Utc>>,
    pub paid_at: Option<DateTime<Utc>>,
    pub closed_at: Option<DateTime<Utc>>,
    pub cancelled_at: Option<DateTime<Utc>>,
    pub version: i64,
    from_currency: Option<String>,
    to_currency: Option<String>,
    rate: Option<Decimal>,
    effective_at: Option<DateTime<Utc>>,
    /// `[{currency, employee_count, gross_minor, …}]`
    totals: Value,
    /// Fiches restées dues : `[{currency, employee_count, net_minor}]`
    unpaid: Value,
    excluded_count: i64,
    total: i64,
}

impl Cycle {
    pub fn periode(&self) -> Result<Periode, ErreurApi> {
        Periode::mois(self.period_start, self.period_end)
            .map(|mois| Periode {
                jours_de_travail: self.working_days,
                ..mois
            })
            .ok_or_else(|| {
                ErreurApi::regle(
                    "PAYROLL_PERIOD_INVALID",
                    "Ce cycle ne couvre pas un mois civil entier : il ne peut pas être calculé.",
                )
            })
    }

    pub fn anomalies(&self) -> usize {
        self.compter("blocking")
    }

    fn compter(&self, severite: &str) -> usize {
        self.findings.as_array().map_or(0, |constats| {
            constats
                .iter()
                .filter(|constat| constat["severity"] == severite)
                .count()
        })
    }

    /// Le versement est enregistré, même si des virements ont échoué.
    pub fn verse(&self) -> bool {
        matches!(self.status.as_str(), "paid" | "partially_paid" | "closed")
    }

    /// Pourquoi cette personne ne peut pas approuver ce cycle.
    pub fn obstacle_a_l_approbation(&self, compte: Uuid) -> Option<&'static str> {
        if self.created_by != compte {
            None
        } else if self.reverses_run_id.is_some() {
            Some("Vous avez demandé cette annulation : une autre personne doit l'approuver.")
        } else {
            Some("Vous avez créé ce cycle : une autre personne doit l'approuver.")
        }
    }

    /// Pourquoi cette personne ne peut pas verser ce cycle ni ses fiches.
    pub fn obstacle_au_versement(&self, compte: Uuid) -> Option<&'static str> {
        if self.approved_by == Some(compte) {
            Some("Vous avez approuvé ce cycle : une autre personne doit le verser.")
        } else if self.created_by == compte {
            Some("Vous avez créé ce cycle : une autre personne doit le verser.")
        } else {
            None
        }
    }

    fn effectif(&self) -> i64 {
        self.totals.as_array().map_or(0, |totaux| {
            totaux
                .iter()
                .filter_map(|total| total["employee_count"].as_i64())
                .sum()
        })
    }

    fn json(&self, montants: Montants, auteurs: &Auteurs) -> Value {
        let (mut totaux, mut restent) = (self.totals.clone(), self.unpaid.clone());
        if !montants.totaux {
            masquer(&mut totaux);
        }
        // Souvent une seule personne, nommée dans les lignes : c'est son salaire.
        if !montants.visibles {
            masquer(&mut restent);
        }
        json!({
            "id": self.id,
            "period_label": self.period_label,
            "period_start": self.period_start,
            "period_end": self.period_end,
            "payment_date": self.payment_date,
            "working_days": taux_json(self.working_days),
            "status": self.status,
            "base_currency": self.base_currency,
            "exchange_rate": self.exchange_rate_id.map(|id| json!({
                "id": id,
                "from_currency": self.from_currency,
                "to_currency": self.to_currency,
                "rate": taux_json(self.rate),
                "effective_at": self.effective_at,
            })),
            "employee_count": self.effectif(),
            "excluded_count": self.excluded_count,
            "totals": totaux,
            "unpaid": restent,
            "total_gross_base_minor": montants.total(self.total_gross_base_minor),
            "total_net_base_minor": montants.total(self.total_net_base_minor),
            "blocking_count": self.compter("blocking"),
            "warning_count": self.compter("warning"),
            "corrects_run_id": self.corrects_run_id,
            "reverses_run_id": self.reverses_run_id,
            "correction_reason": self.correction_reason,
            "cancel_reason": self.cancel_reason,
            "approval_exception_reason": self.approval_exception_reason,
            "payment_exception_reason": self.payment_exception_reason,
            "created_by": auteurs.json(Some(self.created_by)),
            "approved_by": auteurs.json(self.approved_by),
            "paid_by": auteurs.json(self.paid_by),
            "closed_by": auteurs.json(self.closed_by),
            "cancelled_by": auteurs.json(self.cancelled_by),
            "created_at": self.created_at,
            "calculated_at": self.calculated_at,
            "approved_at": self.approved_at,
            "paid_at": self.paid_at,
            "closed_at": self.closed_at,
            "cancelled_at": self.cancelled_at,
            "amounts_visible": montants.visibles,
            "totals_visible": montants.totaux,
            "version": self.version,
        })
    }

    fn comptes(&self) -> [Option<Uuid>; 5] {
        [
            Some(self.created_by),
            self.approved_by,
            self.paid_by,
            self.closed_by,
            self.cancelled_by,
        ]
    }
}

/// Remplace par `null` toutes les valeurs dont la clé finit par `_minor`.
pub(crate) fn masquer(valeur: &mut Value) {
    match valeur {
        Value::Object(champs) => champs.iter_mut().for_each(|(cle, contenu)| {
            if cle.ends_with("_minor") {
                *contenu = Value::Null;
            } else {
                masquer(contenu);
            }
        }),
        Value::Array(elements) => elements.iter_mut().for_each(masquer),
        _ => {}
    }
}

const SELECTION: &str = "SELECT r.id, r.period_label, r.period_start, r.period_end, r.payment_date,
        r.base_currency, r.exchange_rate_id, r.working_days, e.status, e.unpaid,
        r.total_gross_base_minor, r.total_net_base_minor, r.corrects_run_id, r.reverses_run_id,
        r.correction_reason, r.cancel_reason, r.approval_exception_reason,
        r.payment_exception_reason, r.calculation_checksum, r.findings, r.created_by,
        r.approved_by, r.paid_by, r.closed_by, r.cancelled_by, r.created_at, r.calculated_at,
        r.approved_at, r.paid_at, r.closed_at, r.cancelled_at, r.version,
        t.from_currency, t.to_currency, t.rate, t.effective_at,
        coalesce((SELECT jsonb_agg(jsonb_build_object(
                      'currency', x.currency, 'employee_count', x.effectif,
                      'gross_minor', x.brut, 'deductions_minor', x.retenues,
                      'advances_minor', x.avances, 'employer_minor', x.patronal,
                      'already_settled_minor', x.regle, 'overpaid_minor', x.trop,
                      'net_minor', x.net, 'base_net_minor', x.net_reference) ORDER BY x.currency)
                    FROM (SELECT i.currency, count(*) AS effectif, sum(i.gross_minor) AS brut,
                                 sum(i.deductions_minor) AS retenues,
                                 sum(i.advances_minor) AS avances,
                                 sum(i.employer_minor) AS patronal,
                                 sum(i.already_settled_minor) AS regle,
                                 sum(i.overpaid_minor) AS trop, sum(i.net_minor) AS net,
                                 sum(i.base_net_minor) AS net_reference
                            FROM payroll_items i
                           WHERE i.tenant_id = r.tenant_id AND i.payroll_run_id = r.id
                           GROUP BY i.currency) x), '[]'::jsonb) AS totals,
        (SELECT count(*) FROM payroll_run_exclusions x
          WHERE x.tenant_id = r.tenant_id AND x.payroll_run_id = r.id) AS excluded_count,
        count(*) OVER () AS total
 FROM payroll_runs r
 LEFT JOIN exchange_rates t ON t.tenant_id = r.tenant_id AND t.id = r.exchange_rate_id
 CROSS JOIN LATERAL (
     SELECT coalesce(jsonb_agg(jsonb_build_object('currency', x.currency,
                         'employee_count', x.effectif, 'net_minor', x.net) ORDER BY x.currency),
                     '[]'::jsonb) AS unpaid,
            CASE WHEN count(*) > 0 THEN 'partially_paid'
                 WHEN r.status = 'paid' AND r.closed_at IS NOT NULL THEN 'closed'
                 ELSE r.status END AS status
       FROM (SELECT p.currency, count(*) AS effectif, sum(p.net_minor) AS net
               FROM payslips_due p
              WHERE p.tenant_id = r.tenant_id AND p.payroll_run_id = r.id
              GROUP BY p.currency) x) e
 WHERE r.tenant_id = $1 AND ($2::uuid IS NULL OR r.id = $2)
   AND ($3::text IS NULL OR e.status = $3)
 ORDER BY CASE WHEN $6 = 'period' THEN r.period_start END,
          CASE WHEN $6 = 'net' THEN r.total_net_base_minor END,
          CASE WHEN $6 = '-net' THEN r.total_net_base_minor END DESC,
          CASE WHEN $6 = 'paid_at' THEN r.paid_at END,
          CASE WHEN $6 = '-paid_at' THEN r.paid_at END DESC NULLS LAST,
          r.period_start DESC, r.created_at DESC, r.id
 LIMIT $4 OFFSET $5";

async fn charger(
    op: &mut Operation<'_>,
    id: Option<Uuid>,
    statut: Option<&str>,
    tri: Option<&str>,
    (limite, decalage): (i64, i64),
) -> Result<Vec<Cycle>, ErreurApi> {
    let tenant_id = op.acteur.tenant_id();
    Ok(sqlx::query_as(SELECTION)
        .bind(tenant_id)
        .bind(id)
        .bind(statut)
        .bind(limite)
        .bind(decalage)
        .bind(tri)
        .fetch_all(&mut **op)
        .await?)
}

/// Verrouille le cycle jusqu'à la fin de la transaction, puis le lit : les
/// actions concurrentes sur un même cycle passent l'une après l'autre.
pub(crate) async fn verrouiller(op: &mut Operation<'_>, id: Uuid) -> Result<Cycle, ErreurApi> {
    let tenant_id = op.acteur.tenant_id();
    sqlx::query("SELECT 1 FROM payroll_runs WHERE tenant_id = $1 AND id = $2 FOR UPDATE")
        .bind(tenant_id)
        .bind(id)
        .execute(&mut **op)
        .await?;
    lire_cycle(op, id).await
}

pub(crate) async fn lire_cycle(op: &mut Operation<'_>, id: Uuid) -> Result<Cycle, ErreurApi> {
    charger(op, Some(id), None, None, (1, 0))
        .await?
        .pop()
        .ok_or_else(introuvable)
}

#[derive(Debug, Deserialize)]
pub struct FiltreStatut {
    status: Option<String>,
    /// `period`, `net`, `paid_at` ; `-` devant pour l'inverse.
    sort: Option<String>,
}

pub async fn lister(
    acteur: Acteur,
    State(etat): State<AppState>,
    Filtres(pagination): Filtres<Pagination>,
    Filtres(filtre): Filtres<FiltreStatut>,
) -> Resultat {
    let mut op = acteur.ouvrir_etablissement(&etat, "payroll.read").await?;
    let montants = Montants::de(&mut op).await?;
    let statut = filtre.status.as_deref().filter(|statut| !statut.is_empty());
    // Un classement par net dirait quel mois a coûté le plus à qui ne voit pas les sommes.
    let tri = filtre
        .sort
        .as_deref()
        .filter(|tri| montants.totaux || !tri.ends_with("net"));
    let bornes = (pagination.limite(), pagination.decalage());
    let cycles = charger(&mut op, None, statut, tri, bornes).await?;
    let premier = match cycles.first() {
        None if bornes.1 > 0 => charger(&mut op, None, statut, None, (1, 0)).await?,
        _ => Vec::new(),
    };
    let auteurs = Auteurs::lire(&mut op, cycles.iter().flat_map(Cycle::comptes)).await?;
    // Quelles que soient la page et les filtres : l'accueil de la paie le dit
    // tant qu'un salaire reste dû.
    let restent: Vec<(Uuid, String, i64)> = sqlx::query_as(
        "SELECT r.id, r.period_label, count(*)
         FROM payslips_due p
         JOIN payroll_runs r ON r.tenant_id = p.tenant_id AND r.id = p.payroll_run_id
         WHERE p.tenant_id = $1
         GROUP BY r.id, r.period_label, r.period_start ORDER BY r.period_start, r.id",
    )
    .bind(acteur.tenant_id())
    .fetch_all(&mut *op)
    .await?;
    op.valider().await?;
    let total = cycles.first().or(premier.first());
    let total = total.map_or(0, |cycle| cycle.total);
    let items = cycles
        .iter()
        .map(|cycle| cycle.json(montants, &auteurs))
        .collect();
    let mut corps = page(items, total, &pagination);
    corps["amounts_visible"] = json!(montants.visibles);
    corps["totals_visible"] = json!(montants.totaux);
    corps["unpaid_runs"] = restent
        .iter()
        .map(|(id, libelle, nombre)| {
            json!({ "id": id, "period_label": libelle, "employee_count": nombre })
        })
        .collect();
    Ok(Json(corps).into_response())
}

pub async fn lire(
    acteur: Acteur,
    State(etat): State<AppState>,
    Identifiant(id): Identifiant,
) -> Resultat {
    let mut op = acteur.ouvrir_etablissement(&etat, "payroll.read").await?;
    let corps = representer(&mut op, id).await?;
    op.valider().await?;
    Ok(Json(corps).into_response())
}

type Correctif = (Uuid, String, String, DateTime<Utc>);
/// Cycle qui annule celui-ci, ou que celui-ci annule.
type Pendant = (Uuid, String, String, Option<String>, Uuid, DateTime<Utc>);
/// Employé, matricule, nom, post-nom, prénom, motif, auteur.
type Ecarte = (Uuid, String, String, Option<String>, String, String, Uuid);
type Versement = (NaiveDate, String, String, i64, Option<Uuid>, DateTime<Utc>);

/// Fiche complète d'un cycle : constats, répartition par rubrique, exclusions,
/// versement et actions permises à cet utilisateur.
pub(crate) async fn representer(op: &mut Operation<'_>, id: Uuid) -> Result<Value, ErreurApi> {
    let tenant_id = op.acteur.tenant_id();
    let montants = Montants::de(op).await?;
    let cycle = lire_cycle(op, id).await?;

    let repartition: Vec<(String, String, String, i64, i64)> = sqlx::query_as(
        "SELECT d.kind, CASE WHEN d.kind = 'advance' THEN 'Avances' ELSE d.label END, i.currency,
                count(DISTINCT i.id), sum(d.amount_minor)::bigint
         FROM payroll_item_details d
         JOIN payroll_items i ON i.tenant_id = d.tenant_id AND i.id = d.payroll_item_id
         WHERE i.tenant_id = $1 AND i.payroll_run_id = $2
         GROUP BY 1, 2, 3
         ORDER BY array_position(ARRAY['base', 'absence', 'earning', 'deduction', 'advance',
                                       'employer_contribution'], d.kind), min(d.sequence), 2, 3",
    )
    .bind(tenant_id)
    .bind(id)
    .fetch_all(&mut **op)
    .await?;
    let exclusions: Vec<Ecarte> = sqlx::query_as(
        "SELECT x.employee_id, e.employee_number, p.last_name, p.middle_name, p.first_name,
                    x.reason, x.excluded_by
             FROM payroll_run_exclusions x
             JOIN employees e ON e.tenant_id = x.tenant_id AND e.id = x.employee_id
             JOIN persons p ON p.tenant_id = e.tenant_id AND p.id = e.person_id
             WHERE x.tenant_id = $1 AND x.payroll_run_id = $2 ORDER BY p.search_name",
    )
    .bind(tenant_id)
    .bind(id)
    .fetch_all(&mut **op)
    .await?;
    let exceptionnels = exceptionnels(op, id).await?;
    let correctifs: Vec<Correctif> = sqlx::query_as(
        "SELECT r.id, r.period_label,
                CASE WHEN EXISTS (SELECT 1 FROM payslips_due p
                                   WHERE p.tenant_id = r.tenant_id AND p.payroll_run_id = r.id)
                     THEN 'partially_paid'
                     WHEN r.status = 'paid' AND r.closed_at IS NOT NULL THEN 'closed'
                     ELSE r.status END,
                r.created_at
         FROM payroll_runs r
         WHERE r.tenant_id = $1 AND r.corrects_run_id = $2 ORDER BY r.created_at",
    )
    .bind(tenant_id)
    .bind(id)
    .fetch_all(&mut **op)
    .await?;
    let versement: Option<Versement> = sqlx::query_as(
        "SELECT v.payment_date, m.name, v.reference, v.base_amount_minor, v.document_id, v.paid_at
         FROM payroll_payments v
         JOIN payment_methods m ON m.tenant_id = v.tenant_id AND m.id = v.payment_method_id
         WHERE v.tenant_id = $1 AND v.payroll_run_id = $2",
    )
    .bind(tenant_id)
    .bind(id)
    .fetch_optional(&mut **op)
    .await?;
    let pendant: Option<Pendant> = sqlx::query_as(
        "SELECT id, period_label, status, correction_reason, created_by, created_at
         FROM payroll_runs
         WHERE tenant_id = $1 AND (id = $3 OR (reverses_run_id = $2 AND status <> 'cancelled'))",
    )
    .bind(tenant_id)
    .bind(id)
    .bind(cycle.reverses_run_id)
    .fetch_optional(&mut **op)
    .await?;
    let pieces = versement
        .iter()
        .filter_map(|versement| versement.4)
        .chain(exceptionnels.iter().filter_map(|somme| somme.document_id));
    let lisibles = pieces_lisibles(op, pieces.collect()).await?;
    let recuperation = recuperation(op, &cycle, pendant.as_ref()).await?;
    let mut parties = remise::sommes_parties(op, id).await?;
    let verse_faute_de_mieux = op.peut("payroll.pay")
        && (cycle.status == "approved" || cycle.verse())
        && versements::auteur_faute_de_mieux(op, &cycle).await?;
    let refus = if !op.peut("payroll.approve") || cycle.status != "calculated" {
        None
    } else if exceptionnels
        .iter()
        .any(|somme| somme.included_by == op.acteur.user_id())
    {
        Some(SOMME_AJOUTEE)
    } else {
        versements::a_garder_pour_verser(op, &cycle)
            .await?
            .then_some(versements::A_GARDER)
    };
    let comptes = cycle
        .comptes()
        .into_iter()
        .chain(exclusions.iter().map(|exclusion| Some(exclusion.6)))
        .chain(exceptionnels.iter().map(|somme| Some(somme.included_by)))
        .chain(pendant.iter().map(|pendant| Some(pendant.4)));
    let auteurs = Auteurs::lire(op, comptes).await?;

    let mut constats = cycle.findings.clone();
    if !montants.visibles {
        masquer(&mut constats);
        parties.iter_mut().for_each(masquer);
    }
    let mut corps = cycle.json(montants, &auteurs);
    corps["findings"] = constats;
    corps["breakdown"] = repartition
        .iter()
        .map(|(nature, libelle, devise, effectif, montant)| {
            json!({
                "kind": nature,
                "label": libelle,
                "currency": devise,
                "employee_count": effectif,
                "amount_minor": montants.json(*montant),
            })
        })
        .collect();
    corps["exclusions"] = exclusions
        .iter()
        .map(
            |(employe, matricule, nom, post_nom, prenom, motif, auteur)| {
                json!({
                    "employee": {
                        "id": employe,
                        "display_name": nom_affiche(nom, post_nom.as_deref(), prenom),
                        "employee_number": matricule,
                    },
                    "reason": motif,
                    "excluded_by": auteurs.json(Some(*auteur)),
                })
            },
        )
        .collect();
    corps["exceptional_payments"] = exceptionnels
        .iter()
        .map(|somme| {
            json!({
                "employee": {
                    "id": somme.employee_id,
                    "display_name": nom_affiche(
                        &somme.last_name,
                        somme.middle_name.as_deref(),
                        &somme.first_name,
                    ),
                    "employee_number": somme.employee_number,
                },
                "amount_minor": montants.json(somme.amount_minor),
                "currency": somme.currency,
                "reason": somme.reason,
                "document_id": somme.document_id.filter(|piece| lisibles.contains(piece)),
                "included_by": auteurs.json(Some(somme.included_by)),
            })
        })
        .collect();
    corps["corrections"] = correctifs
        .iter()
        .map(|(id, libelle, statut, creation)| {
            json!({ "id": id, "period_label": libelle, "status": statut, "created_at": creation })
        })
        .collect();
    corps["payment"] = versement.map_or(
        Value::Null,
        |(date, mode, reference, montant, piece, le)| {
            json!({
                "payment_date": date,
                "method": mode,
                "reference": reference,
                // Le net du cycle, moins cette somme, donne ce qui reste dû.
                "base_amount_minor": montants.json(montant),
                "document_id": piece.filter(|piece| lisibles.contains(piece)),
                "recorded_at": le,
            })
        },
    );
    corps["payouts"] = json!(parties);
    corps["recovery"] = recuperation
        .into_iter()
        .map(|mut somme| {
            if !montants.visibles {
                masquer(&mut somme);
            }
            somme
        })
        .collect();
    let decrire = |(id, libelle, statut, motif, auteur, le): &Pendant| {
        json!({
            "id": id, "period_label": libelle, "status": statut, "reason": motif,
            "created_by": auteurs.json(Some(*auteur)), "created_at": le,
        })
    };
    let inverse = cycle.reverses_run_id.is_some();
    corps["reverses"] = json!(pendant.as_ref().filter(|_| inverse).map(decrire));
    corps["reversal"] = json!(pendant.as_ref().filter(|_| !inverse).map(decrire));
    let annulation = pendant.as_ref().filter(|_| !inverse).is_some();
    corps["actions"] = actions(
        op,
        &cycle,
        &correctifs,
        annulation,
        verse_faute_de_mieux,
        refus,
    );
    Ok(corps)
}

/// Une somme sans contrat ne vient d'aucune règle : une seconde personne la relit, même
/// quand une autre encore a créé le cycle (BR-PAY-05).
pub(crate) const SOMME_AJOUTEE: &str = "Vous avez ajouté une somme exceptionnelle à ce cycle : une autre personne doit l'approuver, \
     ou l'auteur du cycle doit la saisir à votre place.";

pub(crate) async fn a_ajoute_une_somme(
    op: &mut Operation<'_>,
    cycle: Uuid,
) -> Result<bool, ErreurApi> {
    let (tenant_id, user_id) = (op.acteur.tenant_id(), op.acteur.user_id());
    Ok(sqlx::query_scalar(
        "SELECT EXISTS (SELECT 1 FROM payroll_run_inclusions
                         WHERE tenant_id = $1 AND payroll_run_id = $2 AND included_by = $3)",
    )
    .bind(tenant_id)
    .bind(cycle)
    .bind(user_id)
    .fetch_one(&mut **op)
    .await?)
}

#[derive(sqlx::FromRow)]
struct SommeExceptionnelle {
    employee_id: Uuid,
    employee_number: String,
    last_name: String,
    middle_name: Option<String>,
    first_name: String,
    amount_minor: i64,
    currency: String,
    reason: String,
    document_id: Option<Uuid>,
    included_by: Uuid,
}

/// Sommes versées à des personnes sans contrat ce mois-là (BR-PAY-02).
async fn exceptionnels(
    op: &mut Operation<'_>,
    cycle: Uuid,
) -> Result<Vec<SommeExceptionnelle>, ErreurApi> {
    let tenant_id = op.acteur.tenant_id();
    Ok(sqlx::query_as(
        "SELECT x.employee_id, e.employee_number, p.last_name, p.middle_name, p.first_name,
                x.amount_minor, x.currency, x.reason, x.document_id, x.included_by
         FROM payroll_run_inclusions x
         JOIN employees e ON e.tenant_id = x.tenant_id AND e.id = x.employee_id
         JOIN persons p ON p.tenant_id = e.tenant_id AND p.id = e.person_id
         WHERE x.tenant_id = $1 AND x.payroll_run_id = $2 ORDER BY p.search_name",
    )
    .bind(tenant_id)
    .bind(cycle)
    .fetch_all(&mut **op)
    .await?)
}

/// Sommes que ce cycle fait rendre, par devise : trop-perçus d'un correctif, ou
/// salaires déjà versés d'une paie annulée. Tant que l'annulation n'est pas
/// approuvée, ce qu'elle ferait rendre.
async fn recuperation(
    op: &mut Operation<'_>,
    cycle: &Cycle,
    pendant: Option<&Pendant>,
) -> Result<Vec<Value>, ErreurApi> {
    let tenant_id = op.acteur.tenant_id();
    let (origine, inverse, demandee) = match (cycle.reverses_run_id, pendant) {
        (Some(origine), _) => (origine, cycle.id, cycle.status == "calculated"),
        (None, Some(pendant)) => (cycle.id, pendant.0, pendant.2 == "calculated"),
        (None, None) => (cycle.id, cycle.id, false),
    };
    Ok(sqlx::query_scalar(
        "SELECT jsonb_build_object('currency', x.currency, 'employee_count', count(*),
                    'amount_minor', sum(x.du), 'recovered_minor', sum(x.du - x.reste),
                    'repaid_minor', sum(x.rembourse), 'remaining_minor', sum(x.reste))
         FROM (SELECT a.currency, a.amount_minor AS du, a.remaining_minor AS reste,
                      coalesce((SELECT sum(q.amount_minor) FROM employee_advance_repayments q
                                 WHERE q.tenant_id = a.tenant_id AND q.advance_id = a.id), 0)
                          AS rembourse
                 FROM employee_advances a
                WHERE a.tenant_id = $1 AND a.origin_run_id = $2 AND a.status <> 'cancelled'
                  AND NOT $4
               UNION ALL
               SELECT i.currency, i.net_minor, i.net_minor, 0
                 FROM payroll_items i
                 JOIN payslips f ON f.tenant_id = i.tenant_id AND f.payroll_item_id = i.id
                 JOIN payslip_payments v ON v.tenant_id = f.tenant_id AND v.payslip_id = f.id
                      AND v.status = 'paid'
                WHERE i.tenant_id = $1 AND i.payroll_run_id = $3 AND i.net_minor > 0
                  AND $4) x
         GROUP BY x.currency ORDER BY x.currency",
    )
    .bind(tenant_id)
    .bind(inverse)
    .bind(origine)
    .bind(demandee)
    .fetch_all(&mut **op)
    .await?)
}

/// Ce que l'utilisateur peut faire maintenant et, sinon, pourquoi : l'écran
/// explique la séparation des tâches avant le bouton, pas après un refus.
/// `annulation` : demandée ou approuvée pour ce cycle. `faute_de_mieux` : l'auteur le
/// verse par exception ; `exception` le dit, et l'écran demande alors un motif.
/// `refus` : pourquoi cette personne ne l'approuve pas, quand elle n'en est pas l'auteur.
fn actions(
    op: &Operation<'_>,
    cycle: &Cycle,
    correctifs: &[Correctif],
    annulation: bool,
    faute_de_mieux: bool,
    refus: Option<&'static str>,
) -> Value {
    let moi = op.acteur.user_id();
    let statut = cycle.status.as_str();
    let ouvert = matches!(statut, "draft" | "calculated");
    let inverse = cycle.reverses_run_id.is_some();
    let action = |permission: bool, etat: bool, obstacle: Option<&str>| {
        json!({
            "visible": permission && etat,
            "allowed": permission && etat && obstacle.is_none(),
            "reason": if permission && etat { obstacle } else { None },
        })
    };
    let approbation = cycle.obstacle_a_l_approbation(moi).or(refus).or_else(|| {
        if cycle.anomalies() > 0 {
            Some("Des anomalies bloquent l'approbation. Corrigez-les puis recalculez le cycle.")
        } else if cycle.effectif() == 0 {
            Some("Ce cycle ne contient aucune paie à approuver.")
        } else {
            None
        }
    });
    let suspendu = annulation.then_some("L'annulation de ce cycle attend une décision.");
    let versement = cycle.obstacle_au_versement(moi).filter(|_| !faute_de_mieux);
    let verser = |etat: bool| {
        let mut verser = action(op.peut("payroll.pay"), etat, versement.or(suspendu));
        verser["exception"] = json!(faute_de_mieux && verser["allowed"] == true);
        verser
    };
    let correctif_ouvert = correctifs
        .iter()
        .any(|(_, _, statut, _)| matches!(statut.as_str(), "draft" | "calculated" | "approved"));
    json!({
        "calculate": action(op.peut("payroll.create"), ouvert && !inverse, None),
        "approve": action(op.peut("payroll.approve"), statut == "calculated", approbation),
        "pay": verser(statut == "approved"),
        "pay_payslip": verser(statut == "partially_paid"),
        "fail_payslip": action(
            op.peut("payroll.pay"),
            matches!(statut, "paid" | "partially_paid"),
            versement,
        ),
        "close": action(
            op.peut("payroll.pay") || op.peut("payroll.approve"),
            statut == "paid",
            suspendu,
        ),
        "cancel": action(
            op.peut("payroll.approve") || op.peut("payroll.create"),
            ouvert || ((statut == "approved" || cycle.verse()) && !annulation),
            None,
        ),
        "correct": action(
            op.peut("payroll.create"),
            cycle.verse() && cycle.corrects_run_id.is_none(),
            suspendu.or(correctif_ouvert
                .then_some("Un cycle correctif est déjà en cours pour cette période.")),
        ),
    })
}

#[derive(Debug, Deserialize)]
pub struct Creation {
    period_start: NaiveDate,
    period_end: NaiveDate,
    payment_date: Option<NaiveDate>,
    working_days: Option<Decimal>,
    /// Employés que ce cycle ne paie pas, chacun avec son motif (FR-HR-008).
    #[serde(default)]
    exclusions: Vec<Exclusion>,
}

pub async fn creer(
    acteur: Acteur,
    State(etat): State<AppState>,
    Corps(saisie): Corps<Creation>,
) -> Resultat {
    let mut op = acteur.ouvrir_etablissement(&etat, "payroll.create").await?;
    let ecole = Etablissement::lire(&mut op).await?;
    let mut controle = Controle::default();
    match Periode::mois(saisie.period_start, saisie.period_end) {
        None => controle.refuser(
            "period_end",
            "Un cycle couvre un mois civil entier, du premier au dernier jour.",
        ),
        Some(mois) => {
            if let Some(jours) = saisie.working_days {
                controle.quantite("working_days", jours, mois.jours());
            }
        }
    }
    if ecole
        .jour
        .checked_add_months(Months::new(1))
        .is_some_and(|limite| saisie.period_start > limite)
    {
        controle.refuser(
            "period_start",
            "Un cycle se prépare au plus tôt le mois précédent.",
        );
    }
    if saisie
        .payment_date
        .is_some_and(|date| date < saisie.period_start)
    {
        controle.refuser(
            "payment_date",
            "Le versement ne peut pas précéder la période.",
        );
    }
    controle.conclure()?;
    let (id, libelle) = (Uuid::now_v7(), libelle_mois(saisie.period_start));
    sqlx::query(
        "INSERT INTO payroll_runs
             (id, tenant_id, period_label, period_start, period_end, payment_date, base_currency,
              created_by, working_days)
         VALUES ($1, $2, $3, $4, $5, $6, $7, $8, $9)",
    )
    .bind(id)
    .bind(acteur.tenant_id())
    .bind(&libelle)
    .bind(saisie.period_start)
    .bind(saisie.period_end)
    .bind(saisie.payment_date)
    .bind(ecole.devise.code())
    .bind(acteur.user_id())
    .bind(saisie.working_days)
    .execute(&mut *op)
    .await
    .map_err(|err| {
        ErreurApi::contrainte(
            err,
            &[(
                "payroll_runs_periode_unique",
                "PAYROLL_PERIOD_EXISTS",
                "Un cycle de paie existe déjà pour ce mois.",
            )],
        )
    })?;
    remplacer_exclusions(&mut op, id, &saisie.exclusions).await?;
    auditer_creation(&mut op, id, &libelle, None).await?;
    let corps = representer(&mut op, id).await?;
    op.valider().await?;
    Ok((StatusCode::CREATED, Json(corps)).into_response())
}

async fn auditer_creation(
    op: &mut Operation<'_>,
    id: Uuid,
    libelle: &str,
    correction: Option<(Uuid, &str)>,
) -> Result<(), ErreurApi> {
    op.auditer(
        "payroll.run_created",
        "payroll_run",
        Some(id),
        None,
        Some(&json!({
            "period_label": libelle,
            "status": "draft",
            "corrects_run_id": correction.map(|(origine, _)| origine),
            "correction_reason": correction.map(|(_, motif)| motif),
        })),
    )
    .await
}

#[derive(Debug, Deserialize)]
pub struct Motif {
    reason: String,
    version: Option<i64>,
}

impl Motif {
    fn controler(&self) -> Result<String, ErreurApi> {
        let mut controle = Controle::default();
        let motif = controle.texte(
            "reason",
            &self.reason,
            (5, 500),
            "Expliquez la raison en quelques mots.",
        );
        controle.conclure()?;
        Ok(motif)
    }
}

/// `POST /payroll/runs/{id}/correct` : un cycle versé ne se modifie pas ; le
/// cycle correctif recalcule la même période et ne règle que l'écart.
pub async fn corriger(
    acteur: Acteur,
    State(etat): State<AppState>,
    Identifiant(id): Identifiant,
    Corps(saisie): Corps<Motif>,
) -> Resultat {
    let mut op = acteur.ouvrir_etablissement(&etat, "payroll.create").await?;
    let motif = saisie.controler()?;
    let origine = verrouiller(&mut op, id).await?;
    if origine.corrects_run_id.is_some() {
        return Err(ErreurApi::conflit(
            "PAYROLL_RUN_STATUS",
            "Ce cycle est déjà un correctif : ouvrez la correction depuis le cycle d'origine.",
        ));
    }
    if !origine.verse() {
        return Err(ErreurApi::conflit(
            "PAYROLL_RUN_STATUS",
            "Seul un cycle versé se corrige. Avant le versement, annulez ce cycle avec un motif \
             puis créez-en un nouveau.",
        ));
    }
    annulation::exiger_aucune_demande(&mut op, &origine).await?;
    let rang: i64 = sqlx::query_scalar(
        "SELECT count(*) + 1 FROM payroll_runs
         WHERE tenant_id = $1 AND corrects_run_id = $2 AND status <> 'cancelled'",
    )
    .bind(acteur.tenant_id())
    .bind(id)
    .fetch_one(&mut *op)
    .await?;
    let nouveau = Uuid::now_v7();
    let libelle = format!("{}, correctif {rang}", origine.period_label);
    // Jours de travail de la dernière paie versée du mois : d'autres feraient
    // bouger la retenue de chaque absence déjà réglée.
    sqlx::query(
        "INSERT INTO payroll_runs
             (id, tenant_id, period_label, period_start, period_end, base_currency,
              corrects_run_id, correction_reason, created_by, working_days)
         VALUES ($1, $2, $3, $4, $5, $6, $7, $8, $9,
                 (SELECT r.working_days FROM payroll_runs r
                   WHERE r.tenant_id = $2 AND r.status = 'paid'
                     AND (r.id = $7 OR r.corrects_run_id = $7)
                   ORDER BY r.paid_at DESC, r.created_at DESC LIMIT 1))",
    )
    .bind(nouveau)
    .bind(acteur.tenant_id())
    .bind(&libelle)
    .bind(origine.period_start)
    .bind(origine.period_end)
    .bind(&origine.base_currency)
    .bind(id)
    .bind(&motif)
    .bind(acteur.user_id())
    .execute(&mut *op)
    .await
    .map_err(|err| {
        ErreurApi::contrainte(
            err,
            &[(
                "payroll_runs_correctif_unique",
                "PAYROLL_CORRECTION_OPEN",
                "Un cycle correctif est déjà en cours pour cette période.",
            )],
        )
    })?;
    // Les employés écartés à l'origine le restent, sauf décision contraire.
    sqlx::query(
        "INSERT INTO payroll_run_exclusions
             (id, tenant_id, payroll_run_id, employee_id, reason, excluded_by)
         SELECT gen_random_uuid(), tenant_id, $3, employee_id, reason, $4
         FROM payroll_run_exclusions WHERE tenant_id = $1 AND payroll_run_id = $2",
    )
    .bind(acteur.tenant_id())
    .bind(id)
    .bind(nouveau)
    .bind(acteur.user_id())
    .execute(&mut *op)
    .await?;
    // Une somme exceptionnelle oubliée ici deviendrait un trop-perçu, comme celle qu'un
    // premier correctif a ajoutée ou changée : reprises de la dernière paie versée du mois.
    sqlx::query(
        "INSERT INTO payroll_run_inclusions
             (id, tenant_id, payroll_run_id, employee_id, amount_minor, currency, reason,
              document_id, included_by)
         SELECT gen_random_uuid(), x.tenant_id, $3, x.employee_id, x.amount_minor, x.currency,
                x.reason, x.document_id, $4
         FROM payroll_run_inclusions x
         WHERE x.tenant_id = $1 AND x.payroll_run_id =
               (SELECT r.id FROM payroll_runs r
                 WHERE r.tenant_id = $1 AND r.status = 'paid'
                   AND (r.id = $2 OR r.corrects_run_id = $2)
                 ORDER BY r.paid_at DESC, r.created_at DESC LIMIT 1)",
    )
    .bind(acteur.tenant_id())
    .bind(id)
    .bind(nouveau)
    .bind(acteur.user_id())
    .execute(&mut *op)
    .await?;
    // Écartée à l'origine puis payée par un correctif : elle n'est plus écartée.
    sqlx::query(
        "DELETE FROM payroll_run_exclusions x
         USING payroll_run_inclusions y
         WHERE x.tenant_id = $1 AND x.payroll_run_id = $2 AND y.tenant_id = x.tenant_id
           AND y.payroll_run_id = x.payroll_run_id AND y.employee_id = x.employee_id",
    )
    .bind(acteur.tenant_id())
    .bind(nouveau)
    .execute(&mut *op)
    .await?;
    auditer_creation(&mut op, nouveau, &libelle, Some((id, &motif))).await?;
    let corps = representer(&mut op, nouveau).await?;
    op.valider().await?;
    Ok((StatusCode::CREATED, Json(corps)).into_response())
}

/// `POST /payroll/runs/{id}/cancel` : un cycle qui n'est pas approuvé s'annule
/// aussitôt, comme une demande d'annulation se retire. Approuvé ou versé, il
/// s'annule par un cycle inverse (`201`) qu'une autre personne approuve.
pub async fn annuler(
    acteur: Acteur,
    State(etat): State<AppState>,
    Identifiant(id): Identifiant,
    Corps(saisie): Corps<Motif>,
) -> Resultat {
    let mut op = ouvrir_avec_une(&acteur, &etat, &["payroll.create", "payroll.approve"]).await?;
    let motif = saisie.controler()?;
    let cycle = verrouiller(&mut op, id).await?;
    if saisie
        .version
        .is_some_and(|version| version != cycle.version)
    {
        return Err(ErreurApi::version_perimee());
    }
    match cycle.status.as_str() {
        "draft" | "calculated" => {}
        "cancelled" => {
            return Err(ErreurApi::conflit(
                "PAYROLL_RUN_STATUS",
                "Ce cycle est déjà annulé.",
            ));
        }
        "applied" => {
            return Err(ErreurApi::conflit(
                "PAYROLL_RUN_STATUS",
                "Une annulation approuvée est définitive : préparez un nouveau cycle pour ce mois.",
            ));
        }
        _ => {
            let inverse = annulation::demander(&mut op, &cycle, &motif).await?;
            let corps = representer(&mut op, inverse).await?;
            op.valider().await?;
            return Ok((StatusCode::CREATED, Json(corps)).into_response());
        }
    }
    sqlx::query(
        "UPDATE payroll_runs
         SET status = 'cancelled', cancel_reason = $3, cancelled_by = $4, cancelled_at = now(),
             updated_at = now(), version = version + 1
         WHERE tenant_id = $1 AND id = $2",
    )
    .bind(acteur.tenant_id())
    .bind(id)
    .bind(&motif)
    .bind(acteur.user_id())
    .execute(&mut *op)
    .await?;
    variables::liberer(&mut op, &cycle).await?;
    op.auditer(
        "payroll.run_cancelled",
        "payroll_run",
        Some(id),
        Some(&json!({ "status": cycle.status })),
        Some(&json!({ "status": "cancelled", "reason": motif })),
    )
    .await?;
    let corps = representer(&mut op, id).await?;
    op.valider().await?;
    Ok(Json(corps).into_response())
}

#[derive(Debug, Deserialize)]
pub struct Recherche {
    q: Option<String>,
    /// `pending` : seulement les fiches restées dues.
    payment_status: Option<String>,
}

#[derive(sqlx::FromRow)]
struct LigneDePaie {
    id: Uuid,
    employee_id: Uuid,
    employee_number: String,
    function_title: String,
    last_name: String,
    middle_name: Option<String>,
    first_name: String,
    /// Absent pour un versement exceptionnel.
    contract_id: Option<Uuid>,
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
    /// Fiche et ses tentatives de versement ; absente avant le versement.
    payslip: Option<Value>,
    lines: Value,
    total: i64,
}

/// `GET /payroll/runs/{id}/items` : une ligne par employé avec ses rubriques.
pub async fn lignes(
    acteur: Acteur,
    State(etat): State<AppState>,
    Identifiant(id): Identifiant,
    Filtres(pagination): Filtres<Pagination>,
    Filtres(filtres): Filtres<Recherche>,
) -> Resultat {
    let mut op = acteur.ouvrir_etablissement(&etat, "payroll.read").await?;
    let montants = Montants::de(&mut op).await?;
    lire_cycle(&mut op, id).await?;
    let recherche = filtres
        .q
        .as_deref()
        .map(normaliser)
        .filter(|q| !q.is_empty());
    let etat_cherche = filtres.payment_status.filter(|statut| !statut.is_empty());
    let mut lignes: Vec<LigneDePaie> = sqlx::query_as(concat!(
        "SELECT i.id, i.employee_id, e.employee_number, e.function_title, p.last_name,
                p.middle_name, p.first_name, i.contract_id, i.currency, i.days_covered,
                i.days_in_period, i.base_salary_minor, i.gross_minor, i.deductions_minor,
                i.advances_minor, i.employer_minor, i.already_settled_minor, i.overpaid_minor,
                i.net_minor, i.base_net_minor,
                CASE WHEN f.id IS NOT NULL THEN jsonb_build_object(
                    'id', f.id, 'number', f.number, 'payment_status', s.statut,
                    'payments', ",
        crate::tentatives!(),
        ") END AS payslip,
                coalesce((SELECT jsonb_agg(jsonb_build_object(
                              'kind', d.kind, 'label', d.label,
                              'percentage', trim_scale(d.percentage)::text,
                              'quantity', trim_scale(d.quantity)::text,
                              'base_amount_minor', d.base_amount_minor,
                              'amount_minor', d.amount_minor, 'note', d.note)
                              ORDER BY d.sequence)
                            FROM payroll_item_details d
                           WHERE d.tenant_id = i.tenant_id AND d.payroll_item_id = i.id),
                         '[]'::jsonb) AS lines,
                count(*) OVER () AS total
         FROM payroll_items i
         JOIN payroll_runs r ON r.tenant_id = i.tenant_id AND r.id = i.payroll_run_id
         JOIN employees e ON e.tenant_id = i.tenant_id AND e.id = i.employee_id
         JOIN persons p ON p.tenant_id = e.tenant_id AND p.id = e.person_id
         LEFT JOIN payslips f ON f.tenant_id = i.tenant_id AND f.payroll_item_id = i.id
         CROSS JOIN LATERAL (SELECT ",
        crate::etat_de_fiche!(),
        " AS statut) s
         WHERE i.tenant_id = $1 AND i.payroll_run_id = $2
           AND ($3::text IS NULL OR strpos(p.search_name, $3) > 0
                OR strpos(lower(e.employee_number), $3) > 0)
           AND ($6::text IS NULL OR s.statut = $6)
         ORDER BY p.search_name, e.employee_number
         LIMIT $4 OFFSET $5"
    ))
    .bind(acteur.tenant_id())
    .bind(id)
    .bind(&recherche)
    .bind(pagination.limite())
    .bind(pagination.decalage())
    .bind(&etat_cherche)
    .fetch_all(&mut *op)
    .await?;
    let mut fiches: Vec<&mut Value> = lignes
        .iter_mut()
        .filter_map(|ligne| ligne.payslip.as_mut())
        .collect();
    versements::taire_pieces(&mut op, &mut fiches).await?;
    let total = match lignes.first() {
        Some(ligne) => ligne.total,
        None if pagination.decalage() > 0 => {
            sqlx::query_scalar(concat!(
                "SELECT count(*) FROM payroll_items i
                 JOIN payroll_runs r ON r.tenant_id = i.tenant_id AND r.id = i.payroll_run_id
                 JOIN employees e ON e.tenant_id = i.tenant_id AND e.id = i.employee_id
                 JOIN persons p ON p.tenant_id = e.tenant_id AND p.id = e.person_id
                 LEFT JOIN payslips f ON f.tenant_id = i.tenant_id AND f.payroll_item_id = i.id
                 WHERE i.tenant_id = $1 AND i.payroll_run_id = $2
                   AND ($3::text IS NULL OR strpos(p.search_name, $3) > 0
                        OR strpos(lower(e.employee_number), $3) > 0)
                   AND ($4::text IS NULL OR ",
                crate::etat_de_fiche!(),
                " = $4)"
            ))
            .bind(acteur.tenant_id())
            .bind(id)
            .bind(&recherche)
            .bind(&etat_cherche)
            .fetch_one(&mut *op)
            .await?
        }
        None => 0,
    };
    op.valider().await?;
    let items = lignes
        .into_iter()
        .map(|ligne| ligne.json(montants))
        .collect();
    let mut corps = page(items, total, &pagination);
    corps["amounts_visible"] = json!(montants.visibles);
    Ok(Json(corps).into_response())
}

impl LigneDePaie {
    /// Sans `salary.read`, les libellés restent lisibles ; montants, assiettes
    /// et justifications chiffrées disparaissent.
    fn json(self, montants: Montants) -> Value {
        let (mut detail, mut fiche) = (self.lines, self.payslip);
        if !montants.visibles {
            masquer(&mut detail);
            fiche.iter_mut().for_each(masquer);
            for ligne in detail.as_array_mut().into_iter().flatten() {
                ligne["note"] = Value::Null;
            }
        }
        json!({
            "id": self.id,
            "employee": {
                "id": self.employee_id,
                "display_name":
                    nom_affiche(&self.last_name, self.middle_name.as_deref(), &self.first_name),
                "employee_number": self.employee_number,
                "function_title": self.function_title,
            },
            "contract_id": self.contract_id,
            "currency": self.currency,
            "days_covered": self.days_covered,
            "days_in_period": self.days_in_period,
            "base_salary_minor": montants.json(self.base_salary_minor),
            "gross_minor": montants.json(self.gross_minor),
            "deductions_minor": montants.json(self.deductions_minor),
            "advances_minor": montants.json(self.advances_minor),
            "employer_minor": montants.json(self.employer_minor),
            "already_settled_minor": montants.json(self.already_settled_minor),
            "overpaid_minor": montants.json(self.overpaid_minor),
            "net_minor": montants.json(self.net_minor),
            "base_net_minor": montants.json(self.base_net_minor),
            "lines": detail,
            "payslip": fiche,
        })
    }
}
