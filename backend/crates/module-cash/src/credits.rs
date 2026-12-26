//! Crédits de l'élève (FR-FIN-008) : consultation et affectation à des
//! factures. Un crédit vient d'un trop-perçu ou d'un avoir, et appartient à son
//! paiement d'origine : l'affecter crée des affectations de ce paiement, sans
//! nouvel encaissement ni nouveau reçu. Un paiement peut en porter plusieurs ;
//! ils se lisent et se dépensent ensemble.

use axum::Json;
use axum::extract::{Path, Query, State};
use axum::http::StatusCode;
use axum::response::IntoResponse;
use serde::{Deserialize, Serialize};
use serde_json::{Value, json};
use socle::{
    Acteur, AppState, CleIdempotence, Corps, ErreurApi, Operation, Pagination, PaginationLarge,
    Resultat, page,
};
use uuid::Uuid;

use crate::commun::{
    Controle, Etablissement, devise, exiger_eleve, exiger_taux, motif, nom_personne,
    verrouiller_taux,
};
use crate::encaissement::{
    SaisieAffectation, demandes_de_repartition, inserer_affectations, recalculer_factures,
    reserver_factures, traduire_refus, verifier_affectations,
};
use crate::paiements::{PAIEMENT_INTROUVABLE, eleve_du_paiement, fiche};
use crate::repartition::repartir;

const PORTEE: &str = "finance.credit.allocate";

/// Crédits disponibles de l'établissement `$1`, un par paiement, alias `x`.
macro_rules! credits_disponibles {
    () => {
        "(SELECT c.tenant_id, c.student_id, c.source_payment_id, c.currency,
                 (array_agg(c.id ORDER BY c.created_at, c.id))[1] AS id,
                 sum(c.amount_minor)::bigint AS amount_minor,
                 sum(c.remaining_minor)::bigint AS remaining_minor, min(c.created_at) AS created_at
            FROM student_credits c
           WHERE c.tenant_id = $1 AND c.status = 'available' AND c.remaining_minor > 0
           GROUP BY c.tenant_id, c.student_id, c.source_payment_id, c.currency) x"
    };
}
pub(crate) use credits_disponibles;

/// Crédits d'un paiement qu'il reste à dépenser, verrouillés, du plus ancien au
/// plus récent.
pub async fn verrouiller_restants(
    op: &mut Operation<'_>,
    paiement: Uuid,
) -> Result<Vec<(Uuid, i64)>, ErreurApi> {
    let tenant_id = op.acteur.tenant_id();
    Ok(sqlx::query_as(
        "SELECT id, remaining_minor FROM student_credits
         WHERE tenant_id = $1 AND source_payment_id = $2 AND remaining_minor > 0
         ORDER BY created_at, id FOR UPDATE",
    )
    .bind(tenant_id)
    .bind(paiement)
    .fetch_all(&mut **op)
    .await?)
}

/// Retire `montant` des crédits verrouillés, dans leur ordre. Un crédit vidé
/// prend le statut `epuise`.
pub async fn consommer(
    op: &mut Operation<'_>,
    credits: &[(Uuid, i64)],
    montant: i64,
    epuise: &str,
) -> Result<(), ErreurApi> {
    let tenant_id = op.acteur.tenant_id();
    let mut reste = montant;
    for (credit, disponible) in credits {
        let pris = reste.min(*disponible);
        if pris == 0 {
            break;
        }
        reste -= pris;
        sqlx::query(
            "UPDATE student_credits
                SET remaining_minor = remaining_minor - $3, updated_at = now(),
                    status = CASE WHEN remaining_minor = $3 THEN $4 ELSE status END
              WHERE tenant_id = $1 AND id = $2",
        )
        .bind(tenant_id)
        .bind(credit)
        .bind(pris)
        .bind(epuise)
        .execute(&mut **op)
        .await?;
    }
    Ok(())
}

#[derive(Debug, Deserialize)]
pub struct Filtres {
    student_id: Option<Uuid>,
    currency: Option<String>,
    q: Option<String>,
    sort: Option<String>,
}

/// Filtre commun au décompte et à la page.
macro_rules! credits_visibles {
    () => {
        concat!(
            " FROM ",
            credits_disponibles!(),
            " JOIN payments p ON p.tenant_id = x.tenant_id AND p.id = x.source_payment_id
              JOIN students s ON s.tenant_id = x.tenant_id AND s.id = x.student_id
              JOIN persons pe ON pe.tenant_id = s.tenant_id AND pe.id = s.person_id
              WHERE ($2::uuid IS NULL OR x.student_id = $2)
                AND ($3::boolean OR x.student_id = ANY($4) OR EXISTS (
                     SELECT 1 FROM enrollments e WHERE e.tenant_id = x.tenant_id
                        AND e.student_id = x.student_id AND e.status = 'active'
                        AND e.class_id = ANY($5)))
                AND ($6::text IS NULL OR x.currency = $6)
                AND ($7::text IS NULL OR pe.search_name LIKE $7 OR s.matricule ILIKE $8
                     OR p.number ILIKE $8)"
        )
    };
}

/// Crédits disponibles (les avances des familles), du plus ancien au plus récent,
/// et leur total par devise.
pub async fn lister(
    acteur: Acteur,
    State(etat): State<AppState>,
    Query(filtres): Query<Filtres>,
    Query(pagination): Query<PaginationLarge>,
) -> Resultat {
    let mut op = acteur.ouvrir(&etat, "payment.read").await?;
    let perimetre = op.perimetre("payment.read").await?;
    let pagination = Pagination::from(pagination);
    let classes = perimetre.classes_visibles();
    let recherche = filtres
        .q
        .as_deref()
        .map(str::trim)
        .filter(|q| !q.is_empty());
    let texte = recherche.map(|q| motif(&kernel::texte::normaliser(q)));
    let brut = recherche.map(motif);
    let devise_voulue = filtres
        .currency
        .as_deref()
        .filter(|devise| !devise.is_empty());
    let totaux: Vec<(String, i64, i64, i64)> = sqlx::query_as(concat!(
        "SELECT x.currency, count(*), count(DISTINCT x.student_id),
                sum(x.remaining_minor)::bigint",
        credits_visibles!(),
        " GROUP BY x.currency ORDER BY x.currency DESC"
    ))
    .bind(acteur.tenant_id())
    .bind(filtres.student_id)
    .bind(perimetre.complet)
    .bind(&perimetre.eleves)
    .bind(&classes)
    .bind(devise_voulue)
    .bind(&texte)
    .bind(&brut)
    .fetch_all(&mut *op)
    .await?;
    let items: Vec<Value> = sqlx::query_scalar(concat!(
        "SELECT jsonb_build_object('id', x.id, 'currency', x.currency,
                'amount_minor', x.amount_minor, 'remaining_minor', x.remaining_minor,
                'created_at', x.created_at,
                'payment', jsonb_build_object('id', p.id, 'number', p.number),
                'student', jsonb_build_object('id', s.id, 'matricule', s.matricule, 'display_name', ",
        nom_personne!(),
        "),
                'class', (SELECT jsonb_build_object('id', c.id, 'display_name', c.display_name)
                    FROM enrollments e
                    JOIN classes c ON c.tenant_id = e.tenant_id AND c.id = e.class_id
                   WHERE e.tenant_id = x.tenant_id AND e.student_id = x.student_id
                   ORDER BY (e.status = 'active') DESC, e.enrollment_date DESC LIMIT 1))",
        credits_visibles!(),
        " ORDER BY CASE WHEN $11 = 'student' THEN pe.search_name END ASC,
                   CASE WHEN $11 = '-student' THEN pe.search_name END DESC,
                   CASE WHEN $11 IN ('remaining', '-remaining') THEN x.currency END DESC,
                   CASE WHEN $11 = 'remaining' THEN x.remaining_minor END ASC,
                   CASE WHEN $11 = '-remaining' THEN x.remaining_minor END DESC,
                   CASE WHEN $11 = '-created_at' THEN x.created_at END DESC,
                   x.created_at, x.id LIMIT $9 OFFSET $10"
    ))
    .bind(acteur.tenant_id())
    .bind(filtres.student_id)
    .bind(perimetre.complet)
    .bind(&perimetre.eleves)
    .bind(&classes)
    .bind(devise_voulue)
    .bind(&texte)
    .bind(&brut)
    .bind(pagination.limite())
    .bind(pagination.decalage())
    .bind(filtres.sort.as_deref().unwrap_or_default())
    .fetch_all(&mut *op)
    .await?;
    op.valider().await?;
    let total = totaux.iter().map(|ligne| ligne.1).sum();
    let mut corps = page(items, total, &pagination);
    corps["totals"] = totaux
        .iter()
        .map(|(currency, count, eleves, reste)| {
            json!({
                "currency": currency, "count": count, "student_count": eleves,
                "remaining_minor": reste,
            })
        })
        .collect();
    Ok(Json(corps).into_response())
}

#[derive(Debug, Deserialize, Serialize)]
pub struct Saisie {
    allocations: Vec<SaisieAffectation>,
    exchange_rate_id: Option<Uuid>,
}

/// Affecte le crédit restant d'un paiement. C'est une opération du jour : une
/// conversion suit le taux en vigueur, pas celui de l'encaissement.
pub async fn affecter(
    acteur: Acteur,
    State(etat): State<AppState>,
    Path(id): Path<Uuid>,
    cle: CleIdempotence,
    Corps(saisie): Corps<Saisie>,
) -> Resultat {
    let mut op = acteur.ouvrir(&etat, "payment.create").await?;
    let mut controle = Controle::default();
    verifier_affectations(&mut controle, &saisie.allocations);
    if saisie.allocations.is_empty() {
        controle.refuser("allocations", "choisissez au moins une facture.");
    }
    controle.conclure()?;
    if let Some(reponse) = op.reprendre(PORTEE, &cle, &(id, &saisie)).await? {
        return Ok(reponse);
    }
    let eleve = eleve_du_paiement(&mut op, id).await?;
    exiger_eleve(&mut op, "payment.create", eleve, PAIEMENT_INTROUVABLE).await?;
    let (statut, code): (String, String) = sqlx::query_as(
        "SELECT status, currency FROM payments WHERE tenant_id = $1 AND id = $2 FOR UPDATE",
    )
    .bind(acteur.tenant_id())
    .bind(id)
    .fetch_one(&mut *op)
    .await?;
    let credits = verrouiller_restants(&mut op, id).await?;
    let restant: i64 = credits.iter().map(|(_, reste)| reste).sum();
    if restant == 0 || statut != "validated" {
        return Err(ErreurApi::conflit(
            "CREDIT_UNAVAILABLE",
            "Ce paiement n'a plus de crédit disponible.",
        ));
    }
    refuser_si_reserve(&mut op, id).await?;

    let factures = reserver_factures(&mut op, eleve, &saisie.allocations).await?;
    let demandes = demandes_de_repartition(&saisie.allocations, &factures)?;
    let devise_credit = devise(&code)?;
    let etablissement = Etablissement::lire(&mut op).await?;
    let conversion = devise_credit != etablissement.devise
        || demandes
            .iter()
            .any(|demande| demande.devise != devise_credit);
    let taux = if conversion {
        let taux = exiger_taux(&mut op, saisie.exchange_rate_id, None).await?;
        verrouiller_taux(&mut op, taux.id).await?;
        Some(taux)
    } else {
        None
    };
    let repartition = repartir(
        restant,
        devise_credit,
        etablissement.devise,
        taux.as_ref().map(|taux| &taux.taux),
        &demandes,
    )
    .map_err(traduire_refus)?;
    inserer_affectations(
        &mut op,
        id,
        taux.as_ref().map(|taux| taux.id),
        &repartition.affectations,
    )
    .await?;
    consommer(&mut op, &credits, restant - repartition.credit, "used").await?;
    let concernees: Vec<Uuid> = demandes.iter().map(|demande| demande.facture).collect();
    recalculer_factures(&mut op, &concernees).await?;
    op.auditer(
        "credit.allocated",
        "payment",
        Some(id),
        Some(&json!({ "credit_minor": restant, "currency": code })),
        Some(&json!({
            "credit_minor": repartition.credit,
            "allocations": repartition.affectations.iter().map(|a| json!({
                "invoice_id": a.facture,
                "amount_payment_minor": a.montant_paiement,
                "amount_invoice_minor": a.montant_facture,
            })).collect::<Vec<_>>(),
        })),
    )
    .await?;
    let corps = fiche(&mut op, id, false).await?;
    let reponse = op.memoriser(PORTEE, &cle, StatusCode::OK, corps).await?;
    op.valider().await?;
    Ok(reponse)
}

/// Un remboursement demandé ou approuvé est d'abord repris sur le crédit : ce
/// montant n'est plus disponible pour une facture.
async fn refuser_si_reserve(op: &mut Operation<'_>, paiement: Uuid) -> Result<(), ErreurApi> {
    let tenant_id = op.acteur.tenant_id();
    let en_cours: bool = sqlx::query_scalar(
        "SELECT EXISTS (SELECT 1 FROM refunds
          WHERE tenant_id = $1 AND payment_id = $2 AND status IN ('requested', 'approved'))",
    )
    .bind(tenant_id)
    .bind(paiement)
    .fetch_one(&mut **op)
    .await?;
    if en_cours {
        return Err(ErreurApi::conflit(
            "CREDIT_UNDER_REFUND",
            "Un remboursement de ce paiement est en cours : attendez sa décision avant d'utiliser le crédit.",
        ));
    }
    Ok(())
}
