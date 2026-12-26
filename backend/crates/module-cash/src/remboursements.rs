//! Remboursements (US-13-08) : demandés, approuvés par une autre personne, puis
//! versés. Le montant reste plafonné à ce qui n'est pas déjà remboursé, et
//! l'équivalent garde le taux d'origine du paiement (modèle § 9.1, règle 8).

use axum::Json;
use axum::extract::{Path, Query, State};
use axum::http::{HeaderMap, StatusCode};
use axum::response::IntoResponse;
use serde::{Deserialize, Serialize};
use serde_json::{Value, json};
use socle::mfa::exiger_confirmation;
use socle::notifier::{Notification, comptes_avec_roles};
use socle::{
    Acteur, AppState, CleIdempotence, Corps, ErreurApi, Operation, Pagination, Resultat, page,
};
use uuid::Uuid;

use crate::commun::{
    Controle, Etablissement, annee_close, devise, exiger_autre_personne, exiger_eleve,
    nom_personne, vue_familiale,
};
use crate::credits::{consommer, verrouiller_restants};
use crate::encaissement::{prevenir_famille, recalculer_factures};
use crate::paiements::{PAIEMENT_INTROUVABLE, eleve_du_paiement};
use crate::recu_remboursement;
use crate::repartition::{Active, equivalent_partiel, liberer};
use crate::versement::{Moyen, Sens, controler};

const INTROUVABLE: &str = "Remboursement introuvable.";
const PORTEE_DEMANDE: &str = "finance.refund.request";
const PORTEE_VERSEMENT: &str = "finance.refund.pay";
/// Rôles système qui détiennent `payment.refund`.
const DECIDEURS: &[&str] = &["PROMOTEUR", "COMPTABLE"];

/// Paramètres : établissement, remboursement, paiement, statut, périmètre
/// complet, élèves, classes, vue familiale, limite, décalage.
const LIRE: &str = concat!(
    "WITH x AS (
        SELECT f.*, p.number AS paiement, p.amount_minor AS paye, p.base_currency, p.student_id,
               p.payer_name
          FROM refunds f JOIN payments p ON p.tenant_id = f.tenant_id AND p.id = f.payment_id
         WHERE f.tenant_id = $1 AND ($2::uuid IS NULL OR f.id = $2)
           AND ($3::uuid IS NULL OR f.payment_id = $3) AND ($4::text IS NULL OR f.status = $4)
           AND ($5::boolean OR p.student_id = ANY($6) OR EXISTS (
                SELECT 1 FROM enrollments e WHERE e.tenant_id = p.tenant_id
                   AND e.student_id = p.student_id AND e.status = 'active' AND e.class_id = ANY($7)))
           AND (NOT $8 OR f.status = 'paid')
         ORDER BY CASE WHEN $11 IN ('amount_minor', '-amount_minor') THEN f.currency END DESC,
                  CASE WHEN $11 = 'amount_minor' THEN f.amount_minor END ASC,
                  CASE WHEN $11 = '-amount_minor' THEN f.amount_minor END DESC,
                  CASE WHEN $11 = 'created_at' THEN f.created_at END ASC,
                  f.created_at DESC, f.id DESC LIMIT $9 OFFSET $10),
     auteurs AS (SELECT * FROM libelles_comptes(ARRAY(
        SELECT requested_by FROM x UNION SELECT decided_by FROM x WHERE decided_by IS NOT NULL
         UNION SELECT paid_by FROM x WHERE paid_by IS NOT NULL)))
     SELECT jsonb_build_object(
        'id', x.id, 'number', x.number, 'status', x.status,
        'amount_minor', x.amount_minor, 'currency', x.currency,
        'base_amount_minor', x.base_amount_minor, 'base_currency', x.base_currency,
        'reason', x.reason, 'created_at', x.created_at,
        'payment', jsonb_build_object('id', x.payment_id, 'number', x.paiement,
            'amount_minor', x.paye, 'currency', x.currency),
        'student', jsonb_build_object('id', s.id, 'matricule', s.matricule, 'display_name', ",
    nom_personne!(),
    "),
        'requested_by', CASE WHEN NOT $8
            THEN jsonb_build_object('user_id', x.requested_by, 'label', d.label) END,
        'decided_by', CASE WHEN x.decided_by IS NOT NULL AND NOT $8
            THEN jsonb_build_object('user_id', x.decided_by, 'label', c.label) END,
        'decided_at', x.decided_at, 'decision_note', x.decision_note,
        'paid_by', CASE WHEN x.paid_by IS NOT NULL AND NOT $8
            THEN jsonb_build_object('user_id', x.paid_by, 'label', v.label) END,
        'paid_at', x.paid_at,
        'payer_name', x.payer_name, 'beneficiary_name', x.beneficiary_name,
        'method', CASE WHEN m.id IS NOT NULL
            THEN jsonb_build_object('id', m.id, 'name', m.name, 'kind', m.kind) END,
        'reference', x.payment_reference,
        'cash_register', CASE WHEN g.id IS NOT NULL
            THEN jsonb_build_object('id', g.id, 'name', g.name) END)
     FROM x
     JOIN students s ON s.tenant_id = x.tenant_id AND s.id = x.student_id
     JOIN persons pe ON pe.tenant_id = s.tenant_id AND pe.id = s.person_id
     LEFT JOIN payment_methods m ON m.tenant_id = x.tenant_id AND m.id = x.payment_method_id
     LEFT JOIN cash_sessions k ON k.tenant_id = x.tenant_id AND k.id = x.cash_session_id
     LEFT JOIN cash_registers g ON g.tenant_id = k.tenant_id AND g.id = k.cash_register_id
     LEFT JOIN auteurs d ON d.user_id = x.requested_by
     LEFT JOIN auteurs c ON c.user_id = x.decided_by
     LEFT JOIN auteurs v ON v.user_id = x.paid_by
     ORDER BY CASE WHEN $11 IN ('amount_minor', '-amount_minor') THEN x.currency END DESC,
              CASE WHEN $11 = 'amount_minor' THEN x.amount_minor END ASC,
              CASE WHEN $11 = '-amount_minor' THEN x.amount_minor END DESC,
              CASE WHEN $11 = 'created_at' THEN x.created_at END ASC,
              x.created_at DESC, x.id DESC"
);

#[derive(Debug, Default, Deserialize)]
pub struct Filtres {
    payment_id: Option<Uuid>,
    status: Option<String>,
    sort: Option<String>,
}

async fn charger(
    op: &mut Operation<'_>,
    id: Option<Uuid>,
    filtres: &Filtres,
    limite: i64,
    decalage: i64,
) -> Result<Vec<Value>, ErreurApi> {
    let tenant_id = op.acteur.tenant_id();
    let perimetre = op.perimetre("payment.read").await?;
    Ok(sqlx::query_scalar(LIRE)
        .bind(tenant_id)
        .bind(id)
        .bind(filtres.payment_id)
        .bind(&filtres.status)
        .bind(perimetre.complet)
        .bind(&perimetre.eleves)
        .bind(perimetre.classes_visibles())
        .bind(vue_familiale(&perimetre))
        .bind(limite)
        .bind(decalage)
        .bind(filtres.sort.as_deref().unwrap_or_default())
        .fetch_all(&mut **op)
        .await?)
}

async fn fiche(op: &mut Operation<'_>, id: Uuid) -> Result<Value, ErreurApi> {
    charger(op, Some(id), &Filtres::default(), 1, 0)
        .await?
        .pop()
        .ok_or_else(|| ErreurApi::introuvable(INTROUVABLE))
}

pub async fn lister(
    acteur: Acteur,
    State(etat): State<AppState>,
    Query(filtres): Query<Filtres>,
    Query(pagination): Query<Pagination>,
) -> Resultat {
    let mut op = acteur.ouvrir(&etat, "payment.read").await?;
    let perimetre = op.perimetre("payment.read").await?;
    let total: i64 = sqlx::query_scalar(
        "SELECT count(*) FROM refunds f
         JOIN payments p ON p.tenant_id = f.tenant_id AND p.id = f.payment_id
         WHERE f.tenant_id = $1 AND ($2::uuid IS NULL OR f.payment_id = $2)
           AND ($3::text IS NULL OR f.status = $3)
           AND ($4::boolean OR p.student_id = ANY($5) OR EXISTS (
                SELECT 1 FROM enrollments e WHERE e.tenant_id = p.tenant_id
                   AND e.student_id = p.student_id AND e.status = 'active' AND e.class_id = ANY($6)))
           AND (NOT $7 OR f.status = 'paid')",
    )
    .bind(acteur.tenant_id())
    .bind(filtres.payment_id)
    .bind(&filtres.status)
    .bind(perimetre.complet)
    .bind(&perimetre.eleves)
    .bind(perimetre.classes_visibles())
    .bind(vue_familiale(&perimetre))
    .fetch_one(&mut *op)
    .await?;
    let items = charger(
        &mut op,
        None,
        &filtres,
        pagination.limite(),
        pagination.decalage(),
    )
    .await?;
    op.valider().await?;
    Ok(Json(page(items, total, &pagination)).into_response())
}

pub async fn lire(acteur: Acteur, State(etat): State<AppState>, Path(id): Path<Uuid>) -> Resultat {
    let mut op = acteur.ouvrir(&etat, "payment.read").await?;
    let corps = fiche(&mut op, id).await?;
    op.valider().await?;
    Ok(Json(corps).into_response())
}

#[derive(Debug, Deserialize, Serialize)]
pub struct Demande {
    payment_id: Uuid,
    amount_minor: i64,
    reason: String,
}

#[derive(Debug, sqlx::FromRow)]
struct PaiementOrigine {
    student_id: Uuid,
    academic_year_id: Uuid,
    payer_name: String,
    number: String,
    amount_minor: i64,
    currency: String,
    base_currency: String,
    base_amount_minor: i64,
    exchange_rate_id: Option<Uuid>,
    status: String,
}

/// Verrouille le paiement : deux demandes ou versements simultanés se succèdent
/// et ne dépassent jamais son montant.
async fn verrouiller_paiement(
    op: &mut Operation<'_>,
    id: Uuid,
) -> Result<PaiementOrigine, ErreurApi> {
    let tenant_id = op.acteur.tenant_id();
    let paiement: PaiementOrigine = sqlx::query_as(
        "SELECT student_id, academic_year_id, payer_name, number, amount_minor, currency,
                base_currency, base_amount_minor, exchange_rate_id, status
         FROM payments WHERE tenant_id = $1 AND id = $2 FOR UPDATE",
    )
    .bind(tenant_id)
    .bind(id)
    .fetch_optional(&mut **op)
    .await?
    .ok_or_else(|| ErreurApi::introuvable(PAIEMENT_INTROUVABLE))?;
    if paiement.status != "validated" {
        return Err(ErreurApi::conflit(
            "PAYMENT_NOT_REFUNDABLE",
            "Ce paiement est annulé : il n'y a rien à rembourser.",
        ));
    }
    Ok(paiement)
}

pub async fn demander(
    acteur: Acteur,
    State(etat): State<AppState>,
    cle: CleIdempotence,
    Corps(saisie): Corps<Demande>,
) -> Resultat {
    let mut op = acteur.ouvrir(&etat, "payment.refund").await?;
    let mut controle = Controle::default();
    controle.montant("amount_minor", saisie.amount_minor, 1);
    let motif = controle.texte("reason", &saisie.reason, 5, 500);
    controle.conclure()?;
    if let Some(reponse) = op.reprendre(PORTEE_DEMANDE, &cle, &saisie).await? {
        return Ok(reponse);
    }
    let eleve = eleve_du_paiement(&mut op, saisie.payment_id).await?;
    exiger_eleve(&mut op, "payment.refund", eleve, PAIEMENT_INTROUVABLE).await?;
    let paiement = verrouiller_paiement(&mut op, saisie.payment_id).await?;
    let (deja, deja_reference): (i64, i64) = sqlx::query_as(
        "SELECT coalesce(sum(amount_minor), 0)::bigint, coalesce(sum(base_amount_minor), 0)::bigint
         FROM refunds WHERE tenant_id = $1 AND payment_id = $2 AND status <> 'rejected'",
    )
    .bind(acteur.tenant_id())
    .bind(saisie.payment_id)
    .fetch_one(&mut *op)
    .await?;
    let restant = paiement.amount_minor - deja;
    let plafond = plafond_annee_close(&mut op, saisie.payment_id, &paiement).await?;
    if let Some(plafond) = plafond.filter(|plafond| saisie.amount_minor > *plafond) {
        return Err(refus_annee_close(plafond, &paiement.currency));
    }
    if saisie.amount_minor > restant {
        return Err(ErreurApi::regle(
            "REFUND_EXCEEDS_PAYMENT",
            "Le montant dépasse ce qui reste remboursable sur ce paiement.",
        )
        .avec_details(vec![
            "amount_minor : montant supérieur au reste remboursable.".into(),
        ])
        .avec_donnees(json!({ "refundable_minor": restant, "currency": paiement.currency })));
    }
    // Le remboursement qui solde le paiement reçoit le reste exact.
    let reference = if saisie.amount_minor == restant {
        paiement.base_amount_minor - deja_reference
    } else {
        equivalent_partiel(
            saisie.amount_minor,
            deja,
            paiement.amount_minor,
            paiement.base_amount_minor,
        )
    };
    let etablissement = Etablissement::lire(&mut op).await?;
    let numero = op.numero("refund", etablissement.annee_civile()).await?;
    let id = Uuid::now_v7();
    sqlx::query(
        "INSERT INTO refunds
             (id, tenant_id, payment_id, number, amount_minor, currency, exchange_rate_id,
              base_amount_minor, reason, requested_by)
         VALUES ($1, $2, $3, $4, $5, $6, $7, $8, $9, $10)",
    )
    .bind(id)
    .bind(acteur.tenant_id())
    .bind(saisie.payment_id)
    .bind(&numero)
    .bind(saisie.amount_minor)
    .bind(&paiement.currency)
    .bind(paiement.exchange_rate_id)
    .bind(reference)
    .bind(&motif)
    .bind(acteur.user_id())
    .execute(&mut *op)
    .await?;
    op.auditer(
        "refund.requested",
        "refund",
        Some(id),
        None,
        Some(&json!({
            "number": numero,
            "payment_id": saisie.payment_id,
            "payment_number": paiement.number,
            "amount_minor": saisie.amount_minor,
            "currency": paiement.currency,
            "base_amount_minor": reference,
            "base_currency": paiement.base_currency,
            "reason": motif,
        })),
    )
    .await?;
    let mut decideurs = comptes_avec_roles(&mut op, acteur.tenant_id(), DECIDEURS).await?;
    decideurs.retain(|compte| *compte != acteur.user_id());
    op.notifier(
        &decideurs,
        &Notification {
            type_code: "refund.requested",
            titre: "Remboursement à approuver",
            corps: &format!("La demande de remboursement {numero} attend votre décision."),
            lien: Some("/finances/paiements?onglet=remboursements"),
            donnees: json!({ "refund_id": id }),
        },
    )
    .await?;
    let corps = fiche(&mut op, id).await?;
    let reponse = op
        .memoriser(PORTEE_DEMANDE, &cle, StatusCode::CREATED, corps)
        .await?;
    op.valider().await?;
    Ok(reponse)
}

/// Sur un paiement d'une année clôturée, seule l'avance jamais utilisée se rend :
/// aucune facture close ne bouge. `None` : l'année est ouverte, rien à plafonner.
async fn plafond_annee_close(
    op: &mut Operation<'_>,
    id: Uuid,
    paiement: &PaiementOrigine,
) -> Result<Option<i64>, ErreurApi> {
    if !annee_close(op, paiement.academic_year_id).await? {
        return Ok(None);
    }
    let tenant_id = op.acteur.tenant_id();
    let libre: i64 = sqlx::query_scalar(
        "SELECT (coalesce((SELECT sum(remaining_minor) FROM student_credits
                            WHERE tenant_id = $1 AND source_payment_id = $2), 0)
                 - coalesce((SELECT sum(amount_minor) FROM refunds
                              WHERE tenant_id = $1 AND payment_id = $2
                                AND status IN ('requested', 'approved')), 0))::bigint",
    )
    .bind(tenant_id)
    .bind(id)
    .fetch_one(&mut **op)
    .await?;
    Ok(Some(libre.max(0)))
}

fn refus_annee_close(plafond: i64, devise: &str) -> ErreurApi {
    ErreurApi::conflit(
        "YEAR_CLOSED",
        "L'année scolaire de ce paiement est clôturée : seule son avance non utilisée se rembourse.",
    )
    .avec_donnees(json!({ "refundable_minor": plafond, "currency": devise }))
}

#[derive(Debug, sqlx::FromRow)]
struct EnCours {
    payment_id: Uuid,
    number: String,
    amount_minor: i64,
    currency: String,
    status: String,
    requested_by: Uuid,
}

async fn verrouiller(op: &mut Operation<'_>, id: Uuid) -> Result<EnCours, ErreurApi> {
    let tenant_id = op.acteur.tenant_id();
    let remboursement: EnCours = sqlx::query_as(
        "SELECT payment_id, number, amount_minor, currency, status, requested_by
         FROM refunds WHERE tenant_id = $1 AND id = $2 FOR UPDATE",
    )
    .bind(tenant_id)
    .bind(id)
    .fetch_optional(&mut **op)
    .await?
    .ok_or_else(|| ErreurApi::introuvable(INTROUVABLE))?;
    let eleve = eleve_du_paiement(op, remboursement.payment_id).await?;
    exiger_eleve(op, "payment.refund", eleve, INTROUVABLE).await?;
    Ok(remboursement)
}

pub async fn approuver(
    acteur: Acteur,
    State(etat): State<AppState>,
    Path(id): Path<Uuid>,
    entetes: HeaderMap,
) -> Resultat {
    let mut op = acteur.ouvrir(&etat, "payment.refund").await?;
    let remboursement = verrouiller(&mut op, id).await?;
    if remboursement.status != "requested" {
        return Err(ErreurApi::conflit(
            "REFUND_ALREADY_DECIDED",
            "Cette demande a déjà reçu une décision.",
        ));
    }
    exiger_autre_personne(remboursement.requested_by, acteur.user_id())?;
    exiger_confirmation(&op, &etat, &entetes)?;
    let corps = decider(&mut op, id, &remboursement, "approved", None).await?;
    op.valider().await?;
    Ok(Json(corps).into_response())
}

#[derive(Debug, Deserialize)]
pub struct Refus {
    pub note: String,
}

pub async fn refuser(
    acteur: Acteur,
    State(etat): State<AppState>,
    Path(id): Path<Uuid>,
    Corps(saisie): Corps<Refus>,
) -> Resultat {
    let mut op = acteur.ouvrir(&etat, "payment.refund").await?;
    let mut controle = Controle::default();
    let note = controle.texte("note", &saisie.note, 5, 500);
    controle.conclure()?;
    let remboursement = verrouiller(&mut op, id).await?;
    if !matches!(remboursement.status.as_str(), "requested" | "approved") {
        return Err(ErreurApi::conflit(
            "REFUND_ALREADY_DECIDED",
            "Ce remboursement est déjà versé ou refusé.",
        ));
    }
    exiger_autre_personne(remboursement.requested_by, acteur.user_id())?;
    let corps = decider(&mut op, id, &remboursement, "rejected", Some(&note)).await?;
    op.valider().await?;
    Ok(Json(corps).into_response())
}

async fn decider(
    op: &mut Operation<'_>,
    id: Uuid,
    remboursement: &EnCours,
    statut: &str,
    note: Option<&str>,
) -> Result<Value, ErreurApi> {
    let (tenant_id, user_id) = (op.acteur.tenant_id(), op.acteur.user_id());
    sqlx::query(
        "UPDATE refunds SET status = $3, decided_by = $4, decided_at = now(), decision_note = $5,
                updated_at = now()
         WHERE tenant_id = $1 AND id = $2",
    )
    .bind(tenant_id)
    .bind(id)
    .bind(statut)
    .bind(user_id)
    .bind(note)
    .execute(&mut **op)
    .await?;
    let (action, decision) = if statut == "approved" {
        ("refund.approved", "approuvée")
    } else {
        ("refund.rejected", "refusée")
    };
    op.auditer(
        action,
        "refund",
        Some(id),
        Some(&json!({ "status": remboursement.status })),
        Some(&json!({ "status": statut, "note": note })),
    )
    .await?;
    op.notifier(
        &[remboursement.requested_by],
        &Notification {
            type_code: "refund.decided",
            titre: "Décision sur un remboursement",
            corps: &format!(
                "La demande de remboursement {} a été {decision}.",
                remboursement.number
            ),
            lien: Some("/finances/paiements?onglet=remboursements"),
            donnees: json!({ "refund_id": id, "status": statut }),
        },
    )
    .await?;
    fiche(op, id).await
}

#[derive(Debug, Deserialize, Serialize)]
pub struct SaisieVersement {
    pub payment_method_id: Uuid,
    pub cash_register_id: Option<Uuid>,
    pub reference: Option<String>,
}

impl SaisieVersement {
    pub fn moyen(&self) -> Moyen<'_> {
        Moyen {
            mode: self.payment_method_id,
            caisse: self.cash_register_id,
            reference: self.reference.as_deref(),
        }
    }
}

/// Le moyen de paiement, et la personne qui reçoit l'argent : à défaut, celle qui
/// avait payé.
#[derive(Debug, Deserialize, Serialize)]
pub struct SaisieRemise {
    #[serde(flatten)]
    versement: SaisieVersement,
    beneficiary_name: Option<String>,
}

pub async fn verser(
    acteur: Acteur,
    State(etat): State<AppState>,
    Path(id): Path<Uuid>,
    entetes: HeaderMap,
    cle: CleIdempotence,
    Corps(saisie): Corps<SaisieRemise>,
) -> Resultat {
    let mut op = acteur.ouvrir(&etat, "payment.refund").await?;
    let mut controle = Controle::default();
    let beneficiaire =
        controle.facultatif("beneficiary_name", saisie.beneficiary_name.as_deref(), 150);
    controle.conclure()?;
    if let Some(reponse) = op.reprendre(PORTEE_VERSEMENT, &cle, &(id, &saisie)).await? {
        return Ok(reponse);
    }
    let remboursement = verrouiller(&mut op, id).await?;
    if remboursement.status != "approved" {
        return Err(ErreurApi::conflit(
            "REFUND_NOT_APPROVED",
            "Seul un remboursement approuvé et non versé peut être payé.",
        ));
    }
    exiger_confirmation(&op, &etat, &entetes)?;
    let paiement = verrouiller_paiement(&mut op, remboursement.payment_id).await?;
    let versement = controler(
        &mut op,
        Sens::Sortie,
        remboursement.amount_minor,
        devise(&remboursement.currency)?,
        saisie.versement.moyen(),
    )
    .await?;
    let liberation = liberer_paiement(&mut op, &remboursement, &paiement).await?;
    sqlx::query(
        "UPDATE refunds
            SET status = 'paid', paid_by = $3, paid_at = now(), payment_method_id = $4,
                payment_reference = $5, cash_session_id = $6, beneficiary_name = $7,
                updated_at = now()
          WHERE tenant_id = $1 AND id = $2",
    )
    .bind(acteur.tenant_id())
    .bind(id)
    .bind(acteur.user_id())
    .bind(versement.mode.id)
    .bind(&versement.reference)
    .bind(versement.caisse.as_ref().map(|caisse| caisse.session))
    .bind(beneficiaire.as_ref().unwrap_or(&paiement.payer_name))
    .execute(&mut *op)
    .await?;
    recu_remboursement::emettre(&mut op, id).await?;
    op.auditer(
        "refund.paid",
        "refund",
        Some(id),
        Some(&json!({ "status": "approved" })),
        Some(&json!({
            "status": "paid",
            "number": remboursement.number,
            "amount_minor": remboursement.amount_minor,
            "currency": remboursement.currency,
            "payment_method": versement.mode.name,
            "reference": versement.reference,
            "beneficiary_name": beneficiaire.as_ref().unwrap_or(&paiement.payer_name),
            "cash_session_id": versement.caisse.as_ref().map(|caisse| caisse.session),
            "released": liberation,
        })),
    )
    .await?;
    prevenir_famille(
        &mut op,
        paiement.student_id,
        "refund.paid",
        "Remboursement versé",
        "Un remboursement a été versé pour",
        remboursement.payment_id,
    )
    .await?;
    let corps = fiche(&mut op, id).await?;
    let reponse = op
        .memoriser(PORTEE_VERSEMENT, &cle, StatusCode::OK, corps)
        .await?;
    op.valider().await?;
    Ok(reponse)
}

/// Reprend le montant rendu : d'abord sur les crédits du paiement, puis sur ses
/// affectations, les plus récentes en premier. Les factures concernées
/// retrouvent leur solde.
async fn liberer_paiement(
    op: &mut Operation<'_>,
    remboursement: &EnCours,
    paiement: &PaiementOrigine,
) -> Result<Value, ErreurApi> {
    let tenant_id = op.acteur.tenant_id();
    let credits = verrouiller_restants(op, remboursement.payment_id).await?;
    let restant: i64 = credits.iter().map(|(_, reste)| reste).sum();
    let sur_credit = restant.min(remboursement.amount_minor);
    consommer(op, &credits, sur_credit, "refunded").await?;
    let a_rendre = remboursement.amount_minor - sur_credit;
    if a_rendre == 0 {
        return Ok(json!({ "credit_minor": sur_credit, "allocations": [] }));
    }
    // L'année a pu être clôturée depuis la demande.
    if annee_close(op, paiement.academic_year_id).await? {
        return Err(refus_annee_close(sur_credit, &paiement.currency));
    }

    let factures: Vec<(Uuid, String)> = sqlx::query_as(
        "SELECT i.id, i.currency FROM invoices i
         WHERE i.tenant_id = $1 AND i.id IN (SELECT a.invoice_id FROM payment_allocations a
               WHERE a.tenant_id = $1 AND a.payment_id = $2 AND a.reversed_at IS NULL)
         ORDER BY i.id FOR UPDATE",
    )
    .bind(tenant_id)
    .bind(remboursement.payment_id)
    .fetch_all(&mut **op)
    .await?;
    let lignes: Vec<(Uuid, Uuid, i64, i64)> = sqlx::query_as(
        "SELECT id, invoice_id, amount_invoice_minor, amount_payment_minor
         FROM payment_allocations
         WHERE tenant_id = $1 AND payment_id = $2 AND reversed_at IS NULL
         ORDER BY created_at DESC, id DESC",
    )
    .bind(tenant_id)
    .bind(remboursement.payment_id)
    .fetch_all(&mut **op)
    .await?;
    let actives: Vec<Active> = lignes
        .into_iter()
        .map(|(id, facture, montant_facture, montant_paiement)| Active {
            id,
            facture,
            montant_facture,
            montant_paiement,
        })
        .collect();
    let disponible: i64 = actives.iter().map(|active| active.montant_paiement).sum();
    if disponible < a_rendre {
        return Err(ErreurApi::interne(&format!(
            "paiement {} : affectations et crédit inférieurs au remboursement",
            remboursement.payment_id
        )));
    }
    let liberations = liberer(&actives, a_rendre);
    let annulees: Vec<Uuid> = liberations.iter().map(|liberation| liberation.id).collect();
    sqlx::query(
        "UPDATE payment_allocations SET reversed_at = now()
         WHERE tenant_id = $1 AND id = ANY($2)",
    )
    .bind(tenant_id)
    .bind(&annulees)
    .execute(&mut **op)
    .await?;
    for liberation in &liberations {
        let Some((paye, regle)) = liberation.conserve else {
            continue;
        };
        // Une seule affectation au plus est conservée en partie.
        let devise_facture = factures
            .iter()
            .find(|(facture, _)| *facture == liberation.facture)
            .map_or("", |(_, devise)| devise.as_str());
        let reference = if paiement.currency == paiement.base_currency {
            paye
        } else if devise_facture == paiement.base_currency {
            regle
        } else {
            equivalent_partiel(paye, 0, paiement.amount_minor, paiement.base_amount_minor)
        };
        sqlx::query(
            "INSERT INTO payment_allocations
                 (id, tenant_id, payment_id, invoice_id, amount_payment_minor,
                  amount_invoice_minor, amount_base_minor, exchange_rate_id)
             SELECT $3, tenant_id, payment_id, invoice_id, $4, $5, $6, exchange_rate_id
               FROM payment_allocations WHERE tenant_id = $1 AND id = $2",
        )
        .bind(tenant_id)
        .bind(liberation.id)
        .bind(Uuid::now_v7())
        .bind(paye)
        .bind(regle)
        .bind(reference)
        .execute(&mut **op)
        .await?;
    }
    let concernees: Vec<Uuid> = liberations
        .iter()
        .map(|liberation| liberation.facture)
        .collect();
    recalculer_factures(op, &concernees).await?;
    Ok(json!({
        "credit_minor": sur_credit,
        "allocations": liberations.iter().map(|liberation| json!({
            "invoice_id": liberation.facture,
            "kept_invoice_minor": liberation.conserve.map(|(_, regle)| regle),
        })).collect::<Vec<_>>(),
    }))
}
