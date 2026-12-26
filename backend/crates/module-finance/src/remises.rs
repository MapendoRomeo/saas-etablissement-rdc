//! Remises et exonérations (US-13-06) : demandées par une personne, décidées
//! par une autre, déduites des factures créées après l'approbation.

use std::collections::HashMap;

use axum::Json;
use axum::extract::{Path, Query, State};
use axum::http::StatusCode;
use axum::response::IntoResponse;
use chrono::{DateTime, Utc};
use kernel::Devise;
use kernel::texte::normaliser;
use rust_decimal::Decimal;
use serde::Deserialize;
use serde_json::{Value, json};
use socle::notifier::{Notification, comptes_avec_roles, comptes_des_tuteurs};
use socle::{Acteur, AppState, Corps, ErreurApi, Operation, Pagination, Resultat, page};
use uuid::Uuid;

use crate::commun::{
    Auteurs, annee, consomme_ses_remises, nom_personne, reference, texte, vue_familiale,
};
use crate::frais::MONTANT_MAX;

#[derive(Debug, sqlx::FromRow)]
struct Remise {
    id: Uuid,
    student_id: Uuid,
    matricule: String,
    eleve: String,
    classe_id: Option<Uuid>,
    classe: Option<String>,
    academic_year_id: Uuid,
    annee: String,
    fee_id: Option<Uuid>,
    frais: Option<String>,
    nature: String,
    discount_type: String,
    percentage: Option<Decimal>,
    amount_minor: Option<i64>,
    currency: Option<String>,
    reason: String,
    status: String,
    requested_by: Uuid,
    decided_by: Option<Uuid>,
    decided_at: Option<DateTime<Utc>>,
    decision_note: Option<String>,
    created_at: DateTime<Utc>,
}

/// Déductions effectives d'une remise dans une devise, factures annulées exclues.
#[derive(Debug, sqlx::FromRow)]
struct Application {
    discount_id: Uuid,
    currency: String,
    amount_minor: i64,
    invoice_count: i64,
}

macro_rules! selection {
    ($suite:expr) => {
        concat!(
            "SELECT d.id, d.student_id, s.matricule, ",
            nom_personne!(),
            " AS eleve, c.id AS classe_id, c.display_name AS classe, d.academic_year_id,
                y.name AS annee, d.fee_id, f.name AS frais, d.nature, d.discount_type, d.percentage,
                d.amount_minor, d.currency, d.reason, d.status, d.requested_by, d.decided_by,
                d.decided_at, d.decision_note, d.created_at",
            source!(),
            $suite
        )
    };
}

macro_rules! source {
    () => {
        " FROM discounts d
          JOIN students s ON s.tenant_id = d.tenant_id AND s.id = d.student_id
          JOIN persons p ON p.tenant_id = s.tenant_id AND p.id = s.person_id
          JOIN academic_years y ON y.tenant_id = d.tenant_id AND y.id = d.academic_year_id
          LEFT JOIN fees f ON f.tenant_id = d.tenant_id AND f.id = d.fee_id
          LEFT JOIN enrollments e ON e.tenant_id = d.tenant_id AND e.student_id = d.student_id
               AND e.academic_year_id = d.academic_year_id AND e.status = 'active'
          LEFT JOIN classes c ON c.tenant_id = e.tenant_id AND c.id = e.class_id "
    };
}

/// Une famille voit les décisions qui la concernent, pas les demandes en cours.
macro_rules! filtre {
    () => {
        " WHERE d.tenant_id = $1 AND ($2::uuid IS NULL OR d.academic_year_id = $2)
            AND ($3::uuid IS NULL OR d.student_id = $3) AND ($4::text IS NULL OR d.status = $4)
            AND ($5::text IS NULL OR strpos(p.search_name, $5) > 0 OR strpos(lower(s.matricule), $5) > 0)
            AND ($6 OR c.id = ANY($7) OR (d.student_id = ANY($8) AND d.status <> 'pending'))
            AND ($9::text IS NULL OR d.nature = $9) "
    };
}

impl Remise {
    fn json(&self, auteurs: &Auteurs, applications: &[Application]) -> Value {
        let appliquees: Vec<Value> = applications
            .iter()
            .filter(|a| a.discount_id == self.id)
            .map(|a| {
                json!({
                    "currency": a.currency, "amount_minor": a.amount_minor,
                    "invoice_count": a.invoice_count,
                })
            })
            .collect();
        let deduit: i64 = applications
            .iter()
            .filter(|a| a.discount_id == self.id && Some(&a.currency) == self.currency.as_ref())
            .map(|a| a.amount_minor)
            .sum();
        json!({
            "id": self.id,
            "student": {
                "id": self.student_id, "matricule": self.matricule, "display_name": self.eleve,
            },
            "class": self.classe_id.map(|id| json!({ "id": id, "display_name": self.classe })),
            "academic_year_id": self.academic_year_id,
            "year": reference(Some(self.academic_year_id), Some(&self.annee)),
            "fee": reference(self.fee_id, self.frais.as_deref()),
            "nature": self.nature,
            "discount_type": self.discount_type,
            "percentage": self.percentage.map(|p| p.to_string()),
            "amount_minor": self.amount_minor,
            "currency": self.currency,
            "remaining_minor": self.amount_minor.map(|montant| montant - deduit),
            "applied": appliquees,
            "reason": self.reason,
            "status": self.status,
            "requested_by": auteurs.json(Some(self.requested_by)),
            "decided_by": auteurs.json(self.decided_by),
            "decided_at": self.decided_at,
            "decision_note": self.decision_note,
            "created_at": self.created_at,
        })
    }

    fn audit(&self) -> Value {
        json!({
            "student_id": self.student_id, "fee_id": self.fee_id, "nature": self.nature,
            "discount_type": self.discount_type,
            "percentage": self.percentage.map(|p| p.to_string()),
            "amount_minor": self.amount_minor, "currency": self.currency,
            "reason": self.reason, "status": self.status, "decision_note": self.decision_note,
        })
    }
}

/// Une famille ne lit une déduction qu'une fois la facture émise : elle ne voit
/// pas les brouillons.
async fn en_json(
    op: &mut Operation<'_>,
    remises: &[Remise],
    familiale: bool,
) -> Result<Vec<Value>, ErreurApi> {
    let tenant_id = op.acteur.tenant_id();
    let ids: Vec<Uuid> = remises.iter().map(|remise| remise.id).collect();
    let applications: Vec<Application> = sqlx::query_as(concat!(
        "SELECT a.discount_id, i.currency, sum(a.amount_minor)::bigint AS amount_minor,
                count(DISTINCT i.id) AS invoice_count
         FROM invoice_line_discounts a
         JOIN invoices i ON i.tenant_id = a.tenant_id AND i.id = a.invoice_id
         WHERE a.tenant_id = $1 AND a.discount_id = ANY($2)
           AND (NOT $3 OR i.number IS NOT NULL) AND ",
        consomme_ses_remises!(),
        " GROUP BY a.discount_id, i.currency"
    ))
    .bind(tenant_id)
    .bind(&ids)
    .bind(familiale)
    .fetch_all(&mut **op)
    .await?;
    let auteurs = if familiale {
        Auteurs::masques()
    } else {
        let comptes = remises
            .iter()
            .flat_map(|remise| [Some(remise.requested_by), remise.decided_by]);
        Auteurs::charger(op, comptes).await?
    };
    Ok(remises
        .iter()
        .map(|remise| remise.json(&auteurs, &applications))
        .collect())
}

async fn charger(op: &mut Operation<'_>, id: Uuid) -> Result<Remise, ErreurApi> {
    let tenant_id = op.acteur.tenant_id();
    sqlx::query_as(selection!(" WHERE d.tenant_id = $1 AND d.id = $2"))
        .bind(tenant_id)
        .bind(id)
        .fetch_optional(&mut **op)
        .await?
        .ok_or_else(|| ErreurApi::introuvable("Remise introuvable."))
}

#[derive(Debug, Deserialize)]
pub struct Filtres {
    year_id: Option<Uuid>,
    student_id: Option<Uuid>,
    status: Option<String>,
    nature: Option<String>,
    q: Option<String>,
    sort: Option<String>,
}

pub async fn lister(
    acteur: Acteur,
    State(etat): State<AppState>,
    Query(filtres): Query<Filtres>,
    Query(pagination): Query<Pagination>,
) -> Resultat {
    let mut op = acteur.ouvrir(&etat, "invoice.read").await?;
    let perimetre = op.perimetre("invoice.read").await?;
    let familiale = vue_familiale(&perimetre);
    // Comme pour les factures : le dossier d'un élève couvre toutes ses années.
    let annee_id = match (filtres.year_id, filtres.student_id) {
        (None, Some(_)) => None,
        (demandee, _) => Some(annee(&mut op, demandee).await?.id),
    };
    let recherche = filtres
        .q
        .as_deref()
        .map(normaliser)
        .filter(|texte| !texte.is_empty());
    let classes = perimetre.classes_visibles();
    let comptes: HashMap<String, i64> = sqlx::query_as::<_, (String, i64)>(concat!(
        "SELECT d.status, count(*)",
        source!(),
        filtre!(),
        " GROUP BY d.status"
    ))
    .bind(acteur.tenant_id())
    .bind(annee_id)
    .bind(filtres.student_id)
    .bind(&filtres.status)
    .bind(&recherche)
    .bind(perimetre.complet)
    .bind(&classes)
    .bind(&perimetre.eleves)
    .bind(&filtres.nature)
    .fetch_all(&mut *op)
    .await?
    .into_iter()
    .collect();
    let remises: Vec<Remise> = sqlx::query_as(selection!(concat!(
        filtre!(),
        " ORDER BY CASE WHEN $12 = 'student' THEN p.search_name END ASC,
                   CASE WHEN $12 = '-student' THEN p.search_name END DESC,
                   CASE WHEN $12 = 'created_at' THEN d.created_at END ASC,
                   CASE WHEN $12 = '-created_at' THEN d.created_at END DESC,
                   (d.status = 'pending') DESC, d.created_at DESC, d.id LIMIT $10 OFFSET $11"
    )))
    .bind(acteur.tenant_id())
    .bind(annee_id)
    .bind(filtres.student_id)
    .bind(&filtres.status)
    .bind(&recherche)
    .bind(perimetre.complet)
    .bind(&classes)
    .bind(&perimetre.eleves)
    .bind(&filtres.nature)
    .bind(pagination.limite())
    .bind(pagination.decalage())
    .bind(filtres.sort.as_deref().unwrap_or_default())
    .fetch_all(&mut *op)
    .await?;
    let items = en_json(&mut op, &remises, familiale).await?;
    op.valider().await?;
    let mut corps = page(items, comptes.values().sum(), &pagination);
    corps["pending_count"] = json!(comptes.get("pending").copied().unwrap_or_default());
    Ok(Json(corps).into_response())
}

#[derive(Debug, Deserialize)]
pub struct SaisieRemise {
    year_id: Option<Uuid>,
    student_id: Uuid,
    fee_id: Option<Uuid>,
    /// `reduction` (défaut), `exemption` ou `scholarship`.
    nature: Option<String>,
    discount_type: String,
    percentage: Option<Decimal>,
    amount_minor: Option<i64>,
    currency: Option<Devise>,
    reason: String,
}

const NATURES: [&str; 3] = ["reduction", "exemption", "scholarship"];

pub async fn demander(
    acteur: Acteur,
    State(etat): State<AppState>,
    Corps(saisie): Corps<SaisieRemise>,
) -> Resultat {
    let mut op = acteur.ouvrir(&etat, "fee.manage").await?;
    let annee = annee(&mut op, saisie.year_id).await?;
    annee.exiger_ouverte()?;

    let perimetre = op.perimetre("fee.manage").await?;
    let existe: bool = sqlx::query_scalar(
        "SELECT EXISTS (SELECT 1 FROM students
          WHERE tenant_id = $1 AND id = $2 AND status <> 'archived')",
    )
    .bind(acteur.tenant_id())
    .bind(saisie.student_id)
    .fetch_one(&mut *op)
    .await?;
    if !existe
        || !perimetre
            .couvre_eleve(&mut op, acteur.tenant_id(), saisie.student_id)
            .await?
    {
        return Err(ErreurApi::introuvable("Élève introuvable."));
    }

    let mut erreurs = Vec::new();
    let motif = texte("reason", &saisie.reason, 5, 500, &mut erreurs);
    let nature = saisie.nature.as_deref().unwrap_or(NATURES[0]);
    if !NATURES.contains(&nature) {
        erreurs.push("nature : choisissez réduction, exonération ou bourse.".into());
    }
    let frais: Option<(i64, String)> = match saisie.fee_id {
        Some(id) => {
            let frais = sqlx::query_as(
                "SELECT amount_minor, currency FROM fees
                 WHERE tenant_id = $1 AND id = $2 AND academic_year_id = $3 AND active",
            )
            .bind(acteur.tenant_id())
            .bind(id)
            .bind(annee.id)
            .fetch_optional(&mut *op)
            .await?;
            if frais.is_none() {
                erreurs.push("fee_id : ce frais n'existe pas ou n'est plus actif.".into());
            }
            frais
        }
        None => None,
    };
    let (mut taux, mut montant) = (None, None);
    match saisie.discount_type.as_str() {
        "percentage" => match saisie.percentage.map(|p| p.normalize()) {
            Some(p) if p > Decimal::ZERO && p <= Decimal::ONE_HUNDRED && p.scale() <= 2 => {
                taux = Some(p);
            }
            _ => erreurs.push(
                "percentage : indiquez un pourcentage entre 0,01 et 100 (deux décimales au plus)."
                    .into(),
            ),
        },
        "fixed" => match (saisie.amount_minor, saisie.currency) {
            (Some(valeur), Some(devise)) if (1..=MONTANT_MAX).contains(&valeur) => match &frais {
                Some((_, monnaie)) if monnaie != devise.code() => erreurs.push(format!(
                    "currency : ce frais est en {monnaie}, la remise doit l'être aussi."
                )),
                Some((prix, _)) if valeur > *prix => {
                    erreurs.push("amount_minor : la remise dépasse le montant du frais.".into())
                }
                _ => montant = Some((valeur, devise)),
            },
            (_, None) => erreurs.push("currency : choisissez une devise.".into()),
            _ => erreurs.push("amount_minor : indiquez un montant supérieur à zéro.".into()),
        },
        _ => erreurs.push("discount_type : choisissez un pourcentage ou un montant fixe.".into()),
    }
    if !erreurs.is_empty() {
        return Err(ErreurApi::validation(erreurs));
    }

    let id = Uuid::now_v7();
    sqlx::query(
        "INSERT INTO discounts
             (id, tenant_id, student_id, academic_year_id, fee_id, discount_type, percentage,
              amount_minor, currency, reason, requested_by, nature)
         VALUES ($1, $2, $3, $4, $5, $6, $7, $8, $9, $10, $11, $12)",
    )
    .bind(id)
    .bind(acteur.tenant_id())
    .bind(saisie.student_id)
    .bind(annee.id)
    .bind(saisie.fee_id)
    .bind(&saisie.discount_type)
    .bind(taux)
    .bind(montant.map(|(valeur, _)| valeur))
    .bind(montant.map(|(_, devise)| devise.code()))
    .bind(&motif)
    .bind(acteur.user_id())
    .bind(nature)
    .execute(&mut *op)
    .await?;
    let remise = charger(&mut op, id).await?;
    op.auditer(
        "discount.requested",
        "discount",
        Some(id),
        None,
        Some(&remise.audit()),
    )
    .await?;
    let decideurs: Vec<Uuid> = comptes_avec_roles(&mut op, acteur.tenant_id(), &["PROMOTEUR"])
        .await?
        .into_iter()
        .filter(|compte| *compte != acteur.user_id())
        .collect();
    op.notifier(
        &decideurs,
        &Notification {
            type_code: "discount.requested",
            titre: "Remise à décider",
            corps: "Une demande de remise attend une décision.",
            lien: Some("/finances/remises"),
            donnees: json!({ "discount_id": id }),
        },
    )
    .await?;
    let corps = en_json(&mut op, std::slice::from_ref(&remise), false)
        .await?
        .remove(0);
    op.valider().await?;
    Ok((StatusCode::CREATED, Json(corps)).into_response())
}

/// Mot facultatif écrit à la famille avec la décision.
#[derive(Debug, Deserialize)]
pub struct Decision {
    note: Option<String>,
}

pub async fn approuver(
    acteur: Acteur,
    State(etat): State<AppState>,
    Path(id): Path<Uuid>,
    Corps(decision): Corps<Decision>,
) -> Resultat {
    decider(acteur, etat, id, true, decision).await
}

pub async fn refuser(
    acteur: Acteur,
    State(etat): State<AppState>,
    Path(id): Path<Uuid>,
    Corps(decision): Corps<Decision>,
) -> Resultat {
    decider(acteur, etat, id, false, decision).await
}

async fn decider(
    acteur: Acteur,
    etat: AppState,
    id: Uuid,
    accord: bool,
    decision: Decision,
) -> Resultat {
    let mut op = acteur.ouvrir(&etat, "fee.manage").await?;
    let perimetre = op.perimetre("fee.manage").await?;
    let mut erreurs = Vec::new();
    let note = texte(
        "note",
        decision.note.as_deref().unwrap_or_default(),
        0,
        500,
        &mut erreurs,
    );
    if !erreurs.is_empty() {
        return Err(ErreurApi::validation(erreurs));
    }
    let verrou: Option<(String, Uuid, Uuid, Uuid)> = sqlx::query_as(
        "SELECT status, requested_by, student_id, academic_year_id FROM discounts
         WHERE tenant_id = $1 AND id = $2 FOR UPDATE",
    )
    .bind(acteur.tenant_id())
    .bind(id)
    .fetch_optional(&mut *op)
    .await?;
    let introuvable = || ErreurApi::introuvable("Remise introuvable.");
    let (statut, demandeur, eleve, annee_id) = verrou.ok_or_else(introuvable)?;
    if !perimetre
        .couvre_eleve(&mut op, acteur.tenant_id(), eleve)
        .await?
    {
        return Err(introuvable());
    }
    if statut != "pending" {
        return Err(ErreurApi::conflit(
            "DISCOUNT_ALREADY_DECIDED",
            "Cette remise a déjà été décidée.",
        ));
    }
    if demandeur == acteur.user_id() {
        return Err(ErreurApi::regle(
            "SELF_APPROVAL_FORBIDDEN",
            "Vous avez demandé cette remise : une autre personne doit la décider.",
        ));
    }
    annee(&mut op, Some(annee_id)).await?.exiger_ouverte()?;
    sqlx::query(
        "UPDATE discounts
            SET status = $3, decided_by = $4, decided_at = now(), decision_note = $5,
                updated_at = now()
          WHERE tenant_id = $1 AND id = $2",
    )
    .bind(acteur.tenant_id())
    .bind(id)
    .bind(if accord { "approved" } else { "rejected" })
    .bind(acteur.user_id())
    .bind(Some(note).filter(|note| !note.is_empty()))
    .execute(&mut *op)
    .await?;
    let remise = charger(&mut op, id).await?;
    op.auditer(
        if accord {
            "discount.approved"
        } else {
            "discount.rejected"
        },
        "discount",
        Some(id),
        Some(&json!({ "status": statut })),
        Some(&remise.audit()),
    )
    .await?;
    op.notifier(
        &[demandeur],
        &Notification {
            type_code: "discount.decided",
            titre: if accord { "Remise approuvée" } else { "Remise refusée" },
            corps: if accord {
                "Votre demande de remise a été approuvée. Elle s'appliquera aux prochaines factures."
            } else {
                "Votre demande de remise a été refusée."
            },
            lien: Some("/finances/remises"),
            donnees: json!({ "discount_id": id }),
        },
    )
    .await?;
    prevenir_la_famille(&mut op, id, eleve, accord).await?;
    let corps = en_json(&mut op, std::slice::from_ref(&remise), false)
        .await?
        .remove(0);
    op.valider().await?;
    Ok(Json(corps).into_response())
}

/// L'avis dit seulement que l'école a décidé : le montant, le motif et son mot se
/// lisent dans l'application.
async fn prevenir_la_famille(
    op: &mut Operation<'_>,
    remise: Uuid,
    eleve: Uuid,
    accord: bool,
) -> Result<(), ErreurApi> {
    let tenant_id = op.acteur.tenant_id();
    let tuteurs: Vec<Uuid> = comptes_des_tuteurs(&mut *op, tenant_id, &[eleve])
        .await?
        .into_iter()
        .map(|(compte, _)| compte)
        .collect();
    op.notifier(
        &tuteurs,
        &Notification {
            // Le domaine `invoice` ouvre les paiements dans les applications.
            type_code: "invoice.discount",
            titre: if accord {
                "Remise accordée"
            } else {
                "Remise refusée"
            },
            corps: if accord {
                "L'école accorde une remise sur les frais de votre enfant. Ouvrez l'application \
                 pour voir laquelle."
            } else {
                "L'école n'accorde pas la remise demandée pour votre enfant. Ouvrez l'application \
                 pour lire sa réponse."
            },
            lien: Some(&format!("/famille/{eleve}?onglet=paiements")),
            donnees: json!({ "discount_id": remise, "student_id": eleve }),
        },
    )
    .await?;
    Ok(())
}
