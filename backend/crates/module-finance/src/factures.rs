//! Lecture, émission et annulation des factures (US-13-02, US-13-07).

use axum::Json;
use axum::extract::{Path, Query, State};
use axum::http::HeaderMap;
use axum::response::IntoResponse;
use chrono::{DateTime, NaiveDate, Utc};
use kernel::texte::normaliser;
use serde::Deserialize;
use serde_json::{Value, json};
use socle::mfa::exiger_confirmation;
use socle::{Acteur, AppState, Corps, ErreurApi, Operation, Pagination, Perimetre, Resultat, page};
use uuid::Uuid;

use crate::commun::{
    Auteurs, annee, aujourdhui, exiger_annee_ouverte, nom_personne, texte, vue_familiale,
};
use crate::echeanciers::Echeancier;
use crate::facturation::emettre;
use crate::{avoirs, echeanciers, relances};

/// Brouillons émis d'un coup : au-delà, l'école procède classe par classe.
const BROUILLONS_MAX: usize = 200;

#[derive(Debug, sqlx::FromRow)]
pub struct Facture {
    id: Uuid,
    number: Option<String>,
    student_id: Uuid,
    matricule: String,
    eleve: String,
    classe_id: Uuid,
    classe: String,
    academic_year_id: Uuid,
    annee: String,
    annee_statut: String,
    issue_date: Option<NaiveDate>,
    due_date: Option<NaiveDate>,
    currency: String,
    subtotal_minor: i64,
    discount_minor: i64,
    total_minor: i64,
    paid_minor: i64,
    credited_minor: i64,
    balance_minor: i64,
    status: String,
    void_reason: Option<String>,
    voided_at: Option<DateTime<Utc>>,
    voided_by: Option<Uuid>,
    issued_by: Option<Uuid>,
    created_by: Uuid,
    created_at: DateTime<Utc>,
    version: i64,
    overdue_minor: i64,
    next_due_date: Option<NaiveDate>,
}

impl Facture {
    pub fn json(&self) -> Value {
        json!({
            "id": self.id,
            "number": self.number,
            "student": {
                "id": self.student_id, "matricule": self.matricule, "display_name": self.eleve,
            },
            "class": { "id": self.classe_id, "display_name": self.classe },
            "year": {
                "id": self.academic_year_id, "name": self.annee, "status": self.annee_statut,
            },
            "issue_date": self.issue_date,
            "due_date": self.due_date,
            "next_due_date": self.next_due_date,
            "currency": self.currency,
            "subtotal_minor": self.subtotal_minor,
            "discount_minor": self.discount_minor,
            "total_minor": self.total_minor,
            "paid_minor": self.paid_minor,
            "credited_minor": self.credited_minor,
            "balance_minor": self.balance_minor,
            "overdue_minor": self.overdue_minor,
            "overdue": self.overdue_minor > 0,
            "status": self.status,
            "void_reason": self.void_reason,
            "voided_at": self.voided_at,
            "created_at": self.created_at,
            "version": self.version,
        })
    }
}

/// Tables, retard compris. Le retard se lit sur les échéances en vigueur : une
/// facture en plusieurs tranches est en retard dès qu'une tranche passée n'est
/// pas soldée. Le statut se lit dans la sous-requête : une facture soldée, le cas
/// le plus fréquent, n'ouvre pas la vue. `$2` est la date du jour de
/// l'établissement.
macro_rules! source_factures {
    () => {
        " FROM invoices i
          JOIN enrollments e ON e.tenant_id = i.tenant_id AND e.id = i.enrollment_id
          JOIN classes c ON c.tenant_id = e.tenant_id AND c.id = e.class_id
          JOIN students s ON s.tenant_id = i.tenant_id AND s.id = i.student_id
          JOIN persons p ON p.tenant_id = s.tenant_id AND p.id = s.person_id
          JOIN academic_years y ON y.tenant_id = i.tenant_id AND y.id = i.academic_year_id
          LEFT JOIN LATERAL (
              SELECT coalesce(sum(x.amount_minor - x.paid_minor)
                              FILTER (WHERE x.due_date < $2), 0)::bigint AS montant,
                     min(x.due_date) AS prochaine, max(x.due_date) AS derniere
              FROM echeances_en_vigueur x
              WHERE i.status IN ('issued', 'partially_paid') AND x.tenant_id = i.tenant_id
                AND x.invoice_id = i.id AND x.paid_minor < x.amount_minor) r ON true "
    };
}

/// `$3` complet, `$4` classes, `$5` élèves : une famille ne voit que les
/// factures émises de ses enfants.
macro_rules! filtre_perimetre {
    () => {
        " i.tenant_id = $1
          AND ($3 OR e.class_id = ANY($4) OR (i.student_id = ANY($5) AND i.number IS NOT NULL)) "
    };
}

macro_rules! selection_factures {
    ($suite:expr) => {
        concat!(
            "SELECT i.id, i.number, i.student_id, s.matricule, ",
            nom_personne!(),
            " AS eleve, c.id AS classe_id, c.display_name AS classe, i.academic_year_id,
                y.name AS annee, y.status AS annee_statut, i.issue_date,
                coalesce(r.derniere, (
                    SELECT max(t.due_date) FROM payment_plans q
                    JOIN payment_plan_installments t ON t.tenant_id = q.tenant_id AND t.plan_id = q.id
                    WHERE q.tenant_id = i.tenant_id AND q.invoice_id = i.id AND q.ended_at IS NULL),
                    i.due_date) AS due_date,
                i.currency, i.subtotal_minor,
                i.discount_minor, i.total_minor, i.paid_minor, i.credited_minor,
                i.balance_minor, i.status,
                i.void_reason, i.voided_at, i.voided_by, i.issued_by, i.created_by, i.created_at,
                i.version, coalesce(r.montant, 0)::bigint AS overdue_minor,
                r.prochaine AS next_due_date",
            source_factures!(),
            " WHERE ",
            filtre_perimetre!(),
            $suite
        )
    };
}

macro_rules! filtres_liste {
    () => {
        " AND ($6::uuid IS NULL OR i.academic_year_id = $6)
          AND ($7::uuid IS NULL OR i.student_id = $7)
          AND ($8::uuid IS NULL OR e.class_id = $8)
          AND ($9::text IS NULL OR i.status = $9)
          AND (NOT $10 OR r.montant > 0)
          AND ($11::text IS NULL OR strpos(p.search_name, nullif($11, '')) > 0
               OR strpos(lower(s.matricule), nullif($11, '')) > 0
               OR strpos(lower(i.number), $12) > 0)
          AND ($13::text IS NULL OR i.currency = $13) "
    };
}

#[derive(Debug, Deserialize)]
pub struct Filtres {
    year_id: Option<Uuid>,
    student_id: Option<Uuid>,
    class_id: Option<Uuid>,
    status: Option<String>,
    #[serde(default)]
    overdue: bool,
    currency: Option<String>,
    q: Option<String>,
    sort: Option<String>,
}

#[derive(Debug, sqlx::FromRow)]
struct TotalListe {
    currency: String,
    nombre: i64,
    total_minor: i64,
    credited_minor: i64,
    balance_minor: i64,
    overdue_minor: i64,
}

pub async fn lister(
    acteur: Acteur,
    State(etat): State<AppState>,
    Query(filtres): Query<Filtres>,
    Query(pagination): Query<Pagination>,
) -> Resultat {
    let mut op = acteur.ouvrir(&etat, "invoice.read").await?;
    let perimetre = op.perimetre("invoice.read").await?;
    // Le dossier d'un élève couvre toutes ses années ; une liste, l'année.
    let annee_id = match (filtres.year_id, filtres.student_id) {
        (None, Some(_)) => None,
        (demandee, _) => Some(annee(&mut op, demandee).await?.id),
    };
    let jour = aujourdhui(&mut op).await?;
    let classes = perimetre.classes_visibles();
    let brut = filtres
        .q
        .as_deref()
        .map(str::trim)
        .filter(|q| !q.is_empty());
    let recherche = brut.map(normaliser);
    // Un numéro contient des tirets, que la recherche de noms efface.
    let numero = brut.map(str::to_lowercase);
    macro_rules! lier {
        ($requete:expr) => {
            $requete
                .bind(acteur.tenant_id())
                .bind(jour)
                .bind(perimetre.complet)
                .bind(&classes)
                .bind(&perimetre.eleves)
                .bind(annee_id)
                .bind(filtres.student_id)
                .bind(filtres.class_id)
                .bind(&filtres.status)
                .bind(filtres.overdue)
                .bind(&recherche)
                .bind(&numero)
                .bind(&filtres.currency)
        };
    }
    let totaux: Vec<TotalListe> = lier!(sqlx::query_as(concat!(
        "SELECT i.currency, count(*) AS nombre,
                coalesce(sum(i.total_minor) FILTER (WHERE i.status <> 'void'), 0)::bigint AS total_minor,
                sum(i.credited_minor)::bigint AS credited_minor,
                coalesce(sum(i.balance_minor)
                         FILTER (WHERE i.status IN ('issued', 'partially_paid')), 0)::bigint AS balance_minor,
                coalesce(sum(r.montant), 0)::bigint AS overdue_minor",
        source_factures!(),
        " WHERE ",
        filtre_perimetre!(),
        filtres_liste!(),
        " GROUP BY i.currency ORDER BY i.currency DESC"
    )))
    .fetch_all(&mut *op)
    .await?;
    let factures: Vec<Facture> = lier!(sqlx::query_as(selection_factures!(concat!(
        filtres_liste!(),
        // Deux devises ne se comparent pas : les montants se rangent dans la leur.
        " ORDER BY
            CASE WHEN $16 IN ('total', 'balance', '-total', '-balance') THEN i.currency END DESC,
            CASE $16 WHEN 'total' THEN i.total_minor WHEN 'balance' THEN i.balance_minor END ASC,
            CASE $16 WHEN '-total' THEN i.total_minor WHEN '-balance' THEN i.balance_minor END DESC,
            CASE $16 WHEN 'student' THEN p.search_name WHEN 'class' THEN c.display_name
                     WHEN 'number' THEN i.number END ASC NULLS LAST,
            CASE $16 WHEN '-student' THEN p.search_name WHEN '-class' THEN c.display_name
                     WHEN '-number' THEN i.number END DESC NULLS LAST,
            CASE WHEN $16 = 'due' THEN r.prochaine END ASC NULLS LAST,
            CASE WHEN $16 = '-due' THEN r.prochaine END DESC NULLS LAST,
            i.issue_date DESC NULLS FIRST, i.number DESC, p.search_name, i.id
          LIMIT $14 OFFSET $15"
    ))))
    .bind(pagination.limite())
    .bind(pagination.decalage())
    .bind(filtres.sort.as_deref().unwrap_or_default())
    .fetch_all(&mut *op)
    .await?;
    op.valider().await?;
    let items = factures.iter().map(Facture::json).collect();
    let mut corps = page::<Value>(items, totaux.iter().map(|t| t.nombre).sum(), &pagination);
    corps["totals"] = totaux
        .iter()
        .map(|t| {
            json!({
                "currency": t.currency, "invoice_count": t.nombre, "total_minor": t.total_minor,
                "credited_minor": t.credited_minor, "balance_minor": t.balance_minor,
                "overdue_minor": t.overdue_minor,
            })
        })
        .collect();
    Ok(Json(corps).into_response())
}

/// Factures émises d'un élève, pour son relevé de compte.
pub async fn emises_d_un_eleve(
    op: &mut Operation<'_>,
    perimetre: &Perimetre,
    eleve: Uuid,
    annee_id: Uuid,
    jour: NaiveDate,
) -> Result<Vec<Value>, ErreurApi> {
    let tenant_id = op.acteur.tenant_id();
    let factures: Vec<Facture> = sqlx::query_as(selection_factures!(
        " AND i.student_id = $6 AND i.academic_year_id = $7 AND i.status NOT IN ('draft', 'void')
          ORDER BY i.issue_date, i.number"
    ))
    .bind(tenant_id)
    .bind(jour)
    .bind(perimetre.complet)
    .bind(perimetre.classes_visibles())
    .bind(&perimetre.eleves)
    .bind(eleve)
    .bind(annee_id)
    .fetch_all(&mut **op)
    .await?;
    Ok(factures.iter().map(Facture::json).collect())
}

async fn charger(
    op: &mut Operation<'_>,
    id: Uuid,
    perimetre: &Perimetre,
    jour: NaiveDate,
) -> Result<Facture, ErreurApi> {
    let tenant_id = op.acteur.tenant_id();
    sqlx::query_as(selection_factures!(" AND i.id = $6"))
        .bind(tenant_id)
        .bind(jour)
        .bind(perimetre.complet)
        .bind(perimetre.classes_visibles())
        .bind(&perimetre.eleves)
        .bind(id)
        .fetch_optional(&mut **op)
        .await?
        .ok_or_else(|| ErreurApi::introuvable("Facture introuvable."))
}

#[derive(Debug, sqlx::FromRow)]
struct LigneFacture {
    id: Uuid,
    fee_id: Option<Uuid>,
    description: String,
    quantity: i32,
    unit_amount_minor: i64,
    discount_minor: i64,
    total_minor: i64,
    due_date: Option<NaiveDate>,
}

#[derive(Debug, sqlx::FromRow)]
struct RemiseLigne {
    invoice_line_id: Uuid,
    discount_id: Uuid,
    amount_minor: i64,
    nature: String,
    reason: String,
    percentage: Option<rust_decimal::Decimal>,
}

#[derive(Debug, sqlx::FromRow)]
struct Encaissement {
    payment_id: Uuid,
    number: String,
    paid_at: DateTime<Utc>,
    methode: String,
    amount_invoice_minor: i64,
    amount_payment_minor: i64,
    currency: String,
    taux: Option<rust_decimal::Decimal>,
    reversed_at: Option<DateTime<Utc>>,
}

/// Facture complète : lignes, échéances, encaissements affectés et avoirs.
pub async fn detail(
    op: &mut Operation<'_>,
    id: Uuid,
    perimetre: &Perimetre,
    jour: NaiveDate,
) -> Result<Value, ErreurApi> {
    let facture = charger(op, id, perimetre, jour).await?;
    let familiale = vue_familiale(perimetre);
    let tenant_id = op.acteur.tenant_id();
    // Identifiants v7 : leur ordre est celui de la création.
    let lignes: Vec<LigneFacture> = sqlx::query_as(
        "SELECT id, fee_id, description, quantity, unit_amount_minor, discount_minor, total_minor,
                due_date
         FROM invoice_lines WHERE tenant_id = $1 AND invoice_id = $2 ORDER BY id",
    )
    .bind(tenant_id)
    .bind(id)
    .fetch_all(&mut **op)
    .await?;
    let remises: Vec<RemiseLigne> = sqlx::query_as(
        "SELECT a.invoice_line_id, a.discount_id, a.amount_minor, d.nature, d.reason, d.percentage
         FROM invoice_line_discounts a
         JOIN discounts d ON d.tenant_id = a.tenant_id AND d.id = a.discount_id
         WHERE a.tenant_id = $1 AND a.invoice_id = $2 ORDER BY d.decided_at, d.id",
    )
    .bind(tenant_id)
    .bind(id)
    .fetch_all(&mut **op)
    .await?;
    let echeances: Vec<(i32, String, NaiveDate, i64, i64)> = sqlx::query_as(
        "SELECT sequence, label, due_date, amount_minor, paid_minor FROM echeances_en_vigueur
         WHERE tenant_id = $1 AND invoice_id = $2 ORDER BY sequence",
    )
    .bind(tenant_id)
    .bind(id)
    .fetch_all(&mut **op)
    .await?;
    // Une affectation qu'un avoir ou un remboursement a remplacée n'est pas un
    // paiement annulé : seul un paiement annulé garde sa ligne et sa date.
    let paiements = op.perimetre("payment.read").await?;
    let encaissements: Vec<Encaissement> = if paiements.couvre_classe(facture.classe_id)
        || paiements.eleves.contains(&facture.student_id)
    {
        sqlx::query_as(
            "SELECT a.payment_id, p.number, p.paid_at, m.name AS methode, a.amount_invoice_minor,
                    a.amount_payment_minor, p.currency, x.rate AS taux, a.reversed_at
             FROM payment_allocations a
             JOIN payments p ON p.tenant_id = a.tenant_id AND p.id = a.payment_id
             JOIN payment_methods m ON m.tenant_id = p.tenant_id AND m.id = p.payment_method_id
             LEFT JOIN exchange_rates x ON x.tenant_id = a.tenant_id AND x.id = a.exchange_rate_id
             WHERE a.tenant_id = $1 AND a.invoice_id = $2
               AND (a.reversed_at IS NULL OR a.reversed_at = p.reversed_at)
             ORDER BY p.paid_at, a.id",
        )
        .bind(tenant_id)
        .bind(id)
        .fetch_all(&mut **op)
        .await?
    } else {
        Vec::new()
    };
    let avoirs = avoirs::de_la_facture(op, id).await?;
    let echeancier = echeanciers::en_vigueur(op, id).await?;
    let mut corps = facture.json();
    corps["lines"] = lignes
        .iter()
        .map(|ligne| {
            json!({
                "id": ligne.id,
                "fee_id": ligne.fee_id,
                "description": ligne.description,
                "quantity": ligne.quantity,
                "unit_amount_minor": ligne.unit_amount_minor,
                "discount_minor": ligne.discount_minor,
                "total_minor": ligne.total_minor,
                // Vide sur les lignes d'avant la migration 0048.
                "due_date": ligne.due_date.or(facture.due_date),
                "discounts": remises.iter()
                    .filter(|remise| remise.invoice_line_id == ligne.id)
                    .map(|remise| json!({
                        "discount_id": remise.discount_id,
                        "amount_minor": remise.amount_minor,
                        "percentage": remise.percentage.map(|p| p.to_string()),
                        "nature": remise.nature,
                        "reason": remise.reason,
                    }))
                    .collect::<Vec<_>>(),
            })
        })
        .collect();
    let exigible = matches!(facture.status.as_str(), "issued" | "partially_paid");
    corps["installments"] = echeances
        .iter()
        .map(|(sequence, libelle, date, montant, paye)| {
            json!({
                "sequence": sequence, "label": libelle, "due_date": date,
                "amount_minor": montant, "paid_minor": paye,
                "overdue": exigible && paye < montant && *date < jour,
            })
        })
        .collect();
    corps["payment_plan"] = echeancier.as_ref().map_or(Value::Null, Echeancier::json);
    corps["payments"] = encaissements
        .iter()
        .map(|e| {
            json!({
                "payment_id": e.payment_id, "number": e.number, "paid_at": e.paid_at,
                "method": e.methode, "amount_invoice_minor": e.amount_invoice_minor,
                "amount_payment_minor": e.amount_payment_minor, "currency": e.currency,
                "exchange_rate": e.taux.map(|taux| taux.to_string()),
                "reversed_at": e.reversed_at,
            })
        })
        .collect();
    let mut notes: Vec<Value> = avoirs
        .iter()
        .map(|avoir| {
            json!({
                "id": avoir.id, "number": avoir.number, "amount_minor": avoir.amount_minor,
                "released_minor": avoir.released_minor, "reason": avoir.reason,
                "issued_at": avoir.issued_at,
            })
        })
        .collect();
    if !familiale {
        let auteurs = Auteurs::charger(
            op,
            [
                Some(facture.created_by),
                facture.issued_by,
                facture.voided_by,
            ]
            .into_iter()
            .chain(avoirs.iter().map(|avoir| Some(avoir.issued_by)))
            .chain([echeancier.as_ref().map(|accorde| accorde.granted_by)]),
        )
        .await?;
        if let Some(accorde) = &echeancier {
            corps["payment_plan"]["granted_by"] = auteurs.json(Some(accorde.granted_by));
        }
        for (note, avoir) in notes.iter_mut().zip(&avoirs) {
            note["issued_by"] = auteurs.json(Some(avoir.issued_by));
        }
        corps["created_by"] = auteurs.json(Some(facture.created_by));
        corps["issued_by"] = auteurs.json(facture.issued_by);
        corps["voided_by"] = auteurs.json(facture.voided_by);
        corps["reminders"] = relances::de_la_facture(op, id).await?;
    }
    corps["credit_notes"] = notes.into();
    Ok(corps)
}

pub async fn lire(acteur: Acteur, State(etat): State<AppState>, Path(id): Path<Uuid>) -> Resultat {
    let mut op = acteur.ouvrir(&etat, "invoice.read").await?;
    let perimetre = op.perimetre("invoice.read").await?;
    let jour = aujourdhui(&mut op).await?;
    let corps = detail(&mut op, id, &perimetre, jour).await?;
    op.valider().await?;
    Ok(Json(corps).into_response())
}

/// État d'une facture verrouillée.
#[derive(Debug, sqlx::FromRow)]
pub struct Verrouillee {
    pub number: Option<String>,
    pub student_id: Uuid,
    pub academic_year_id: Uuid,
    pub currency: String,
    pub total_minor: i64,
    pub paid_minor: i64,
    pub credited_minor: i64,
    pub balance_minor: i64,
    pub status: String,
    pub version: i64,
}

/// Verrouille une facture du périmètre et renvoie son état.
pub async fn verrouiller(
    op: &mut Operation<'_>,
    id: Uuid,
    perimetre: &Perimetre,
) -> Result<Verrouillee, ErreurApi> {
    let tenant_id = op.acteur.tenant_id();
    sqlx::query_as(
        "SELECT i.number, i.student_id, i.academic_year_id, i.currency, i.total_minor, i.paid_minor,
                i.credited_minor, i.balance_minor, i.status, i.version
         FROM invoices i
         JOIN enrollments e ON e.tenant_id = i.tenant_id AND e.id = i.enrollment_id
         WHERE i.tenant_id = $1 AND i.id = $2 AND ($3 OR e.class_id = ANY($4))
         FOR UPDATE OF i",
    )
    .bind(tenant_id)
    .bind(id)
    .bind(perimetre.complet)
    .bind(perimetre.classes_visibles())
    .fetch_optional(&mut **op)
    .await?
    .ok_or_else(|| ErreurApi::introuvable("Facture introuvable."))
}

pub async fn emettre_une(
    acteur: Acteur,
    State(etat): State<AppState>,
    Path(id): Path<Uuid>,
) -> Resultat {
    let mut op = acteur.ouvrir(&etat, "invoice.update").await?;
    let perimetre = op.perimetre("invoice.update").await?;
    let facture = verrouiller(&mut op, id, &perimetre).await?;
    if facture.status != "draft" {
        return Err(ErreurApi::conflit(
            "INVOICE_NOT_DRAFT",
            "Cette facture est déjà émise ou annulée.",
        ));
    }
    exiger_annee_ouverte(&mut op, facture.academic_year_id).await?;
    let jour = aujourdhui(&mut op).await?;
    emettre(&mut op, &[id], jour).await?;
    let corps = detail(&mut op, id, &perimetre, jour).await?;
    op.valider().await?;
    Ok(Json(corps).into_response())
}

#[derive(Debug, Deserialize)]
pub struct Brouillons {
    invoice_ids: Vec<Uuid>,
}

/// Émet des brouillons vérifiés, tous ou aucun, numérotés classe par classe. Un
/// second envoi ne trouve plus de brouillon et ne change rien.
pub async fn emettre_des_brouillons(
    acteur: Acteur,
    State(etat): State<AppState>,
    Corps(saisie): Corps<Brouillons>,
) -> Resultat {
    let mut op = acteur.ouvrir(&etat, "invoice.update").await?;
    let perimetre = op.perimetre("invoice.update").await?;
    let mut ids = saisie.invoice_ids;
    ids.sort_unstable();
    ids.dedup();
    if ids.is_empty() || ids.len() > BROUILLONS_MAX {
        // La confirmation à l'écran ne montre que le message.
        return Err(ErreurApi::regle(
            "SELECTION_TOO_LARGE",
            format!("Choisissez de 1 à {BROUILLONS_MAX} brouillons à la fois."),
        ));
    }
    let verrouillees: Vec<(String, Uuid)> = sqlx::query_as(
        "SELECT i.status, i.academic_year_id FROM invoices i
         JOIN enrollments e ON e.tenant_id = i.tenant_id AND e.id = i.enrollment_id
         WHERE i.tenant_id = $1 AND i.id = ANY($2) AND ($3 OR e.class_id = ANY($4))
         ORDER BY i.id FOR UPDATE OF i",
    )
    .bind(acteur.tenant_id())
    .bind(&ids)
    .bind(perimetre.complet)
    .bind(perimetre.classes_visibles())
    .fetch_all(&mut *op)
    .await?;
    if verrouillees.len() != ids.len() {
        return Err(ErreurApi::introuvable("Facture introuvable."));
    }
    if verrouillees.iter().any(|(statut, _)| statut != "draft") {
        return Err(ErreurApi::conflit(
            "INVOICE_NOT_DRAFT",
            "Une de ces factures n'est plus un brouillon. Rechargez la liste.",
        ));
    }
    let annees: std::collections::BTreeSet<Uuid> =
        verrouillees.iter().map(|(_, annee)| *annee).collect();
    for annee in annees {
        exiger_annee_ouverte(&mut op, annee).await?;
    }
    let ordre: Vec<Uuid> = sqlx::query_scalar(
        "SELECT i.id FROM invoices i
         JOIN enrollments e ON e.tenant_id = i.tenant_id AND e.id = i.enrollment_id
         JOIN classes c ON c.tenant_id = e.tenant_id AND c.id = e.class_id
         JOIN students s ON s.tenant_id = i.tenant_id AND s.id = i.student_id
         JOIN persons p ON p.tenant_id = s.tenant_id AND p.id = s.person_id
         WHERE i.tenant_id = $1 AND i.id = ANY($2)
         ORDER BY c.display_name, p.search_name, i.currency DESC, i.id",
    )
    .bind(acteur.tenant_id())
    .bind(&ids)
    .fetch_all(&mut *op)
    .await?;
    let jour = aujourdhui(&mut op).await?;
    let emises = emettre(&mut op, &ordre, jour).await?;
    op.valider().await?;
    Ok(Json(json!({
        "issued_count": emises.len(),
        "invoices": emises.iter().map(|(id, numero)| json!({ "id": id, "number": numero }))
            .collect::<Vec<_>>(),
    }))
    .into_response())
}

#[derive(Debug, Deserialize)]
pub struct SaisieAnnulation {
    reason: String,
}

/// Annule une facture sans encaissement ni avoir. Son numéro reste attribué, ses
/// frais redeviennent facturables et son échéancier ne vaut plus.
pub async fn annuler(
    acteur: Acteur,
    State(etat): State<AppState>,
    Path(id): Path<Uuid>,
    entetes: HeaderMap,
    Corps(saisie): Corps<SaisieAnnulation>,
) -> Resultat {
    let mut op = acteur.ouvrir(&etat, "invoice.void").await?;
    let perimetre = op.perimetre("invoice.void").await?;
    let mut erreurs = Vec::new();
    let motif = texte("reason", &saisie.reason, 5, 500, &mut erreurs);
    if !erreurs.is_empty() {
        return Err(ErreurApi::validation(erreurs));
    }
    let facture = verrouiller(&mut op, id, &perimetre).await?;
    if facture.status == "void" {
        return Err(ErreurApi::conflit(
            "INVOICE_ALREADY_VOID",
            "Cette facture est déjà annulée.",
        ));
    }
    if facture.credited_minor > 0 {
        return Err(ErreurApi::conflit(
            "INVOICE_HAS_CREDIT_NOTES",
            "Cette facture a déjà un avoir : elle ne s'annule plus. Établissez un avoir pour le reste.",
        ));
    }
    if facture.paid_minor > 0 {
        return Err(ErreurApi::conflit(
            "INVOICE_HAS_PAYMENTS",
            "Un paiement règle déjà cette facture. Corrigez-la par un avoir, ou annulez d'abord ce paiement s'il est faux.",
        ));
    }
    exiger_annee_ouverte(&mut op, facture.academic_year_id).await?;
    exiger_confirmation(&op, &etat, &entetes)?;
    echeanciers::clore(&mut op, id, &motif).await?;
    sqlx::query(
        "UPDATE invoices
            SET status = 'void', void_reason = $3, voided_by = $4, voided_at = now(),
                updated_at = now(), version = version + 1
          WHERE tenant_id = $1 AND id = $2",
    )
    .bind(acteur.tenant_id())
    .bind(id)
    .bind(&motif)
    .bind(acteur.user_id())
    .execute(&mut *op)
    .await?;
    op.auditer(
        "invoice.voided",
        "invoice",
        Some(id),
        Some(&json!({ "status": facture.status })),
        Some(&json!({ "status": "void", "reason": motif })),
    )
    .await?;
    let jour = aujourdhui(&mut op).await?;
    let corps = detail(&mut op, id, &perimetre, jour).await?;
    op.valider().await?;
    Ok(Json(corps).into_response())
}
