//! Reçu d'un remboursement (FR-FIN-009) : la preuve que l'argent a été rendu, à
//! qui et comment. Comme le reçu d'un paiement, c'est un instantané immuable et
//! chaque impression redonne les mêmes octets.

use axum::extract::{Path, State};
use axum::http::{StatusCode, header};
use axum::response::IntoResponse;
use chrono::{DateTime, Utc};
use edition::{Bloc, Document, Format, Image, Marges, Style};
use kernel::Devise;
use serde::Deserialize;
use serde_json::{Value, json};
use socle::{Acteur, AppState, ErreurApi, Operation, Resultat};
use uuid::Uuid;

use crate::commun::{Etablissement, nom_personne};
use crate::lettres::montant_en_lettres;
use crate::recu_pdf::{Ecole, Eleve, Mode, entete, montant};
use crate::recus::{exiger_acces, image};

const INTROUVABLE: &str = "Remboursement introuvable.";

/// Paramètres : établissement, remboursement, nom de repli de l'école, fuseau. Un
/// caissier sans nom enregistré reste en blanc : son adresse e-mail n'y figure pas.
const INSTANTANE: &str = concat!(
    "SELECT jsonb_build_object(
        'version', 1,
        'refund_number', f.number,
        'payment_number', p.number,
        'receipt_number', (SELECT r.number FROM receipts r
            WHERE r.tenant_id = p.tenant_id AND r.payment_id = p.id),
        'local_date', to_char(f.paid_at AT TIME ZONE $4, 'DD/MM/YYYY'),
        'local_time', to_char(f.paid_at AT TIME ZONE $4, 'HH24:MI'),
        'school', coalesce((SELECT jsonb_build_object('name', e.name,
                'approval_number', e.approval_number, 'address', e.address, 'commune', e.commune,
                'province', e.education_province, 'phone', e.phone, 'email', e.email,
                'motto', e.motto) || jsonb_strip_nulls(jsonb_build_object(
                    'logo_image_id', e.logo_image_id))
            FROM schools e WHERE e.tenant_id = f.tenant_id), jsonb_build_object('name', $3::text)),
        'academic_year', y.name,
        'student', jsonb_build_object('matricule', s.matricule, 'display_name', ",
    nom_personne!(),
    "),
        'class_name', (SELECT c.display_name FROM enrollments e
            JOIN classes c ON c.tenant_id = e.tenant_id AND c.id = e.class_id
           WHERE e.tenant_id = p.tenant_id AND e.student_id = p.student_id
             AND e.academic_year_id = p.academic_year_id
           ORDER BY (e.status = 'active') DESC, e.enrollment_date DESC LIMIT 1),
        'beneficiary_name', coalesce(f.beneficiary_name, p.payer_name),
        'reason', f.reason,
        'amount_minor', f.amount_minor, 'currency', f.currency,
        'base_amount_minor', f.base_amount_minor, 'base_currency', p.base_currency,
        'method', jsonb_build_object('name', m.name),
        'reference', f.payment_reference,
        'cash_register', (SELECT g.name FROM cash_sessions k
            JOIN cash_registers g ON g.tenant_id = k.tenant_id AND g.id = k.cash_register_id
           WHERE k.tenant_id = f.tenant_id AND k.id = f.cash_session_id),
        'cashier', (SELECT concat_ws(' ', c.first_name, c.last_name) FROM persons c
            WHERE c.tenant_id = f.tenant_id AND c.user_id = f.paid_by))
     FROM refunds f
     JOIN payments p ON p.tenant_id = f.tenant_id AND p.id = f.payment_id
     JOIN academic_years y ON y.tenant_id = p.tenant_id AND y.id = p.academic_year_id
     JOIN payment_methods m ON m.tenant_id = f.tenant_id AND m.id = f.payment_method_id
     JOIN students s ON s.tenant_id = p.tenant_id AND s.id = p.student_id
     JOIN persons pe ON pe.tenant_id = s.tenant_id AND pe.id = s.person_id
     WHERE f.tenant_id = $1 AND f.id = $2 AND f.status = 'paid'"
);

/// Émet le reçu d'un remboursement versé, une seule fois : deux ouvertures
/// simultanées d'un ancien remboursement n'en créent qu'un.
pub async fn emettre(op: &mut Operation<'_>, remboursement: Uuid) -> Result<(), ErreurApi> {
    let (tenant_id, user_id) = (op.acteur.tenant_id(), op.acteur.user_id());
    let etablissement = Etablissement::lire(op).await?;
    let instantane: Option<Value> = sqlx::query_scalar(INSTANTANE)
        .bind(tenant_id)
        .bind(remboursement)
        .bind(&etablissement.nom)
        .bind(&etablissement.fuseau)
        .fetch_optional(&mut **op)
        .await?;
    let instantane = instantane.ok_or_else(|| {
        ErreurApi::conflit(
            "REFUND_NOT_PAID",
            "Ce remboursement n'est pas encore versé : il n'a pas de reçu.",
        )
    })?;
    sqlx::query(
        "INSERT INTO refund_receipts (id, tenant_id, refund_id, number, snapshot, checksum, issued_by)
         VALUES ($1, $2, $3, $4, $5,
                 encode(sha256(convert_to($5::jsonb::text, 'UTF8')), 'hex'), $6)
         ON CONFLICT (tenant_id, refund_id) DO NOTHING",
    )
    .bind(Uuid::now_v7())
    .bind(tenant_id)
    .bind(remboursement)
    .bind(instantane["refund_number"].as_str())
    .bind(&instantane)
    .bind(user_id)
    .execute(&mut **op)
    .await?;
    Ok(())
}

#[derive(Debug, sqlx::FromRow)]
struct Recu {
    number: String,
    snapshot: Value,
    checksum: String,
    intact: bool,
    issued_at: DateTime<Utc>,
}

async fn lire(op: &mut Operation<'_>, remboursement: Uuid) -> Result<Option<Recu>, ErreurApi> {
    let tenant_id = op.acteur.tenant_id();
    Ok(sqlx::query_as(
        "SELECT number, snapshot, checksum, issued_at,
                checksum = encode(sha256(convert_to(snapshot::text, 'UTF8')), 'hex') AS intact
         FROM refund_receipts WHERE tenant_id = $1 AND refund_id = $2",
    )
    .bind(tenant_id)
    .bind(remboursement)
    .fetch_optional(&mut **op)
    .await?)
}

/// `GET /finance/refunds/{id}/pdf`. Un parent ouvre celui de son enfant, comme un
/// reçu de paiement.
pub async fn pdf(acteur: Acteur, State(etat): State<AppState>, Path(id): Path<Uuid>) -> Resultat {
    let mut op = acteur.ouvrir_membre(&etat).await?;
    let eleve: Option<Uuid> = sqlx::query_scalar(
        "SELECT p.student_id FROM refunds f
         JOIN payments p ON p.tenant_id = f.tenant_id AND p.id = f.payment_id
         WHERE f.tenant_id = $1 AND f.id = $2",
    )
    .bind(acteur.tenant_id())
    .bind(id)
    .fetch_optional(&mut *op)
    .await?;
    exiger_acces(&mut op, eleve, INTROUVABLE).await?;
    let recu = match lire(&mut op, id).await? {
        Some(recu) => recu,
        // Versé avant que les remboursements aient leur reçu.
        None => {
            emettre(&mut op, id).await?;
            lire(&mut op, id)
                .await?
                .ok_or_else(|| ErreurApi::interne(&"reçu de remboursement émis puis introuvable"))?
        }
    };
    if !recu.intact {
        return Err(ErreurApi::interne(&format!(
            "empreinte du reçu du remboursement {id} différente de son instantané"
        )));
    }
    let logo = image(&mut op, &recu.snapshot["school"]["logo_image_id"]).await?;
    let fichier = composer(&recu, logo.map(|(image, _)| image))?;
    op.auditer(
        "receipt.downloaded",
        "refund",
        Some(id),
        None,
        Some(&json!({ "number": recu.number })),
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

#[derive(Debug, Deserialize)]
struct Instantane {
    payment_number: String,
    receipt_number: Option<String>,
    local_date: String,
    local_time: String,
    school: Ecole,
    academic_year: String,
    student: Eleve,
    class_name: Option<String>,
    beneficiary_name: String,
    reason: String,
    amount_minor: i64,
    currency: Devise,
    base_amount_minor: i64,
    base_currency: Devise,
    method: Mode,
    reference: Option<String>,
    cash_register: Option<String>,
    cashier: Option<String>,
}

fn composer(recu: &Recu, logo: Option<Image>) -> Result<Vec<u8>, ErreurApi> {
    let vu: Instantane =
        serde_json::from_value(recu.snapshot.clone()).map_err(|err| ErreurApi::interne(&err))?;
    let titre = format!("Reçu de remboursement {}", recu.number);
    let mut doc = Document::nouveau(Format::A5Portrait, Marges::toutes(12.0));
    doc.titre(titre.clone())
        .auteur(vu.school.name.clone())
        .cree_le(recu.issued_at);
    // Le pied tient sur une ligne : plus long, il perdrait l'empreinte.
    doc.pied(format!(
        "{titre} · Empreinte {}",
        &recu.checksum[..recu.checksum.len().min(12)]
    ));
    let quand = format!("{} à {}", vu.local_date, vu.local_time);
    entete(
        &mut doc,
        &vu.school,
        &["REÇU", &format!("Remboursement {}", recu.number), &quand],
        logo,
        true,
    );

    let mut champs = vec![
        ("Remis à", vu.beneficiary_name.as_str()),
        ("Mode", vu.method.name.as_str()),
        ("Élève", vu.student.display_name.as_str()),
        ("Matricule", vu.student.matricule.as_str()),
        ("Classe", vu.class_name.as_deref().unwrap_or("—")),
        ("Année", vu.academic_year.as_str()),
        ("Paiement", vu.payment_number.as_str()),
    ];
    if let Some(origine) = vu.receipt_number.as_deref() {
        champs.push(("Reçu d'origine", origine));
    }
    if let Some(reference) = vu.reference.as_deref() {
        champs.push(("Référence", reference));
    }
    if let Some(caisse) = vu.cash_register.as_deref() {
        champs.push(("Caisse", caisse));
    }
    doc.champs(2, &champs, &Style::corps().taille(9.0));
    doc.espace(5.0);

    doc.reserver(34.0);
    doc.encadrer(3.0, |doc| {
        doc.colonnes(
            4.0,
            &[
                Bloc::nouveau(1.0).ligne("Montant rendu", Style::corps().taille(10.0)),
                Bloc::nouveau(2.0).ligne(
                    montant(vu.amount_minor, vu.currency),
                    Style::titre().droite(),
                ),
            ],
        );
        doc.paragraphe(
            &format!(
                "Arrêté à la somme de {}.",
                montant_en_lettres(vu.amount_minor, vu.currency)
            ),
            &Style::corps().taille(8.5).italique(),
        );
        if vu.currency != vu.base_currency {
            doc.espace(1.0);
            doc.paragraphe(
                &format!(
                    "Soit {}, au taux du paiement d'origine.",
                    montant(vu.base_amount_minor, vu.base_currency)
                ),
                &Style::corps().taille(8.5),
            );
        }
    });
    doc.espace(4.0);
    doc.paragraphe(
        &format!("Motif : {}", vu.reason),
        &Style::corps().taille(9.0),
    );

    let nom = Style::corps().taille(8.5);
    doc.reserver(30.0);
    doc.espace(10.0);
    doc.colonnes(
        10.0,
        &[
            Bloc::nouveau(1.0)
                .ligne("La personne remboursée, signature", Style::mention())
                .ligne(vu.beneficiary_name.as_str(), nom),
            Bloc::nouveau(1.0)
                .ligne(
                    "Le caissier, signature et cachet",
                    Style::mention().droite(),
                )
                .ligne(vu.cashier.as_deref().unwrap_or_default(), nom.droite()),
        ],
    );
    Ok(doc.terminer())
}
