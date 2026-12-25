//! Soldes et échéances (US-13-07). Le solde se lit sur les factures émises :
//! facturé − avoirs − payé. USD et CDF restent séparés, aucune somme ne les
//! mélange.

use std::collections::HashMap;

use axum::Json;
use axum::extract::{Path, Query, State};
use axum::response::IntoResponse;
use chrono::{DateTime, NaiveDate, Utc};
use kernel::Devise;
use kernel::texte::normaliser;
use serde::{Deserialize, Serialize};
use serde_json::{Value, json};
use socle::{Acteur, AppState, ErreurApi, Pagination, Resultat, page};
use uuid::Uuid;

use crate::commun::{Auteurs, TotauxDevise, annee, aujourdhui, nom_personne, vue_familiale};
use crate::{factures, taux};

/// Factures émises de l'année `$3`, avec leur retard au jour `$2`, limitées au
/// périmètre (`$4` complet, `$5` classes, `$6` élèves).
macro_rules! factures_dues {
    () => {
        "WITH dues AS (
             SELECT i.id, i.student_id, i.currency, i.total_minor, i.paid_minor, i.credited_minor,
                    CASE WHEN i.status IN ('issued', 'partially_paid')
                         THEN i.balance_minor ELSE 0 END AS solde,
                    coalesce(r.montant, 0)::bigint AS retard, r.plus_ancienne
             FROM invoices i
             JOIN enrollments e ON e.tenant_id = i.tenant_id AND e.id = i.enrollment_id
             LEFT JOIN LATERAL (
                 SELECT sum(x.amount_minor - x.paid_minor) AS montant,
                        min(x.due_date) AS plus_ancienne
                 FROM echeances_en_vigueur x
                 WHERE i.status IN ('issued', 'partially_paid') AND x.tenant_id = i.tenant_id
                   AND x.invoice_id = i.id AND x.paid_minor < x.amount_minor AND x.due_date < $2
             ) r ON true
             WHERE i.tenant_id = $1 AND i.academic_year_id = $3
               AND i.status NOT IN ('draft', 'void')
               AND ($4 OR e.class_id = ANY($5) OR i.student_id = ANY($6))) "
    };
}

#[derive(Debug, Deserialize)]
pub struct Filtres {
    year_id: Option<Uuid>,
    class_id: Option<Uuid>,
    #[serde(default)]
    overdue: bool,
    q: Option<String>,
}

#[derive(Debug, sqlx::FromRow)]
struct LigneSolde {
    student_id: Uuid,
    matricule: String,
    eleve: String,
    classe_id: Option<Uuid>,
    classe: Option<String>,
    plus_ancienne: Option<NaiveDate>,
    total: i64,
}

/// Totaux d'une devise, avoirs compris.
#[derive(Debug, Serialize, sqlx::FromRow)]
struct Totaux {
    #[sqlx(flatten)]
    #[serde(flatten)]
    devise: TotauxDevise,
    credited_minor: i64,
}

#[derive(Debug, sqlx::FromRow)]
struct TotauxEleve {
    student_id: Uuid,
    #[sqlx(flatten)]
    totaux: Totaux,
}

/// Élèves dont un solde reste ouvert, les plus en retard d'abord.
pub async fn lister(
    acteur: Acteur,
    State(etat): State<AppState>,
    Query(filtres): Query<Filtres>,
    Query(pagination): Query<Pagination>,
) -> Resultat {
    let mut op = acteur.ouvrir(&etat, "invoice.read").await?;
    let perimetre = op.perimetre("invoice.read").await?;
    let annee = annee(&mut op, filtres.year_id).await?;
    let jour = aujourdhui(&mut op).await?;
    let classes = perimetre.classes_visibles();
    let recherche = filtres
        .q
        .as_deref()
        .map(normaliser)
        .filter(|texte| !texte.is_empty());
    let lignes: Vec<LigneSolde> = sqlx::query_as(concat!(
        factures_dues!(),
        "SELECT d.student_id, s.matricule, ",
        nom_personne!(),
        " AS eleve, c.id AS classe_id, c.display_name AS classe,
            min(d.plus_ancienne) AS plus_ancienne, count(*) OVER () AS total
         FROM dues d
         JOIN students s ON s.tenant_id = $1 AND s.id = d.student_id
         JOIN persons p ON p.tenant_id = s.tenant_id AND p.id = s.person_id
         LEFT JOIN enrollments a ON a.tenant_id = $1 AND a.student_id = d.student_id
              AND a.academic_year_id = $3 AND a.status = 'active'
         LEFT JOIN classes c ON c.tenant_id = a.tenant_id AND c.id = a.class_id
         WHERE ($7::uuid IS NULL OR c.id = $7)
           AND ($8::text IS NULL OR strpos(p.search_name, $8) > 0
                OR strpos(lower(s.matricule), $8) > 0)
         GROUP BY d.student_id, s.matricule, p.last_name, p.middle_name, p.first_name,
                  p.search_name, c.id, c.display_name
         HAVING sum(d.solde) > 0 AND (NOT $9 OR sum(d.retard) > 0)
         ORDER BY min(d.plus_ancienne) NULLS LAST, p.search_name, d.student_id
         LIMIT $10 OFFSET $11"
    ))
    .bind(acteur.tenant_id())
    .bind(jour)
    .bind(annee.id)
    .bind(perimetre.complet)
    .bind(&classes)
    .bind(&perimetre.eleves)
    .bind(filtres.class_id)
    .bind(&recherche)
    .bind(filtres.overdue)
    .bind(pagination.limite())
    .bind(pagination.decalage())
    .fetch_all(&mut *op)
    .await?;
    let eleves: Vec<Uuid> = lignes.iter().map(|ligne| ligne.student_id).collect();
    let totaux: Vec<TotauxEleve> = sqlx::query_as(concat!(
        factures_dues!(),
        "SELECT student_id, currency, sum(total_minor)::bigint AS invoiced_minor,
                sum(credited_minor)::bigint AS credited_minor,
                sum(paid_minor)::bigint AS paid_minor, sum(solde)::bigint AS balance_minor,
                sum(retard)::bigint AS overdue_minor
         FROM dues WHERE student_id = ANY($7)
         GROUP BY student_id, currency ORDER BY student_id, currency DESC"
    ))
    .bind(acteur.tenant_id())
    .bind(jour)
    .bind(annee.id)
    .bind(perimetre.complet)
    .bind(&classes)
    .bind(&perimetre.eleves)
    .bind(&eleves)
    .fetch_all(&mut *op)
    .await?;
    op.valider().await?;
    let mut par_eleve: HashMap<Uuid, Vec<Totaux>> = HashMap::new();
    for ligne in totaux {
        par_eleve
            .entry(ligne.student_id)
            .or_default()
            .push(ligne.totaux);
    }
    let items = lignes
        .iter()
        .map(|ligne| {
            json!({
                "student": {
                    "id": ligne.student_id, "matricule": ligne.matricule,
                    "display_name": ligne.eleve,
                },
                "class": ligne.classe_id.map(|id| json!({ "id": id, "display_name": ligne.classe })),
                "oldest_due_date": ligne.plus_ancienne,
                "currency_totals": par_eleve.get(&ligne.student_id),
            })
        })
        .collect::<Vec<Value>>();
    let total = lignes.first().map_or(0, |ligne| ligne.total);
    Ok(Json(page(items, total, &pagination)).into_response())
}

#[derive(Debug, Deserialize)]
pub struct FiltreAnnee {
    year_id: Option<Uuid>,
}

/// Relevé d'un élève : totaux, factures émises et crédits disponibles.
pub async fn eleve(
    acteur: Acteur,
    State(etat): State<AppState>,
    Path(eleve): Path<Uuid>,
    Query(filtre): Query<FiltreAnnee>,
) -> Resultat {
    let mut op = acteur.ouvrir(&etat, "invoice.read").await?;
    let perimetre = op.perimetre("invoice.read").await?;
    let introuvable = || ErreurApi::introuvable("Élève introuvable.");
    let annee = annee(&mut op, filtre.year_id).await?;
    let identite: Option<(String, String, Option<Uuid>, Option<String>)> = sqlx::query_as(concat!(
        "SELECT s.matricule, ",
        nom_personne!(),
        ", c.id, c.display_name
         FROM students s
         JOIN persons p ON p.tenant_id = s.tenant_id AND p.id = s.person_id
         LEFT JOIN enrollments a ON a.tenant_id = s.tenant_id AND a.student_id = s.id
              AND a.academic_year_id = $3 AND a.status = 'active'
         LEFT JOIN classes c ON c.tenant_id = a.tenant_id AND c.id = a.class_id
         WHERE s.tenant_id = $1 AND s.id = $2"
    ))
    .bind(acteur.tenant_id())
    .bind(eleve)
    .bind(annee.id)
    .fetch_optional(&mut *op)
    .await?;
    let (matricule, nom, classe_id, classe) = identite.ok_or_else(introuvable)?;
    if !perimetre
        .couvre_eleve(&mut op, acteur.tenant_id(), eleve)
        .await?
    {
        return Err(introuvable());
    }
    let jour = aujourdhui(&mut op).await?;
    let totaux: Vec<Totaux> = sqlx::query_as(concat!(
        factures_dues!(),
        "SELECT currency, sum(total_minor)::bigint AS invoiced_minor,
                sum(credited_minor)::bigint AS credited_minor,
                sum(paid_minor)::bigint AS paid_minor, sum(solde)::bigint AS balance_minor,
                sum(retard)::bigint AS overdue_minor
         FROM dues WHERE student_id = $7 GROUP BY currency ORDER BY currency DESC"
    ))
    .bind(acteur.tenant_id())
    .bind(jour)
    .bind(annee.id)
    .bind(perimetre.complet)
    .bind(perimetre.classes_visibles())
    .bind(&perimetre.eleves)
    .bind(eleve)
    .fetch_all(&mut *op)
    .await?;
    let factures = factures::emises_d_un_eleve(&mut op, &perimetre, eleve, annee.id, jour).await?;
    let credits: Vec<(String, i64)> = sqlx::query_as(
        "SELECT currency, sum(remaining_minor)::bigint FROM student_credits
         WHERE tenant_id = $1 AND student_id = $2 AND status = 'available' AND remaining_minor > 0
         GROUP BY currency ORDER BY currency DESC",
    )
    .bind(acteur.tenant_id())
    .bind(eleve)
    .fetch_all(&mut *op)
    .await?;
    op.valider().await?;
    Ok(Json(json!({
        "student": { "id": eleve, "matricule": matricule, "display_name": nom },
        "class": classe_id.map(|id| json!({ "id": id, "display_name": classe })),
        "year": annee.json(),
        "currency_totals": totaux,
        "invoices": factures,
        "credits": credits.iter().map(|(devise, reste)| json!({
            "currency": devise, "remaining_minor": reste,
        })).collect::<Vec<_>>(),
    }))
    .into_response())
}

#[derive(Debug, sqlx::FromRow)]
struct Synthese {
    #[sqlx(flatten)]
    totaux: Totaux,
    open_invoices: i64,
    overdue_invoices: i64,
}

/// Opération récente. Les factures émises ensemble forment une seule ligne.
#[derive(Debug, sqlx::FromRow)]
struct Mouvement {
    kind: String,
    id: Uuid,
    number: Option<String>,
    nombre: i64,
    eleve: Option<String>,
    classe: Option<String>,
    amount_minor: i64,
    currency: String,
    occurred_at: DateTime<Utc>,
    auteur: Option<Uuid>,
}

/// Vue d'ensemble du comptable : à encaisser, en retard, taux en vigueur,
/// décisions en attente et dernières opérations.
pub async fn synthese(
    acteur: Acteur,
    State(etat): State<AppState>,
    Query(filtre): Query<FiltreAnnee>,
) -> Resultat {
    let mut op = acteur.ouvrir(&etat, "invoice.read").await?;
    let perimetre = op.perimetre("invoice.read").await?;
    let familiale = vue_familiale(&perimetre);
    let annee = annee(&mut op, filtre.year_id).await?;
    let jour = aujourdhui(&mut op).await?;
    let classes = perimetre.classes_visibles();
    let lignes: Vec<Synthese> = sqlx::query_as(concat!(
        factures_dues!(),
        "SELECT currency, sum(total_minor)::bigint AS invoiced_minor,
                sum(credited_minor)::bigint AS credited_minor,
                sum(paid_minor)::bigint AS paid_minor, sum(solde)::bigint AS balance_minor,
                sum(retard)::bigint AS overdue_minor,
                count(*) FILTER (WHERE solde > 0) AS open_invoices,
                count(*) FILTER (WHERE retard > 0) AS overdue_invoices
         FROM dues GROUP BY currency ORDER BY currency DESC"
    ))
    .bind(acteur.tenant_id())
    .bind(jour)
    .bind(annee.id)
    .bind(perimetre.complet)
    .bind(&classes)
    .bind(&perimetre.eleves)
    .fetch_all(&mut *op)
    .await?;
    // Un élève en retard dans les deux devises ne compte qu'une fois.
    let retardataires: i64 = sqlx::query_scalar(concat!(
        factures_dues!(),
        "SELECT count(DISTINCT student_id) FROM dues WHERE retard > 0"
    ))
    .bind(acteur.tenant_id())
    .bind(jour)
    .bind(annee.id)
    .bind(perimetre.complet)
    .bind(&classes)
    .bind(&perimetre.eleves)
    .fetch_one(&mut *op)
    .await?;
    // Les paiements suivent leur propre permission, qui peut venir d'un autre rôle.
    let paiements = op.perimetre("payment.read").await?;
    let mouvements: Vec<Mouvement> = sqlx::query_as(concat!(
        "SELECT m.kind, m.id, m.number, m.nombre, CASE WHEN m.eleve_id IS NOT NULL THEN ",
        nom_personne!(),
        " END AS eleve, m.classe, m.amount_minor, m.currency, m.occurred_at, m.auteur
         FROM (
             (SELECT 'invoice_issued' AS kind, (array_agg(i.id ORDER BY i.number))[1] AS id,
                     min(i.number) AS number, count(*) AS nombre,
                     CASE WHEN count(*) = 1 THEN (array_agg(i.student_id))[1] END AS eleve_id,
                     CASE WHEN count(DISTINCT c.id) = 1 THEN min(c.display_name) END AS classe,
                     sum(i.total_minor)::bigint AS amount_minor, i.currency,
                     greatest(i.created_at, i.issue_date::timestamptz) AS occurred_at,
                     i.issued_by AS auteur
              FROM invoices i
              JOIN enrollments e ON e.tenant_id = i.tenant_id AND e.id = i.enrollment_id
              JOIN classes c ON c.tenant_id = e.tenant_id AND c.id = e.class_id
              WHERE i.tenant_id = $1 AND i.academic_year_id = $2 AND i.number IS NOT NULL
                AND ($3 OR e.class_id = ANY($4) OR i.student_id = ANY($5))
              GROUP BY i.created_at, i.issue_date, i.issued_by, i.currency
              ORDER BY occurred_at DESC LIMIT 10)
             UNION ALL
             (SELECT 'invoice_voided', i.id, i.number, 1, i.student_id, c.display_name,
                     i.total_minor, i.currency, i.voided_at, i.voided_by
              FROM invoices i
              JOIN enrollments e ON e.tenant_id = i.tenant_id AND e.id = i.enrollment_id
              JOIN classes c ON c.tenant_id = e.tenant_id AND c.id = e.class_id
              WHERE i.tenant_id = $1 AND i.academic_year_id = $2 AND i.status = 'void'
                AND i.number IS NOT NULL
                AND ($3 OR e.class_id = ANY($4) OR i.student_id = ANY($5))
              ORDER BY i.voided_at DESC LIMIT 10)
             UNION ALL
             (SELECT CASE q.status WHEN 'reversed' THEN 'payment_reversed'
                                   ELSE 'payment_recorded' END,
                     q.id, q.number, 1, q.student_id, c.display_name, q.amount_minor, q.currency,
                     coalesce(q.reversed_at, q.paid_at), coalesce(q.reversed_by, q.cashier_user_id)
              FROM payments q
              LEFT JOIN enrollments e ON e.tenant_id = q.tenant_id AND e.student_id = q.student_id
                   AND e.academic_year_id = q.academic_year_id AND e.status = 'active'
              LEFT JOIN classes c ON c.tenant_id = e.tenant_id AND c.id = e.class_id
              WHERE q.tenant_id = $1 AND q.academic_year_id = $2
                AND ($6 OR e.class_id = ANY($7) OR q.student_id = ANY($8))
              ORDER BY coalesce(q.reversed_at, q.paid_at) DESC LIMIT 10)) m
         LEFT JOIN students s ON s.tenant_id = $1 AND s.id = m.eleve_id
         LEFT JOIN persons p ON p.tenant_id = s.tenant_id AND p.id = s.person_id
         ORDER BY m.occurred_at DESC, m.id DESC LIMIT 10"
    ))
    .bind(acteur.tenant_id())
    .bind(annee.id)
    .bind(perimetre.complet)
    .bind(&classes)
    .bind(&perimetre.eleves)
    .bind(paiements.complet)
    .bind(paiements.classes_visibles())
    .bind(&paiements.eleves)
    .fetch_all(&mut *op)
    .await?;
    let auteurs = if familiale {
        Auteurs::masques()
    } else {
        Auteurs::charger(&mut op, mouvements.iter().map(|m| m.auteur)).await?
    };
    // Tâches internes à l'école : sans objet pour une famille.
    let en_attente = if familiale {
        Value::Null
    } else {
        let (brouillons, remises, taux): (i64, i64, i64) = sqlx::query_as(
            "SELECT (SELECT count(*) FROM invoices i
                       JOIN enrollments e ON e.tenant_id = i.tenant_id AND e.id = i.enrollment_id
                      WHERE i.tenant_id = $1 AND i.academic_year_id = $2 AND i.status = 'draft'
                        AND ($3 OR e.class_id = ANY($4))),
                    (SELECT count(*) FROM discounts d
                      WHERE d.tenant_id = $1 AND d.academic_year_id = $2 AND d.status = 'pending'
                        AND ($3 OR EXISTS (SELECT 1 FROM enrollments e
                              WHERE e.tenant_id = d.tenant_id AND e.student_id = d.student_id
                                AND e.status = 'active' AND e.class_id = ANY($4)))),
                    (SELECT count(*) FROM exchange_rates WHERE tenant_id = $1 AND status = 'draft')",
        )
        .bind(acteur.tenant_id())
        .bind(annee.id)
        .bind(perimetre.complet)
        .bind(&classes)
        .fetch_one(&mut *op)
        .await?;
        json!({ "draft_invoices": brouillons, "pending_discounts": remises, "draft_rates": taux })
    };
    let actuel = taux::en_vigueur(&mut op, Devise::Usd, Devise::Cdf).await?;
    op.valider().await?;
    Ok(Json(json!({
        "year": annee.json(),
        "date": jour,
        "currency_totals": lignes.iter().map(|ligne| json!({
            "currency": ligne.totaux.devise.currency,
            "invoiced_minor": ligne.totaux.devise.invoiced_minor,
            "credited_minor": ligne.totaux.credited_minor,
            "paid_minor": ligne.totaux.devise.paid_minor,
            "balance_minor": ligne.totaux.devise.balance_minor,
            "overdue_minor": ligne.totaux.devise.overdue_minor,
            "open_invoices": ligne.open_invoices,
            "overdue_invoices": ligne.overdue_invoices,
        })).collect::<Vec<_>>(),
        "overdue_students": retardataires,
        "current_rate": actuel.map(|taux| taux.json_en_vigueur()),
        "pending": en_attente,
        "recent": mouvements.iter().map(|m| json!({
            "kind": m.kind, "id": m.id, "number": m.number, "count": m.nombre,
            "student_name": m.eleve, "class_name": m.classe, "amount_minor": m.amount_minor, "currency": m.currency,
            "occurred_at": m.occurred_at, "actor": auteurs.json(m.auteur),
        })).collect::<Vec<_>>(),
    }))
    .into_response())
}
