//! Reçus (US-13-05). Le reçu est un instantané immuable, émis avec le paiement :
//! chaque impression repart de lui et redonne les mêmes octets. Une annulation
//! ou un remboursement ultérieur s'y ajoute comme mention, sans le réécrire.

use axum::Json;
use axum::extract::{Path, State};
use axum::http::{StatusCode, header};
use axum::response::IntoResponse;
use chrono::{DateTime, Utc};
use edition::Image;
use serde_json::{Value, json};
use socle::{Acteur, AppState, ErreurApi, Operation, Resultat};
use uuid::Uuid;

use crate::commun::{Etablissement, exiger_eleve, nom_personne};
use crate::recu_pdf;

const RECU_INTROUVABLE: &str = "Reçu introuvable.";

/// Paramètres : établissement, paiement, nom de repli de l'école. Les taux sont
/// des chaînes : aucun flottant dans l'instantané. Le reçu est remis à la
/// famille : un caissier sans nom enregistré y reste en blanc, son adresse e-mail
/// n'y figure jamais. Le logo et la signature du jour y entrent par leur
/// identifiant : l'image citée ne change plus.
const INSTANTANE: &str = concat!(
    "SELECT jsonb_build_object(
        'version', 2,
        'payment_number', p.number,
        'paid_at', p.paid_at,
        'local_date', to_char(p.paid_at AT TIME ZONE $4, 'DD/MM/YYYY'),
        'local_time', CASE WHEN p.paid_at = p.created_at
            THEN to_char(p.paid_at AT TIME ZONE $4, 'HH24:MI') END,
        'recorded_on', CASE WHEN p.paid_at <> p.created_at
            THEN to_char(p.created_at AT TIME ZONE $4, 'DD/MM/YYYY') END,
        'mentions', (SELECT jsonb_strip_nulls(jsonb_build_object(
                'payment_terms', r.payment_terms, 'bank_details', r.bank_details,
                'footer', r.footer))
            FROM finance_settings r WHERE r.tenant_id = p.tenant_id),
        'school', coalesce((SELECT jsonb_build_object('name', e.name, 'legal_name', e.legal_name,
                'approval_number', e.approval_number, 'address', e.address, 'commune', e.commune,
                'province', e.education_province, 'phone', e.phone, 'email', e.email,
                'motto', e.motto) || jsonb_strip_nulls(jsonb_build_object(
                    'logo_image_id', e.logo_image_id,
                    'signature', CASE WHEN e.signature_image_id IS NOT NULL THEN
                        jsonb_build_object('image_id', e.signature_image_id,
                            'name', e.signatory_name, 'title', e.signatory_title) END))
            FROM schools e WHERE e.tenant_id = p.tenant_id), jsonb_build_object('name', $3::text)),
        'academic_year', y.name,
        'student', jsonb_build_object('id', s.id, 'matricule', s.matricule, 'display_name', ",
    nom_personne!(),
    "),
        'class_name', (SELECT c.display_name FROM enrollments e
            JOIN classes c ON c.tenant_id = e.tenant_id AND c.id = e.class_id
           WHERE e.tenant_id = p.tenant_id AND e.student_id = p.student_id
             AND e.academic_year_id = p.academic_year_id
           ORDER BY (e.status = 'active') DESC, e.enrollment_date DESC LIMIT 1),
        'payer_name', p.payer_name,
        'amount_minor', p.amount_minor, 'currency', p.currency,
        'base_amount_minor', p.base_amount_minor, 'base_currency', p.base_currency,
        'exchange_rate', (SELECT jsonb_build_object('from_currency', t.from_currency,
                'to_currency', t.to_currency, 'rate', trim_scale(t.rate)::text,
                'effective_on', to_char(t.effective_at AT TIME ZONE $4, 'DD/MM/YYYY'))
            FROM exchange_rates t WHERE t.tenant_id = p.tenant_id AND t.id = p.exchange_rate_id),
        'method', jsonb_build_object('name', m.name, 'kind', m.kind),
        'reference', p.reference,
        'cash_register', (SELECT g.name FROM cash_registers g
            WHERE g.tenant_id = p.tenant_id AND g.id = p.cash_register_id),
        'cashier', (SELECT concat_ws(' ', c.first_name, c.last_name) FROM persons c
            WHERE c.tenant_id = p.tenant_id AND c.user_id = p.cashier_user_id),
        'allocations', (SELECT coalesce(jsonb_agg(jsonb_build_object(
                'invoice_number', i.number, 'invoice_currency', i.currency,
                'amount_invoice_minor', a.amount_invoice_minor,
                'amount_payment_minor', a.amount_payment_minor,
                'balance_after_minor', i.balance_minor) ORDER BY a.id), '[]'::jsonb)
            FROM payment_allocations a
            JOIN invoices i ON i.tenant_id = a.tenant_id AND i.id = a.invoice_id
           WHERE a.tenant_id = p.tenant_id AND a.payment_id = p.id),
        'credit_minor', coalesce((SELECT x.amount_minor FROM student_credits x
            WHERE x.tenant_id = p.tenant_id AND x.source_payment_id = p.id), 0))
     FROM payments p
     JOIN academic_years y ON y.tenant_id = p.tenant_id AND y.id = p.academic_year_id
     JOIN payment_methods m ON m.tenant_id = p.tenant_id AND m.id = p.payment_method_id
     JOIN students s ON s.tenant_id = p.tenant_id AND s.id = p.student_id
     JOIN persons pe ON pe.tenant_id = s.tenant_id AND pe.id = s.person_id
     WHERE p.tenant_id = $1 AND p.id = $2"
);

/// Émet le reçu d'un paiement qui vient d'être écrit. L'empreinte est calculée
/// par la base sur la forme canonique du `jsonb`, donc vérifiable plus tard.
pub async fn emettre(
    op: &mut Operation<'_>,
    paiement: Uuid,
    etablissement: &Etablissement,
) -> Result<String, ErreurApi> {
    let (tenant_id, user_id) = (op.acteur.tenant_id(), op.acteur.user_id());
    let mut instantane: Value = sqlx::query_scalar(INSTANTANE)
        .bind(tenant_id)
        .bind(paiement)
        .bind(&etablissement.nom)
        .bind(&etablissement.fuseau)
        .fetch_one(&mut **op)
        .await?;
    let numero = op.numero("receipt", etablissement.annee_civile()).await?;
    instantane["receipt_number"] = json!(numero);
    sqlx::query(
        "INSERT INTO receipts (id, tenant_id, payment_id, number, snapshot, checksum, issued_by)
         VALUES ($1, $2, $3, $4, $5,
                 encode(sha256(convert_to($5::jsonb::text, 'UTF8')), 'hex'), $6)",
    )
    .bind(Uuid::now_v7())
    .bind(tenant_id)
    .bind(paiement)
    .bind(&numero)
    .bind(&instantane)
    .bind(user_id)
    .execute(&mut **op)
    .await?;
    Ok(numero)
}

#[derive(Debug, sqlx::FromRow)]
pub struct Recu {
    pub id: Uuid,
    pub payment_id: Uuid,
    pub student_id: Uuid,
    pub number: String,
    pub snapshot: Value,
    pub checksum: String,
    intact: bool,
    pub issued_at: DateTime<Utc>,
    pub status: String,
    pub reversed_at: Option<DateTime<Utc>>,
    /// Date locale d'annulation, telle qu'imprimée.
    pub annule_le: Option<String>,
    pub refunded_minor: i64,
}

/// L'élève est-il l'enfant de l'acteur ? Le lien actif et vérifié compte, pas le
/// rôle (contrats-modules § 4.12) : un enseignant de l'école paie aussi pour son
/// enfant. L'élève lui-même ne voit pas les finances sans permission.
async fn enfant_de_l_acteur(op: &mut Operation<'_>, eleve: Uuid) -> Result<bool, ErreurApi> {
    let (tenant_id, user_id) = (op.acteur.tenant_id(), op.acteur.user_id());
    Ok(sqlx::query_scalar(
        "SELECT EXISTS (
             SELECT 1 FROM persons p
             JOIN guardians g
               ON g.tenant_id = p.tenant_id AND g.person_id = p.id AND g.status = 'active'
             JOIN guardian_students gs ON gs.tenant_id = g.tenant_id AND gs.guardian_id = g.id
              AND gs.status = 'active' AND gs.verified_at IS NOT NULL
             JOIN students s
               ON s.tenant_id = gs.tenant_id AND s.id = gs.student_id AND s.status <> 'archived'
             WHERE p.tenant_id = $1 AND p.user_id = $2 AND s.id = $3)",
    )
    .bind(tenant_id)
    .bind(user_id)
    .bind(eleve)
    .fetch_one(&mut **op)
    .await?)
}

/// Un parent ouvre les reçus de ses enfants ; toute autre personne a besoin de
/// `payment.read` et du bon périmètre. `eleve` est absent si la pièce n'existe pas.
pub async fn exiger_acces(
    op: &mut Operation<'_>,
    eleve: Option<Uuid>,
    absent: &'static str,
) -> Result<(), ErreurApi> {
    if let Some(eleve) = eleve
        && enfant_de_l_acteur(op, eleve).await?
    {
        return Ok(());
    }
    op.exiger("payment.read")?;
    let eleve = eleve.ok_or_else(|| ErreurApi::introuvable(absent))?;
    exiger_eleve(op, "payment.read", eleve, absent).await
}

/// Lit un reçu accessible à l'acteur ; une empreinte différente révèle une
/// altération en base et bloque l'impression.
async fn charger(op: &mut Operation<'_>, id: Uuid) -> Result<Recu, ErreurApi> {
    let tenant_id = op.acteur.tenant_id();
    let recu: Option<Recu> = sqlx::query_as(
        "SELECT r.id, r.payment_id, p.student_id, r.number, r.snapshot, r.checksum, r.issued_at,
                r.checksum = encode(sha256(convert_to(r.snapshot::text, 'UTF8')), 'hex') AS intact,
                p.status, p.reversed_at,
                to_char(p.reversed_at AT TIME ZONE (SELECT timezone FROM tenant_courant()),
                        'DD/MM/YYYY') AS annule_le,
                (SELECT coalesce(sum(f.amount_minor), 0)::bigint FROM refunds f
                  WHERE f.tenant_id = p.tenant_id AND f.payment_id = p.id AND f.status = 'paid')
                    AS refunded_minor
         FROM receipts r
         JOIN payments p ON p.tenant_id = r.tenant_id AND p.id = r.payment_id
         WHERE r.tenant_id = $1 AND r.id = $2",
    )
    .bind(tenant_id)
    .bind(id)
    .fetch_optional(&mut **op)
    .await?;
    let eleve = recu.as_ref().map(|recu| recu.student_id);
    exiger_acces(op, eleve, RECU_INTROUVABLE).await?;
    let recu = recu.ok_or_else(|| ErreurApi::introuvable(RECU_INTROUVABLE))?;
    if !recu.intact {
        return Err(ErreurApi::interne(&format!(
            "empreinte du reçu {id} différente de son instantané"
        )));
    }
    Ok(recu)
}

pub async fn lire(acteur: Acteur, State(etat): State<AppState>, Path(id): Path<Uuid>) -> Resultat {
    let mut op = acteur.ouvrir(&etat, "payment.read").await?;
    let recu = charger(&mut op, id).await?;
    op.valider().await?;
    Ok(Json(json!({
        "id": recu.id,
        "number": recu.number,
        "payment_id": recu.payment_id,
        "issued_at": recu.issued_at,
        "status": recu.status,
        "reversed_at": recu.reversed_at,
        "refunded_minor": recu.refunded_minor,
        "checksum": recu.checksum,
        "snapshot": recu.snapshot,
    }))
    .into_response())
}

/// Image citée par l'instantané, avec le rapport de sa largeur à sa hauteur ;
/// `None` pour un reçu émis sans elle.
pub async fn image(op: &mut Operation<'_>, id: &Value) -> Result<Option<(Image, f64)>, ErreurApi> {
    let Some(id) = id.as_str().and_then(|id| Uuid::parse_str(id).ok()) else {
        return Ok(None);
    };
    let (contenu, largeur, hauteur): (Vec<u8>, i32, i32) = sqlx::query_as(
        "SELECT content, width, height FROM school_images WHERE tenant_id = $1 AND id = $2",
    )
    .bind(op.acteur.tenant_id())
    .bind(id)
    .fetch_one(&mut **op)
    .await?;
    let image = Image::lire(&contenu).map_err(|err| ErreurApi::interne(&err))?;
    Ok(Some((image, f64::from(largeur) / f64::from(hauteur))))
}

pub async fn pdf(acteur: Acteur, State(etat): State<AppState>, Path(id): Path<Uuid>) -> Resultat {
    let mut op = acteur.ouvrir_membre(&etat).await?;
    let recu = charger(&mut op, id).await?;
    let ecole = &recu.snapshot["school"];
    let logo = image(&mut op, &ecole["logo_image_id"]).await?;
    let signature = image(&mut op, &ecole["signature"]["image_id"]).await?;
    let fichier = recu_pdf::composer(&recu, logo, signature)?;
    op.auditer(
        "receipt.downloaded",
        "receipt",
        Some(id),
        None,
        Some(&json!({ "number": recu.number, "payment_id": recu.payment_id })),
    )
    .await?;
    op.valider().await?;
    Ok((
        StatusCode::OK,
        [
            (header::CONTENT_TYPE, "application/pdf".to_string()),
            (
                header::CONTENT_DISPOSITION,
                format!("inline; filename=\"recu-{}.pdf\"", recu.number),
            ),
            (header::CACHE_CONTROL, "private, no-store".to_string()),
        ],
        fichier,
    )
        .into_response())
}
